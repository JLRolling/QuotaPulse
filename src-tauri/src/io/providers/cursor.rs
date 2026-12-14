use std::collections::HashSet;

use crate::domain::attention::{evaluate_attention_state, AttentionSignals};
use crate::domain::detector::DetectionRoots;
use crate::io::providers::cache::resolve_quota_with_cache;
use crate::io::providers::{
    display_mode_for, has_running_process, latest_mtime_secs, ProviderAdapter,
};
use crate::models::provider::{ProviderId, ProviderSnapshot};

pub struct CursorAdapter;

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
        let parsed = resolve_quota_with_cache(
            ProviderId::Cursor,
            "cursor",
            None,
            "cursor-local",
            now_unix_secs,
        );
        let workspace_storage = roots
            .roaming_app_data
            .join("Cursor")
            .join("User")
            .join("workspaceStorage");
        let last_activity_at = latest_mtime_secs(&workspace_storage, 2);
        let process_running = has_running_process(running_procs, &["Cursor.exe", "cursor"]);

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
            id: ProviderId::Cursor,
            name: ProviderId::Cursor.display_name().to_string(),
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
