pub mod antigravity;
pub mod cache;
pub mod claude;
pub mod codex;
pub mod cursor;
pub mod gemini;
pub mod ollama;

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::domain::detector::DetectionRoots;
use crate::domain::parser::{build_local_activity_fallback, ParsedQuota};
use crate::io::providers::cache::{has_real_quota, load_cached_quota_from, mark_cached_source};
use crate::models::provider::{AgentAttentionState, DisplayMode, ProviderId, ProviderSnapshot};

/// Common read-only adapter interface for each auto-detected AI provider.
pub trait ProviderAdapter: Send + Sync {
    fn id(&self) -> ProviderId;
    fn collect(
        &self,
        roots: &DetectionRoots,
        running_procs: &HashSet<String>,
        now_unix_secs: i64,
    ) -> ProviderSnapshot;

    fn collect_with_options(
        &self,
        roots: &DetectionRoots,
        running_procs: &HashSet<String>,
        now_unix_secs: i64,
        _force_refresh: bool,
    ) -> ProviderSnapshot {
        self.collect(roots, running_procs, now_unix_secs)
    }
}

/// Checks if any executable name in `exe_names` (lowercase) exists in the process snapshot.
pub fn has_running_process(running_procs: &HashSet<String>, exe_names: &[&str]) -> bool {
    exe_names
        .iter()
        .any(|exe| running_procs.contains(&exe.to_ascii_lowercase()))
}

/// Returns the modification timestamp (Unix seconds) of the most recently updated file under `dir`.
pub fn latest_mtime_secs(dir: &Path, max_depth: usize) -> Option<i64> {
    fn walk(path: &Path, depth: usize, best: &mut Option<i64>) {
        if depth == 0 {
            return;
        }
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_file() {
                if let Ok(meta) = entry.metadata() {
                    if let Ok(modified) = meta.modified() {
                        if let Ok(dur) = modified.duration_since(UNIX_EPOCH) {
                            let secs = dur.as_secs() as i64;
                            *best = Some(best.map_or(secs, |cur| cur.max(secs)));
                        }
                    }
                }
            } else if ft.is_dir() && depth > 1 {
                walk(&entry.path(), depth - 1, best);
            }
        }
    }

    let mut best = None;
    walk(dir, max_depth, &mut best);
    best
}

fn provider_cache_keys(id: ProviderId) -> (&'static str, &'static str) {
    match id {
        ProviderId::ClaudeCode => ("claude", "local-logs"),
        ProviderId::Antigravity => ("antigravity", "antigravity-local"),
        ProviderId::CodexCli => ("codex", "codex-local"),
        ProviderId::GeminiCli => ("gemini", "gemini-local"),
        ProviderId::Cursor => ("cursor", "cursor-local"),
        ProviderId::Ollama => ("ollama", "ollama-local"),
    }
}

/// `Quota` when the payload carries a real percentage, otherwise `Activity`.
pub fn display_mode_for(parsed: &ParsedQuota) -> DisplayMode {
    if has_real_quota(parsed) {
        DisplayMode::Quota
    } else {
        DisplayMode::Activity
    }
}

fn idle_snapshot(id: ProviderId, parsed: ParsedQuota) -> ProviderSnapshot {
    let is_quota = has_real_quota(&parsed);
    ProviderSnapshot {
        id,
        name: id.display_name().to_string(),
        attention: AgentAttentionState::Idle,
        display_mode: if is_quota {
            DisplayMode::Quota
        } else {
            DisplayMode::Activity
        },
        detail_label: None,
        primary_percent: if is_quota {
            parsed.primary_percent
        } else {
            None
        },
        weekly_percent: if is_quota {
            parsed.weekly_percent
        } else {
            None
        },
        windows: if is_quota { parsed.windows } else { Vec::new() },
        data_source: parsed.data_source,
        can_focus_window: false,
    }
}

/// Builds instant zero-network startup snapshots strictly from disk caches (<5ms).
pub fn collect_cached_seed(detected: &[ProviderId], cache_dir: &Path) -> Vec<ProviderSnapshot> {
    let now_unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    detected
        .iter()
        .map(|&id| {
            let (slug, fallback_source) = provider_cache_keys(id);
            let parsed = load_cached_quota_from(cache_dir, slug, now_unix_secs)
                .or_else(|| {
                    if id == ProviderId::ClaudeCode {
                        claude::load_persisted_oauth_cache()
                    } else {
                        None
                    }
                })
                .map(mark_cached_source)
                .unwrap_or_else(|| build_local_activity_fallback(id, fallback_source));
            idle_snapshot(id, parsed)
        })
        .collect()
}

fn collect_single(
    id: ProviderId,
    roots: &DetectionRoots,
    running_procs: &HashSet<String>,
    now_unix_secs: i64,
    force_refresh: bool,
) -> ProviderSnapshot {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        collect_adapter(id, roots, running_procs, now_unix_secs, force_refresh)
    }))
    .unwrap_or_else(|_| {
        let (_, fallback_source) = provider_cache_keys(id);
        idle_snapshot(id, build_local_activity_fallback(id, fallback_source))
    })
}

fn collect_adapter(
    id: ProviderId,
    roots: &DetectionRoots,
    running_procs: &HashSet<String>,
    now_unix_secs: i64,
    force_refresh: bool,
) -> ProviderSnapshot {
    match id {
        ProviderId::ClaudeCode => claude::ClaudeAdapter.collect_with_options(
            roots,
            running_procs,
            now_unix_secs,
            force_refresh,
        ),
        ProviderId::Antigravity => antigravity::AntigravityAdapter.collect_with_options(
            roots,
            running_procs,
            now_unix_secs,
            force_refresh,
        ),
        ProviderId::CodexCli => codex::CodexAdapter.collect(roots, running_procs, now_unix_secs),
        ProviderId::GeminiCli => gemini::GeminiAdapter.collect(roots, running_procs, now_unix_secs),
        ProviderId::Cursor => cursor::CursorAdapter.collect(roots, running_procs, now_unix_secs),
        ProviderId::Ollama => ollama::OllamaAdapter.collect(roots, running_procs, now_unix_secs),
    }
}

/// Collects snapshots concurrently for all detected providers while preserving canonical order.
pub fn collect_all(
    detected: &[ProviderId],
    roots: &DetectionRoots,
    running_procs: &HashSet<String>,
    now_unix_secs: i64,
    force_refresh: bool,
) -> Vec<ProviderSnapshot> {
    if detected.len() <= 1 {
        return detected
            .iter()
            .map(|&id| collect_single(id, roots, running_procs, now_unix_secs, force_refresh))
            .collect();
    }

    std::thread::scope(|scope| {
        let handles: Vec<_> = detected
            .iter()
            .map(|&id| {
                scope.spawn(move || {
                    collect_single(id, roots, running_procs, now_unix_secs, force_refresh)
                })
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}
