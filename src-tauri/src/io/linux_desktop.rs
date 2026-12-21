#[cfg(target_os = "linux")]
use std::collections::HashSet;
#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::io::Read;
#[cfg(target_os = "linux")]
use std::path::Path;
#[cfg(target_os = "linux")]
use std::process::Command;

#[cfg(target_os = "linux")]
use crate::config::constants::{FLYOUT_BASE_HEIGHT_PX, STRIP_WINDOW_LABEL};
#[cfg(target_os = "linux")]
use crate::config::settings::TaskbarPlacement;
#[cfg(target_os = "linux")]
use crate::domain::detector::{resolve_launch_target_for_os, FsProbe, LaunchTarget, TargetOs};
#[cfg(target_os = "linux")]
use crate::domain::layout::flyout_metrics;
#[cfg(target_os = "linux")]
use crate::domain::linux_bar::{
    compute_linux_flyout_near_strip, compute_linux_flyout_position,
    compute_linux_strip_logical_size,
};
#[cfg(target_os = "linux")]
use crate::io::fs_probe::{env_detection_roots, WindowsFsProbe};
#[cfg(target_os = "linux")]
use crate::models::app_state::AppSnapshot;
#[cfg(target_os = "linux")]
use crate::models::provider::{ProviderId, ProviderSnapshot};

/// Captures lowercase process names from `/proc/<pid>/comm` and `/proc/<pid>/cmdline`.
#[cfg(target_os = "linux")]
pub fn snapshot_running_processes() -> HashSet<String> {
    let mut set = HashSet::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return set;
    };
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let pid_str = fname.to_string_lossy();
        if !pid_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let proc_dir = entry.path();
        if let Ok(comm) = fs::read_to_string(proc_dir.join("comm")) {
            let trimmed = comm.trim().to_ascii_lowercase();
            if !trimmed.is_empty() {
                set.insert(trimmed);
            }
        }
        if let Ok(file) = fs::File::open(proc_dir.join("cmdline")) {
            let mut raw = Vec::new();
            let _ = file.take(512).read_to_end(&mut raw);
            for arg in raw.split(|&b| b == 0).take(3) {
                if arg.is_empty() {
                    continue;
                }
                let arg_str = String::from_utf8_lossy(arg);
                if let Some(base) = Path::new(arg_str.as_ref()).file_name() {
                    let lower = base.to_string_lossy().to_ascii_lowercase();
                    if !lower.is_empty() {
                        set.insert(lower);
                    }
                }
            }
        }
    }
    set
}

#[cfg(target_os = "linux")]
fn flyout_logical_height(
    providers: &[ProviderSnapshot],
    settings_open: bool,
    has_update_banner: bool,
) -> f64 {
    use crate::config::constants::{
        FLYOUT_ACTIVITY_ROW_PX, FLYOUT_DETAIL_ROW_PX, FLYOUT_EMPTY_BODY_HEIGHT_PX,
        FLYOUT_PROVIDER_HEADER_PX, FLYOUT_SETTINGS_EXTRA_PX, FLYOUT_UPDATE_EXTRA_PX,
        FLYOUT_WINDOW_ROW_PX,
    };

    let m = flyout_metrics(providers);
    let body_height = if m.total_providers == 0 {
        FLYOUT_EMPTY_BODY_HEIGHT_PX
    } else {
        (m.quota_providers as f64 * FLYOUT_PROVIDER_HEADER_PX)
            + (m.quota_windows as f64 * FLYOUT_WINDOW_ROW_PX)
            + (m.activity_providers as f64 * FLYOUT_ACTIVITY_ROW_PX)
            + (m.activity_details as f64 * FLYOUT_DETAIL_ROW_PX)
    };
    let effective_body = if settings_open {
        body_height.max(FLYOUT_SETTINGS_EXTRA_PX)
    } else {
        body_height
    };
    let update_extra = if has_update_banner {
        FLYOUT_UPDATE_EXTRA_PX
    } else {
        0.0
    };
    FLYOUT_BASE_HEIGHT_PX + effective_body + update_extra
}

/// Creates the floating Clear Glass strip pill window on Linux if not already present.
#[cfg(target_os = "linux")]
pub fn ensure_linux_strip_window(app: &tauri::AppHandle, providers: &[ProviderSnapshot]) {
    use tauri::Manager;

    if app.get_webview_window(STRIP_WINDOW_LABEL).is_some() {
        return;
    }

    let (logical_w, logical_h) = compute_linux_strip_logical_size(providers);
    let builder = tauri::WebviewWindowBuilder::new(
        app,
        STRIP_WINDOW_LABEL,
        tauri::WebviewUrl::App("strip.html".into()),
    )
    .title("QuotaPulse Strip")
    .inner_size(logical_w, logical_h)
    .min_inner_size(40.0, 24.0)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .visible(true);

    let Ok(strip) = builder.build() else {
        return;
    };
    let _ = strip.set_min_size(Some(tauri::LogicalSize::new(40.0, 24.0)));
    let _ = strip.set_size(tauri::LogicalSize::new(logical_w, logical_h));

    if let Some(mon) = strip
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| strip.current_monitor().ok().flatten())
    {
        let scale = mon.scale_factor().max(0.5);
        let phys_h = (logical_h * scale).round() as i32;
        let x = mon.position().x + (24.0 * scale).round() as i32;
        let y =
            (mon.position().y + mon.size().height as i32 - phys_h - (48.0 * scale).round() as i32)
                .max(mon.position().y + 12);
        let _ = strip.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

/// Resizes the floating Linux Clear Glass strip window when detected providers change.
#[cfg(target_os = "linux")]
pub fn update_linux_strip_window(app: &tauri::AppHandle, snapshot: &AppSnapshot) {
    use tauri::Manager;

    let Some(strip) = app.get_webview_window(STRIP_WINDOW_LABEL) else {
        return;
    };
    let scale = strip
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| m.scale_factor().max(0.5))
        .unwrap_or(1.0);
    let (logical_w, logical_h) = compute_linux_strip_logical_size(&snapshot.providers);
    let target_w = (logical_w * scale).round() as u32;
    let target_h = (logical_h * scale).round() as u32;
    let current = strip.outer_size().ok();
    if current.is_none_or(|s| s.width != target_w || s.height != target_h) {
        let _ = strip.set_min_size(Some(tauri::LogicalSize::new(40.0, 24.0)));
        let _ = strip.set_size(tauri::PhysicalSize::new(target_w, target_h));
    }
}

/// Positions and sizes the Linux flyout window anchored to the floating strip or monitor work area.
#[cfg(target_os = "linux")]
pub fn position_flyout_window(
    window: &tauri::WebviewWindow,
    providers: &[ProviderSnapshot],
    settings_open: bool,
    has_update_banner: bool,
    _placement: TaskbarPlacement,
    _activate: bool,
) {
    use tauri::Manager;

    use crate::config::constants::FLYOUT_WIDTH_PX;

    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    let Some(mon) = monitor else {
        return;
    };

    let scale = mon.scale_factor().max(0.5);
    let phys_w = (FLYOUT_WIDTH_PX * scale).round() as u32;
    let max_h = mon
        .size()
        .height
        .saturating_sub((48.0 * scale).round() as u32)
        .max(160);
    let phys_h = ((flyout_logical_height(providers, settings_open, has_update_banner) * scale)
        .round() as u32)
        .min(max_h);

    let (fx, fy) = if let Some(strip) = window.app_handle().get_webview_window(STRIP_WINDOW_LABEL) {
        if let (Ok(pos), Ok(size)) = (strip.outer_position(), strip.outer_size()) {
            compute_linux_flyout_near_strip(
                pos.x,
                pos.y,
                size.width,
                size.height,
                mon.position().x,
                mon.position().y,
                mon.size().width,
                mon.size().height,
                phys_w,
                phys_h,
            )
        } else {
            compute_linux_flyout_position(
                mon.position().x,
                mon.position().y,
                mon.size().width,
                mon.size().height,
                phys_w,
                phys_h,
                None,
            )
        }
    } else {
        let cursor = window
            .cursor_position()
            .ok()
            .map(|p| (p.x.round() as i32, p.y.round() as i32));
        compute_linux_flyout_position(
            mon.position().x,
            mon.position().y,
            mon.size().width,
            mon.size().height,
            phys_w,
            phys_h,
            cursor,
        )
    };

    if window
        .outer_size()
        .ok()
        .is_none_or(|s| s.width != phys_w || s.height != phys_h)
    {
        let _ = window.set_size(tauri::PhysicalSize::new(phys_w, phys_h));
    }
    if window
        .outer_position()
        .ok()
        .is_none_or(|p| p.x != fx || p.y != fy)
    {
        let _ = window.set_position(tauri::PhysicalPosition::new(fx, fy));
    }
}

#[cfg(target_os = "linux")]
fn provider_window_patterns(provider: ProviderId) -> &'static [&'static str] {
    match provider {
        ProviderId::ClaudeCode => &["claude"],
        ProviderId::Antigravity => &["antigravity"],
        ProviderId::CodexCli => &["codex"],
        ProviderId::GeminiCli => &["gemini"],
        ProviderId::Cursor => &["cursor"],
        ProviderId::Ollama => &["ollama"],
    }
}

#[cfg(target_os = "linux")]
fn try_focus_compositor_window(patterns: &[&str]) -> bool {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        for pat in patterns {
            if let Ok(st) = Command::new("hyprctl")
                .args(["dispatch", "focuswindow", &format!("class:(?i).*{pat}.*")])
                .status()
            {
                if st.success() {
                    return true;
                }
            }
        }
    }

    if std::env::var_os("SWAYSOCK").is_some() {
        for pat in patterns {
            if let Ok(st) = Command::new("swaymsg")
                .args([&format!("[app_id=\".*{pat}.*\"] focus")])
                .status()
            {
                if st.success() {
                    return true;
                }
            }
        }
    }

    if std::env::var_os("DISPLAY").is_some() {
        for pat in patterns {
            if let Ok(st) = Command::new("wmctrl").args(["-xa", pat]).status() {
                if st.success() {
                    return true;
                }
            }
            if let Ok(out) = Command::new("xdotool")
                .args(["search", "--name", pat])
                .output()
            {
                if out.status.success() {
                    let first = String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .next()
                        .map(str::trim)
                        .unwrap_or("")
                        .to_string();
                    if !first.is_empty()
                        && Command::new("xdotool")
                            .args(["windowactivate", &first])
                            .status()
                            .is_ok_and(|s| s.success())
                    {
                        return true;
                    }
                }
            }
        }
    }

    false
}

/// Focuses an active Linux window for `provider` or launches its CLI/GUI binary.
#[cfg(target_os = "linux")]
pub fn focus_provider_window(provider: ProviderId) -> Result<(), String> {
    let patterns = provider_window_patterns(provider);
    if try_focus_compositor_window(patterns) {
        return Ok(());
    }

    let roots = env_detection_roots();
    let probe = WindowsFsProbe;
    let target = resolve_launch_target_for_os(provider, &probe, &roots, TargetOs::Linux)
        .ok_or_else(|| format!("No launchable binary found for {}", provider.display_name()))?;

    match target {
        LaunchTarget::GuiApp(bin) => Command::new(&bin)
            .current_dir(&roots.user_profile)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to start {}: {e}", provider.display_name())),
        LaunchTarget::TerminalCli(cli) => {
            let terminals: [(&str, &[&str]); 8] = [
                ("xdg-terminal-exec", &[]),
                ("kitty", &[]),
                ("alacritty", &["-e"]),
                ("wezterm", &["start", "--"]),
                ("foot", &[]),
                ("gnome-terminal", &["--"]),
                ("konsole", &["-e"]),
                ("xterm", &["-e"]),
            ];
            for (term, prefix) in terminals {
                if let Some(term_bin) = probe.find_in_path(term) {
                    return Command::new(term_bin)
                        .args(prefix)
                        .arg(&cli)
                        .current_dir(&roots.user_profile)
                        .spawn()
                        .map(|_| ())
                        .map_err(|e| format!("Failed to start {}: {e}", provider.display_name()));
                }
            }
            Err(format!(
                "No terminal emulator found to launch {}",
                provider.display_name()
            ))
        }
    }
}
