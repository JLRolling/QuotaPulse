use chrono::{DateTime, Local};
use serde::Deserialize;

use crate::models::provider::{ProviderId, QuotaWindow, WindowKind};

/// Parsed quota summary returned by pure provider payload parsers.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedQuota {
    pub primary_percent: Option<f64>,
    pub weekly_percent: Option<f64>,
    pub windows: Vec<QuotaWindow>,
    pub data_source: String,
}

#[derive(Debug, Deserialize)]
struct ClaudeStatuslineRoot {
    rate_limits: Option<ClaudeRateLimits>,
}

#[derive(Debug, Deserialize)]
struct ClaudeRateLimits {
    five_hour: Option<ClaudeWindowPayload>,
    seven_day: Option<ClaudeWindowPayload>,
}

#[derive(Debug, Deserialize)]
struct ClaudeWindowPayload {
    used_percentage: Option<f64>,
    resets_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct AgyUsageRoot {
    #[serde(default)]
    pools: Vec<AgyPoolPayload>,
}

#[derive(Debug, Deserialize)]
struct AgyPoolPayload {
    name: String,
    window: String,
    #[serde(alias = "usedPercentage")]
    used_percentage: Option<f64>,
    #[serde(alias = "resetsAt")]
    resets_at: Option<i64>,
}

fn clamp_percent(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 100.0)
    }
}

/// Parses Claude Code `statusline` JSON payload (`rate_limits.five_hour` and `seven_day`).
pub fn parse_claude_statusline(raw: &str, now_unix_secs: i64) -> Result<ParsedQuota, String> {
    let root: ClaudeStatuslineRoot =
        serde_json::from_str(raw).map_err(|e| format!("invalid claude statusline json: {e}"))?;
    let limits = root
        .rate_limits
        .ok_or_else(|| "missing rate_limits object".to_string())?;

    let mut windows = Vec::new();
    let mut primary_percent = None;
    let mut weekly_percent = None;

    if let Some(five) = limits.five_hour {
        let pct = five.used_percentage.map(clamp_percent);
        primary_percent = pct;
        windows.push(QuotaWindow {
            label: "5h".to_string(),
            kind: WindowKind::Short,
            used_percent: pct,
            resets_label: five
                .resets_at
                .map(|ts| format_reset_countdown(ts, now_unix_secs))
                .unwrap_or_else(|| "--".to_string()),
        });
    }

    if let Some(seven) = limits.seven_day {
        let pct = seven.used_percentage.map(clamp_percent);
        weekly_percent = pct;
        windows.push(QuotaWindow {
            label: "7d Weekly".to_string(),
            kind: WindowKind::Weekly,
            used_percent: pct,
            resets_label: seven
                .resets_at
                .map(|ts| format_reset_label(ts, now_unix_secs, WindowKind::Weekly))
                .unwrap_or_else(|| "--".to_string()),
        });
    }

    Ok(ParsedQuota {
        primary_percent,
        weekly_percent,
        windows,
        data_source: "claude-statusline".to_string(),
    })
}

#[derive(Debug, Deserialize)]
struct ClaudeOAuthUsageRoot {
    five_hour: Option<ClaudeOAuthWindow>,
    seven_day: Option<ClaudeOAuthWindow>,
}

#[derive(Debug, Deserialize)]
struct ClaudeOAuthWindow {
    utilization: Option<f64>,
    resets_at: Option<String>,
}

/// Parses Anthropic OAuth `/api/oauth/usage` JSON response (`utilization` + ISO-8601 `resets_at`).
pub fn parse_claude_oauth_usage(raw: &str, now_unix_secs: i64) -> Result<ParsedQuota, String> {
    let root: ClaudeOAuthUsageRoot =
        serde_json::from_str(raw).map_err(|e| format!("invalid claude oauth json: {e}"))?;

    let mut windows = Vec::new();
    let mut primary_percent = None;
    let mut weekly_percent = None;

    if let Some(five) = root.five_hour {
        let pct = five.utilization.map(clamp_percent);
        primary_percent = pct;
        let resets_label = five
            .resets_at
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| format_reset_countdown(dt.timestamp(), now_unix_secs))
            .unwrap_or_else(|| "--".to_string());
        windows.push(QuotaWindow {
            label: "5h".to_string(),
            kind: WindowKind::Short,
            used_percent: pct,
            resets_label,
        });
    }

    if let Some(seven) = root.seven_day {
        let pct = seven.utilization.map(clamp_percent);
        weekly_percent = pct;
        let resets_label = seven
            .resets_at
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| format_reset_label(dt.timestamp(), now_unix_secs, WindowKind::Weekly))
            .unwrap_or_else(|| "--".to_string());
        windows.push(QuotaWindow {
            label: "7d Weekly".to_string(),
            kind: WindowKind::Weekly,
            used_percent: pct,
            resets_label,
        });
    }

    if windows.is_empty() {
        return Err("claude oauth response contained no quota windows".to_string());
    }

    Ok(ParsedQuota {
        primary_percent,
        weekly_percent,
        windows,
        data_source: "claude-oauth".to_string(),
    })
}

/// Parses `agy usage --json` output into Antigravity Gemini/Partner quota windows.
pub fn parse_agy_usage_json(raw: &str, now_unix_secs: i64) -> Result<ParsedQuota, String> {
    let root: AgyUsageRoot =
        serde_json::from_str(raw).map_err(|e| format!("invalid agy usage json: {e}"))?;
    if root.pools.is_empty() {
        return Err("empty agy pools".to_string());
    }

    let mut windows = Vec::with_capacity(root.pools.len());
    let mut primary_percent = None;
    let mut weekly_percent: Option<f64> = None;

    for pool in root.pools {
        let kind = if pool.window.eq_ignore_ascii_case("5h")
            || pool.window.eq_ignore_ascii_case("short")
        {
            WindowKind::Short
        } else {
            WindowKind::Weekly
        };
        let pct = pool.used_percentage.map(clamp_percent);
        if kind == WindowKind::Short && primary_percent.is_none() {
            primary_percent = pct;
        }
        if kind == WindowKind::Weekly {
            if let Some(p) = pct {
                weekly_percent = Some(weekly_percent.map_or(p, |cur| cur.max(p)));
            }
        }
        let resets_label = pool
            .resets_at
            .map(|ts| format_reset_label(ts, now_unix_secs, kind))
            .unwrap_or_else(|| "--".to_string());
        windows.push(QuotaWindow {
            label: format!("{} {}", pool.name, pool.window),
            kind,
            used_percent: pct,
            resets_label,
        });
    }

    Ok(ParsedQuota {
        primary_percent,
        weekly_percent,
        windows,
        data_source: "agy-cli".to_string(),
    })
}

/// Formats remaining seconds until reset into compact UI strings (`2h 18m` or `45m`).
pub fn format_reset_countdown(resets_at_unix: i64, now_unix_secs: i64) -> String {
    let delta = resets_at_unix - now_unix_secs;
    if delta <= 0 {
        return "Resetting".to_string();
    }
    let total_mins = delta / 60;
    let hours = total_mins / 60;
    let mins = total_mins % 60;
    if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

fn format_reset_label(resets_at_unix: i64, now_unix_secs: i64, kind: WindowKind) -> String {
    let delta = resets_at_unix - now_unix_secs;
    if kind == WindowKind::Weekly && delta >= 86_400 {
        if let Some(utc) = DateTime::from_timestamp(resets_at_unix, 0) {
            let local: DateTime<Local> = utc.with_timezone(&Local);
            return local.format("%a %H:%M").to_string();
        }
    }
    format_reset_countdown(resets_at_unix, now_unix_secs)
}

/// Builds a graceful placeholder quota when a detected tool has no server-side percentage API.
pub fn build_local_activity_fallback(provider: ProviderId, source: &str) -> ParsedQuota {
    let short_label = match provider {
        ProviderId::Antigravity => "Gemini 5h",
        _ => "5h",
    };
    let weekly_label = match provider {
        ProviderId::Antigravity => "Gemini 7d",
        _ => "7d Weekly",
    };
    ParsedQuota {
        primary_percent: None,
        weekly_percent: None,
        windows: vec![
            QuotaWindow {
                label: short_label.to_string(),
                kind: WindowKind::Short,
                used_percent: None,
                resets_label: "Local".to_string(),
            },
            QuotaWindow {
                label: weekly_label.to_string(),
                kind: WindowKind::Weekly,
                used_percent: None,
                resets_label: "Local".to_string(),
            },
        ],
        data_source: source.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_claude_statusline_rate_limits() {
        let now = 1_700_000_000_i64;
        let payload = r#"{
            "rate_limits": {
                "five_hour": { "used_percentage": 42.4, "resets_at": 1700008280 },
                "seven_day": { "used_percentage": 67.0, "resets_at": 1700200000 }
            }
        }"#;

        let parsed = parse_claude_statusline(payload, now).expect("valid claude payload");
        assert_eq!(parsed.primary_percent, Some(42.4));
        assert_eq!(parsed.weekly_percent, Some(67.0));
        assert_eq!(parsed.windows.len(), 2);
        assert_eq!(parsed.windows[0].label, "5h");
        assert_eq!(parsed.windows[0].kind, WindowKind::Short);
        assert_eq!(parsed.windows[0].resets_label, "2h 18m");
        assert_eq!(parsed.windows[1].label, "7d Weekly");
        assert_eq!(parsed.windows[1].kind, WindowKind::Weekly);
    }

    #[test]
    fn clamps_percentages_and_rejects_malformed_json() {
        let now = 1_700_000_000_i64;
        let payload = r#"{ "rate_limits": { "five_hour": { "used_percentage": 140.0, "resets_at": 1700000600 } } }"#;
        let parsed = parse_claude_statusline(payload, now).expect("partial payload");
        assert_eq!(parsed.primary_percent, Some(100.0));
        assert_eq!(parsed.weekly_percent, None);
        assert_eq!(parsed.windows[0].resets_label, "10m");

        assert!(parse_claude_statusline("{broken", now).is_err());
    }

    #[test]
    fn parses_agy_usage_json_pools() {
        let now = 1_700_000_000_i64;
        let payload = r#"{
            "pools": [
                { "name": "Gemini", "window": "5h", "usedPercentage": 28.0, "resetsAt": 1700013500 },
                { "name": "Gemini", "window": "7d", "usedPercentage": 51.0, "resetsAt": 1700300000 },
                { "name": "Partner", "window": "7d", "usedPercentage": 54.0, "resetsAt": 1700300000 }
            ]
        }"#;

        let parsed = parse_agy_usage_json(payload, now).expect("valid agy payload");
        assert_eq!(parsed.primary_percent, Some(28.0));
        assert_eq!(parsed.weekly_percent, Some(54.0));
        assert_eq!(parsed.windows.len(), 3);
        assert_eq!(parsed.windows[0].label, "Gemini 5h");
        assert_eq!(parsed.windows[1].label, "Gemini 7d");
        assert_eq!(parsed.windows[2].label, "Partner 7d");
    }

    #[test]
    fn parses_claude_oauth_usage_response() {
        let now = 1_765_720_000_i64;
        let payload = r#"{
            "five_hour": { "utilization": 34.5, "resets_at": "2025-12-14T15:56:40Z" },
            "seven_day": { "utilization": 61.0, "resets_at": "2025-12-18T13:00:00Z" }
        }"#;
        let parsed = parse_claude_oauth_usage(payload, now).expect("valid oauth payload");
        assert_eq!(parsed.primary_percent, Some(34.5));
        assert_eq!(parsed.weekly_percent, Some(61.0));
        assert_eq!(parsed.data_source, "claude-oauth");
        assert_eq!(parsed.windows.len(), 2);
        assert_eq!(parsed.windows[0].label, "5h");
        assert_eq!(parsed.windows[1].label, "7d Weekly");
    }

    #[test]
    fn formats_expired_or_short_countdowns_cleanly() {
        assert_eq!(format_reset_countdown(1_000, 1_500), "Resetting");
        assert_eq!(format_reset_countdown(1_900, 1_000), "15m");
        assert_eq!(format_reset_countdown(8_280, 0), "2h 18m");
    }
}
