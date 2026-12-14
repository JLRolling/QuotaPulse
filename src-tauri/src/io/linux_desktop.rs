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
use crate::config::constants::FLYOUT_BASE_HEIGHT_PX;
#[cfg(target_os = "linux")]
use crate::config::settings::TaskbarPlacement;
#[cfg(target_os = "linux")]
use crate::domain::detector::{resolve_launch_target_for_os, FsProbe, LaunchTarget, TargetOs};
#[cfg(target_os = "linux")]
use crate::domain::layout::flyout_metrics;
#[cfg(target_os = "linux")]
use crate::domain::linux_bar::compute_linux_flyout_position;
#[cfg(target_os = "linux")]
use crate::io::fs_probe::{env_detection_roots, WindowsFsProbe};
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
        FLYOUT_ACTIVITY_ROW_PX, FLYOUT_DETAIL_ROW_PX, FLYOUT_PROVIDER_HEADER_PX,
        FLYOUT_WINDOW_ROW_PX,
    };

    let m = flyout_metrics(providers);
    let body_height = if m.total_providers == 0 {
        126.0
    } else {
        (m.quota_providers as f64 * FLYOUT_PROVIDER_HEADER_PX)
            + (m.quota_windows as f64 * FLYOUT_WINDOW_ROW_PX)
            + (m.activity_providers as f64 * FLYOUT_ACTIVITY_ROW_PX)
            + (m.activity_details as f64 * FLYOUT_DETAIL_ROW_PX)
    };
    let settings_extra = if settings_open { 216.0 } else { 0.0 };
    let update_extra = if has_update_banner { 40.0 } else { 0.0 };
    FLYOUT_BASE_HEIGHT_PX + body_height + settings_extra + update_extra
}

/// Positions and sizes the Linux flyout window within the active monitor bounds.
#[cfg(target_os = "linux")]
pub fn position_flyout_window(
    window: &tauri::WebviewWindow,
    providers: &[ProviderSnapshot],
    settings_open: bool,
    has_update_banner: bool,
    _placement: TaskbarPlacement,
    _activate: bool,
) {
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
    let phys_h =
        (flyout_logical_height(providers, settings_open, has_update_banner) * scale).round() as u32;
    let cursor = window
        .cursor_position()
        .ok()
        .map(|p| (p.x.round() as i32, p.y.round() as i32));
    let (fx, fy) = compute_linux_flyout_position(
        mon.position().x,
        mon.position().y,
        mon.size().width,
        mon.size().height,
        phys_w,
        phys_h,
        cursor,
    );

    let _ = window.set_size(tauri::PhysicalSize::new(phys_w, phys_h));
    let _ = window.set_position(tauri::PhysicalPosition::new(fx, fy));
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
