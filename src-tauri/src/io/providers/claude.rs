use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, UNIX_EPOCH};

use chrono::DateTime;
use serde::{Deserialize, Serialize};

use crate::config::constants::WORKING_STATE_TTL_SECS;
use crate::config::settings::app_data_dir;
use crate::domain::attention::{evaluate_attention_state, AttentionSignals};
use crate::domain::detector::DetectionRoots;
use crate::domain::parser::{parse_claude_oauth_usage, parse_claude_statusline, ParsedQuota};
use crate::io::providers::cache::resolve_quota_with_cache;
use crate::io::providers::{has_running_process, latest_mtime_secs, ProviderAdapter};
use crate::models::provider::{ProviderId, ProviderSnapshot};

pub struct ClaudeAdapter;

const QUOTAPULSE_HOOK_MARKER: &str = "quotapulse/hooks";
const LEGACY_WORK_EVENTS: [&str; 2] = ["PreToolUse", "PostToolUse"];
const OAUTH_USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const OAUTH_CACHE_TTL: Duration = Duration::from_secs(90);
const OAUTH_ERROR_BACKOFF: Duration = Duration::from_secs(120);
const STATUSLINE_STALE_SECS: i64 = 600;

struct OAuthCache {
    next_fetch_after: Instant,
    rate_limited_until: Option<Instant>,
    last_good: Option<ParsedQuota>,
    stale: bool,
    hydrated: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedOAuthCache {
    quota: ParsedQuota,
}

static CLAUDE_OAUTH_CACHE: Mutex<Option<OAuthCache>> = Mutex::new(None);
static CLAUDE_HTTP_CLIENT: std::sync::OnceLock<Option<reqwest::blocking::Client>> =
    std::sync::OnceLock::new();

fn shared_claude_client() -> Option<&'static reqwest::blocking::Client> {
    CLAUDE_HTTP_CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(Duration::from_millis(2500))
                .build()
                .ok()
        })
        .as_ref()
}

#[derive(Debug, Deserialize)]
struct ClaudeCredentialsFile {
    #[serde(rename = "claudeAiOauth")]
    claude_ai_oauth: Option<ClaudeOAuthToken>,
}

#[derive(Debug, Deserialize)]
struct ClaudeOAuthToken {
    #[serde(rename = "accessToken")]
    access_token: Option<String>,
    #[serde(rename = "expiresAt")]
    expires_at: Option<serde_json::Value>,
}

fn claude_config_dir(roots: &DetectionRoots) -> PathBuf {
    env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| roots.user_profile.join(".claude"))
}

fn events_dir() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("events"))
}

fn file_mtime_secs(path: &Path) -> Option<i64> {
    fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}

pub(super) fn load_persisted_oauth_cache() -> Option<ParsedQuota> {
    let path = events_dir()?.join("claude_oauth_cache.json");
    let raw = fs::read_to_string(path).ok()?;
    let clean = raw.trim_start_matches('\u{feff}');
    serde_json::from_str::<PersistedOAuthCache>(clean)
        .ok()
        .map(|entry| entry.quota)
}

fn save_persisted_oauth_cache(quota: &ParsedQuota) {
    let Some(dir) = events_dir() else {
        return;
    };
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("claude_oauth_cache.json");
    let tmp = dir.join("claude_oauth_cache.json.tmp");
    if let Ok(json) = serde_json::to_string(&PersistedOAuthCache {
        quota: quota.clone(),
    }) {
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

fn token_is_expired(expires_at: Option<&serde_json::Value>, now_unix_secs: i64) -> bool {
    let Some(val) = expires_at else {
        return false;
    };
    if let Some(num) = val.as_i64() {
        let secs = if num > 10_000_000_000 {
            num / 1000
        } else {
            num
        };
        return secs <= now_unix_secs + 30;
    }
    if let Some(s) = val.as_str() {
        if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
            return dt.timestamp() <= now_unix_secs + 30;
        }
    }
    false
}

fn mark_stale(mut quota: ParsedQuota) -> ParsedQuota {
    quota.data_source = "claude-oauth-stale".to_string();
    quota
}

enum OAuthFetchOutcome {
    Success(ParsedQuota),
    RateLimited(Duration),
    Backoff(Duration),
}

fn query_claude_oauth_usage_cached(
    roots: &DetectionRoots,
    now_unix_secs: i64,
    force_refresh: bool,
) -> Option<ParsedQuota> {
    let now_inst = Instant::now();
    let last_good_snapshot = {
        let mut guard = CLAUDE_OAUTH_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let state = guard.get_or_insert_with(|| OAuthCache {
            next_fetch_after: now_inst,
            rate_limited_until: None,
            last_good: None,
            stale: false,
            hydrated: false,
        });
        if !state.hydrated {
            state.hydrated = true;
            if state.last_good.is_none() {
                state.last_good = load_persisted_oauth_cache();
                if state.last_good.is_some() {
                    state.stale = true;
                }
            }
        }
        let in_rate_limit = state
            .rate_limited_until
            .is_some_and(|until| now_inst < until);
        if in_rate_limit || (!force_refresh && now_inst < state.next_fetch_after) {
            return state
                .last_good
                .clone()
                .map(|q| if state.stale { mark_stale(q) } else { q });
        }
        state.last_good.clone()
    };

    let config_dir = claude_config_dir(roots);
    let cred_path = config_dir.join(".credentials.json");
    let oauth_token = fs::read_to_string(cred_path)
        .ok()
        .and_then(|raw| {
            serde_json::from_str::<ClaudeCredentialsFile>(raw.trim_start_matches('\u{feff}')).ok()
        })
        .and_then(|c| c.claude_ai_oauth);

    let outcome = match oauth_token {
        Some(tok)
            if !token_is_expired(tok.expires_at.as_ref(), now_unix_secs)
                && tok
                    .access_token
                    .as_deref()
                    .is_some_and(|t| !t.trim().is_empty()) =>
        {
            let access_token = tok.access_token.unwrap_or_default();
            match shared_claude_client() {
                Some(c) => match c
                    .get(OAUTH_USAGE_URL)
                    .header("Authorization", format!("Bearer {access_token}"))
                    .header("anthropic-beta", "oauth-2025-04-20")
                    .header("User-Agent", "claude-code/2.1.0")
                    .send()
                {
                    Ok(resp) if resp.status().is_success() => match resp.text() {
                        Ok(body) => match parse_claude_oauth_usage(&body, now_unix_secs) {
                            Ok(parsed) => OAuthFetchOutcome::Success(parsed),
                            Err(_) => OAuthFetchOutcome::Backoff(OAUTH_ERROR_BACKOFF),
                        },
                        Err(_) => OAuthFetchOutcome::Backoff(OAUTH_ERROR_BACKOFF),
                    },
                    Ok(resp) if resp.status().as_u16() == 429 => {
                        let retry_secs = resp
                            .headers()
                            .get("retry-after")
                            .and_then(|v| v.to_str().ok())
                            .and_then(|s| s.trim().parse::<u64>().ok())
                            .map(|s| s.clamp(120, 900))
                            .unwrap_or(180);
                        OAuthFetchOutcome::RateLimited(Duration::from_secs(retry_secs))
                    }
                    Ok(_) | Err(_) => OAuthFetchOutcome::Backoff(OAUTH_ERROR_BACKOFF),
                },
                None => OAuthFetchOutcome::Backoff(OAUTH_ERROR_BACKOFF),
            }
        }
        _ => OAuthFetchOutcome::Backoff(OAUTH_ERROR_BACKOFF),
    };

    let mut guard = CLAUDE_OAUTH_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let state = guard.get_or_insert_with(|| OAuthCache {
        next_fetch_after: Instant::now(),
        rate_limited_until: None,
        last_good: last_good_snapshot.clone(),
        stale: true,
        hydrated: true,
    });

    match outcome {
        OAuthFetchOutcome::Success(parsed) => {
            save_persisted_oauth_cache(&parsed);
            state.last_good = Some(parsed.clone());
            state.stale = false;
            state.rate_limited_until = None;
            state.next_fetch_after = Instant::now() + OAUTH_CACHE_TTL;
            Some(parsed)
        }
        OAuthFetchOutcome::RateLimited(delay) => {
            state.stale = true;
            let until = Instant::now() + delay;
            state.rate_limited_until = Some(until);
            state.next_fetch_after = until;
            state.last_good.clone().map(mark_stale)
        }
        OAuthFetchOutcome::Backoff(delay) => {
            state.stale = true;
            state.rate_limited_until = None;
            state.next_fetch_after = Instant::now() + delay;
            state.last_good.clone().map(mark_stale)
        }
    }
}

#[derive(Debug, Deserialize)]
struct ClaudeAttentionEvent {
    needs_input_at: Option<i64>,
    stopped_at: Option<i64>,
    working_at: Option<i64>,
}

fn read_attention_event() -> (Option<i64>, Option<i64>, Option<i64>) {
    let Some(path) = events_dir().map(|d| d.join("claude_attention.json")) else {
        return (None, None, None);
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return (None, None, None);
    };
    let clean = raw.trim_start_matches('\u{feff}');
    match serde_json::from_str::<ClaudeAttentionEvent>(clean) {
        Ok(ev) => (ev.needs_input_at, ev.stopped_at, ev.working_at),
        Err(_) => (None, None, None),
    }
}

fn read_fresh_statusline(now_unix_secs: i64) -> Option<ParsedQuota> {
    let path = events_dir()?.join("claude_statusline.json");
    let mtime = file_mtime_secs(&path)?;
    if now_unix_secs.saturating_sub(mtime) > STATUSLINE_STALE_SECS {
        return None;
    }
    let raw = fs::read_to_string(path).ok()?;
    parse_claude_statusline(raw.trim_start_matches('\u{feff}'), now_unix_secs).ok()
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
        self.collect_with_options(roots, running_procs, now_unix_secs, false)
    }

    fn collect_with_options(
        &self,
        roots: &DetectionRoots,
        running_procs: &HashSet<String>,
        now_unix_secs: i64,
        force_refresh: bool,
    ) -> ProviderSnapshot {
        let live = read_fresh_statusline(now_unix_secs)
            .or_else(|| query_claude_oauth_usage_cached(roots, now_unix_secs, force_refresh));
        let parsed = resolve_quota_with_cache(
            ProviderId::ClaudeCode,
            "claude",
            live,
            "local-logs",
            now_unix_secs,
        );

        let (needs_at, stopped_at, working_at) = read_attention_event();
        let config_dir = claude_config_dir(roots);
        let projects_mtime = latest_mtime_secs(&config_dir.join("projects"), 3);
        let sessions_mtime = latest_mtime_secs(&config_dir.join("sessions"), 2);
        let last_activity_at = match (projects_mtime, sessions_mtime) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        let recent_activity = last_activity_at
            .into_iter()
            .chain(working_at)
            .max()
            .is_some_and(|t| now_unix_secs.saturating_sub(t) <= WORKING_STATE_TTL_SECS);
        let process_running = has_running_process(running_procs, &["claude.exe", "claude"])
            || (recent_activity && has_running_process(running_procs, &["node.exe", "node"]));

        let attention = evaluate_attention_state(
            &AttentionSignals {
                hook_needs_input_at: needs_at,
                hook_stopped_at: stopped_at,
                hook_working_at: working_at,
                last_activity_at,
                process_running,
            },
            now_unix_secs,
        );

        ProviderSnapshot {
            id: ProviderId::ClaudeCode,
            name: ProviderId::ClaudeCode.display_name().to_string(),
            attention,
            display_mode: super::display_mode_for(&parsed),
            detail_label: None,
            primary_percent: parsed.primary_percent,
            weekly_percent: parsed.weekly_percent,
            windows: parsed.windows,
            data_source: parsed.data_source,
            can_focus_window: process_running || recent_activity,
        }
    }
}

#[cfg(windows)]
fn ps_single_quote_escape(path: &Path) -> String {
    path.display().to_string().replace('\'', "''")
}

fn entry_has_quotapulse_marker(val: &serde_json::Value) -> bool {
    match val {
        serde_json::Value::String(s) => s
            .to_lowercase()
            .replace('\\', "/")
            .contains(QUOTAPULSE_HOOK_MARKER),
        serde_json::Value::Array(items) => items.iter().any(entry_has_quotapulse_marker),
        serde_json::Value::Object(map) => map.values().any(entry_has_quotapulse_marker),
        _ => false,
    }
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

fn apply_quotapulse_hooks(
    obj: &mut serde_json::Map<String, serde_json::Value>,
    enabled: bool,
    status_script: &Path,
    attention_script: &Path,
) -> Result<(), String> {
    apply_quotapulse_hooks_for_os(
        obj,
        enabled,
        status_script,
        attention_script,
        cfg!(not(target_os = "linux")),
    )
}

fn apply_quotapulse_hooks_for_os(
    obj: &mut serde_json::Map<String, serde_json::Value>,
    enabled: bool,
    status_script: &Path,
    attention_script: &Path,
    use_powershell: bool,
) -> Result<(), String> {
    if enabled {
        let should_write_statusline = match obj.get("statusLine") {
            None => true,
            Some(existing) => entry_has_quotapulse_marker(existing),
        };
        if should_write_statusline {
            let status_cmd = if use_powershell {
                format!(
                    "powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\"",
                    status_script.display()
                )
            } else {
                format!("sh \"{}\"", status_script.display())
            };
            obj.insert(
                "statusLine".to_string(),
                serde_json::json!({
                    "type": "command",
                    "command": status_cmd
                }),
            );
        }

        let hooks = obj
            .entry("hooks")
            .or_insert_with(|| serde_json::json!({}))
            .as_object_mut()
            .ok_or_else(|| "settings.json hooks field is not an object".to_string())?;

        for (event, kind) in [
            ("Notification", "needs_input"),
            ("Stop", "stop"),
            ("UserPromptSubmit", "working"),
        ] {
            let attn_cmd = if use_powershell {
                format!(
                    "powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\" -Kind {kind}",
                    attention_script.display()
                )
            } else {
                format!("sh \"{}\" {kind}", attention_script.display())
            };
            upsert_hook_entry(hooks, event, attn_cmd);
        }
        for legacy in LEGACY_WORK_EVENTS {
            remove_hook_entry(hooks, legacy);
        }
    } else {
        if obj
            .get("statusLine")
            .is_some_and(entry_has_quotapulse_marker)
        {
            obj.remove("statusLine");
        }
        if let Some(hooks) = obj.get_mut("hooks").and_then(|v| v.as_object_mut()) {
            for event_name in ["Notification", "Stop", "UserPromptSubmit"]
                .into_iter()
                .chain(LEGACY_WORK_EVENTS)
            {
                remove_hook_entry(hooks, event_name);
            }
        }
    }
    Ok(())
}

fn write_file_if_changed(path: &Path, body: &str, label: &str) -> Result<bool, String> {
    if let Ok(existing) = fs::read_to_string(path) {
        if existing == body {
            return Ok(false);
        }
    }
    fs::write(path, body).map_err(|e| format!("failed to write {label}: {e}"))?;
    Ok(true)
}

/// Safely merges or removes QuotaPulse hooks in `~/.claude/settings.json` with one-time `.bak` preservation.
pub fn configure_claude_hooks(enabled: bool) -> Result<(), String> {
    let Some(claude_dir) = env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".claude")))
    else {
        return Ok(());
    };
    if !claude_dir.exists() {
        return Ok(());
    }

    let settings_path = claude_dir.join("settings.json");
    if settings_path.exists() {
        let backup_path = claude_dir.join("settings.json.quotapulse.bak");
        if !backup_path.exists() {
            fs::copy(&settings_path, &backup_path)
                .map_err(|e| format!("failed to backup settings.json: {e}"))?;
        }
    }

    let raw_existing = if settings_path.exists() {
        Some(
            fs::read_to_string(&settings_path)
                .map_err(|e| format!("failed to read settings.json: {e}"))?,
        )
    } else {
        None
    };

    let mut root: serde_json::Value = match raw_existing.as_deref() {
        Some(raw) => serde_json::from_str(raw.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("invalid settings.json: {e}"))?,
        None => serde_json::json!({}),
    };

    let obj = root
        .as_object_mut()
        .ok_or_else(|| "settings.json root is not an object".to_string())?;

    let data_dir =
        app_data_dir().ok_or_else(|| "cannot resolve QuotaPulse data directory".to_string())?;
    let events = data_dir.join("events");
    let hooks_dir = data_dir.join("hooks");
    fs::create_dir_all(&events).map_err(|e| format!("failed to create events dir: {e}"))?;
    fs::create_dir_all(&hooks_dir).map_err(|e| format!("failed to create hooks dir: {e}"))?;

    #[cfg(windows)]
    let (status_name, attention_name) = ("statusline_capture.ps1", "attention_capture.ps1");
    #[cfg(not(windows))]
    let (status_name, attention_name) = ("statusline_capture.sh", "attention_capture.sh");

    let status_script = hooks_dir.join(status_name);
    let attention_script = hooks_dir.join(attention_name);

    if enabled {
        let status_target = events.join("claude_statusline.json");
        let attention_target = events.join("claude_attention.json");

        #[cfg(windows)]
        let (status_body, attention_body) = {
            // Write UTF-8 without BOM so PowerShell 5.1 does not break strict JSON parsers.
            let ps_status = format!(
                "$raw = [Console]::In.ReadToEnd()\n\
if ($raw) {{\n\
  $enc = New-Object System.Text.UTF8Encoding $false\n\
  $target = '{}'\n\
  $tmp = $target + '.' + $PID + '.tmp'\n\
  [System.IO.File]::WriteAllText($tmp, $raw, $enc)\n\
  Move-Item -LiteralPath $tmp -Destination $target -Force\n\
}}\n",
                ps_single_quote_escape(&status_target)
            );
            let ps_attention = format!(
                "param([string]$Kind)\n\
$raw = [Console]::In.ReadToEnd()\n\
$payload = $null\n\
if ($raw) {{ try {{ $payload = $raw | ConvertFrom-Json }} catch {{}} }}\n\
if ($Kind -eq 'needs_input') {{\n\
  $ntype = if ($payload -and $payload.PSObject.Properties['notification_type']) {{ [string]$payload.notification_type }} else {{ '' }}\n\
  if ($ntype -ne 'permission_prompt' -and $ntype -ne 'elicitation_dialog') {{ exit 0 }}\n\
}}\n\
$now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()\n\
$path = '{}'\n\
$cur = New-Object PSObject\n\
if (Test-Path $path) {{\n\
  try {{ $loaded = (Get-Content $path -Raw).TrimStart([char]0xFEFF) | ConvertFrom-Json; if ($loaded) {{ $cur = $loaded }} }} catch {{}}\n\
}}\n\
if ($Kind -eq 'needs_input') {{\n\
  $cur | Add-Member -MemberType NoteProperty -Name 'needs_input_at' -Value $now -Force\n\
}} elseif ($Kind -eq 'working') {{\n\
  $cur | Add-Member -MemberType NoteProperty -Name 'working_at' -Value $now -Force\n\
}} else {{\n\
  $cur | Add-Member -MemberType NoteProperty -Name 'stopped_at' -Value $now -Force\n\
}}\n\
$json = $cur | ConvertTo-Json\n\
$enc = New-Object System.Text.UTF8Encoding $false\n\
$tmp = $path + '.' + $PID + '.tmp'\n\
[System.IO.File]::WriteAllText($tmp, $json, $enc)\n\
Move-Item -LiteralPath $tmp -Destination $path -Force\n",
                ps_single_quote_escape(&attention_target)
            );
            (ps_status, ps_attention)
        };

        #[cfg(not(windows))]
        let (status_body, attention_body) = (
            crate::domain::linux_bar::render_posix_statusline_hook(&status_target),
            crate::domain::linux_bar::render_posix_attention_hook(&attention_target),
        );

        let status_written =
            write_file_if_changed(&status_script, &status_body, "statusline hook script")?;
        let attention_written =
            write_file_if_changed(&attention_script, &attention_body, "attention hook script")?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if status_written {
                let _ = fs::set_permissions(&status_script, fs::Permissions::from_mode(0o755));
            }
            if attention_written {
                let _ = fs::set_permissions(&attention_script, fs::Permissions::from_mode(0o755));
            }
        }
        #[cfg(not(unix))]
        let _ = (status_written, attention_written);

        apply_quotapulse_hooks(obj, true, &status_script, &attention_script)?;
    } else {
        apply_quotapulse_hooks(obj, false, &status_script, &attention_script)?;
    }

    let formatted = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("failed to serialize settings.json: {e}"))?;
    if raw_existing.as_deref() == Some(formatted.as_str()) {
        return Ok(());
    }
    let tmp_path = settings_path.with_extension("json.quotapulse.tmp");
    fs::write(&tmp_path, formatted)
        .map_err(|e| format!("failed to write temp settings.json: {e}"))?;
    fs::rename(&tmp_path, &settings_path)
        .map_err(|e| format!("failed to commit settings.json: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn win_cmd(kind: &str) -> String {
        format!("powershell -NoProfile -File \"C:\\Users\\x\\AppData\\Local\\QuotaPulse\\hooks\\attention_capture.ps1\" -Kind {kind}")
    }

    fn run(settings: serde_json::Value, enabled: bool) -> serde_json::Value {
        let mut root = settings;
        let obj = root.as_object_mut().unwrap();
        apply_quotapulse_hooks(
            obj,
            enabled,
            Path::new("C:\\q\\QuotaPulse\\hooks\\statusline_capture.ps1"),
            Path::new("C:\\q\\QuotaPulse\\hooks\\attention_capture.ps1"),
        )
        .unwrap();
        root
    }

    #[test]
    fn marker_matches_windows_backslashes_after_serialization() {
        let entry = json!({"hooks": [{"type": "command", "command": win_cmd("stop")}]});
        let roundtrip: serde_json::Value =
            serde_json::from_str(&serde_json::to_string(&entry).unwrap()).unwrap();
        assert!(entry_has_quotapulse_marker(&roundtrip));
    }

    #[test]
    fn marker_matches_forward_slashes_and_ignores_case() {
        let entry =
            json!({"command": "pwsh -File c:/users/x/appdata/local/QUOTAPULSE/Hooks/a.ps1"});
        assert!(entry_has_quotapulse_marker(&entry));
        assert!(!entry_has_quotapulse_marker(
            &json!({"command": "other-tool"})
        ));
    }

    #[test]
    fn enabling_deduplicates_existing_entries_and_keeps_foreign_ones() {
        let settings = json!({"hooks": {"Stop": [
            {"hooks": [{"type": "command", "command": win_cmd("stop")}]},
            {"hooks": [{"type": "command", "command": win_cmd("stop")}]},
            {"hooks": [{"type": "command", "command": "echo foreign"}]}
        ]}});
        let out = run(settings, true);
        let stop = out["hooks"]["Stop"].as_array().unwrap();
        let ours = stop
            .iter()
            .filter(|e| entry_has_quotapulse_marker(e))
            .count();
        assert_eq!(ours, 1);
        assert_eq!(stop.len(), 2);
    }

    #[test]
    fn enabling_removes_legacy_tool_hooks_and_registers_only_three_events() {
        let settings = json!({"hooks": {
            "PreToolUse": [{"hooks": [{"type": "command", "command": win_cmd("working")}]}],
            "PostToolUse": [{"hooks": [{"type": "command", "command": win_cmd("working")}]}]
        }});
        let out = run(settings, true);
        let hooks = out["hooks"].as_object().unwrap();
        assert!(!hooks.contains_key("PreToolUse"));
        assert!(!hooks.contains_key("PostToolUse"));
        for k in ["Notification", "Stop", "UserPromptSubmit"] {
            assert!(hooks.contains_key(k), "{k}");
        }
    }

    #[test]
    fn disabling_cleans_everything_including_statusline() {
        let mut legacy = run(json!({}), true);
        legacy["hooks"]["PreToolUse"] =
            json!([{"hooks": [{"type": "command", "command": win_cmd("working")}]}]);
        let out = run(legacy, false);
        assert!(out.get("statusLine").is_none());
        assert!(out["hooks"].as_object().unwrap().is_empty());
    }

    #[test]
    fn registers_and_cleans_posix_shell_hooks_on_linux() {
        let mut root = json!({});
        let obj = root.as_object_mut().unwrap();
        let status = Path::new("/home/u/.local/share/QuotaPulse/hooks/statusline_capture.sh");
        let attn = Path::new("/home/u/.local/share/QuotaPulse/hooks/attention_capture.sh");

        apply_quotapulse_hooks_for_os(obj, true, status, attn, false).unwrap();
        let sl_cmd = root["statusLine"]["command"].as_str().unwrap();
        assert!(sl_cmd.starts_with("sh "));
        assert!(entry_has_quotapulse_marker(&root["statusLine"]));

        apply_quotapulse_hooks_for_os(root.as_object_mut().unwrap(), false, status, attn, false)
            .unwrap();
        assert!(root.get("statusLine").is_none());
        assert!(root["hooks"].as_object().unwrap().is_empty());
    }
}
