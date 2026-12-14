use std::sync::atomic::{AtomicBool, AtomicI64};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;
use tokio::sync::{Mutex, RwLock};

use crate::config::settings::AppSettings;
use crate::models::provider::ProviderSnapshot;
use crate::models::theme::ThemeTokens;

/// Complete state payload pushed to both `pill` and `flyout` windows.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub detected_count: u32,
    pub providers: Vec<ProviderSnapshot>,
    pub updated_unix_ms: f64,
    pub settings: AppSettings,
    pub theme: ThemeTokens,
    pub locale: String,
}

/// Thread-safe shared backend state managed by Tauri.
#[derive(Clone, Default)]
pub struct SharedState {
    pub inner: Arc<RwLock<AppSnapshot>>,
    pub refresh_lock: Arc<Mutex<()>>,
    pub last_flyout_hidden_ms: Arc<AtomicI64>,
    pub settings_open: Arc<AtomicBool>,
}
