use std::collections::HashSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::domain::attention::{evaluate_attention_state, AttentionSignals};
use crate::domain::detector::DetectionRoots;
use crate::domain::parser::{parse_codex_rollout_rate_limits, ParsedQuota};
use crate::io::providers::cache::resolve_quota_with_cache;
use crate::io::providers::{display_mode_for, has_running_process, ProviderAdapter};
use crate::models::provider::{ProviderId, ProviderSnapshot};

pub struct CodexAdapter;

const ROLLOUT_TAIL_BYTES: u64 = 65_536;

fn find_newest_rollout(dir: &Path, depth: usize, best: &mut Option<(SystemTime, PathBuf)>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if ft.is_file() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with("rollout-") && name_str.ends_with(".jsonl") {
                if let Ok(meta) = entry.metadata() {
                    if let Ok(mtime) = meta.modified() {
                        if best.as_ref().is_none_or(|(cur, _)| mtime > *cur) {
                            *best = Some((mtime, path));
                        }
                    }
                }
            }
        } else if ft.is_dir() && depth > 1 {
            find_newest_rollout(&path, depth - 1, best);
        }
    }
}

fn read_codex_rollout_quota(
    roots: &DetectionRoots,
    now_unix_secs: i64,
) -> (Option<ParsedQuota>, Option<i64>) {
    let sessions_dir = roots.user_profile.join(".codex").join("sessions");
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    find_newest_rollout(&sessions_dir, 4, &mut newest);
    let Some((mtime, path)) = newest else {
        return (None, None);
    };
    let mtime_secs = mtime
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64);

    let parsed = (|| {
        let mut file = fs::File::open(path).ok()?;
        let meta = file.metadata().ok()?;
        let tail_start = meta.len().saturating_sub(ROLLOUT_TAIL_BYTES);
        file.seek(SeekFrom::Start(tail_start)).ok()?;

        let mut buf = Vec::new();
        file.read_to_end(&mut buf).ok()?;
        let text = String::from_utf8_lossy(&buf);
        parse_codex_rollout_rate_limits(&text, now_unix_secs)
    })();
    (parsed, mtime_secs)
}

impl ProviderAdapter for CodexAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::CodexCli
    }

    fn collect(
        &self,
        roots: &DetectionRoots,
        running_procs: &HashSet<String>,
        now_unix_secs: i64,
    ) -> ProviderSnapshot {
        let (live, last_activity_at) = read_codex_rollout_quota(roots, now_unix_secs);
        let parsed = resolve_quota_with_cache(
            ProviderId::CodexCli,
            "codex",
            live,
            "codex-local",
            now_unix_secs,
        );
        let process_running = has_running_process(running_procs, &["codex.exe", "codex"]);

        let attention = evaluate_attention_state(
            &AttentionSignals {
                hook_needs_input_at: None,
                hook_stopped_at: None,
                hook_working_at: None,
                last_activity_at,
                process_running,
            },
            now_unix_secs,
        );

        let display_mode = display_mode_for(&parsed);
        ProviderSnapshot {
            id: ProviderId::CodexCli,
            name: ProviderId::CodexCli.display_name().to_string(),
            attention,
            primary_percent: parsed.primary_percent,
            weekly_percent: parsed.weekly_percent,
            windows: parsed.windows,
            data_source: parsed.data_source,
            can_focus_window: process_running,
            display_mode,
            detail_label: None,
        }
    }
}
