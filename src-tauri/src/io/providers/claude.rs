use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::config::settings::app_data_dir;
use crate::domain::attention::{evaluate_attention_state, AttentionSignals};
use crate::domain::detector::DetectionRoots;
use crate::domain::parser::{
    build_local_activity_fallback, parse_claude_oauth_usage, parse_claude_statusline, ParsedQuota,
};
use crate::io::providers::{has_running_process, latest_mtime_secs, ProviderAdapter};
use crate::models::provider::{ProviderId, ProviderSnapshot};

pub struct ClaudeAdapter;

const QUOTAPULSE_HOOK_MARKER: &str = "QuotaPulse\\hooks";
const OAUTH_USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const OAUTH_CACHE_TTL: Duration = Duration::from_secs(60);

struct OAuthCache {
    fetched_at: Instant,
    quota: Option<ParsedQuota>,
}

static CLAUDE_OAUTH_CACHE: Mutex<Option<OAuthCache>> = Mutex::new(None);

#[derive(Debug, Deserialize)]
struct ClaudeCredentialsFile {
    #[serde(rename = "claudeAiOauth")]
    claude_ai_oauth: Option<ClaudeOAuthToken>,
}

#[derive(Debug, Deserialize)]
struct ClaudeOAuthToken {
    #[serde(rename = "accessToken")]
    access_token: Option<String>,
}

fn query_claude_oauth_usage_cached(
    roots: &DetectionRoots,
    now_unix_secs: i64,
) -> Option<ParsedQuota> {
    {
        let guard = CLAUDE_OAUTH_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = guard.as_ref() {
            if cached.fetched_at.elapsed() < OAUTH_CACHE_TTL {
                return cached.quota.clone();
            }
        }
    }

    let cred_path = roots.user_profile.join(r".claude\.credentials.json");
    let token = fs::read_to_string(cred_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<ClaudeCredentialsFile>(&raw).ok())
        .and_then(|c| c.claude_ai_oauth)
        .and_then(|o| o.access_token)
        .filter(|t| !t.trim().is_empty());

    let quota = token.and_then(|access_token| {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(3))
            .build()
            .ok()?;
        let resp = client
            .get(OAUTH_USAGE_URL)
            .header("Authorization", format!("Bearer {access_token}"))
            .header("anthropic-beta", "oauth-2025-04-20")
            .header("User-Agent", "QuotaPulse/0.2")
            .send()
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let body = resp.text().ok()?;
        parse_claude_oauth_usage(&body, now_unix_secs).ok()
    });

    let mut guard = CLAUDE_OAUTH_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(OAuthCache {
        fetched_at: Instant::now(),
        quota: quota.clone(),
    });
    quota
}

#[derive(Debug, Deserialize)]
struct ClaudeAttentionEvent {
    needs_input_at: Option<i64>,
    stopped_at: Option<i64>,
}

fn events_dir() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("events"))
}

fn read_attention_event() -> (Option<i64>, Option<i64>) {
    let Some(path) = events_dir().map(|d| d.join("claude_attention.json")) else {
        return (None, None);
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return (None, None);
    };
    match serde_json::from_str::<ClaudeAttentionEvent>(&raw) {
        Ok(ev) => (ev.needs_input_at, ev.stopped_at),
        Err(_) => (None, None),
    }
}

impl ProviderAdapter for ClaudeAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::ClaudeCode
    }

    fn collect(
        &self,
        roots: &DetectionRoots,
        running_procs: &HashSet<String>,
        now_unix_secs: i64,
    ) -> ProviderSnapshot {
        let parsed = events_dir()
            .map(|d| d.join("claude_statusline.json"))
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|raw| parse_claude_statusline(&raw, now_unix_secs).ok())
            .or_else(|| query_claude_oauth_usage_cached(roots, now_unix_secs))
            .unwrap_or_else(|| build_local_activity_fallback(ProviderId::ClaudeCode, "local-logs"));

        let (needs_at, stopped_at) = read_attention_event();
        let projects_dir = roots.user_profile.join(r".claude\projects");
        let last_activity_at = latest_mtime_secs(&projects_dir, 3);
        let process_running = has_running_process(running_procs, &["claude.exe"]);

        let attention = evaluate_attention_state(
            &AttentionSignals {
                hook_needs_input_at: needs_at,
                hook_stopped_at: stopped_at,
                last_activity_at,
                process_running,
            },
            now_unix_secs,
        );

        ProviderSnapshot {
            id: ProviderId::ClaudeCode,
            name: ProviderId::ClaudeCode.display_name().to_string(),
            attention,
            primary_percent: parsed.primary_percent,
            weekly_percent: parsed.weekly_percent,
            windows: parsed.windows,
            data_source: parsed.data_source,
            can_focus_window: process_running,
        }
    }
}

fn ps_single_quote_escape(path: &std::path::Path) -> String {
    path.display().to_string().replace('\'', "''")
}

fn entry_has_quotapulse_marker(val: &serde_json::Value) -> bool {
    val.to_string().contains(QUOTAPULSE_HOOK_MARKER)
}

fn upsert_hook_entry(
    hooks_obj: &mut serde_json::Map<String, serde_json::Value>,
    event_name: &str,
    command: String,
) {
    let arr = hooks_obj
        .entry(event_name.to_string())
        .or_insert_with(|| serde_json::json!([]))
        .as_array_mut();

    let Some(list) = arr else {
        return;
    };
    list.retain(|item| !entry_has_quotapulse_marker(item));
    list.push(serde_json::json!({
        "hooks": [{
            "type": "command",
            "command": command
        }]
    }));
}

fn remove_hook_entry(hooks_obj: &mut serde_json::Map<String, serde_json::Value>, event_name: &str) {
    if let Some(list) = hooks_obj.get_mut(event_name).and_then(|v| v.as_array_mut()) {
        list.retain(|item| !entry_has_quotapulse_marker(item));
        if list.is_empty() {
            hooks_obj.remove(event_name);
        }
    }
}

/// Safely merges or removes QuotaPulse hooks in `~/.claude/settings.json` with one-time `.bak` preservation.
pub fn configure_claude_hooks(enabled: bool) -> Result<(), String> {
    let home = dirs::home_dir().ok_or_else(|| "cannot resolve user home directory".to_string())?;
    let claude_dir = home.join(".claude");
    if !claude_dir.exists() {
        return Err("Claude Code directory ~/.claude not found".to_string());
    }

    let settings_path = claude_dir.join("settings.json");
    if settings_path.exists() {
        let backup_path = claude_dir.join("settings.json.quotapulse.bak");
        if !backup_path.exists() {
            fs::copy(&settings_path, &backup_path)
                .map_err(|e| format!("failed to backup settings.json: {e}"))?;
        }
    }

    let mut root: serde_json::Value = if settings_path.exists() {
        let raw = fs::read_to_string(&settings_path)
            .map_err(|e| format!("failed to read settings.json: {e}"))?;
        serde_json::from_str(&raw).map_err(|e| format!("invalid settings.json: {e}"))?
    } else {
        serde_json::json!({})
    };

    let obj = root
        .as_object_mut()
        .ok_or_else(|| "settings.json root is not an object".to_string())?;

    let data_dir = app_data_dir().ok_or_else(|| "cannot resolve %LOCALAPPDATA%".to_string())?;
    let events = data_dir.join("events");
    let hooks_dir = data_dir.join("hooks");
    fs::create_dir_all(&events).map_err(|e| format!("failed to create events dir: {e}"))?;
    fs::create_dir_all(&hooks_dir).map_err(|e| format!("failed to create hooks dir: {e}"))?;

    if enabled {
        let status_script = hooks_dir.join("statusline_capture.ps1");
        let attention_script = hooks_dir.join("attention_capture.ps1");
        let status_target = events.join("claude_statusline.json");
        let attention_target = events.join("claude_attention.json");

        let ps_status = format!(
            "$raw = [Console]::In.ReadToEnd(); if ($raw) {{ Set-Content -Path '{}' -Value $raw -Encoding UTF8 }}",
            ps_single_quote_escape(&status_target)
        );
        // Compatible with Windows PowerShell 5.1 (uses PSCustomObject instead of -AsHashtable).
        let ps_attention = format!(
            "param([string]$Kind)\n$now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()\n$path = '{}'\n$cur = New-Object PSObject\nif (Test-Path $path) {{\n  try {{ $loaded = Get-Content $path -Raw | ConvertFrom-Json; if ($loaded) {{ $cur = $loaded }} }} catch {{}}\n}}\nif ($Kind -eq 'needs_input') {{\n  $cur | Add-Member -MemberType NoteProperty -Name 'needs_input_at' -Value $now -Force\n}} else {{\n  $cur | Add-Member -MemberType NoteProperty -Name 'stopped_at' -Value $now -Force\n}}\n$cur | ConvertTo-Json | Set-Content -Path $path -Encoding UTF8\n",
            ps_single_quote_escape(&attention_target)
        );

        fs::write(&status_script, ps_status)
            .map_err(|e| format!("failed to write statusline hook script: {e}"))?;
        fs::write(&attention_script, ps_attention)
            .map_err(|e| format!("failed to write attention hook script: {e}"))?;

        let should_write_statusline = match obj.get("statusLine") {
            None => true,
            Some(existing) => entry_has_quotapulse_marker(existing),
        };
        if should_write_statusline {
            obj.insert(
                "statusLine".to_string(),
                serde_json::json!({
                    "type": "command",
                    "command": format!("powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\"", status_script.display())
                }),
            );
        }

        let hooks = obj
            .entry("hooks")
            .or_insert_with(|| serde_json::json!({}))
            .as_object_mut()
            .ok_or_else(|| "settings.json hooks field is not an object".to_string())?;

        upsert_hook_entry(
            hooks,
            "Notification",
            format!(
                "powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\" -Kind needs_input",
                attention_script.display()
            ),
        );
        upsert_hook_entry(
            hooks,
            "Stop",
            format!(
                "powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\" -Kind stop",
                attention_script.display()
            ),
        );
    } else {
        if obj
            .get("statusLine")
            .is_some_and(entry_has_quotapulse_marker)
        {
            obj.remove("statusLine");
        }
        if let Some(hooks) = obj.get_mut("hooks").and_then(|v| v.as_object_mut()) {
            remove_hook_entry(hooks, "Notification");
            remove_hook_entry(hooks, "Stop");
        }
    }

    let formatted = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("failed to serialize settings.json: {e}"))?;
    let tmp_path = settings_path.with_extension("json.quotapulse.tmp");
    fs::write(&tmp_path, formatted)
        .map_err(|e| format!("failed to write temp settings.json: {e}"))?;
    fs::rename(&tmp_path, &settings_path)
        .map_err(|e| format!("failed to commit settings.json: {e}"))
}
