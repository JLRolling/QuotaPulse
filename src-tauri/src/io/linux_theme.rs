#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::io::Read;
#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

use crate::models::theme::ThemeTokens;

#[cfg(target_os = "linux")]
const DEFAULT_ACCENT_RGB: (u8, u8, u8) = (96, 205, 255);

#[cfg(target_os = "linux")]
fn linux_frosted_tokens(is_dark: bool, accent: (u8, u8, u8)) -> ThemeTokens {
    let mut tokens = ThemeTokens::from_windows_colors(is_dark, accent);
    // Linux compositors lack Windows DWM blur-behind, so use higher opacity for Clear Glass legibility.
    if is_dark {
        tokens.surface_bg = "rgba(18, 24, 34, 0.93)".to_string();
        tokens.border_color = "rgba(255, 255, 255, 0.18)".to_string();
    } else {
        tokens.surface_bg = "rgba(246, 248, 252, 0.94)".to_string();
        tokens.border_color = "rgba(15, 23, 42, 0.18)".to_string();
    }
    tokens
}

/// Parses XDG Desktop Portal `color-scheme` D-Bus reply (`uint32 1` = dark, `2` = light).
pub fn parse_portal_color_scheme(output: &str) -> Option<bool> {
    if output.contains("uint32 1") || output.contains(" 1)") || output.trim() == "1" {
        Some(true)
    } else if output.contains("uint32 2") || output.contains(" 2)") || output.trim() == "2" {
        Some(false)
    } else {
        None
    }
}

/// Parses XDG Desktop Portal `accent-color` tuple `(r, g, b)` of `0.0..=1.0` floats into RGB bytes.
pub fn parse_portal_accent_rgb(output: &str) -> Option<(u8, u8, u8)> {
    let start = output.rfind('(')?;
    let end = output[start..].find(')')? + start;
    let inner = &output[start + 1..end];
    let nums: Vec<f64> = inner
        .split(',')
        .filter_map(|part| part.trim().parse::<f64>().ok())
        .collect();
    if nums.len() != 3
        || nums
            .iter()
            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
    {
        return None;
    }
    Some((
        (nums[0] * 255.0).round() as u8,
        (nums[1] * 255.0).round() as u8,
        (nums[2] * 255.0).round() as u8,
    ))
}

/// Maps GNOME `gsettings` accent color names to Clear Glass RGB accents.
pub fn parse_gnome_accent_name(raw: &str) -> Option<(u8, u8, u8)> {
    let clean = raw.trim().trim_matches('\'').to_ascii_lowercase();
    match clean.as_str() {
        "blue" => Some((53, 132, 228)),
        "teal" => Some((33, 144, 164)),
        "green" => Some((58, 148, 74)),
        "yellow" => Some((200, 136, 0)),
        "orange" => Some((237, 91, 0)),
        "red" => Some((230, 45, 66)),
        "pink" => Some((213, 97, 153)),
        "purple" => Some((145, 65, 172)),
        "slate" => Some((111, 131, 150)),
        _ => None,
    }
}

/// Parses `~/.config/gtk-3.0/settings.ini` for dark theme preference.
pub fn parse_gtk_ini_dark(ini: &str) -> Option<bool> {
    let mut theme_dark = None;
    for line in ini.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.starts_with(';') || !trimmed.contains('=') {
            continue;
        }
        let Some((key, val)) = trimmed.split_once('=') else {
            continue;
        };
        let k = key.trim().to_ascii_lowercase();
        let v = val.trim().to_ascii_lowercase();
        if k == "gtk-application-prefer-dark-theme" {
            if v == "1" || v == "true" {
                return Some(true);
            }
            if v == "0" || v == "false" {
                return Some(false);
            }
        } else if k == "gtk-theme-name" {
            if v.contains("dark") {
                theme_dark = Some(true);
            } else if !v.is_empty() {
                theme_dark = Some(false);
            }
        }
    }
    theme_dark
}

/// Parses `~/.config/kdeglobals` for dark color scheme and `AccentColor=r,g,b`.
pub fn parse_kdeglobals_theme(ini: &str) -> (Option<bool>, Option<(u8, u8, u8)>) {
    let mut is_dark = None;
    let mut accent = None;
    for line in ini.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.starts_with('[') || !trimmed.contains('=') {
            continue;
        }
        let Some((key, val)) = trimmed.split_once('=') else {
            continue;
        };
        let k = key.trim();
        let v = val.trim();
        if k.eq_ignore_ascii_case("AccentColor") {
            let parts: Vec<u8> = v
                .split(',')
                .filter_map(|p| p.trim().parse::<u8>().ok())
                .collect();
            if parts.len() == 3 {
                accent = Some((parts[0], parts[1], parts[2]));
            }
        } else if k.eq_ignore_ascii_case("ColorScheme")
            || k.eq_ignore_ascii_case("LookAndFeelPackage")
        {
            let lower = v.to_ascii_lowercase();
            if lower.contains("dark") || lower.contains("breezedark") {
                is_dark = Some(true);
            } else if lower.contains("light") || lower == "breeze" {
                is_dark = Some(false);
            }
        }
    }
    (is_dark, accent)
}

#[cfg(target_os = "linux")]
fn run_short_command(program: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut stdout).take(8192).read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + Duration::from_millis(250);
    let ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let bytes = reader.join().ok()?;
    ok.then(|| String::from_utf8_lossy(&bytes).into_owned())
}

/// Reads Linux desktop polarity and accent color via XDG Portal, GNOME gsettings, GTK, or KDE config.
#[cfg(target_os = "linux")]
pub fn try_read_linux_theme_tokens() -> Option<ThemeTokens> {
    let mut is_dark: Option<bool> = None;
    let mut accent: Option<(u8, u8, u8)> = None;

    if let Some(out) = run_short_command(
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Settings.Read",
            "org.freedesktop.appearance",
            "color-scheme",
        ],
    ) {
        is_dark = parse_portal_color_scheme(&out);
    }

    if let Some(out) = run_short_command(
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Settings.Read",
            "org.freedesktop.appearance",
            "accent-color",
        ],
    ) {
        accent = parse_portal_accent_rgb(&out);
    }

    if is_dark.is_none() {
        if let Some(out) = run_short_command(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "color-scheme"],
        ) {
            let lower = out.to_ascii_lowercase();
            if lower.contains("prefer-dark") {
                is_dark = Some(true);
            } else if lower.contains("prefer-light") {
                is_dark = Some(false);
            }
        }
    }

    if accent.is_none() {
        if let Some(out) = run_short_command(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "accent-color"],
        ) {
            accent = parse_gnome_accent_name(&out);
        }
    }

    if let Some(cfg) = dirs::config_dir() {
        if is_dark.is_none() {
            if let Ok(raw) = fs::read_to_string(cfg.join("gtk-3.0").join("settings.ini")) {
                is_dark = parse_gtk_ini_dark(&raw);
            }
        }
        if is_dark.is_none() || accent.is_none() {
            if let Ok(raw) = fs::read_to_string(cfg.join("kdeglobals")) {
                let (kde_dark, kde_accent) = parse_kdeglobals_theme(&raw);
                is_dark = is_dark.or(kde_dark);
                accent = accent.or(kde_accent);
            }
        }
    }

    Some(linux_frosted_tokens(
        is_dark.unwrap_or(true),
        accent.unwrap_or(DEFAULT_ACCENT_RGB),
    ))
}

#[cfg(not(target_os = "linux"))]
pub fn try_read_linux_theme_tokens() -> Option<ThemeTokens> {
    None
}

/// Reads Linux theme tokens with a safe dark Clear Glass fallback.
pub fn read_linux_theme_tokens() -> ThemeTokens {
    #[cfg(target_os = "linux")]
    {
        try_read_linux_theme_tokens()
            .unwrap_or_else(|| linux_frosted_tokens(true, DEFAULT_ACCENT_RGB))
    }
    #[cfg(not(target_os = "linux"))]
    {
        try_read_linux_theme_tokens().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xdg_portal_color_scheme_and_accent() {
        assert_eq!(parse_portal_color_scheme("(<uint32 1>,)"), Some(true));
        assert_eq!(parse_portal_color_scheme("(<uint32 2>,)"), Some(false));
        assert_eq!(parse_portal_color_scheme("(<uint32 0>,)"), None);

        assert_eq!(
            parse_portal_accent_rgb("(<(0.2078, 0.5176, 0.8941)>,)"),
            Some((53, 132, 228))
        );
        assert_eq!(parse_portal_accent_rgb("(<(2.0, 0.0, 0.0)>,)"), None);
    }

    #[test]
    fn parses_gtk_and_kde_theme_configs() {
        let gtk = "[Settings]\ngtk-application-prefer-dark-theme=1\ngtk-theme-name=Adwaita\n";
        assert_eq!(parse_gtk_ini_dark(gtk), Some(true));

        let kde = "[General]\nColorScheme=BreezeDark\nAccentColor=61,174,233\n";
        assert_eq!(
            parse_kdeglobals_theme(kde),
            (Some(true), Some((61, 174, 233)))
        );
    }
}
