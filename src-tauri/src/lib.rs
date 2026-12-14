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

use crate::config::constants::{FLYOUT_WINDOW_LABEL, TASKBAR_WATCH_INTERVAL_MS};
use crate::config::settings::{app_data_dir, load_settings_from};
use crate::ipc::commands::{
    focus_provider, get_snapshot, get_theme_tokens, hide_flyout, hide_flyout_hover_internal,
    refresh_now, refresh_snapshot_internal, set_autostart, set_claude_hooks,
    set_flyout_settings_open, show_flyout_hover_internal, toggle_flyout, toggle_flyout_internal,
};
use crate::models::app_state::{AppSnapshot, SharedState};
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
        ])
        .events(collect_events![AppSnapshot, ThemeTokens])
}

/// Runs the Tauri v2 application lifecycle and exports `src/bindings.ts` in debug builds.
pub fn run() {
    let builder = build_specta_registry();

    #[cfg(debug_assertions)]
    {
        let bindings_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/bindings.ts");
        let _ = builder.export(Typescript::default(), bindings_path);
    }

    let initial_settings = app_data_dir()
        .map(|d| load_settings_from(&d.join("settings.json")))
        .unwrap_or_default();

    let shared_state = SharedState::default();
    {
        let mut guard = shared_state.inner.blocking_write();
        guard.settings = initial_settings;
        guard.theme = io::win_theme::read_windows_theme_tokens();
    }

    tauri::Builder::default()
        .manage(shared_state.clone())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            let _ = builder.mount_events(app);

            // Minimal system tray menu so the borderless taskbar widget can always exit cleanly.
            let toggle_item =
                MenuItem::with_id(app, "toggle", "Show / Hide QuotaPulse", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&toggle_item, &quit_item])?;
            let tray_state = shared_state.clone();
            let _tray = TrayIconBuilder::new()
                .icon(
                    app.default_window_icon()
                        .cloned()
                        .ok_or("missing default icon")?,
                )
                .menu(&tray_menu)
                .on_menu_event(move |app_handle, event| match event.id.as_ref() {
                    "quit" => app_handle.exit(0),
                    "toggle" => {
                        let handle = app_handle.clone();
                        let st = tray_state.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = toggle_flyout_internal(&handle, &st).await;
                        });
                    }
                    _ => {}
                })
                .build(app)?;

            let initial_theme = io::win_theme::read_windows_theme_tokens();
            let mut flyout_hwnd_raw: isize = 0;
            if let Some(flyout) = app.get_webview_window(FLYOUT_WINDOW_LABEL) {
                if let Ok(h) = flyout.hwnd() {
                    flyout_hwnd_raw = h.0 as isize;
                }
                io::win_theme::apply_clear_glass_effect(&flyout, initial_theme.is_dark);
                let flyout_handle = flyout.clone();
                let hide_ts = shared_state.last_flyout_hidden_ms.clone();
                flyout.on_window_event(move |event| {
                    if matches!(event, WindowEvent::Focused(false)) {
                        hide_ts.store(Utc::now().timestamp_millis(), Ordering::Relaxed);
                        let _ = flyout_handle.hide();
                    }
                });
            }

            // Spawn BatteryHub-style native layered child strip inside Shell_TrayWnd (zero background, hover reveal).
            let hover_in_app = app.handle().clone();
            let hover_in_state = shared_state.clone();
            let hover_out_app = app.handle().clone();
            let hover_out_state = shared_state.clone();
            let click_app = app.handle().clone();
            let click_state = shared_state.clone();
            io::win_taskbar_strip::start_taskbar_strip(io::win_taskbar_strip::StripCallbacks {
                flyout_hwnd_raw,
                on_hover_enter: Box::new(move || {
                    let handle = hover_in_app.clone();
                    let st = hover_in_state.clone();
                    tauri::async_runtime::spawn(async move {
                        show_flyout_hover_internal(&handle, &st).await;
                    });
                }),
                on_hover_leave: Box::new(move || {
                    let handle = hover_out_app.clone();
                    let st = hover_out_state.clone();
                    tauri::async_runtime::spawn(async move {
                        hide_flyout_hover_internal(&handle, &st).await;
                    });
                }),
                on_click: Box::new(move || {
                    let handle = click_app.clone();
                    let st = click_state.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = toggle_flyout_internal(&handle, &st).await;
                    });
                }),
            });

            let app_handle = app.handle().clone();
            let poll_state = shared_state.clone();
            tauri::async_runtime::spawn(async move {
                let mut last_theme = io::win_theme::read_windows_theme_tokens();
                let mut tick_count: u64 = 0;

                loop {
                    let interval_secs =
                        u64::from(poll_state.inner.read().await.settings.refresh_interval_secs);
                    let ticks_per_refresh =
                        ((interval_secs * 1000) / TASKBAR_WATCH_INTERVAL_MS).max(1);

                    if tick_count.is_multiple_of(ticks_per_refresh) {
                        let _ = refresh_snapshot_internal(&app_handle, &poll_state).await;
                    } else {
                        let flyout = app_handle.get_webview_window(FLYOUT_WINDOW_LABEL);
                        let snap = poll_state.inner.read().await.clone();
                        io::win_taskbar_strip::update_taskbar_strip(&snap, flyout.as_ref());
                    }

                    if let Some(current_theme) = io::win_theme::try_read_windows_theme_tokens() {
                        if current_theme != last_theme {
                            last_theme = current_theme.clone();
                            if let Some(flyout) = app_handle.get_webview_window(FLYOUT_WINDOW_LABEL)
                            {
                                io::win_theme::apply_clear_glass_effect(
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
                            io::win_taskbar_strip::update_taskbar_strip(
                                &updated_snap,
                                flyout.as_ref(),
                            );
                            let _ = current_theme.emit(&app_handle);
                        }
                    }

                    tick_count = tick_count.wrapping_add(1);
                    tokio::time::sleep(Duration::from_millis(TASKBAR_WATCH_INTERVAL_MS)).await;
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
