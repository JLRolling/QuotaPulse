use crate::config::constants::{QUOTA_EXHAUSTED_THRESHOLD_PCT, QUOTA_WARNING_THRESHOLD_PCT};
use crate::models::provider::{AgentAttentionState, DisplayMode, ProviderId, ProviderSnapshot};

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

/// Filters out user-hidden providers while preserving canonical display order.
pub fn filter_visible_providers(
    providers: Vec<ProviderSnapshot>,
    hidden_providers: &[ProviderId],
) -> Vec<ProviderSnapshot> {
    if hidden_providers.is_empty() {
        return providers;
    }
    providers
        .into_iter()
        .filter(|p| !hidden_providers.contains(&p.id))
        .collect()
}

/// Formats a concise multi-line native tooltip for the Windows taskbar strip.
pub fn format_strip_tooltip(
    providers: &[ProviderSnapshot],
    locale: &str,
    now_unix_secs: i64,
) -> String {
    if providers.is_empty() {
        return if locale.starts_with("pl") {
            "QuotaPulse: brak widocznych narzędzi AI".to_string()
        } else {
            "QuotaPulse: no visible AI tools".to_string()
        };
    }

    let is_pl = locale.starts_with("pl");
    let mut lines = Vec::with_capacity(providers.len());
    for p in providers {
        let status = match p.attention {
            AgentAttentionState::NeedsInput => {
                if is_pl {
                    "Wymaga uwagi"
                } else {
                    "Needs input"
                }
            }
            AgentAttentionState::Working => {
                if is_pl {
                    "Pracuje"
                } else {
                    "Working"
                }
            }
            AgentAttentionState::Idle => {
                if is_pl {
                    "Bezczynny"
                } else {
                    "Idle"
                }
            }
        };

        if p.display_mode == DisplayMode::Quota {
            let p5 = p
                .primary_percent
                .filter(|v| v.is_finite())
                .map_or_else(|| "--".to_string(), |v| format!("{}%", v.round() as u8));
            let p7 = p
                .weekly_percent
                .filter(|v| v.is_finite())
                .map_or_else(|| "--".to_string(), |v| format!("{}%", v.round() as u8));
            let reset_clock = p
                .windows
                .iter()
                .find(|w| w.kind == crate::models::provider::WindowKind::Short)
                .and_then(|w| w.resets_at_unix)
                .filter(|&ts| ts.is_finite() && (ts as i64) > now_unix_secs)
                .and_then(|ts| chrono::DateTime::<chrono::Utc>::from_timestamp(ts as i64, 0))
                .map(|dt| dt.with_timezone(&chrono::Local).format("%H:%M").to_string());

            if let Some(clock) = reset_clock {
                lines.push(format!("{}: 5h {p5} ({clock}) · 7d {p7}", p.name));
            } else {
                lines.push(format!("{}: 5h {p5} · 7d {p7}", p.name));
            }
        } else if let Some(detail) = p.detail_label.as_deref().filter(|s| !s.trim().is_empty()) {
            lines.push(format!("{}: {status} · {detail}", p.name));
        } else {
            lines.push(format!("{}: {status}", p.name));
        }
    }
    lines.join("\n")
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

    #[test]
    fn filters_hidden_providers_and_formats_strip_tooltip() {
        let claude = sample_provider(Some(100.0), Some(63.0), DisplayMode::Quota);
        let mut ollama = sample_provider(None, None, DisplayMode::Activity);
        ollama.id = ProviderId::Ollama;
        ollama.name = "Ollama".to_string();
        ollama.attention = AgentAttentionState::Working;

        let visible =
            filter_visible_providers(vec![claude.clone(), ollama.clone()], &[ProviderId::Ollama]);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, ProviderId::ClaudeCode);

        let tip = format_strip_tooltip(&[claude, ollama], "pl-PL", 1_700_000_000);
        assert!(tip.contains("Claude: 5h 100%"));
        assert!(tip.contains("7d 63%"));
        assert!(tip.contains("Ollama: Pracuje"));
        assert!(format_strip_tooltip(&[], "en-US", 0).contains("no visible AI tools"));
    }
}
