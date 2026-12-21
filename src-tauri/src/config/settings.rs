use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::config::constants::{
    DEFAULT_REFRESH_INTERVAL_SECS, MAX_REFRESH_INTERVAL_SECS, MIN_REFRESH_INTERVAL_SECS,
};
use crate::models::provider::ProviderId;

/// User preference for anchoring the taskbar strip along the active Windows taskbar.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub enum TaskbarPlacement {
    #[default]
    Auto,
    Left,
    BeforeTray,
}

fn default_auto_update() -> bool {
    true
}

/// Persistent user preferences stored under `%LOCALAPPDATA%\QuotaPulse\settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub autostart_enabled: bool,
    pub claude_hooks_enabled: bool,
    pub refresh_interval_secs: u32,
    #[serde(default)]
    pub taskbar_placement: TaskbarPlacement,
    #[serde(default = "default_auto_update")]
    pub auto_update_enabled: bool,
    #[serde(default)]
    pub hidden_providers: Vec<ProviderId>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            autostart_enabled: false,
            claude_hooks_enabled: false,
            refresh_interval_secs: DEFAULT_REFRESH_INTERVAL_SECS,
            taskbar_placement: TaskbarPlacement::Auto,
            auto_update_enabled: true,
            hidden_providers: Vec::new(),
        }
    }
}

impl AppSettings {
    /// Clamps configurable intervals to safe bounds and deduplicates hidden providers.
    pub fn normalized(mut self) -> Self {
        self.refresh_interval_secs = self
            .refresh_interval_secs
            .clamp(MIN_REFRESH_INTERVAL_SECS, MAX_REFRESH_INTERVAL_SECS);
        self.hidden_providers.sort();
        self.hidden_providers.dedup();
        self
    }
}

/// Returns the default QuotaPulse settings directory (`%LOCALAPPDATA%\QuotaPulse`).
pub fn app_data_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|base| base.join("QuotaPulse"))
}

/// Loads settings from `path`, falling back to defaults when missing or malformed.
pub fn load_settings_from(path: &Path) -> AppSettings {
    match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<AppSettings>(&raw)
            .map(AppSettings::normalized)
            .unwrap_or_default(),
        Err(_) => AppSettings::default(),
    }
}

/// Atomically writes settings JSON to `path`.
pub fn save_settings_to(path: &Path, settings: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("failed to create settings dir: {e}"))?;
    }
    let normalized = settings.clone().normalized();
    let serialized = serde_json::to_string_pretty(&normalized)
        .map_err(|e| format!("failed to serialize settings: {e}"))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, serialized).map_err(|e| format!("failed to write temp settings: {e}"))?;
    fs::rename(&tmp_path, path).map_err(|e| format!("failed to commit settings file: {e}"))
}
