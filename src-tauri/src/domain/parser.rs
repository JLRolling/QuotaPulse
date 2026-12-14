use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::models::provider::{ProviderId, QuotaWindow, WindowKind};

/// Parsed quota summary returned by pure provider payload parsers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

fn parse_rfc3339_unix(raw: Option<&str>) -> Option<f64> {
    raw.and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.timestamp() as f64)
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
    let clean = raw.trim_start_matches('\u{feff}');
    let root: ClaudeStatuslineRoot =
        serde_json::from_str(clean).map_err(|e| format!("invalid claude statusline json: {e}"))?;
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
            resets_at_unix: five.resets_at.map(|ts| ts as f64),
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
            resets_at_unix: seven.resets_at.map(|ts| ts as f64),
        });
    }

    if windows.is_empty() {
        return Err("claude statusline contained no quota windows".to_string());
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
        let resets_at_unix = parse_rfc3339_unix(five.resets_at.as_deref());
        let resets_label = resets_at_unix
            .map(|ts| format_reset_countdown(ts as i64, now_unix_secs))
            .unwrap_or_else(|| "--".to_string());
        windows.push(QuotaWindow {
            label: "5h".to_string(),
            kind: WindowKind::Short,
            used_percent: pct,
            resets_label,
            resets_at_unix,
        });
    }

    if let Some(seven) = root.seven_day {
        let pct = seven.utilization.map(clamp_percent);
        weekly_percent = pct;
        let resets_at_unix = parse_rfc3339_unix(seven.resets_at.as_deref());
        let resets_label = resets_at_unix
            .map(|ts| format_reset_label(ts as i64, now_unix_secs, WindowKind::Weekly))
            .unwrap_or_else(|| "--".to_string());
        windows.push(QuotaWindow {
            label: "7d Weekly".to_string(),
            kind: WindowKind::Weekly,
            used_percent: pct,
            resets_label,
            resets_at_unix,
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

#[derive(Debug, Deserialize)]
struct AntigravityQuotaSummaryEnvelope {
    response: Option<AntigravityQuotaSummaryBody>,
    #[serde(default)]
    groups: Vec<AntigravityQuotaGroup>,
}

#[derive(Debug, Deserialize)]
struct AntigravityQuotaSummaryBody {
    #[serde(default)]
    groups: Vec<AntigravityQuotaGroup>,
}

#[derive(Debug, Deserialize)]
struct AntigravityQuotaGroup {
    #[serde(rename = "displayName", default)]
    display_name: String,
    #[serde(default)]
    buckets: Vec<AntigravityQuotaBucket>,
}

#[derive(Debug, Deserialize)]
struct AntigravityQuotaBucket {
    #[serde(rename = "bucketId", default)]
    bucket_id: String,
    #[serde(default)]
    window: String,
    #[serde(rename = "remainingFraction")]
    remaining_fraction: Option<f64>,
    #[serde(rename = "resetTime")]
    reset_time: Option<String>,
}

/// Parses Antigravity local `RetrieveUserQuotaSummary` JSON response into Gemini & Partner pools.
pub fn parse_antigravity_quota_summary(
    raw: &str,
    now_unix_secs: i64,
) -> Result<ParsedQuota, String> {
    let envelope: AntigravityQuotaSummaryEnvelope = serde_json::from_str(raw)
        .map_err(|e| format!("invalid antigravity quota summary json: {e}"))?;
    let groups = envelope
        .response
        .map(|r| r.groups)
        .filter(|g| !g.is_empty())
        .unwrap_or(envelope.groups);
    if groups.is_empty() {
        return Err("empty antigravity quota groups".to_string());
    }

    let mut gemini_5h: Option<QuotaWindow> = None;
    let mut gemini_7d: Option<QuotaWindow> = None;
    let mut partner_5h: Option<QuotaWindow> = None;
    let mut partner_7d: Option<QuotaWindow> = None;

    for group in groups {
        let is_gemini = group.display_name.to_ascii_lowercase().contains("gemini");
        for bucket in group.buckets {
            let is_5h =
                bucket.window.eq_ignore_ascii_case("5h") || bucket.bucket_id.ends_with("-5h");
            let kind = if is_5h {
                WindowKind::Short
            } else {
                WindowKind::Weekly
            };
            let used_pct = bucket
                .remaining_fraction
                .map(|rem| clamp_percent((1.0 - rem) * 100.0));
            let resets_at_unix = parse_rfc3339_unix(bucket.reset_time.as_deref());
            let resets_label = resets_at_unix
                .map(|ts| format_reset_label(ts as i64, now_unix_secs, kind))
                .unwrap_or_else(|| "--".to_string());

            if is_gemini || bucket.bucket_id.starts_with("gemini") {
                let row = QuotaWindow {
                    label: if is_5h { "Gemini 5h" } else { "Gemini 7d" }.to_string(),
                    kind,
                    used_percent: used_pct,
                    resets_label,
                    resets_at_unix,
                };
                if is_5h {
                    gemini_5h = Some(row);
                } else {
                    gemini_7d = Some(row);
                }
            } else {
                let row = QuotaWindow {
                    label: if is_5h { "Partner 5h" } else { "Partner 7d" }.to_string(),
                    kind,
                    used_percent: used_pct,
                    resets_label,
                    resets_at_unix,
                };
                if is_5h {
                    partner_5h = Some(row);
                } else {
                    partner_7d = Some(row);
                }
            }
        }
    }

    let primary_percent = gemini_5h
        .as_ref()
        .and_then(|w| w.used_percent)
        .or_else(|| partner_5h.as_ref().and_then(|w| w.used_percent));
    let weekly_percent = gemini_7d
        .as_ref()
        .and_then(|w| w.used_percent)
        .or_else(|| partner_7d.as_ref().and_then(|w| w.used_percent));

    let mut windows = Vec::new();
    if let Some(w) = gemini_5h {
        windows.push(w);
    }
    if let Some(w) = gemini_7d {
        windows.push(w);
    }
    if let Some(w) = partner_5h {
        if w.used_percent.is_some_and(|p| p >= 0.5) {
            windows.push(w);
        }
    }
    if let Some(w) = partner_7d {
        windows.push(w);
    }

    if windows.is_empty() {
        return Err("no usable antigravity quota buckets".to_string());
    }

    Ok(ParsedQuota {
        primary_percent,
        weekly_percent,
        windows,
        data_source: "antigravity-rpc".to_string(),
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
            resets_at_unix: pool.resets_at.map(|ts| ts as f64),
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

/// Builds an empty activity-only fallback when a detected tool has no server-side percentage API.
pub fn build_local_activity_fallback(_provider: ProviderId, source: &str) -> ParsedQuota {
    ParsedQuota {
        primary_percent: None,
        weekly_percent: None,
        windows: Vec::new(),
        data_source: source.to_string(),
    }
}

#[derive(Debug, Deserialize)]
struct CodexRolloutLine {
    #[serde(default)]
    r#type: String,
    payload: Option<CodexRolloutPayload>,
}

#[derive(Debug, Deserialize)]
struct CodexRolloutPayload {
    #[serde(default)]
    r#type: String,
    rate_limits: Option<CodexRateLimits>,
}

#[derive(Debug, Deserialize)]
struct CodexRateLimits {
    primary: Option<CodexRateWindow>,
    secondary: Option<CodexRateWindow>,
}

#[derive(Debug, Deserialize)]
struct CodexRateWindow {
    used_percent: Option<f64>,
    resets_in_seconds: Option<i64>,
    resets_at: Option<i64>,
}

/// Parses the newest `token_count` `rate_limits` event from a Codex CLI rollout JSONL tail.
pub fn parse_codex_rollout_rate_limits(raw_tail: &str, now_unix_secs: i64) -> Option<ParsedQuota> {
    for line in raw_tail.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.contains("rate_limits") {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<CodexRolloutLine>(trimmed) else {
            continue;
        };
        if entry.r#type != "event_msg" {
            continue;
        }
        let Some(payload) = entry.payload else {
            continue;
        };
        if payload.r#type != "token_count" {
            continue;
        }
        let Some(limits) = payload.rate_limits else {
            continue;
        };

        let mut windows = Vec::new();
        let mut primary_percent = None;
        let mut weekly_percent = None;

        if let Some(p) = limits.primary {
            let pct = p.used_percent.map(clamp_percent);
            if pct.is_some() {
                primary_percent = pct;
                let reset_unix = p
                    .resets_at
                    .or_else(|| p.resets_in_seconds.map(|s| now_unix_secs + s.max(0)));
                let resets_label = reset_unix
                    .map(|ts| format_reset_countdown(ts, now_unix_secs))
                    .unwrap_or_else(|| "--".to_string());
                windows.push(QuotaWindow {
                    label: "5h".to_string(),
                    kind: WindowKind::Short,
                    used_percent: pct,
                    resets_label,
                    resets_at_unix: reset_unix.map(|ts| ts as f64),
                });
            }
        }

        if let Some(s) = limits.secondary {
            let pct = s.used_percent.map(clamp_percent);
            if pct.is_some() {
                weekly_percent = pct;
                let reset_unix = s
                    .resets_at
                    .or_else(|| s.resets_in_seconds.map(|sec| now_unix_secs + sec.max(0)));
                let resets_label = reset_unix
                    .map(|ts| format_reset_label(ts, now_unix_secs, WindowKind::Weekly))
                    .unwrap_or_else(|| "--".to_string());
                windows.push(QuotaWindow {
                    label: "7d Weekly".to_string(),
                    kind: WindowKind::Weekly,
                    used_percent: pct,
                    resets_label,
                    resets_at_unix: reset_unix.map(|ts| ts as f64),
                });
            }
        }

        if !windows.is_empty() {
            return Some(ParsedQuota {
                primary_percent,
                weekly_percent,
                windows,
                data_source: "codex-rollout".to_string(),
            });
        }
    }
    None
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
    fn parses_antigravity_quota_summary_groups() {
        let now = 1_765_720_000_i64;
        let payload = r#"{
            "response": {
                "groups": [
                    {
                        "displayName": "Gemini Models",
                        "buckets": [
                            { "bucketId": "gemini-weekly", "window": "weekly", "remainingFraction": 0.385, "resetTime": "2025-12-20T09:30:50Z" },
                            { "bucketId": "gemini-5h", "window": "5h", "remainingFraction": 0.735, "resetTime": "2025-12-14T15:55:55Z" }
                        ]
                    },
                    {
                        "displayName": "Claude and GPT models",
                        "buckets": [
                            { "bucketId": "3p-weekly", "window": "weekly", "remainingFraction": 0.979, "resetTime": "2025-12-20T16:30:58Z" },
                            { "bucketId": "3p-5h", "window": "5h", "remainingFraction": 1.0 }
                        ]
                    }
                ]
            }
        }"#;
        let parsed = parse_antigravity_quota_summary(payload, now).expect("valid antigravity rpc");
        assert_eq!(parsed.data_source, "antigravity-rpc");
        assert!((parsed.primary_percent.unwrap() - 26.5).abs() < 0.01);
        assert!((parsed.weekly_percent.unwrap() - 61.5).abs() < 0.01);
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

    #[test]
    fn strips_utf8_bom_and_rejects_empty_statusline() {
        let bom_payload = "\u{feff}{\"rate_limits\":{\"five_hour\":{\"used_percentage\":42.0}}}";
        let parsed = parse_claude_statusline(bom_payload, 1_000).expect("valid BOM statusline");
        assert_eq!(parsed.primary_percent, Some(42.0));

        let empty_payload = r#"{"rate_limits":{}}"#;
        assert!(parse_claude_statusline(empty_payload, 1_000).is_err());
    }

    #[test]
    fn parses_latest_codex_rollout_token_count_rate_limits() {
        let now = 1_700_000_000_i64;
        let tail = concat!(
            r#"{"type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":12.0,"resets_in_seconds":3600}}}}"#,
            "\n",
            r#"{"type":"event_msg","payload":{"type":"agent_message","text":"hello"}}"#,
            "\n",
            r#"{"type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":38.5,"resets_in_seconds":1800},"secondary":{"used_percent":64.0,"resets_in_seconds":172800}}}}"#,
            "\n",
        );
        let parsed = parse_codex_rollout_rate_limits(tail, now).expect("valid codex rollout");
        assert_eq!(parsed.data_source, "codex-rollout");
        assert_eq!(parsed.primary_percent, Some(38.5));
        assert_eq!(parsed.weekly_percent, Some(64.0));
        assert_eq!(parsed.windows.len(), 2);
        assert_eq!(parsed.windows[0].resets_at_unix, Some((now + 1800) as f64));
    }
}
