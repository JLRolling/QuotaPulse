use std::collections::HashSet;

use crate::config::settings::TaskbarPlacement;
use crate::models::app_state::AppSnapshot;
use crate::models::provider::{ProviderId, ProviderSnapshot};
use crate::models::theme::ThemeTokens;

/// Acquires the OS single-instance lock or signals the running instance to toggle its flyout.
pub fn acquire_or_activate_existing() -> bool {
    #[cfg(windows)]
    {
        crate::io::win_single_instance::acquire_or_activate_existing()
    }
    #[cfg(target_os = "linux")]
    {
        crate::io::linux_single_instance::acquire_or_activate_existing()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        true
    }
}

/// Releases the OS single-instance lock prior to updater relaunch or exit.
pub fn release_singleton() {
    #[cfg(windows)]
    {
        crate::io::win_single_instance::release_singleton_mutex();
    }
    #[cfg(target_os = "linux")]
    {
        crate::io::linux_single_instance::release_singleton();
    }
}

/// Detects the OS UI locale (`"pl"` or `"en"`).
pub fn detect_ui_locale() -> String {
    #[cfg(windows)]
    {
        crate::io::win_locale::detect_windows_ui_locale()
    }
    #[cfg(target_os = "linux")]
    {
        crate::io::linux_locale::detect_linux_ui_locale()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        "en".to_string()
    }
}

/// Reads current OS theme tokens if available.
pub fn try_read_theme_tokens() -> Option<ThemeTokens> {
    #[cfg(windows)]
    {
        crate::io::win_theme::try_read_windows_theme_tokens()
    }
    #[cfg(target_os = "linux")]
    {
        crate::io::linux_theme::try_read_linux_theme_tokens()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

/// Reads current OS theme tokens with a safe default fallback.
pub fn read_theme_tokens() -> ThemeTokens {
    try_read_theme_tokens().unwrap_or_default()
}

/// Applies platform backdrop/chrome adjustments to the flyout window.
pub fn apply_flyout_glass_effect(window: &tauri::WebviewWindow, is_dark: bool) {
    #[cfg(windows)]
    {
        crate::io::win_theme::apply_clear_glass_effect(window, is_dark);
    }
    #[cfg(not(windows))]
    {
        let _ = (window, is_dark);
    }
}

/// Captures lowercase running process names for the active OS.
pub fn snapshot_running_processes() -> HashSet<String> {
    #[cfg(windows)]
    {
        crate::io::win_taskbar::snapshot_running_processes()
    }
    #[cfg(target_os = "linux")]
    {
        crate::io::linux_desktop::snapshot_running_processes()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        HashSet::new()
    }
}

/// Positions the flyout window on the active OS.
pub fn position_flyout_window(
    window: &tauri::WebviewWindow,
    providers: &[ProviderSnapshot],
    settings_open: bool,
    has_update_banner: bool,
    placement: TaskbarPlacement,
    activate: bool,
) {
    #[cfg(windows)]
    {
        crate::io::win_taskbar::position_flyout_window(
            window,
            providers,
            settings_open,
            has_update_banner,
            placement,
            activate,
        );
    }
    #[cfg(target_os = "linux")]
    {
        crate::io::linux_desktop::position_flyout_window(
            window,
            providers,
            settings_open,
            has_update_banner,
            placement,
            activate,
        );
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (
            window,
            providers,
            settings_open,
            has_update_banner,
            placement,
            activate,
        );
    }
}

/// Focuses or launches a provider on the active OS.
pub fn focus_provider_window(provider: ProviderId) -> Result<(), String> {
    #[cfg(windows)]
    {
        crate::io::win_taskbar::focus_provider_window(provider)
    }
    #[cfg(target_os = "linux")]
    {
        crate::io::linux_desktop::focus_provider_window(provider)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = provider;
        Ok(())
    }
}

/// Returns `true` when the mouse cursor is currently inside the Windows taskbar strip.
pub fn is_cursor_over_strip() -> bool {
    #[cfg(windows)]
    {
        crate::io::win_taskbar_strip::is_cursor_over_strip()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Updates the taskbar strip (Windows) or SNI tray icon + Waybar JSON (Linux).
pub fn update_status_surface(
    app: &tauri::AppHandle,
    snapshot: &AppSnapshot,
    flyout: Option<&tauri::WebviewWindow>,
) {
    #[cfg(windows)]
    {
        let _ = app;
        crate::io::win_taskbar_strip::update_taskbar_strip(snapshot, flyout);
    }
    #[cfg(target_os = "linux")]
    {
        let _ = flyout;
        crate::io::linux_tray::update_linux_tray_and_waybar(app, snapshot);
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (app, snapshot, flyout);
    }
}
