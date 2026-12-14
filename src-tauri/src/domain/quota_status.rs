use crate::config::constants::{QUOTA_EXHAUSTED_THRESHOLD_PCT, QUOTA_WARNING_THRESHOLD_PCT};
use crate::models::provider::{DisplayMode, ProviderSnapshot};

/// Visual alert level derived from quota consumption thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum QuotaSeverity {
    #[default]
    Normal,
    Warning,
    Exhausted,
}

/// Maps a single usage percentage (`0.0..=100.0`) to `Normal`, `Warning` (>=80%), or `Exhausted` (>=99.5%).
pub fn quota_severity_for_percent(used_percent: Option<f64>) -> QuotaSeverity {
    let Some(pct) = used_percent else {
        return QuotaSeverity::Normal;
    };
    if !pct.is_finite() {
        return QuotaSeverity::Normal;
    }
    if pct >= QUOTA_EXHAUSTED_THRESHOLD_PCT {
        QuotaSeverity::Exhausted
    } else if pct >= QUOTA_WARNING_THRESHOLD_PCT {
        QuotaSeverity::Warning
    } else {
        QuotaSeverity::Normal
    }
}

/// Returns the highest severity across all quota windows of a provider (`Normal` for `Activity` cards).
pub fn provider_quota_severity(provider: &ProviderSnapshot) -> QuotaSeverity {
    if provider.display_mode == DisplayMode::Activity {
        return QuotaSeverity::Normal;
    }
    let mut best = quota_severity_for_percent(provider.primary_percent)
        .max(quota_severity_for_percent(provider.weekly_percent));
    for window in &provider.windows {
        best = best.max(quota_severity_for_percent(window.used_percent));
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::provider::{AgentAttentionState, ProviderId, QuotaWindow, WindowKind};

    fn sample_provider(p5: Option<f64>, p7: Option<f64>, mode: DisplayMode) -> ProviderSnapshot {
        ProviderSnapshot {
            id: ProviderId::ClaudeCode,
            name: "Claude".to_string(),
            attention: AgentAttentionState::Idle,
            primary_percent: p5,
            weekly_percent: p7,
            windows: vec![
                QuotaWindow {
                    label: "5h".to_string(),
                    kind: WindowKind::Short,
                    used_percent: p5,
                    resets_label: "1h".to_string(),
                    resets_at_unix: None,
                },
                QuotaWindow {
                    label: "7d Weekly".to_string(),
                    kind: WindowKind::Weekly,
                    used_percent: p7,
                    resets_label: "Mon 10:00".to_string(),
                    resets_at_unix: None,
                },
            ],
            data_source: "claude-oauth".to_string(),
            can_focus_window: false,
            display_mode: mode,
            detail_label: None,
        }
    }

    #[test]
    fn classifies_thresholds_including_rounded_hundred_and_nan() {
        assert_eq!(quota_severity_for_percent(None), QuotaSeverity::Normal);
        assert_eq!(
            quota_severity_for_percent(Some(f64::NAN)),
            QuotaSeverity::Normal
        );
        assert_eq!(
            quota_severity_for_percent(Some(79.9)),
            QuotaSeverity::Normal
        );
        assert_eq!(
            quota_severity_for_percent(Some(80.0)),
            QuotaSeverity::Warning
        );
        assert_eq!(
            quota_severity_for_percent(Some(99.4)),
            QuotaSeverity::Warning
        );
        assert_eq!(
            quota_severity_for_percent(Some(99.5)),
            QuotaSeverity::Exhausted
        );
        assert_eq!(
            quota_severity_for_percent(Some(100.0)),
            QuotaSeverity::Exhausted
        );
    }

    #[test]
    fn picks_highest_severity_across_5h_and_7d_windows() {
        let weekly_warn = sample_provider(Some(25.0), Some(84.0), DisplayMode::Quota);
        assert_eq!(
            provider_quota_severity(&weekly_warn),
            QuotaSeverity::Warning
        );

        let weekly_exhausted = sample_provider(Some(15.0), Some(100.0), DisplayMode::Quota);
        assert_eq!(
            provider_quota_severity(&weekly_exhausted),
            QuotaSeverity::Exhausted
        );

        let activity_only = sample_provider(Some(100.0), Some(100.0), DisplayMode::Activity);
        assert_eq!(
            provider_quota_severity(&activity_only),
            QuotaSeverity::Normal
        );
    }
}
