use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

/// Dynamic Windows 11 theme and system accent color tokens forwarded to the frontend.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct ThemeTokens {
    pub is_dark: bool,
    pub accent_hex: String,
    pub accent_muted_hex: String,
    pub attention_hex: String,
    pub danger_hex: String,
    pub surface_bg: String,
    pub border_color: String,
    pub text_primary: String,
    pub text_muted: String,
}

impl Default for ThemeTokens {
    fn default() -> Self {
        Self::from_windows_colors(true, (96, 205, 255))
    }
}

impl ThemeTokens {
    /// Builds adaptive Clear Glass CSS tokens from Windows theme polarity and RGB accent.
    pub fn from_windows_colors(is_dark: bool, accent_rgb: (u8, u8, u8)) -> Self {
        let (r, g, b) = accent_rgb;
        let accent_hex = format!("#{r:02X}{g:02X}{b:02X}");
        let accent_muted_hex = if is_dark {
            format!("rgba({r}, {g}, {b}, 0.42)")
        } else {
            format!("rgba({r}, {g}, {b}, 0.50)")
        };

        if is_dark {
            Self {
                is_dark: true,
                accent_hex,
                accent_muted_hex,
                attention_hex: "#F59E0B".to_string(),
                danger_hex: "#EF4444".to_string(),
                surface_bg: "rgba(16, 22, 32, 0.12)".to_string(),
                border_color: "rgba(255, 255, 255, 0.16)".to_string(),
                text_primary: "rgba(255, 255, 255, 0.96)".to_string(),
                text_muted: "rgba(255, 255, 255, 0.68)".to_string(),
            }
        } else {
            Self {
                is_dark: false,
                accent_hex,
                accent_muted_hex,
                attention_hex: "#D97706".to_string(),
                danger_hex: "#DC2626".to_string(),
                surface_bg: "rgba(255, 255, 255, 0.18)".to_string(),
                border_color: "rgba(15, 23, 42, 0.14)".to_string(),
                text_primary: "rgba(15, 23, 42, 0.92)".to_string(),
                text_muted: "rgba(15, 23, 42, 0.62)".to_string(),
            }
        }
    }
}
