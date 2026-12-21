use std::path::Path;

use crate::config::constants::{
    ACTIVITY_SLOT_WIDTH_PX, PILL_BASE_PADDING_PX, PILL_HEIGHT_PX, PILL_SLOT_WIDTH_PX,
};
use crate::domain::layout::SlotKind;
use crate::domain::quota_status::{provider_quota_severity, QuotaSeverity};
use crate::models::app_state::AppSnapshot;
use crate::models::provider::{AgentAttentionState, DisplayMode, ProviderId, ProviderSnapshot};

const TRAY_ICON_DIM: usize = 32;

fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let trimmed = hex.trim().trim_start_matches('#');
    if trimmed.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&trimmed[0..2], 16),
            u8::from_str_radix(&trimmed[2..4], 16),
            u8::from_str_radix(&trimmed[4..6], 16),
        ) {
            return (r, g, b);
        }
    }
    (96, 165, 250)
}

fn provider_short_code(id: ProviderId) -> &'static str {
    match id {
        ProviderId::ClaudeCode => "C",
        ProviderId::Antigravity => "A",
        ProviderId::CodexCli => "X",
        ProviderId::GeminiCli => "G",
        ProviderId::Cursor => "Cu",
        ProviderId::Ollama => "O",
    }
}

fn highest_snapshot_severity(snapshot: &AppSnapshot) -> QuotaSeverity {
    snapshot
        .providers
        .iter()
        .map(provider_quota_severity)
        .max()
        .unwrap_or(QuotaSeverity::Normal)
}

fn highest_snapshot_attention(snapshot: &AppSnapshot) -> AgentAttentionState {
    if snapshot
        .providers
        .iter()
        .any(|p| p.attention == AgentAttentionState::NeedsInput)
    {
        AgentAttentionState::NeedsInput
    } else if snapshot
        .providers
        .iter()
        .any(|p| p.attention == AgentAttentionState::Working)
    {
        AgentAttentionState::Working
    } else {
        AgentAttentionState::Idle
    }
}

fn max_quota_percentage(snapshot: &AppSnapshot) -> u8 {
    snapshot
        .providers
        .iter()
        .filter(|p| p.display_mode == DisplayMode::Quota)
        .filter_map(|p| p.primary_percent)
        .filter(|v| v.is_finite())
        .fold(0.0_f64, f64::max)
        .clamp(0.0, 100.0)
        .round() as u8
}

/// Formats a single-line JSON status payload and its plain tooltip string for Waybar/tray.
pub fn format_waybar_payload(snapshot: &AppSnapshot) -> (String, String) {
    let quota_parts: Vec<String> = snapshot
        .providers
        .iter()
        .filter(|p| p.display_mode == DisplayMode::Quota)
        .filter_map(|p| {
            p.primary_percent
                .filter(|v| v.is_finite())
                .map(|pct| format!("{} {}%", provider_short_code(p.id), pct.round() as u8))
        })
        .collect();

    let text = if !quota_parts.is_empty() {
        quota_parts.join(" ")
    } else if !snapshot.providers.is_empty() {
        let active_count = snapshot
            .providers
            .iter()
            .filter(|p| p.attention != AgentAttentionState::Idle)
            .count();
        if active_count > 0 {
            format!("QP {active_count} active")
        } else {
            format!("QP {}", snapshot.providers.len())
        }
    } else {
        "QP --".to_string()
    };

    let mut tooltip_lines: Vec<String> = Vec::with_capacity(snapshot.providers.len() + 1);
    for p in &snapshot.providers {
        let status = match p.attention {
            AgentAttentionState::NeedsInput => "Needs input",
            AgentAttentionState::Working => "Working",
            AgentAttentionState::Idle => "Idle",
        };
        if p.display_mode == DisplayMode::Quota {
            let p5 = p
                .primary_percent
                .map_or_else(|| "--".to_string(), |v| format!("{}%", v.round() as u8));
            let p7 = p
                .weekly_percent
                .map_or_else(|| "--".to_string(), |v| format!("{}%", v.round() as u8));
            tooltip_lines.push(format!("{}: 5h {p5} · 7d {p7} ({status})", p.name));
        } else {
            let detail = p.detail_label.as_deref().unwrap_or("Activity");
            tooltip_lines.push(format!("{}: {detail} ({status})", p.name));
        }
    }
    if tooltip_lines.is_empty() {
        tooltip_lines.push("QuotaPulse: No AI tools detected".to_string());
    }
    let tooltip = tooltip_lines.join("\n");

    let severity = highest_snapshot_severity(snapshot);
    let attention = highest_snapshot_attention(snapshot);
    let mut classes = vec!["quotapulse"];
    match severity {
        QuotaSeverity::Exhausted => classes.push("exhausted"),
        QuotaSeverity::Warning => classes.push("warning"),
        QuotaSeverity::Normal => classes.push("normal"),
    }
    match attention {
        AgentAttentionState::NeedsInput => classes.push("needs-input"),
        AgentAttentionState::Working => classes.push("working"),
        AgentAttentionState::Idle => classes.push("idle"),
    }

    let payload = serde_json::json!({
        "text": text,
        "tooltip": tooltip,
        "class": classes,
        "percentage": max_quota_percentage(snapshot),
    });
    let json = serde_json::to_string(&payload).unwrap_or_else(|_| {
        r#"{"text":"QP","tooltip":"QuotaPulse","class":["quotapulse"],"percentage":0}"#.to_string()
    });
    (json, tooltip)
}

/// Formats a single-line JSON status payload compatible with Waybar and Polybar custom modules.
pub fn format_waybar_json(snapshot: &AppSnapshot) -> String {
    format_waybar_payload(snapshot).0
}

fn blend_pixel(buf: &mut [u8], x: i32, y: i32, rgb: (u8, u8, u8), alpha: u8) {
    if !(0..TRAY_ICON_DIM as i32).contains(&x) || !(0..TRAY_ICON_DIM as i32).contains(&y) {
        return;
    }
    let idx = ((y as usize) * TRAY_ICON_DIM + (x as usize)) * 4;
    let a = f32::from(alpha) / 255.0;
    let inv = 1.0 - a;
    let dst_a = f32::from(buf[idx + 3]) / 255.0;
    let out_a = a + dst_a * inv;
    if out_a <= 0.0 {
        return;
    }
    for (ch, src) in [rgb.0, rgb.1, rgb.2].into_iter().enumerate() {
        let dst = f32::from(buf[idx + ch]);
        let blended = (f32::from(src) * a + dst * dst_a * inv) / out_a;
        buf[idx + ch] = blended.clamp(0.0, 255.0).round() as u8;
    }
    buf[idx + 3] = (out_a * 255.0).clamp(0.0, 255.0).round() as u8;
}

/// Renders a 32x32 RGBA tray icon reflecting QuotaPulse severity and agent attention state.
pub fn render_linux_tray_rgba(snapshot: &AppSnapshot) -> Vec<u8> {
    let mut buf = vec![0u8; TRAY_ICON_DIM * TRAY_ICON_DIM * 4];
    let severity = highest_snapshot_severity(snapshot);
    let attention = highest_snapshot_attention(snapshot);
    let pct = f32::from(max_quota_percentage(snapshot)) / 100.0;

    let accent = match severity {
        QuotaSeverity::Exhausted => (239, 68, 68),
        QuotaSeverity::Warning => (245, 158, 11),
        QuotaSeverity::Normal => parse_hex_rgb(&snapshot.theme.accent_hex),
    };
    let bg = if snapshot.theme.is_dark {
        (24, 28, 36)
    } else {
        (241, 245, 249)
    };
    let fg = if snapshot.theme.is_dark {
        (248, 250, 252)
    } else {
        (15, 23, 42)
    };

    // Rounded square Clear Glass badge with severity border.
    for y in 2..30_i32 {
        for x in 2..30_i32 {
            let corner_dist = ((x - 15).abs().max(y - 15) - 10).max(0);
            if corner_dist > 4 {
                continue;
            }
            let is_border = x <= 3 || x >= 28 || y <= 3 || y >= 28;
            if is_border {
                blend_pixel(&mut buf, x, y, accent, 235);
            } else {
                blend_pixel(&mut buf, x, y, bg, 225);
            }
        }
    }

    // Pulse waveform bars in the center.
    let wave = [
        (8, 16, 19),
        (11, 13, 21),
        (14, 9, 22),
        (17, 11, 23),
        (20, 14, 19),
        (23, 15, 18),
    ];
    for (wx, y0, y1) in wave {
        for wy in y0..=y1 {
            let color = if attention == AgentAttentionState::Working {
                accent
            } else {
                fg
            };
            blend_pixel(&mut buf, wx, wy, color, 245);
            blend_pixel(&mut buf, wx + 1, wy, color, 200);
        }
    }

    // Bottom quota progress micro-bar (x=6..26, y=25..27).
    let fill_end = 6 + ((20.0 * pct).round() as i32);
    for y in 25..=26 {
        for x in 6..26 {
            if x < fill_end {
                blend_pixel(&mut buf, x, y, accent, 255);
            } else {
                blend_pixel(&mut buf, x, y, fg, 55);
            }
        }
    }

    // Top-right NeedsInput attention indicator dot.
    if attention == AgentAttentionState::NeedsInput {
        let dot_rgb = (249, 115, 22);
        for dy in -3..=3_i32 {
            for dx in -3..=3_i32 {
                if dx * dx + dy * dy <= 9 {
                    blend_pixel(&mut buf, 26 + dx, 6 + dy, dot_rgb, 255);
                }
            }
        }
    }

    buf
}

/// Generates an XDG `.desktop` autostart entry pointing to `exec_path`.
pub fn render_autostart_desktop(exec_path: &Path) -> String {
    let escaped = exec_path.display().to_string().replace('"', "\\\"");
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=QuotaPulse\n\
         Comment=Minimalist AI Quota & Agent Attention Monitor\n\
         Exec=\"{escaped}\"\n\
         Terminal=false\n\
         Categories=Utility;Development;\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

fn sh_single_quote_escape(path: &Path) -> String {
    path.display().to_string().replace('\'', "'\\''")
}

/// Generates the POSIX `/bin/sh` statusline hook script for Claude Code on Linux.
pub fn render_posix_statusline_hook(target_path: &Path) -> String {
    let escaped = sh_single_quote_escape(target_path);
    format!(
        "#!/bin/sh\n\
         RAW=$(cat)\n\
         [ -z \"$RAW\" ] && exit 0\n\
         TARGET='{escaped}'\n\
         TMP=\"$TARGET.$$.tmp\"\n\
         printf '%s' \"$RAW\" > \"$TMP\" && mv -f \"$TMP\" \"$TARGET\"\n"
    )
}

/// Generates the POSIX `/bin/sh` attention hook script for Claude Code on Linux.
pub fn render_posix_attention_hook(target_path: &Path) -> String {
    let escaped = sh_single_quote_escape(target_path);
    format!(
        "#!/bin/sh\n\
         KIND=\"$1\"\n\
         RAW=$(cat)\n\
         TARGET='{escaped}'\n\
         if command -v python3 >/dev/null 2>&1; then\n\
           python3 - \"$KIND\" \"$TARGET\" \"$RAW\" <<'PY'\n\
import json, os, sys, time\n\
kind, target, raw = sys.argv[1], sys.argv[2], sys.argv[3]\n\
if kind == 'needs_input':\n\
    try:\n\
        ntype = json.loads(raw).get('notification_type', '') if raw else ''\n\
    except Exception:\n\
        ntype = ''\n\
    if ntype not in ('permission_prompt', 'elicitation_dialog'):\n\
        sys.exit(0)\n\
cur = {{}}\n\
if os.path.exists(target):\n\
    try:\n\
        with open(target, 'r', encoding='utf-8-sig') as fh:\n\
            loaded = json.load(fh)\n\
            if isinstance(loaded, dict):\n\
                cur = loaded\n\
    except Exception:\n\
        pass\n\
key = 'needs_input_at' if kind == 'needs_input' else ('working_at' if kind == 'working' else 'stopped_at')\n\
cur[key] = int(time.time())\n\
tmp = f\"{{target}}.{{os.getpid()}}.tmp\"\n\
with open(tmp, 'w', encoding='utf-8') as fh:\n\
    json.dump(cur, fh)\n\
os.replace(tmp, target)\n\
PY\n\
           exit 0\n\
         fi\n\
         if [ \"$KIND\" = \"needs_input\" ]; then\n\
           case \"$RAW\" in\n\
             *permission_prompt*|*elicitation_dialog*) ;;\n\
             *) exit 0 ;;\n\
           esac\n\
         fi\n\
         NOW=$(date +%s)\n\
         TMP=\"$TARGET.$$.tmp\"\n\
         case \"$KIND\" in\n\
           needs_input) printf '{{\"needs_input_at\":%s}}' \"$NOW\" > \"$TMP\" ;;\n\
           working) printf '{{\"working_at\":%s}}' \"$NOW\" > \"$TMP\" ;;\n\
           *) printf '{{\"stopped_at\":%s}}' \"$NOW\" > \"$TMP\" ;;\n\
         esac\n\
         mv -f \"$TMP\" \"$TARGET\"\n"
    )
}

/// Computes `(x, y)` top-left physical coordinates for the Linux flyout inside a monitor work area.
pub fn compute_linux_flyout_position(
    monitor_x: i32,
    monitor_y: i32,
    monitor_w: u32,
    monitor_h: u32,
    flyout_w: u32,
    flyout_h: u32,
    cursor: Option<(i32, i32)>,
) -> (i32, i32) {
    let margin = 12_i32;
    let fw = flyout_w as i32;
    let fh = flyout_h as i32;
    let min_x = monitor_x + margin;
    let min_y = monitor_y + margin;
    let max_x = (monitor_x + monitor_w as i32 - fw - margin).max(min_x);
    let max_y = (monitor_y + monitor_h as i32 - fh - margin).max(min_y);

    match cursor {
        Some((cx, cy)) => {
            let preferred_x = cx - fw / 2;
            let preferred_y = if cy - monitor_y > (monitor_h as i32) / 2 {
                cy - fh - margin
            } else {
                cy + margin
            };
            (
                preferred_x.clamp(min_x, max_x),
                preferred_y.clamp(min_y, max_y),
            )
        }
        None => (max_x, min_y + 32),
    }
}

/// Computes logical `(width, height)` in pixels for the floating Linux Clear Glass strip.
pub fn compute_linux_strip_logical_size(providers: &[ProviderSnapshot]) -> (f64, f64) {
    if providers.is_empty() {
        return (68.0, PILL_HEIGHT_PX);
    }
    let slots_width: f64 = providers
        .iter()
        .map(|p| match SlotKind::from_provider(p) {
            SlotKind::Quota => PILL_SLOT_WIDTH_PX,
            SlotKind::Activity => ACTIVITY_SLOT_WIDTH_PX,
        })
        .sum();
    (
        (PILL_BASE_PADDING_PX + slots_width).max(68.0),
        PILL_HEIGHT_PX,
    )
}

/// Anchors the Linux flyout directly above or below the floating strip inside monitor bounds.
#[allow(clippy::too_many_arguments)]
pub fn compute_linux_flyout_near_strip(
    strip_x: i32,
    strip_y: i32,
    strip_w: u32,
    strip_h: u32,
    monitor_x: i32,
    monitor_y: i32,
    monitor_w: u32,
    monitor_h: u32,
    flyout_w: u32,
    flyout_h: u32,
) -> (i32, i32) {
    let margin = 10_i32;
    let gap = 8_i32;
    let fw = flyout_w as i32;
    let fh = flyout_h as i32;
    let min_x = monitor_x + margin;
    let min_y = monitor_y + margin;
    let max_x = (monitor_x + monitor_w as i32 - fw - margin).max(min_x);
    let max_y = (monitor_y + monitor_h as i32 - fh - margin).max(min_y);

    let strip_center_x = strip_x + (strip_w as i32) / 2;
    let monitor_center_x = monitor_x + (monitor_w as i32) / 2;
    let raw_x = if strip_center_x > monitor_center_x {
        strip_x + strip_w as i32 - fw
    } else {
        strip_x
    };

    let strip_center_y = strip_y + (strip_h as i32) / 2;
    let monitor_center_y = monitor_y + (monitor_h as i32) / 2;
    let raw_y = if strip_center_y >= monitor_center_y {
        strip_y - gap - fh
    } else {
        strip_y + strip_h as i32 + gap
    };

    (raw_x.clamp(min_x, max_x), raw_y.clamp(min_y, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::provider::{AgentAttentionState, DisplayMode, ProviderId, ProviderSnapshot};

    fn provider(
        id: ProviderId,
        name: &str,
        pct5: Option<f64>,
        attention: AgentAttentionState,
        mode: DisplayMode,
    ) -> ProviderSnapshot {
        ProviderSnapshot {
            id,
            name: name.to_string(),
            attention,
            display_mode: mode,
            detail_label: None,
            primary_percent: pct5,
            weekly_percent: None,
            windows: Vec::new(),
            data_source: "test".to_string(),
            can_focus_window: true,
        }
    }

    #[test]
    fn formats_waybar_json_with_highest_severity_and_attention_class() {
        let snap = AppSnapshot {
            providers: vec![
                provider(
                    ProviderId::ClaudeCode,
                    "Claude Code",
                    Some(84.4),
                    AgentAttentionState::Working,
                    DisplayMode::Quota,
                ),
                provider(
                    ProviderId::Ollama,
                    "Ollama",
                    None,
                    AgentAttentionState::Idle,
                    DisplayMode::Activity,
                ),
            ],
            ..Default::default()
        };

        let raw = format_waybar_json(&snap);
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid JSON");
        assert!(parsed["text"].as_str().unwrap().contains("84%"));
        assert_eq!(parsed["percentage"].as_u64(), Some(84));
        assert!(parsed["class"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "warning"));
        assert!(parsed["class"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "working"));
        assert!(parsed["tooltip"].as_str().unwrap().contains("Claude Code"));
        assert!(parsed["tooltip"].as_str().unwrap().contains("Ollama"));
    }

    #[test]
    fn renders_32x32_rgba_tray_icon_with_status_tint_and_badge() {
        let idle_snap = AppSnapshot {
            providers: vec![provider(
                ProviderId::ClaudeCode,
                "Claude Code",
                Some(25.0),
                AgentAttentionState::Idle,
                DisplayMode::Quota,
            )],
            ..Default::default()
        };

        let alert_snap = AppSnapshot {
            providers: vec![provider(
                ProviderId::ClaudeCode,
                "Claude Code",
                Some(100.0),
                AgentAttentionState::NeedsInput,
                DisplayMode::Quota,
            )],
            ..Default::default()
        };

        let idle_rgba = render_linux_tray_rgba(&idle_snap);
        let alert_rgba = render_linux_tray_rgba(&alert_snap);
        assert_eq!(idle_rgba.len(), 32 * 32 * 4);
        assert_eq!(alert_rgba.len(), 32 * 32 * 4);
        assert_ne!(idle_rgba, alert_rgba);
        assert!(idle_rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
    }

    #[test]
    fn renders_valid_xdg_autostart_desktop_entry() {
        let desktop = render_autostart_desktop(Path::new("/usr/bin/quotapulse"));
        assert!(desktop.contains("[Desktop Entry]"));
        assert!(desktop.contains("Exec=\"/usr/bin/quotapulse\""));
        assert!(desktop.contains("X-GNOME-Autostart-enabled=true"));
    }

    #[test]
    fn renders_posix_claude_hook_scripts_with_atomic_tmp_write() {
        let status_sh = render_posix_statusline_hook(Path::new(
            "/home/u/.local/share/QuotaPulse/events/s.json",
        ));
        assert!(status_sh.starts_with("#!/bin/sh"));
        assert!(status_sh.contains("mv -f"));
        let attn_sh =
            render_posix_attention_hook(Path::new("/home/u/.local/share/QuotaPulse/events/a.json"));
        assert!(attn_sh.starts_with("#!/bin/sh"));
        assert!(attn_sh.contains("needs_input"));
        assert!(attn_sh.contains("permission_prompt"));
    }

    #[test]
    fn clamps_linux_flyout_position_inside_monitor_bounds() {
        let (x, y) = compute_linux_flyout_position(0, 0, 1920, 1080, 328, 340, Some((1900, 1060)));
        assert!(x >= 0 && x + 328 <= 1920);
        assert!(y >= 0 && y + 340 <= 1080);

        let (wx, wy) = compute_linux_flyout_position(100, 50, 1280, 720, 328, 340, None);
        assert!(wx >= 100 && wx + 328 <= 1380);
        assert!(wy >= 50 && wy + 340 <= 770);
    }

    #[test]
    fn computes_linux_strip_size_and_anchors_flyout_above_or_below_strip() {
        let providers = vec![
            provider(
                ProviderId::ClaudeCode,
                "Claude",
                Some(84.0),
                AgentAttentionState::Idle,
                DisplayMode::Quota,
            ),
            provider(
                ProviderId::Ollama,
                "Ollama",
                None,
                AgentAttentionState::Working,
                DisplayMode::Activity,
            ),
        ];
        let (w, h) = compute_linux_strip_logical_size(&providers);
        assert_eq!((w, h), (118.0, 32.0));
        assert_eq!(compute_linux_strip_logical_size(&[]), (68.0, 32.0));

        // Strip near bottom-left -> flyout opens directly above strip.
        let (fx, fy) =
            compute_linux_flyout_near_strip(24, 990, 150, 32, 0, 0, 1920, 1080, 328, 340);
        assert_eq!(fx, 24);
        assert_eq!(fy, 990 - 8 - 340);

        // Strip near top-right -> flyout opens below strip and right-aligns inside monitor.
        let (fx_top, fy_top) =
            compute_linux_flyout_near_strip(1740, 20, 150, 32, 0, 0, 1920, 1080, 328, 340);
        assert_eq!(fx_top, 1740 + 150 - 328);
        assert_eq!(fy_top, 20 + 32 + 8);
    }
}
