use std::collections::HashSet;

use crate::domain::attention::{evaluate_attention_state, AttentionSignals};
use crate::domain::detector::DetectionRoots;
use crate::io::providers::cache::resolve_quota_with_cache;
use crate::io::providers::{has_running_process, latest_mtime_secs, ProviderAdapter};
use crate::models::provider::{ProviderId, ProviderSnapshot};

pub struct CodexAdapter;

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
        let parsed = resolve_quota_with_cache(
            ProviderId::CodexCli,
            "codex",
            None,
            "codex-local",
            now_unix_secs,
        );
        let last_activity_at = latest_mtime_secs(&roots.user_profile.join(".codex"), 3);
        let process_running = has_running_process(running_procs, &["codex.exe"]);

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
            id: ProviderId::CodexCli,
            name: ProviderId::CodexCli.display_name().to_string(),
            attention,
            primary_percent: parsed.primary_percent,
            weekly_percent: parsed.weekly_percent,
            windows: parsed.windows,
            data_source: parsed.data_source,
            can_focus_window: process_running,
        }
    }
}
