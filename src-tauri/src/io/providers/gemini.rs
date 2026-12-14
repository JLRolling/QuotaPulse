use std::collections::HashSet;

use crate::domain::attention::{evaluate_attention_state, AttentionSignals};
use crate::domain::detector::DetectionRoots;
use crate::domain::parser::build_local_activity_fallback;
use crate::io::providers::{has_running_process, latest_mtime_secs, ProviderAdapter};
use crate::models::provider::{ProviderId, ProviderSnapshot};

pub struct GeminiAdapter;

impl ProviderAdapter for GeminiAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::GeminiCli
    }

    fn collect(
        &self,
        roots: &DetectionRoots,
        running_procs: &HashSet<String>,
        now_unix_secs: i64,
    ) -> ProviderSnapshot {
        let parsed = build_local_activity_fallback(ProviderId::GeminiCli, "gemini-cli-local");
        let last_activity_at = latest_mtime_secs(&roots.user_profile.join(r".gemini\tmp"), 2);
        let process_running = has_running_process(running_procs, &["gemini.exe"]);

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
            id: ProviderId::GeminiCli,
            name: ProviderId::GeminiCli.display_name().to_string(),
            attention,
            primary_percent: parsed.primary_percent,
            weekly_percent: parsed.weekly_percent,
            windows: parsed.windows,
            data_source: parsed.data_source,
            can_focus_window: process_running,
        }
    }
}
