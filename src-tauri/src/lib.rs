pub mod config;
pub mod domain;
pub mod io;
pub mod ipc;
pub mod models;

#[cfg(any(debug_assertions, test))]
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use chrono::Utc;
#[cfg(any(debug_assertions, test))]
use specta_typescript::Typescript;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, WindowEvent};
use tauri_specta::{collect_commands, collect_events, Builder, Event};

use crate::config::constants::{
    FLYOUT_WINDOW_LABEL, MIN_REFRESH_INTERVAL_SECS, TASKBAR_WATCH_INTERVAL_MS,
};
use crate::config::settings::{app_data_dir, load_settings_from};
use crate::ipc::commands::{
    check_for_updates, focus_provider, get_snapshot, get_theme_tokens, hide_flyout, install_update,
    refresh_now, refresh_snapshot_internal, reposition_flyout, set_auto_update, set_autostart,
    set_claude_hooks, set_flyout_settings_open, set_provider_visible, set_taskbar_placement,
    toggle_flyout, toggle_flyout_internal,
};
use crate::models::app_state::{AppSnapshot, SharedState};
use crate::models::provider::{ProviderId, ProviderMeta};
use crate::models::theme::ThemeTokens;

/// Builds the `tauri-specta` command and event registry.
pub fn build_specta_registry() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            get_snapshot,
            get_theme_tokens,
            refresh_now,
            toggle_flyout,
            set_flyout_settings_open,
            hide_flyout,
            focus_provider,
            set_autostart,
            set_claude_hooks,
            set_taskbar_placement,
            set_auto_update,
            set_provider_visible,
            check_for_updates,
            install_update,
        ])
        .events(collect_events![AppSnapshot, ThemeTokens])
}

/// Runs the Tauri v2 application lifecycle and exports `src/bindings.ts` in debug builds.
pub fn run() {
    if io::linux_tray::handle_waybar_cli() {
        return;
    }

    if std::env::args().any(|a| a == "--uninstall-cleanup") {
        let _ = io::providers::claude::configure_claude_hooks(false);
        let _ = io::autostart::set_windows_autostart(false);
        return;
    }

    if !io::platform::acquire_or_activate_existing() {
        return;
    }

    let builder = build_specta_registry();

    #[cfg(debug_assertions)]
    {
        let bindings_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/bindings.ts");
        let _ = builder.export(Typescript::default(), bindings_path);
    }

    let initial_settings = app_data_dir()
        .map(|d| load_settings_from(&d.join("settings.json")))
        .unwrap_or_default();

    let claude_hooks_enabled = initial_settings.claude_hooks_enabled;
    let initial_locale = io::platform::detect_ui_locale();
    let shared_state = SharedState::default();
    let seed_roots = io::fs_probe::env_detection_roots();
    let seed_detected =
        domain::detector::detect_installed_providers(&io::fs_probe::WindowsFsProbe, &seed_roots);
    let seed_providers = app_data_dir()
        .map(|d| io::providers::collect_cached_seed(&seed_detected, &d.join("events")))
        .unwrap_or_default();
    let seed_meta: Vec<ProviderMeta> = seed_providers
        .iter()
        .map(|p| ProviderMeta {
            id: p.id,
            name: p.name.clone(),
        })
        .collect();
    let visible_seed = domain::quota_status::filter_visible_providers(
        seed_providers.clone(),
        &initial_settings.hidden_providers,
    );
    let initial_theme = io::platform::read_theme_tokens();
    let initial_theme_setup = initial_theme.clone();
    {
        let mut all_guard = shared_state.all_providers.blocking_write();
        *all_guard = seed_providers;
    }
    {
        let mut guard = shared_state.inner.blocking_write();
        guard.app_version = env!("CARGO_PKG_VERSION").to_string();
        guard.detected_count = seed_meta.len() as u32;
        guard.detected_providers = seed_meta;
        guard.providers = visible_seed;
        guard.settings = initial_settings;
        guard.theme = initial_theme;
        guard.locale = initial_locale.clone();
    }

    if claude_hooks_enabled {
        tauri::async_runtime::spawn(async {
            let _ =
                tokio::task::spawn_blocking(|| io::providers::claude::configure_claude_hooks(true))
                    .await;
        });
    }

    tauri::Builder::default()
        .manage(shared_state.clone())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            let _ = builder.mount_events(app);

            // Minimal system tray menu so the borderless taskbar widget can always exit cleanly.
            let (toggle_label, quit_label) = if initial_locale == "pl" {
                ("Pokaż / Ukryj QuotaPulse", "Zakończ")
            } else {
                ("Show / Hide QuotaPulse", "Quit")
            };
            let toggle_item = MenuItem::with_id(app, "toggle", toggle_label, true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&toggle_item, &quit_item])?;
            let tray_state = shared_state.clone();
            let tray_click_state = shared_state.clone();
            let _tray = TrayIconBuilder::with_id(io::linux_tray::MAIN_TRAY_ID)
                .icon(
                    app.default_window_icon()
                        .cloned()
                        .ok_or("missing default icon")?,
                )
                .menu(&tray_menu)
                .on_menu_event(move |app_handle, event| match event.id.as_ref() {
                    "quit" => {
                        io::platform::release_singleton();
                        app_handle.exit(0);
                    }
                    "toggle" => {
                        let handle = app_handle.clone();
                        let st = tray_state.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = toggle_flyout_internal(&handle, &st).await;
                        });
                    }
                    _ => {}
                })
                .on_tray_icon_event(move |tray_icon, event| {
                    if cfg!(target_os = "linux") {
                        if let tauri::tray::TrayIconEvent::Click {
                            button: tauri::tray::MouseButton::Left,
                            button_state: tauri::tray::MouseButtonState::Up,
                            ..
                        } = event
                        {
                            let handle = tray_icon.app_handle().clone();
                            let st = tray_click_state.clone();
                            tauri::async_runtime::spawn(async move {
                                let _ = toggle_flyout_internal(&handle, &st).await;
                            });
                        }
                    }
                })
                .build(app)?;

            let linux_has_tray = if cfg!(target_os = "linux") {
                io::linux_tray::has_status_notifier_watcher()
            } else {
                true
            };
            if let Some(flyout) = app.get_webview_window(FLYOUT_WINDOW_LABEL) {
                io::platform::apply_flyout_glass_effect(&flyout, initial_theme_setup.is_dark);
                let flyout_handle = flyout.clone();
                let hide_ts = shared_state.last_flyout_hidden_ms.clone();
                let hide_by_strip = shared_state.hidden_by_strip_click.clone();
                flyout.on_window_event(move |event| {
                    if linux_has_tray && matches!(event, WindowEvent::Focused(false)) {
                        hide_by_strip
                            .store(io::platform::is_cursor_over_strip(), Ordering::Relaxed);
                        hide_ts.store(Utc::now().timestamp_millis(), Ordering::Relaxed);
                        let _ = flyout_handle.hide();
                    }
                });
            }

            // Spawn Windows native taskbar strip or Linux singleton/tray hooks.
            #[cfg(windows)]
            {
                let click_app = app.handle().clone();
                let click_state = shared_state.clone();
                io::win_taskbar_strip::start_taskbar_strip(io::win_taskbar_strip::StripCallbacks {
                    on_click: Box::new(move || {
                        let handle = click_app.clone();
                        let st = click_state.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = toggle_flyout_internal(&handle, &st).await;
                        });
                    }),
                });
            }
            #[cfg(target_os = "linux")]
            {
                if let Ok(guard) = shared_state.inner.try_read() {
                    let initial_snap = guard.clone();
                    drop(guard);
                    io::linux_desktop::ensure_linux_strip_window(
                        app.handle(),
                        &initial_snap.providers,
                    );
                    io::linux_tray::update_linux_tray_and_waybar(app.handle(), &initial_snap);
                }
                if !linux_has_tray || std::env::args().any(|a| a == "--show") {
                    let show_app = app.handle().clone();
                    let show_state = shared_state.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = toggle_flyout_internal(&show_app, &show_state).await;
                    });
                }
                let sock_app = app.handle().clone();
                let sock_state = shared_state.clone();
                io::linux_single_instance::start_single_instance_listener(move || {
                    let handle = sock_app.clone();
                    let st = sock_state.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = toggle_flyout_internal(&handle, &st).await;
                    });
                });
            }

            let app_handle = app.handle().clone();
            let poll_state = shared_state.clone();
            let mut last_theme = initial_theme_setup.clone();
            tauri::async_runtime::spawn(async move {
                let mut tick_count: u64 = 0;

                loop {
                    let (interval_secs, ollama_active) = {
                        let guard = poll_state.inner.read().await;
                        let ollama_running = guard.providers.iter().any(|p| {
                            p.id == ProviderId::Ollama
                                && (p.attention
                                    == crate::models::provider::AgentAttentionState::Working
                                    || p.detail_label.is_some())
                        });
                        (
                            u64::from(guard.settings.refresh_interval_secs),
                            ollama_running,
                        )
                    };
                    let effective_interval = if ollama_active {
                        interval_secs.min(u64::from(MIN_REFRESH_INTERVAL_SECS))
                    } else {
                        interval_secs
                    };
                    let ticks_per_refresh =
                        ((effective_interval * 1000) / TASKBAR_WATCH_INTERVAL_MS).max(1);

                    if tick_count.is_multiple_of(ticks_per_refresh) {
                        let _ = refresh_snapshot_internal(&app_handle, &poll_state, false).await;
                    } else {
                        let flyout = app_handle.get_webview_window(FLYOUT_WINDOW_LABEL);
                        let snap = poll_state.inner.read().await.clone();
                        io::platform::update_status_surface(&app_handle, &snap, flyout.as_ref());
                    }

                    if tick_count.is_multiple_of(2) {
                        if let Ok(Some(current_theme)) =
                            tokio::task::spawn_blocking(io::platform::try_read_theme_tokens).await
                        {
                            if current_theme != last_theme {
                                last_theme = current_theme.clone();
                                if let Some(flyout) =
                                    app_handle.get_webview_window(FLYOUT_WINDOW_LABEL)
                                {
                                    io::platform::apply_flyout_glass_effect(
                                        &flyout,
                                        current_theme.is_dark,
                                    );
                                }
                                let updated_snap = {
                                    let mut guard = poll_state.inner.write().await;
                                    guard.theme = current_theme.clone();
                                    guard.clone()
                                };
                                let flyout = app_handle.get_webview_window(FLYOUT_WINDOW_LABEL);
                                io::platform::update_status_surface(
                                    &app_handle,
                                    &updated_snap,
                                    flyout.as_ref(),
                                );
                                let _ = current_theme.emit(&app_handle);
                            }
                        }
                    }

                    tick_count = tick_count.wrapping_add(1);
                    tokio::time::sleep(Duration::from_millis(TASKBAR_WATCH_INTERVAL_MS)).await;
                }
            });

            let upd_app = app.handle().clone();
            let upd_state = shared_state.clone();
            tauri::async_runtime::spawn(async move {
                let _ =
                    tokio::task::spawn_blocking(io::updater::cleanup_stale_update_artifacts).await;
                tokio::time::sleep(Duration::from_secs(5)).await;
                loop {
                    if let Ok(Ok(found)) =
                        tokio::task::spawn_blocking(|| io::updater::check_for_updates(false)).await
                    {
                        let (changed, snapshot) = {
                            let mut guard = upd_state.inner.write().await;
                            let changed = guard.update_available != found;
                            guard.app_version = env!("CARGO_PKG_VERSION").to_string();
                            guard.update_available = found.clone();
                            (changed, guard.clone())
                        };
                        if changed {
                            if let Some(flyout) = upd_app.get_webview_window(FLYOUT_WINDOW_LABEL) {
                                if flyout.is_visible().unwrap_or(false) {
                                    let settings_open =
                                        upd_state.settings_open.load(Ordering::Relaxed);
                                    reposition_flyout(&flyout, &snapshot, settings_open, false);
                                }
                            }
                            let _ = snapshot.emit(&upd_app);
                        }

                        if snapshot.settings.auto_update_enabled {
                            if let Some(info) = found {
                                let flyout_open = upd_app
                                    .get_webview_window(FLYOUT_WINDOW_LABEL)
                                    .is_some_and(|w| w.is_visible().unwrap_or(false));
                                let kind = io::updater::detect_install_kind();
                                let can_silent_apply = matches!(
                                    kind,
                                    domain::updater::InstallKind::Portable
                                        | domain::updater::InstallKind::PerUser
                                );
                                if can_silent_apply
                                    && !flyout_open
                                    && io::updater::should_auto_apply_version(&info.version)
                                    && upd_state
                                        .update_in_progress
                                        .compare_exchange(
                                            false,
                                            true,
                                            Ordering::AcqRel,
                                            Ordering::Acquire,
                                        )
                                        .is_ok()
                                {
                                    let version_tag = info.version.clone();
                                    let applied = tokio::task::spawn_blocking(move || {
                                        let staged = io::updater::stage_verified_update(&info)?;
                                        io::updater::apply_staged_update(staged)?;
                                        io::updater::record_auto_update_attempt(&version_tag);
                                        Ok::<bool, String>(true)
                                    })
                                    .await;
                                    upd_state.update_in_progress.store(false, Ordering::Release);
                                    if matches!(applied, Ok(Ok(true))) {
                                        upd_app.exit(0);
                                        return;
                                    }
                                }
                            }
                        }
                    }
                    tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
                }
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running QuotaPulse");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_typescript_bindings() {
        let bindings_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/bindings.ts");
        build_specta_registry()
            .export(Typescript::default(), bindings_path)
            .expect("TypeScript bindings export must succeed");
    }
}
