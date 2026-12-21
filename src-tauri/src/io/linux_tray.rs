#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::process::Command;
#[cfg(target_os = "linux")]
use std::sync::Mutex;
#[cfg(target_os = "linux")]
use std::time::{Duration, SystemTime};

#[cfg(target_os = "linux")]
use crate::domain::linux_bar::{format_waybar_json, format_waybar_payload, render_linux_tray_rgba};
#[cfg(target_os = "linux")]
use crate::models::app_state::AppSnapshot;

pub const MAIN_TRAY_ID: &str = "main";

#[cfg(target_os = "linux")]
static LAST_WAYBAR_STATE: Mutex<Option<(String, bool)>> = Mutex::new(None);

#[cfg(target_os = "linux")]
fn waybar_status_path() -> PathBuf {
    let base = dirs::runtime_dir()
        .or_else(|| {
            std::env::var_os("XDG_RUNTIME_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("quotapulse-waybar.json")
}

/// Updates the Linux `linux-ksni` StatusNotifierItem icon + tooltip, floating strip, and Waybar JSON.
#[cfg(target_os = "linux")]
pub fn update_linux_tray_and_waybar(app: &tauri::AppHandle, snapshot: &AppSnapshot) {
    crate::io::linux_desktop::update_linux_strip_window(app, snapshot);

    let (waybar_json, tooltip) = format_waybar_payload(snapshot);
    {
        let guard = LAST_WAYBAR_STATE.lock().unwrap_or_else(|e| e.into_inner());
        if guard.as_ref().is_some_and(|(prev, prev_dark)| {
            prev == &waybar_json && *prev_dark == snapshot.theme.is_dark
        }) {
            return;
        }
    }

    let path = waybar_status_path();
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, &waybar_json).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }

    if let Some(tray) = app.tray_by_id(MAIN_TRAY_ID) {
        let rgba = render_linux_tray_rgba(snapshot);
        let _ = tray.set_icon(Some(tauri::image::Image::new_owned(rgba, 32, 32)));
        let _ = tray.set_tooltip(Some(tooltip.as_str()));
    }

    let mut guard = LAST_WAYBAR_STATE.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some((waybar_json, snapshot.theme.is_dark));
}

#[cfg(not(target_os = "linux"))]
pub fn update_linux_tray_and_waybar(
    _app: &tauri::AppHandle,
    _snapshot: &crate::models::app_state::AppSnapshot,
) {
}

/// Handles `--waybar` / `--status-json` CLI invocations by printing single-line Waybar JSON.
#[cfg(target_os = "linux")]
pub fn handle_waybar_cli() -> bool {
    if !std::env::args().any(|a| a == "--waybar" || a == "--status-json") {
        return false;
    }

    let path = waybar_status_path();
    if let Ok(meta) = fs::metadata(&path) {
        if let Ok(modified) = meta.modified() {
            if SystemTime::now()
                .duration_since(modified)
                .is_ok_and(|age| age <= Duration::from_secs(60))
            {
                if let Ok(cached) = fs::read_to_string(&path) {
                    println!("{}", cached.trim());
                    return true;
                }
            }
        }
    }

    let roots = crate::io::fs_probe::env_detection_roots();
    let detected = crate::domain::detector::detect_installed_providers(
        &crate::io::fs_probe::WindowsFsProbe,
        &roots,
    );
    let procs = crate::io::linux_desktop::snapshot_running_processes();
    let now_secs = chrono::Utc::now().timestamp();
    let providers = crate::io::providers::collect_all(&detected, &roots, &procs, now_secs, false);
    let settings = crate::config::settings::app_data_dir()
        .map(|d| crate::config::settings::load_settings_from(&d.join("settings.json")))
        .unwrap_or_default();
    let visible = crate::domain::quota_status::filter_visible_providers(
        providers,
        &settings.hidden_providers,
    );
    let snap = AppSnapshot {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        detected_count: detected.len() as u32,
        providers: visible,
        settings,
        ..Default::default()
    };
    println!("{}", format_waybar_json(&snap));
    true
}

/// Returns `true` when `--show` is passed or no D-Bus `StatusNotifierWatcher` tray host is active.
#[cfg(target_os = "linux")]
pub fn should_show_flyout_on_startup() -> bool {
    if std::env::args().any(|a| a == "--show") {
        return true;
    }
    !has_status_notifier_watcher()
}

/// Checks whether a system tray host owns `org.kde.StatusNotifierWatcher` on the session D-Bus.
#[cfg(target_os = "linux")]
pub fn has_status_notifier_watcher() -> bool {
    let Ok(out) = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.DBus",
            "--object-path",
            "/org/freedesktop/DBus",
            "--method",
            "org.freedesktop.DBus.NameHasOwner",
            "org.kde.StatusNotifierWatcher",
        ])
        .output()
    else {
        return false;
    };
    out.status.success() && String::from_utf8_lossy(&out.stdout).contains("true")
}

#[cfg(not(target_os = "linux"))]
pub fn has_status_notifier_watcher() -> bool {
    true
}

#[cfg(not(target_os = "linux"))]
pub fn handle_waybar_cli() -> bool {
    false
}
