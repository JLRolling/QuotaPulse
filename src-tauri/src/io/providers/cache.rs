use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::config::settings::app_data_dir;
use crate::domain::parser::{build_local_activity_fallback, ParsedQuota};
use crate::models::provider::ProviderId;

pub const MAX_CACHE_AGE_SECS: i64 = 7 * 24 * 3600;
const MAX_CACHE_FUTURE_SKEW_SECS: i64 = 300;

static LAST_SAVED_QUOTA: OnceLock<Mutex<HashMap<PathBuf, ParsedQuota>>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedQuotaEntry {
    saved_at_unix_secs: i64,
    quota: ParsedQuota,
}

/// Returns `true` when the quota payload holds at least one real percentage value.
pub fn has_real_quota(quota: &ParsedQuota) -> bool {
    quota.primary_percent.is_some()
        || quota.weekly_percent.is_some()
        || quota.windows.iter().any(|w| w.used_percent.is_some())
}

/// Marks a cached fallback quota's `data_source` idempotently so the UI shows the `Cached` pill.
pub fn mark_cached_source(mut quota: ParsedQuota) -> ParsedQuota {
    if !quota.data_source.ends_with("-cached") && !quota.data_source.ends_with("-stale") {
        quota.data_source = format!("{}-cached", quota.data_source);
    }
    quota
}

fn cache_file_path(dir: &Path, provider_slug: &str) -> PathBuf {
    dir.join(format!("{provider_slug}_quota_cache.json"))
}

/// Loads a previously persisted provider quota snapshot from `dir` when it contains real values.
/// Entries older than `MAX_CACHE_AGE_SECS` or dated more than `MAX_CACHE_FUTURE_SKEW_SECS` ahead are ignored.
pub fn load_cached_quota_from(
    dir: &Path,
    provider_slug: &str,
    now_unix_secs: i64,
) -> Option<ParsedQuota> {
    let raw = fs::read_to_string(cache_file_path(dir, provider_slug)).ok()?;
    let clean = raw.trim_start_matches('\u{feff}');
    let entry = serde_json::from_str::<PersistedQuotaEntry>(clean).ok()?;
    let age = now_unix_secs.saturating_sub(entry.saved_at_unix_secs);
    if !(-MAX_CACHE_FUTURE_SKEW_SECS..=MAX_CACHE_AGE_SECS).contains(&age) {
        return None;
    }
    Some(entry.quota).filter(has_real_quota)
}

/// Atomically persists a live quota snapshot to `dir` while skipping empty fallback entries
/// and redundant disk writes when the parsed payload is unchanged.
pub fn save_cached_quota_to(
    dir: &Path,
    provider_slug: &str,
    quota: &ParsedQuota,
    now_unix_secs: i64,
) {
    if !has_real_quota(quota)
        || quota.data_source.ends_with("-stale")
        || quota.data_source.ends_with("-cached")
    {
        return;
    }
    let path = cache_file_path(dir, provider_slug);
    let cache = LAST_SAVED_QUOTA.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if guard.get(&path) == Some(quota) {
            return;
        }
    }
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let tmp = dir.join(format!("{provider_slug}_quota_cache.json.tmp"));
    let payload = PersistedQuotaEntry {
        saved_at_unix_secs: now_unix_secs,
        quota: quota.clone(),
    };
    if let Ok(json) = serde_json::to_string(&payload) {
        if fs::write(&tmp, json).is_ok() && fs::rename(&tmp, &path).is_ok() {
            if let Ok(mut guard) = cache.lock() {
                guard.insert(path, quota.clone());
            }
        }
    }
}

/// Resolves live quota, updates persistent disk cache, or restores last cached quota offline.
pub fn resolve_quota_with_cache_in(
    dir: Option<&Path>,
    provider_id: ProviderId,
    provider_slug: &str,
    live_quota: Option<ParsedQuota>,
    fallback_source: &str,
    now_unix_secs: i64,
) -> ParsedQuota {
    if let Some(live) = live_quota.filter(has_real_quota) {
        if let Some(cache_dir) = dir {
            if !live.data_source.ends_with("-stale") && !live.data_source.ends_with("-cached") {
                save_cached_quota_to(cache_dir, provider_slug, &live, now_unix_secs);
            }
        }
        return live;
    }
    if let Some(cache_dir) = dir {
        if let Some(cached) = load_cached_quota_from(cache_dir, provider_slug, now_unix_secs) {
            return mark_cached_source(cached);
        }
    }
    build_local_activity_fallback(provider_id, fallback_source)
}

/// Resolves live quota using the default `%LOCALAPPDATA%\QuotaPulse\events` cache directory.
pub fn resolve_quota_with_cache(
    provider_id: ProviderId,
    provider_slug: &str,
    live_quota: Option<ParsedQuota>,
    fallback_source: &str,
    now_unix_secs: i64,
) -> ParsedQuota {
    let dir = app_data_dir().map(|d| d.join("events"));
    resolve_quota_with_cache_in(
        dir.as_deref(),
        provider_id,
        provider_slug,
        live_quota,
        fallback_source,
        now_unix_secs,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::provider::{QuotaWindow, WindowKind};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("quotapulse_cache_{label}_{nanos}"))
    }

    fn sample_antigravity_quota() -> ParsedQuota {
        ParsedQuota {
            primary_percent: Some(54.0),
            weekly_percent: Some(67.0),
            windows: vec![
                QuotaWindow {
                    label: "Gemini 5h".to_string(),
                    kind: WindowKind::Short,
                    used_percent: Some(54.0),
                    resets_label: "2h 45m".to_string(),
                    resets_at_unix: None,
                },
                QuotaWindow {
                    label: "Gemini 7d".to_string(),
                    kind: WindowKind::Weekly,
                    used_percent: Some(67.0),
                    resets_label: "Sun 10:30".to_string(),
                    resets_at_unix: None,
                },
            ],
            data_source: "antigravity-daemon-rpc".to_string(),
        }
    }

    #[test]
    fn persists_and_restores_real_quota_with_cached_marker() {
        let dir = unique_temp_dir("roundtrip");
        let live = sample_antigravity_quota();

        let online = resolve_quota_with_cache_in(
            Some(&dir),
            ProviderId::Antigravity,
            "antigravity",
            Some(live.clone()),
            "antigravity-local",
            1_700_000_000,
        );
        assert_eq!(online.data_source, "antigravity-daemon-rpc");
        assert_eq!(online.primary_percent, Some(54.0));

        let offline = resolve_quota_with_cache_in(
            Some(&dir),
            ProviderId::Antigravity,
            "antigravity",
            None,
            "antigravity-local",
            1_700_000_120,
        );
        assert_eq!(offline.data_source, "antigravity-daemon-rpc-cached");
        assert_eq!(offline.primary_percent, Some(54.0));
        assert_eq!(offline.weekly_percent, Some(67.0));
        assert_eq!(offline.windows.len(), 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ignores_empty_fallback_snapshots_when_saving_cache() {
        let dir = unique_temp_dir("preserve");
        let live = sample_antigravity_quota();
        save_cached_quota_to(&dir, "antigravity", &live, 1_700_000_000);

        let empty = build_local_activity_fallback(ProviderId::Antigravity, "antigravity-local");
        let resolved = resolve_quota_with_cache_in(
            Some(&dir),
            ProviderId::Antigravity,
            "antigravity",
            Some(empty),
            "antigravity-local",
            1_700_000_060,
        );
        assert_eq!(resolved.data_source, "antigravity-daemon-rpc-cached");
        assert_eq!(resolved.primary_percent, Some(54.0));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ignores_entries_older_than_ttl_or_from_the_future() {
        let dir = unique_temp_dir("ttl");
        let saved = 1_700_000_000;
        save_cached_quota_to(&dir, "antigravity", &sample_antigravity_quota(), saved);

        assert!(load_cached_quota_from(&dir, "antigravity", saved + MAX_CACHE_AGE_SECS).is_some());
        assert!(
            load_cached_quota_from(&dir, "antigravity", saved + MAX_CACHE_AGE_SECS + 1).is_none()
        );
        assert!(load_cached_quota_from(&dir, "antigravity", saved - 301).is_none());
        assert!(load_cached_quota_from(&dir, "antigravity", saved - 300).is_some());

        let expired = resolve_quota_with_cache_in(
            Some(&dir),
            ProviderId::Antigravity,
            "antigravity",
            None,
            "antigravity-local",
            saved + MAX_CACHE_AGE_SECS + 10,
        );
        assert_eq!(expired.data_source, "antigravity-local");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tolerates_utf8_bom_and_corrupt_json_gracefully() {
        let dir = unique_temp_dir("bom");
        fs::create_dir_all(&dir).expect("temp dir");
        let payload = PersistedQuotaEntry {
            saved_at_unix_secs: 1_700_000_000,
            quota: sample_antigravity_quota(),
        };
        let with_bom = format!("\u{feff}{}", serde_json::to_string(&payload).unwrap());
        fs::write(cache_file_path(&dir, "antigravity"), with_bom).expect("write bom");

        let loaded =
            load_cached_quota_from(&dir, "antigravity", 1_700_000_100).expect("should strip BOM");
        assert_eq!(loaded.primary_percent, Some(54.0));

        fs::write(cache_file_path(&dir, "antigravity"), "{invalid-json").expect("corrupt write");
        let fallback = resolve_quota_with_cache_in(
            Some(&dir),
            ProviderId::Antigravity,
            "antigravity",
            None,
            "antigravity-local",
            1_700_000_120,
        );
        assert_eq!(fallback.data_source, "antigravity-local");
        assert_eq!(fallback.primary_percent, None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn does_not_refresh_disk_ttl_for_stale_live_quota() {
        let dir = unique_temp_dir("stale_ttl");
        let saved_at = 1_700_000_000;
        let live = sample_antigravity_quota();
        save_cached_quota_to(&dir, "claude", &live, saved_at);

        let mut stale = live.clone();
        stale.data_source = "claude-oauth-stale".to_string();
        let resolved = resolve_quota_with_cache_in(
            Some(&dir),
            ProviderId::ClaudeCode,
            "claude",
            Some(stale),
            "local-logs",
            saved_at + MAX_CACHE_AGE_SECS + 10,
        );
        assert_eq!(resolved.data_source, "claude-oauth-stale");
        assert!(
            load_cached_quota_from(&dir, "claude", saved_at + MAX_CACHE_AGE_SECS + 10).is_none()
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
