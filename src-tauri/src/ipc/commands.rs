use std::sync::atomic::Ordering;

use chrono::Utc;
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;

use crate::config::constants::FLYOUT_WINDOW_LABEL;
use crate::config::settings::{app_data_dir, save_settings_to};
use crate::domain::detector::detect_installed_providers;
use crate::io::autostart::set_windows_autostart;
use crate::io::fs_probe::{env_detection_roots, WindowsFsProbe};
use crate::io::providers;
use crate::io::providers::claude::configure_claude_hooks;
use crate::io::win_taskbar::{
    focus_provider_window, position_flyout_window, snapshot_running_processes,
};
use crate::io::win_taskbar_strip::update_taskbar_strip;
use crate::io::win_theme::try_read_windows_theme_tokens;
use crate::models::app_state::{AppSnapshot, SharedState};
use crate::models::provider::ProviderId;
use crate::models::theme::ThemeTokens;

const FLYOUT_TOGGLE_DEBOUNCE_MS: i64 = 250;

/// Recomputes full provider + theme snapshot on a blocking worker, updates shared state, and emits UI events.
pub async fn refresh_snapshot_internal(app: &AppHandle, state: &SharedState) -> AppSnapshot {
    let _refresh_guard = state.refresh_lock.lock().await;

    let (providers_data, theme_opt) = tokio::task::spawn_blocking(|| {
        let roots = env_detection_roots();
        let detected = detect_installed_providers(&WindowsFsProbe, &roots);
        let running_procs = snapshot_running_processes();
        let now_secs = Utc::now().timestamp();
        let data = providers::collect_all(&detected, &roots, &running_procs, now_secs);
        let theme = try_read_windows_theme_tokens();
        (data, theme)
    })
    .await
    .unwrap_or_else(|_| (Vec::new(), None));

    let now_ms = Utc::now().timestamp_millis() as f64;
    let snapshot = {
        let mut guard = state.inner.write().await;
        guard.detected_count = providers_data.len() as u32;
        guard.providers = providers_data;
        guard.updated_unix_ms = now_ms;
        if let Some(theme) = theme_opt {
            guard.theme = theme;
        }
        guard.clone()
    };

    let flyout = app.get_webview_window(FLYOUT_WINDOW_LABEL);
    update_taskbar_strip(&snapshot, flyout.as_ref());

    let _ = snapshot.emit(app);
    snapshot
}

/// Shows the flyout popover on mouse hover without stealing focus from active apps.
pub async fn show_flyout_hover_internal(app: &AppHandle, state: &SharedState) {
    let Some(flyout) = app.get_webview_window(FLYOUT_WINDOW_LABEL) else {
        return;
    };
    if flyout.is_visible().unwrap_or(false) {
        return;
    }
    let snapshot = state.inner.read().await.clone();
    let total_rows: usize = snapshot.providers.iter().map(|p| p.windows.len()).sum();
    let settings_open = state.settings_open.load(Ordering::Relaxed);
    position_flyout_window(
        &flyout,
        snapshot.providers.len().max(1),
        total_rows,
        settings_open,
        false,
    );
    let _ = flyout.show();
}

/// Hides the hover-opened flyout when cursor leaves both strip and flyout (unless pinned/focused).
pub async fn hide_flyout_hover_internal(app: &AppHandle, state: &SharedState) {
    let Some(flyout) = app.get_webview_window(FLYOUT_WINDOW_LABEL) else {
        return;
    };
    if state.settings_open.load(Ordering::Relaxed) || flyout.is_focused().unwrap_or(false) {
        return;
    }
    if flyout.is_visible().unwrap_or(false) {
        let _ = flyout.hide();
        state
            .last_flyout_hidden_ms
            .store(Utc::now().timestamp_millis(), Ordering::Relaxed);
    }
}

/// Toggles the flyout popover from either the native Win32 taskbar strip click or IPC.
pub async fn toggle_flyout_internal(app: &AppHandle, state: &SharedState) -> Result<bool, String> {
    let flyout = app
        .get_webview_window(FLYOUT_WINDOW_LABEL)
        .ok_or_else(|| "flyout window not initialized".to_string())?;

    let is_visible = flyout.is_visible().unwrap_or(false);
    if is_visible {
        if !flyout.is_focused().unwrap_or(false) {
            let _ = flyout.set_focus();
            return Ok(true);
        }
        let _ = flyout.hide();
        state
            .last_flyout_hidden_ms
            .store(Utc::now().timestamp_millis(), Ordering::Relaxed);
        return Ok(false);
    }

    let hidden_at = state.last_flyout_hidden_ms.load(Ordering::Relaxed);
    if Utc::now().timestamp_millis() - hidden_at < FLYOUT_TOGGLE_DEBOUNCE_MS {
        return Ok(false);
    }

    let snapshot = state.inner.read().await.clone();
    let total_rows: usize = snapshot.providers.iter().map(|p| p.windows.len()).sum();
    let settings_open = state.settings_open.load(Ordering::Relaxed);
    position_flyout_window(
        &flyout,
        snapshot.providers.len().max(1),
        total_rows,
        settings_open,
        true,
    );
    let _ = flyout.show();
    let _ = flyout.set_focus();
    Ok(true)
}

#[tauri::command]
pub async fn get_snapshot(state: State<'_, SharedState>) -> Result<AppSnapshot, String> {
    Ok(state.inner.read().await.clone())
}

#[tauri::command]
pub async fn get_theme_tokens(state: State<'_, SharedState>) -> Result<ThemeTokens, String> {
    Ok(state.inner.read().await.theme.clone())
}

#[tauri::command]
pub async fn refresh_now(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<AppSnapshot, String> {
    Ok(refresh_snapshot_internal(&app, &state).await)
}

#[tauri::command]
pub async fn toggle_flyout(app: AppHandle, state: State<'_, SharedState>) -> Result<bool, String> {
    toggle_flyout_internal(&app, &state).await
}

#[tauri::command]
pub async fn set_flyout_settings_open(
    open: bool,
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<(), String> {
    state.settings_open.store(open, Ordering::Relaxed);
    if let Some(flyout) = app.get_webview_window(FLYOUT_WINDOW_LABEL) {
        if flyout.is_visible().unwrap_or(false) {
            let snapshot = state.inner.read().await.clone();
            let total_rows: usize = snapshot.providers.iter().map(|p| p.windows.len()).sum();
            position_flyout_window(
                &flyout,
                snapshot.providers.len().max(1),
                total_rows,
                open,
                true,
            );
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn hide_flyout(app: AppHandle, state: State<'_, SharedState>) -> Result<(), String> {
    if let Some(flyout) = app.get_webview_window(FLYOUT_WINDOW_LABEL) {
        let _ = flyout.hide();
        state
            .last_flyout_hidden_ms
            .store(Utc::now().timestamp_millis(), Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub async fn focus_provider(provider_id: ProviderId) -> Result<(), String> {
    tokio::task::spawn_blocking(move || focus_provider_window(provider_id))
        .await
        .map_err(|e| format!("focus task failed: {e}"))?
}

#[tauri::command]
pub async fn set_autostart(
    enabled: bool,
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<AppSnapshot, String> {
    set_windows_autostart(enabled)?;
    let mut updated_settings = state.inner.read().await.settings.clone();
    updated_settings.autostart_enabled = enabled;
    if let Some(path) = app_data_dir().map(|d| d.join("settings.json")) {
        save_settings_to(&path, &updated_settings)?;
    }
    let snapshot = {
        let mut guard = state.inner.write().await;
        guard.settings = updated_settings;
        guard.clone()
    };
    let _ = snapshot.emit(&app);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_claude_hooks(
    enabled: bool,
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<AppSnapshot, String> {
    tokio::task::spawn_blocking(move || configure_claude_hooks(enabled))
        .await
        .map_err(|e| format!("hook config task failed: {e}"))??;

    let mut updated_settings = state.inner.read().await.settings.clone();
    updated_settings.claude_hooks_enabled = enabled;
    if let Some(path) = app_data_dir().map(|d| d.join("settings.json")) {
        save_settings_to(&path, &updated_settings)?;
    }
    let snapshot = {
        let mut guard = state.inner.write().await;
        guard.settings = updated_settings;
        guard.clone()
    };
    let _ = snapshot.emit(&app);
    Ok(snapshot)
}
