use std::collections::HashSet;

use rusqlite::{Connection, OpenFlags};

use crate::domain::attention::{evaluate_attention_state, AttentionSignals};
use crate::domain::detector::DetectionRoots;
use crate::io::providers::cache::resolve_quota_with_cache;
use crate::io::providers::{has_running_process, latest_mtime_secs, ProviderAdapter};
use crate::models::provider::{ProviderId, ProviderSnapshot};

pub struct CursorAdapter;

/// Verifies Cursor's local SQLite state strictly in READ_ONLY query_only mode without mutating WAL/SHM.
fn probe_cursor_vscdb_readonly(roots: &DetectionRoots) -> bool {
    let db_path = roots
        .roaming_app_data
        .join(r"Cursor\User\globalStorage\state.vscdb");
    if !db_path.is_file() {
        return false;
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = Connection::open_with_flags(db_path, flags) else {
        return false;
    };
    let _ = conn.execute_batch("PRAGMA query_only = 1;");
    conn.query_row("SELECT 1 FROM sqlite_master LIMIT 1", [], |_| Ok(()))
        .is_ok()
}

impl ProviderAdapter for CursorAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::Cursor
    }

    fn collect(
        &self,
        roots: &DetectionRoots,
        running_procs: &HashSet<String>,
        now_unix_secs: i64,
    ) -> ProviderSnapshot {
        let source = if probe_cursor_vscdb_readonly(roots) {
            "cursor-vscdb-ro"
        } else {
            "cursor-local"
        };
        let parsed =
            resolve_quota_with_cache(ProviderId::Cursor, "cursor", None, source, now_unix_secs);
        let last_activity_at = latest_mtime_secs(
            &roots.roaming_app_data.join(r"Cursor\User\workspaceStorage"),
            2,
        );
        let process_running = has_running_process(running_procs, &["Cursor.exe"]);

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

        ProviderSnapshot {
            id: ProviderId::Cursor,
            name: ProviderId::Cursor.display_name().to_string(),
            attention,
            primary_percent: parsed.primary_percent,
            weekly_percent: parsed.weekly_percent,
            windows: parsed.windows,
            data_source: parsed.data_source,
            can_focus_window: process_running,
        }
    }
}
