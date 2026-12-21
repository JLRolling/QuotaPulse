use std::sync::atomic::{AtomicBool, AtomicI64};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;
use tokio::sync::{Mutex, RwLock};

use crate::config::settings::AppSettings;
use crate::models::provider::{ProviderMeta, ProviderSnapshot};
use crate::models::theme::ThemeTokens;

/// Available newer release metadata fetched from GitHub Releases.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub download_url: String,
    pub release_url: String,
    pub is_installer: bool,
    pub sha256: Option<String>,
}

/// Complete state payload pushed to both `pill` and `flyout` windows.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub app_version: String,
    pub detected_count: u32,
    pub detected_providers: Vec<ProviderMeta>,
    pub providers: Vec<ProviderSnapshot>,
    pub updated_unix_ms: Option<f64>,
    pub settings: AppSettings,
    pub theme: ThemeTokens,
    pub locale: String,
    pub update_available: Option<UpdateInfo>,
}

/// Thread-safe shared backend state managed by Tauri.
#[derive(Clone, Default)]
pub struct SharedState {
    pub inner: Arc<RwLock<AppSnapshot>>,
    pub all_providers: Arc<RwLock<Vec<ProviderSnapshot>>>,
    pub refresh_lock: Arc<Mutex<()>>,
    pub last_flyout_hidden_ms: Arc<AtomicI64>,
    pub hidden_by_strip_click: Arc<AtomicBool>,
    pub settings_open: Arc<AtomicBool>,
    pub update_in_progress: Arc<AtomicBool>,
}
