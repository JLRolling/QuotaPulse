use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::Read;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, UNIX_EPOCH};

use crate::config::constants::OLLAMA_WORKING_TTL_SECS;
use crate::domain::detector::DetectionRoots;
use crate::domain::ollama::{parse_ollama_ps, resolve_ollama_endpoint, OllamaPsSnapshot};
use crate::io::providers::{has_running_process, ProviderAdapter};
use crate::models::provider::{AgentAttentionState, DisplayMode, ProviderId, ProviderSnapshot};

pub struct OllamaAdapter;

const MAX_PS_RESPONSE_BYTES: u64 = 64 * 1024;

#[derive(Debug, Default)]
struct OllamaActivityTracker {
    last_fingerprint: String,
    working_until_unix: i64,
}

static OLLAMA_CLIENT: OnceLock<Option<reqwest::blocking::Client>> = OnceLock::new();
static OLLAMA_TRACKER: Mutex<Option<OllamaActivityTracker>> = Mutex::new(None);

fn shared_ollama_client() -> Option<&'static reqwest::blocking::Client> {
    OLLAMA_CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .no_proxy()
                .connect_timeout(Duration::from_millis(150))
                .timeout(Duration::from_millis(250))
                .pool_max_idle_per_host(0)
                .build()
                .ok()
        })
        .as_ref()
}

fn query_ollama_ps() -> Option<OllamaPsSnapshot> {
    let env_host = env::var("OLLAMA_HOST").ok();
    let base_url = resolve_ollama_endpoint(env_host.as_deref())?;
    let client = shared_ollama_client()?;
    let url = format!("{base_url}/api/ps");

    let resp = client.get(&url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }

    let mut body = String::new();
    let mut limited = resp.take(MAX_PS_RESPONSE_BYTES);
    limited.read_to_string(&mut body).ok()?;
    parse_ollama_ps(&body).ok()
}

fn server_log_mtime_secs(roots: &DetectionRoots) -> Option<i64> {
    let candidates = [
        roots.local_app_data.join("Ollama").join("server.log"),
        roots
            .user_profile
            .join(".ollama")
            .join("logs")
            .join("server.log"),
    ];
    candidates
        .into_iter()
        .filter_map(|p| {
            fs::metadata(p)
                .ok()?
                .modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|d| d.as_secs() as i64)
        })
        .max()
}

fn evaluate_ollama_working(
    ps: Option<&OllamaPsSnapshot>,
    log_mtime: Option<i64>,
    now_unix_secs: i64,
) -> bool {
    let log_fresh =
        log_mtime.is_some_and(|t| now_unix_secs.saturating_sub(t) <= OLLAMA_WORKING_TTL_SECS);

    let mut guard = OLLAMA_TRACKER.lock().unwrap_or_else(|e| e.into_inner());
    let tracker = guard.get_or_insert_with(OllamaActivityTracker::default);

    if let Some(snap) = ps {
        if snap.loaded_count > 0 && snap.expires_fingerprint != tracker.last_fingerprint {
            tracker.last_fingerprint = snap.expires_fingerprint.clone();
            tracker.working_until_unix = now_unix_secs + OLLAMA_WORKING_TTL_SECS;
        } else if snap.loaded_count == 0 {
            tracker.last_fingerprint.clear();
            tracker.working_until_unix = 0;
        }
    } else {
        tracker.last_fingerprint.clear();
        tracker.working_until_unix = 0;
    }

    let ps_fresh =
        ps.is_some_and(|s| s.loaded_count > 0) && now_unix_secs <= tracker.working_until_unix;
    log_fresh || ps_fresh
}

impl ProviderAdapter for OllamaAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::Ollama
    }

    fn collect(
        &self,
        roots: &DetectionRoots,
        running_procs: &HashSet<String>,
        now_unix_secs: i64,
    ) -> ProviderSnapshot {
        let process_running =
            has_running_process(running_procs, &["ollama.exe", "ollama app.exe", "ollama"]);
        if !process_running {
            return ProviderSnapshot {
                id: ProviderId::Ollama,
                name: ProviderId::Ollama.display_name().to_string(),
                attention: AgentAttentionState::Idle,
                primary_percent: None,
                weekly_percent: None,
                windows: Vec::new(),
                data_source: "ollama-offline".to_string(),
                can_focus_window: false,
                display_mode: DisplayMode::Activity,
                detail_label: None,
            };
        }

        let ps = query_ollama_ps();
        let log_mtime = server_log_mtime_secs(roots);
        let working = evaluate_ollama_working(ps.as_ref(), log_mtime, now_unix_secs);

        ProviderSnapshot {
            id: ProviderId::Ollama,
            name: ProviderId::Ollama.display_name().to_string(),
            attention: if working {
                AgentAttentionState::Working
            } else {
                AgentAttentionState::Idle
            },
            primary_percent: None,
            weekly_percent: None,
            windows: Vec::new(),
            data_source: if ps.is_some() {
                "ollama-ps".to_string()
            } else {
                "ollama-local".to_string()
            },
            can_focus_window: true,
            display_mode: DisplayMode::Activity,
            detail_label: ps.and_then(|s| s.detail_label),
        }
    }
}
