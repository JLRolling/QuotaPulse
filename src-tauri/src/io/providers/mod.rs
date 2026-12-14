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
use crate::models::provider::{ProviderId, ProviderSnapshot};

/// Common read-only adapter interface for each auto-detected AI provider.
pub trait ProviderAdapter: Send + Sync {
    fn id(&self) -> ProviderId;
    fn collect(
        &self,
        roots: &DetectionRoots,
        running_procs: &HashSet<String>,
        now_unix_secs: i64,
    ) -> ProviderSnapshot;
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

/// Collects snapshots for all currently detected providers using a single process snapshot.
pub fn collect_all(
    detected: &[ProviderId],
    roots: &DetectionRoots,
    running_procs: &HashSet<String>,
    now_unix_secs: i64,
) -> Vec<ProviderSnapshot> {
    detected
        .iter()
        .map(|id| match id {
            ProviderId::ClaudeCode => {
                claude::ClaudeAdapter.collect(roots, running_procs, now_unix_secs)
            }
            ProviderId::Antigravity => {
                antigravity::AntigravityAdapter.collect(roots, running_procs, now_unix_secs)
            }
            ProviderId::CodexCli => {
                codex::CodexAdapter.collect(roots, running_procs, now_unix_secs)
            }
            ProviderId::GeminiCli => {
                gemini::GeminiAdapter.collect(roots, running_procs, now_unix_secs)
            }
            ProviderId::Cursor => {
                cursor::CursorAdapter.collect(roots, running_procs, now_unix_secs)
            }
        })
        .collect()
}
