use std::sync::atomic::Ordering;

use chrono::Utc;
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;

use crate::config::constants::FLYOUT_WINDOW_LABEL;
use crate::config::settings::TaskbarPlacement;
use crate::config::settings::{app_data_dir, save_settings_to};
use crate::domain::detector::detect_installed_providers;
use crate::domain::quota_status::filter_visible_providers;
use crate::io::autostart::set_windows_autostart;
use crate::io::fs_probe::{env_detection_roots, WindowsFsProbe};
use crate::io::platform::{
    detect_ui_locale, focus_provider_window, position_flyout_window, snapshot_running_processes,
    update_status_surface,
};
use crate::io::providers;
use crate::io::providers::claude::configure_claude_hooks;
use crate::models::app_state::{AppSnapshot, SharedState, UpdateInfo};
use crate::models::provider::{AgentAttentionState, ProviderId, ProviderMeta};
use crate::models::theme::ThemeTokens;

const FLYOUT_STRIP_CLICK_GUARD_MS: i64 = 2000;

/// Recomputes full provider snapshot on a blocking worker, updates shared state, and emits UI events.
pub async fn refresh_snapshot_internal(
    app: &AppHandle,
    state: &SharedState,
    force_refresh: bool,
) -> AppSnapshot {
    let _refresh_guard = state.refresh_lock.lock().await;

    let hooks_enabled = state.inner.read().await.settings.claude_hooks_enabled;
    let (mut providers_data, locale) = tokio::task::spawn_blocking(move || {
        let roots = env_detection_roots();
        let detected = detect_installed_providers(&WindowsFsProbe, &roots);
        let running_procs = snapshot_running_processes();
        let now_secs = Utc::now().timestamp();
        let data =
            providers::collect_all(&detected, &roots, &running_procs, now_secs, force_refresh);
        let locale = detect_ui_locale();
        (data, locale)
    })
    .await
    .unwrap_or_else(|_| (Vec::new(), detect_ui_locale()));

    if !hooks_enabled {
        for provider in &mut providers_data {
            if provider.id == ProviderId::ClaudeCode
                && provider.attention == AgentAttentionState::NeedsInput
            {
                provider.attention = AgentAttentionState::Idle;
            }
        }
    }

    let now_ms = Utc::now().timestamp_millis() as f64;
    let detected_providers: Vec<ProviderMeta> = providers_data
        .iter()
        .map(|p| ProviderMeta {
            id: p.id,
            name: p.name.clone(),
        })
        .collect();
    {
        let mut all_guard = state.all_providers.write().await;
        *all_guard = providers_data.clone();
    }
    let snapshot = {
        let mut guard = state.inner.write().await;
        let visible = filter_visible_providers(providers_data, &guard.settings.hidden_providers);
        guard.app_version = env!("CARGO_PKG_VERSION").to_string();
        guard.detected_count = detected_providers.len() as u32;
        guard.detected_providers = detected_providers;
        guard.providers = visible;
        guard.updated_unix_ms = Some(now_ms);
        guard.locale = locale;
        guard.clone()
    };

    let flyout = app.get_webview_window(FLYOUT_WINDOW_LABEL);
    update_status_surface(app, &snapshot, flyout.as_ref());

    // Linux's floating strip is a WebView listening to `appSnapshot`, so only skip hidden emits on Windows.
    if cfg!(not(windows))
        || flyout
            .as_ref()
            .is_some_and(|w| w.is_visible().unwrap_or(false))
    {
        let _ = snapshot.emit(app);
    }
    snapshot
}

/// Repositions the flyout window relative to the taskbar strip using current snapshot metrics.
pub fn reposition_flyout(
    flyout: &tauri::WebviewWindow,
    snapshot: &AppSnapshot,
    settings_open: bool,
    activate: bool,
) {
    position_flyout_window(
        flyout,
        &snapshot.providers,
        settings_open,
        snapshot.update_available.is_some(),
        snapshot.settings.taskbar_placement,
        activate,
    );
}

/// Toggles the flyout popover from either the native Win32 taskbar strip click or IPC.
pub async fn toggle_flyout_internal(app: &AppHandle, state: &SharedState) -> Result<bool, String> {
    let flyout = app
        .get_webview_window(FLYOUT_WINDOW_LABEL)
        .ok_or_else(|| "flyout window not initialized".to_string())?;

    let is_visible = flyout.is_visible().unwrap_or(false);
    if is_visible {
        state.hidden_by_strip_click.store(false, Ordering::Relaxed);
        let _ = flyout.hide();
        state
            .last_flyout_hidden_ms
            .store(Utc::now().timestamp_millis(), Ordering::Relaxed);
        return Ok(false);
    }

    if state.hidden_by_strip_click.swap(false, Ordering::Relaxed) {
        let hidden_at = state.last_flyout_hidden_ms.load(Ordering::Relaxed);
        if Utc::now().timestamp_millis() - hidden_at < FLYOUT_STRIP_CLICK_GUARD_MS {
            return Ok(false);
        }
    }

    let snapshot = state.inner.read().await.clone();
    let settings_open = state.settings_open.load(Ordering::Relaxed);
    let _ = snapshot.emit(app);
    reposition_flyout(&flyout, &snapshot, settings_open, false);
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
    Ok(refresh_snapshot_internal(&app, &state, true).await)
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
            reposition_flyout(&flyout, &snapshot, open, false);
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
pub async fn focus_provider(
    provider_id: ProviderId,
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || focus_provider_window(provider_id))
        .await
        .map_err(|e| format!("focus task failed: {e}"))??;

    if let Some(flyout) = app.get_webview_window(FLYOUT_WINDOW_LABEL) {
        let _ = flyout.hide();
        state
            .last_flyout_hidden_ms
            .store(Utc::now().timestamp_millis(), Ordering::Relaxed);
    }

    let app_clone = app.clone();
    let state_clone = state.inner().clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(1800)).await;
        let _ = refresh_snapshot_internal(&app_clone, &state_clone, false).await;
    });

    Ok(())
}

#[tauri::command]
pub async fn set_autostart(
    enabled: bool,
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<AppSnapshot, String> {
    let mut updated_settings = state.inner.read().await.settings.clone();
    updated_settings.autostart_enabled = enabled;
    let settings_to_save = updated_settings.clone();
    tokio::task::spawn_blocking(move || {
        set_windows_autostart(enabled)?;
        if let Some(path) = app_data_dir().map(|d| d.join("settings.json")) {
            save_settings_to(&path, &settings_to_save)?;
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("autostart task failed: {e}"))??;
    {
        let mut guard = state.inner.write().await;
        guard.settings = updated_settings;
    }
    Ok(refresh_snapshot_internal(&app, &state, false).await)
}

#[tauri::command]
pub async fn set_claude_hooks(
    enabled: bool,
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<AppSnapshot, String> {
    let mut updated_settings = state.inner.read().await.settings.clone();
    updated_settings.claude_hooks_enabled = enabled;
    let settings_to_save = updated_settings.clone();
    tokio::task::spawn_blocking(move || {
        configure_claude_hooks(enabled)?;
        if let Some(path) = app_data_dir().map(|d| d.join("settings.json")) {
            save_settings_to(&path, &settings_to_save)?;
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("hook config task failed: {e}"))??;
    {
        let mut guard = state.inner.write().await;
        guard.settings = updated_settings;
    }
    Ok(refresh_snapshot_internal(&app, &state, false).await)
}

#[tauri::command]
pub async fn set_taskbar_placement(
    placement: TaskbarPlacement,
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<AppSnapshot, String> {
    let mut updated_settings = state.inner.read().await.settings.clone();
    updated_settings.taskbar_placement = placement;
    let settings_to_save = updated_settings.clone();
    tokio::task::spawn_blocking(move || {
        if let Some(path) = app_data_dir().map(|d| d.join("settings.json")) {
            save_settings_to(&path, &settings_to_save)?;
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("save settings task failed: {e}"))??;
    let snapshot = {
        let mut guard = state.inner.write().await;
        guard.settings = updated_settings;
        guard.clone()
    };
    let flyout = app.get_webview_window(FLYOUT_WINDOW_LABEL);
    update_status_surface(&app, &snapshot, flyout.as_ref());
    if let Some(ref f) = flyout {
        if f.is_visible().unwrap_or(false) {
            let settings_open = state.settings_open.load(Ordering::Relaxed);
            reposition_flyout(f, &snapshot, settings_open, false);
        }
    }
    let _ = snapshot.emit(&app);
    Ok(snapshot)
}

#[tauri::command]
pub async fn check_for_updates(
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<Option<UpdateInfo>, String> {
    let result = tokio::task::spawn_blocking(|| crate::io::updater::check_for_updates(true))
        .await
        .map_err(|e| format!("update check task failed: {e}"))??;

    let snapshot = {
        let mut guard = state.inner.write().await;
        guard.app_version = env!("CARGO_PKG_VERSION").to_string();
        guard.update_available = result.clone();
        guard.clone()
    };

    if let Some(flyout) = app.get_webview_window(FLYOUT_WINDOW_LABEL) {
        if flyout.is_visible().unwrap_or(false) {
            let settings_open = state.settings_open.load(Ordering::Relaxed);
            reposition_flyout(&flyout, &snapshot, settings_open, false);
        }
    }
    let _ = snapshot.emit(&app);
    Ok(result)
}

#[tauri::command]
pub async fn set_auto_update(
    enabled: bool,
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<AppSnapshot, String> {
    let mut updated_settings = state.inner.read().await.settings.clone();
    updated_settings.auto_update_enabled = enabled;
    let settings_to_save = updated_settings.clone();
    tokio::task::spawn_blocking(move || {
        if let Some(path) = app_data_dir().map(|d| d.join("settings.json")) {
            save_settings_to(&path, &settings_to_save)?;
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("save settings task failed: {e}"))??;
    let snapshot = {
        let mut guard = state.inner.write().await;
        guard.settings = updated_settings;
        guard.clone()
    };
    let _ = snapshot.emit(&app);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_provider_visible(
    provider_id: ProviderId,
    visible: bool,
    app: AppHandle,
    state: State<'_, SharedState>,
) -> Result<AppSnapshot, String> {
    let mut updated_settings = state.inner.read().await.settings.clone();
    if visible {
        updated_settings
            .hidden_providers
            .retain(|&id| id != provider_id);
    } else if !updated_settings.hidden_providers.contains(&provider_id) {
        updated_settings.hidden_providers.push(provider_id);
    }
    let updated_settings = updated_settings.normalized();
    let settings_to_save = updated_settings.clone();
    tokio::task::spawn_blocking(move || {
        if let Some(path) = app_data_dir().map(|d| d.join("settings.json")) {
            save_settings_to(&path, &settings_to_save)?;
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("save settings task failed: {e}"))??;

    let all_providers = state.all_providers.read().await.clone();
    let snapshot = {
        let mut guard = state.inner.write().await;
        guard.providers =
            filter_visible_providers(all_providers, &updated_settings.hidden_providers);
        guard.settings = updated_settings;
        guard.clone()
    };
    let flyout = app.get_webview_window(FLYOUT_WINDOW_LABEL);
    update_status_surface(&app, &snapshot, flyout.as_ref());
    if let Some(ref f) = flyout {
        if f.is_visible().unwrap_or(false) {
            let settings_open = state.settings_open.load(Ordering::Relaxed);
            reposition_flyout(f, &snapshot, settings_open, false);
        }
    }
    let _ = snapshot.emit(&app);
    Ok(snapshot)
}

struct UpdateBusyReset<'a>(&'a std::sync::atomic::AtomicBool);

impl Drop for UpdateBusyReset<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, SharedState>) -> Result<(), String> {
    if state
        .update_in_progress
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err("update already in progress".to_string());
    }
    let _busy_guard = UpdateBusyReset(&state.update_in_progress);

    let info = state
        .inner
        .read()
        .await
        .update_available
        .clone()
        .ok_or_else(|| "no update available".to_string())?;

    tokio::task::spawn_blocking(move || crate::io::updater::download_and_install_update(&info))
        .await
        .map_err(|e| format!("install update task failed: {e}"))??;

    app.exit(0);
    Ok(())
}
