use std::collections::HashSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use serde::Deserialize;

use crate::domain::attention::{evaluate_attention_state, AttentionSignals};
use crate::domain::detector::{DetectionRoots, FsProbe};
use crate::domain::parser::{parse_agy_usage_json, parse_antigravity_quota_summary, ParsedQuota};
use crate::io::fs_probe::WindowsFsProbe;
use crate::io::providers::cache::resolve_quota_with_cache;
use crate::io::providers::{has_running_process, ProviderAdapter};
use crate::models::provider::{ProviderId, ProviderSnapshot};

pub struct AntigravityAdapter;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const QUOTA_CACHE_TTL: Duration = Duration::from_secs(10);
const QUOTA_FAILURE_CACHE_TTL: Duration = Duration::from_secs(60);
const AGY_TIMEOUT: Duration = Duration::from_secs(3);
const AGY_MAX_STDOUT_BYTES: u64 = 512 * 1024;
const RPC_TIMEOUT: Duration = Duration::from_millis(450);
const TRANSCRIPT_TAIL_BYTES: u64 = 65_536;

struct AgyCache {
    fetched_at: Instant,
    quota: Option<ParsedQuota>,
}

static AGY_CACHE: Mutex<Option<AgyCache>> = Mutex::new(None);
static AGY_RPC_CLIENT: std::sync::OnceLock<Option<reqwest::blocking::Client>> =
    std::sync::OnceLock::new();

fn shared_agy_client() -> Option<&'static reqwest::blocking::Client> {
    AGY_RPC_CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .no_proxy()
                .timeout(RPC_TIMEOUT)
                .build()
                .ok()
        })
        .as_ref()
}

#[derive(Debug, Deserialize)]
struct DaemonHubFile {
    #[serde(rename = "httpPort")]
    http_port: Option<u16>,
    #[serde(rename = "csrfToken")]
    csrf_token: Option<String>,
}

fn query_daemon_rpc_usage(roots: &DetectionRoots, now_unix_secs: i64) -> Option<ParsedQuota> {
    let daemon_dir = roots
        .user_profile
        .join(".gemini")
        .join("antigravity")
        .join("daemon");
    let entries = fs::read_dir(daemon_dir).ok()?;

    let mut hub_files: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with("hub_") && name_str.ends_with(".json") {
            if let Ok(meta) = entry.metadata() {
                if let Ok(mtime) = meta.modified() {
                    hub_files.push((mtime, path));
                }
            }
        }
    }
    hub_files.sort_by_key(|a| std::cmp::Reverse(a.0));

    let client = shared_agy_client()?;

    for (_, hub_path) in hub_files.into_iter().take(3) {
        let Ok(raw) = fs::read_to_string(&hub_path) else {
            continue;
        };
        let Ok(hub) = serde_json::from_str::<DaemonHubFile>(&raw) else {
            continue;
        };
        let (Some(port), Some(csrf)) = (hub.http_port, hub.csrf_token) else {
            continue;
        };
        if csrf.trim().is_empty() || port == 0 {
            continue;
        }
        let url = format!(
            "http://127.0.0.1:{port}/exa.language_server_pb.LanguageServerService/RetrieveUserQuotaSummary"
        );
        let resp = client
            .post(&url)
            .header("Content-Type", "application/json")
            .header("x-codeium-csrf-token", csrf)
            .header("Connect-Protocol-Version", "1")
            .body(r#"{"metadata":{"ideName":"antigravity","extensionName":"antigravity","locale":"en"}}"#)
            .send();

        if let Ok(ok_resp) = resp {
            if ok_resp.status().is_success() {
                if let Ok(body) = ok_resp.text() {
                    if let Ok(parsed) = parse_antigravity_quota_summary(&body, now_unix_secs) {
                        return Some(parsed);
                    }
                }
            }
        }
    }
    None
}

fn run_agy_with_timeout(agy_bin: &Path) -> Option<String> {
    let mut cmd = Command::new(agy_bin);
    cmd.args(["usage", "--json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut stdout)
            .take(AGY_MAX_STDOUT_BYTES)
            .read_to_end(&mut buf);
        let _ = tx.send(buf);
    });

    let deadline = Instant::now() + AGY_TIMEOUT;
    let success = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };

    if !success {
        return None;
    }
    let bytes = rx.recv_timeout(Duration::from_millis(500)).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn query_antigravity_usage_cached(
    roots: &DetectionRoots,
    now_unix_secs: i64,
    allow_cli_fallback: bool,
    force_refresh: bool,
) -> Option<ParsedQuota> {
    if !force_refresh {
        let guard = AGY_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = guard.as_ref() {
            let ttl = if cached.quota.is_some() {
                QUOTA_CACHE_TTL
            } else {
                QUOTA_FAILURE_CACHE_TTL
            };
            if cached.fetched_at.elapsed() < ttl {
                return cached.quota.clone();
            }
        }
    }

    let quota = query_daemon_rpc_usage(roots, now_unix_secs).or_else(|| {
        if !allow_cli_fallback {
            return None;
        }
        let probe = WindowsFsProbe;
        probe
            .find_in_path("agy.exe")
            .or_else(|| probe.find_in_path("agy.cmd"))
            .or_else(|| probe.find_in_path("agy"))
            .and_then(|bin| run_agy_with_timeout(&bin))
            .and_then(|stdout| parse_agy_usage_json(&stdout, now_unix_secs).ok())
    });

    let mut guard = AGY_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(AgyCache {
        fetched_at: Instant::now(),
        quota: quota.clone(),
    });
    quota
}

/// Checks only the newest conversation transcript (avoiding walking thousands of screenshots/artifacts).
fn detect_brain_activity_and_input(brain_dir: &Path) -> (Option<i64>, Option<i64>) {
    let Ok(entries) = fs::read_dir(brain_dir) else {
        return (None, None);
    };
    let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;

    for entry in entries.flatten() {
        let transcript = entry
            .path()
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        if let Ok(meta) = fs::metadata(&transcript) {
            if let Ok(mtime) = meta.modified() {
                if newest.as_ref().is_none_or(|(best, _)| mtime > *best) {
                    newest = Some((mtime, transcript));
                }
            }
        }
    }

    let Some((mtime, path)) = newest else {
        return (None, None);
    };
    let secs = mtime
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64);

    let Ok(mut file) = fs::File::open(path) else {
        return (secs, None);
    };
    let Ok(meta) = file.metadata() else {
        return (secs, None);
    };
    let tail_start = meta.len().saturating_sub(TRANSCRIPT_TAIL_BYTES);
    if file.seek(SeekFrom::Start(tail_start)).is_err() {
        return (secs, None);
    }

    let mut raw_bytes = Vec::new();
    if file.read_to_end(&mut raw_bytes).is_err() {
        return (secs, None);
    }
    let text = String::from_utf8_lossy(&raw_bytes);

    let mut lines = text.lines();
    if tail_start > 0 {
        let _ = lines.next();
    }

    let last_line = lines.rev().find(|l| !l.trim().is_empty());
    let needs_input = if last_line
        .is_some_and(|l| l.contains("\"ask_question\"") || l.contains("\"RequestFeedback\":true"))
    {
        secs
    } else {
        None
    };
    (secs, needs_input)
}

impl ProviderAdapter for AntigravityAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::Antigravity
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
        let process_running = has_running_process(
            running_procs,
            &["Antigravity.exe", "agy.exe", "antigravity", "agy"],
        );
        let live = query_antigravity_usage_cached(
            roots,
            now_unix_secs,
            process_running || force_refresh,
            force_refresh,
        );
        let parsed = resolve_quota_with_cache(
            ProviderId::Antigravity,
            "antigravity",
            live,
            "antigravity-local",
            now_unix_secs,
        );

        let brain_dir = roots
            .user_profile
            .join(".gemini")
            .join("antigravity")
            .join("brain");
        let (last_activity_at, needs_input_at) = detect_brain_activity_and_input(&brain_dir);

        let attention = evaluate_attention_state(
            &AttentionSignals {
                hook_needs_input_at: needs_input_at,
                hook_stopped_at: None,
                hook_working_at: None,
                last_activity_at,
                process_running,
            },
            now_unix_secs,
        );

        ProviderSnapshot {
            id: ProviderId::Antigravity,
            name: ProviderId::Antigravity.display_name().to_string(),
            attention,
            display_mode: super::display_mode_for(&parsed),
            detail_label: None,
            primary_percent: parsed.primary_percent,
            weekly_percent: parsed.weekly_percent,
            windows: parsed.windows,
            data_source: parsed.data_source,
            can_focus_window: process_running,
        }
    }
}
