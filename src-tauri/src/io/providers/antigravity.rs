use std::collections::HashSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use crate::domain::attention::{evaluate_attention_state, AttentionSignals};
use crate::domain::detector::{DetectionRoots, FsProbe};
use crate::domain::parser::{build_local_activity_fallback, parse_agy_usage_json, ParsedQuota};
use crate::io::fs_probe::WindowsFsProbe;
use crate::io::providers::{has_running_process, latest_mtime_secs, ProviderAdapter};
use crate::models::provider::{ProviderId, ProviderSnapshot};

pub struct AntigravityAdapter;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const AGY_CACHE_TTL: Duration = Duration::from_secs(60);
const AGY_TIMEOUT: Duration = Duration::from_secs(5);
const TRANSCRIPT_TAIL_BYTES: u64 = 65_536;

struct AgyCache {
    fetched_at: Instant,
    quota: Option<ParsedQuota>,
}

static AGY_CACHE: Mutex<Option<AgyCache>> = Mutex::new(None);

fn run_agy_with_timeout(agy_bin: &Path) -> Option<String> {
    let mut cmd = Command::new(agy_bin);
    cmd.args(["usage", "--json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + AGY_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let output = child.wait_with_output().ok()?;
                return Some(String::from_utf8_lossy(&output.stdout).into_owned());
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => return None,
        }
    }
}

fn query_agy_cli_usage_cached(now_unix_secs: i64) -> Option<ParsedQuota> {
    {
        let guard = AGY_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = guard.as_ref() {
            if cached.fetched_at.elapsed() < AGY_CACHE_TTL {
                return cached.quota.clone();
            }
        }
    }

    let probe = WindowsFsProbe;
    let quota = probe
        .find_in_path("agy.exe")
        .or_else(|| probe.find_in_path("agy.cmd"))
        .and_then(|bin| run_agy_with_timeout(&bin))
        .and_then(|stdout| parse_agy_usage_json(&stdout, now_unix_secs).ok());

    let mut guard = AGY_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(AgyCache {
        fetched_at: Instant::now(),
        quota: quota.clone(),
    });
    quota
}

/// Checks the tail of the most recently modified `transcript.jsonl` (strictly read-only, UTF-8 safe).
fn detect_pending_antigravity_input(brain_dir: &Path) -> Option<i64> {
    let entries = fs::read_dir(brain_dir).ok()?;
    let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;

    for entry in entries.flatten() {
        let transcript = entry
            .path()
            .join(r".system_generated\logs\transcript.jsonl");
        if let Ok(meta) = fs::metadata(&transcript) {
            if let Ok(mtime) = meta.modified() {
                if newest.as_ref().is_none_or(|(best, _)| mtime > *best) {
                    newest = Some((mtime, transcript));
                }
            }
        }
    }

    let (mtime, path) = newest?;
    let secs = mtime
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)?;

    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let tail_start = len.saturating_sub(TRANSCRIPT_TAIL_BYTES);
    file.seek(SeekFrom::Start(tail_start)).ok()?;

    let mut raw_bytes = Vec::new();
    file.read_to_end(&mut raw_bytes).ok()?;
    let text = String::from_utf8_lossy(&raw_bytes);

    let mut lines = text.lines();
    if tail_start > 0 {
        // Discard potentially truncated first line when seeking mid-file.
        let _ = lines.next();
    }

    let last_line = lines.rev().find(|l| !l.trim().is_empty())?;
    if last_line.contains("\"ask_question\"") || last_line.contains("\"RequestFeedback\":true") {
        Some(secs)
    } else {
        None
    }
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
        let parsed = query_agy_cli_usage_cached(now_unix_secs).unwrap_or_else(|| {
            build_local_activity_fallback(ProviderId::Antigravity, "antigravity-local")
        });

        let brain_dir = roots.user_profile.join(r".gemini\antigravity\brain");
        let last_activity_at = latest_mtime_secs(&brain_dir, 4);
        let needs_input_at = detect_pending_antigravity_input(&brain_dir);
        let process_running = has_running_process(running_procs, &["Antigravity.exe", "agy.exe"]);

        let attention = evaluate_attention_state(
            &AttentionSignals {
                hook_needs_input_at: needs_input_at,
                hook_stopped_at: None,
                last_activity_at,
                process_running,
            },
            now_unix_secs,
        );

        ProviderSnapshot {
            id: ProviderId::Antigravity,
            name: ProviderId::Antigravity.display_name().to_string(),
            attention,
            primary_percent: parsed.primary_percent,
            weekly_percent: parsed.weekly_percent,
            windows: parsed.windows,
            data_source: parsed.data_source,
            can_focus_window: process_running,
        }
    }
}
