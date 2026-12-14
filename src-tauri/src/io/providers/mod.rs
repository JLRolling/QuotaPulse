pub mod antigravity;
pub mod cache;
pub mod claude;
pub mod codex;
pub mod cursor;
pub mod gemini;

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::domain::detector::DetectionRoots;
use crate::io::providers::cache::{load_cached_quota_from, mark_cached_source};
use crate::models::provider::{AgentAttentionState, ProviderId, ProviderSnapshot};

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
            let entry_path = entry.path();
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    if let Ok(modified) = meta.modified() {
                        if let Ok(dur) = modified.duration_since(UNIX_EPOCH) {
                            let secs = dur.as_secs() as i64;
                            *best = Some(best.map_or(secs, |cur| cur.max(secs)));
                        }
                    }
                } else if meta.is_dir() && depth > 1 {
                    walk(&entry_path, depth - 1, best);
                }
            }
        }
    }

    let mut best = None;
    walk(dir, max_depth, &mut best);
    best
}

/// Builds instant zero-network startup snapshots strictly from disk caches (<5ms).
pub fn collect_cached_seed(detected: &[ProviderId], cache_dir: &Path) -> Vec<ProviderSnapshot> {
    use crate::domain::parser::build_local_activity_fallback;

    detected
        .iter()
        .map(|&id| {
            let (slug, fallback_source) = match id {
                ProviderId::ClaudeCode => ("claude", "local-logs"),
                ProviderId::Antigravity => ("antigravity", "antigravity-local"),
                ProviderId::CodexCli => ("codex", "codex-local"),
                ProviderId::GeminiCli => ("gemini", "gemini-local"),
                ProviderId::Cursor => ("cursor", "cursor-local"),
            };
            let parsed = load_cached_quota_from(cache_dir, slug)
                .or_else(|| {
                    if id == ProviderId::ClaudeCode {
                        claude::load_persisted_oauth_cache()
                    } else {
                        None
                    }
                })
                .map(mark_cached_source)
                .unwrap_or_else(|| build_local_activity_fallback(id, fallback_source));

            ProviderSnapshot {
                id,
                name: id.display_name().to_string(),
                attention: AgentAttentionState::Idle,
                primary_percent: parsed.primary_percent,
                weekly_percent: parsed.weekly_percent,
                windows: parsed.windows,
                data_source: parsed.data_source,
                can_focus_window: false,
            }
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
