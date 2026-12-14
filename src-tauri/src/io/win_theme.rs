#[cfg(windows)]
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
#[cfg(windows)]
use windows::Win32::UI::Controls::MARGINS;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_STYLE, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_CAPTION, WS_MAXIMIZEBOX,
    WS_MINIMIZEBOX, WS_SYSMENU, WS_THICKFRAME,
};
#[cfg(windows)]
use windows::UI::ViewManagement::{UIColorType, UISettings};

use crate::models::theme::ThemeTokens;

/// Reads current Windows 11 Light/Dark polarity and system Accent Color via WinRT `UISettings`.
#[cfg(windows)]
pub fn try_read_windows_theme_tokens() -> Option<ThemeTokens> {
    let settings = UISettings::new().ok()?;
    let bg = settings.GetColorValue(UIColorType::Background).ok()?;
    let is_dark = bg.R < 128;
    let accent = settings
        .GetColorValue(if is_dark {
            UIColorType::AccentLight2
        } else {
            UIColorType::Accent
        })
        .ok()?;

    Some(ThemeTokens::from_windows_colors(
        is_dark,
        (accent.R, accent.G, accent.B),
    ))
}

#[cfg(not(windows))]
pub fn try_read_windows_theme_tokens() -> Option<ThemeTokens> {
    None
}

/// Reads Windows theme tokens with a safe default fallback on startup.
pub fn read_windows_theme_tokens() -> ThemeTokens {
    try_read_windows_theme_tokens().unwrap_or_default()
}

/// Applies Clear Glass Acrylic backdrop to the flyout window while stripping Win32 caption chrome.
#[cfg(windows)]
pub fn apply_clear_glass_effect(window: &tauri::WebviewWindow, is_dark: bool) {
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    unsafe {
        // Strip caption/frame flags so DWM never paints ghost minimize/maximize/close controls.
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let strip_mask =
            (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0)
                as isize;
        let clean_style = style & !strip_mask;
        if clean_style != style {
            let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, clean_style);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }

        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        let backdrop = DWMSBT_TRANSIENTWINDOW;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&backdrop as *const _) as *const std::ffi::c_void,
            std::mem::size_of_val(&backdrop) as u32,
        );

        let dark_flag: i32 = i32::from(is_dark);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_flag as *const i32) as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );

        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner as *const _) as *const std::ffi::c_void,
            std::mem::size_of_val(&corner) as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn apply_clear_glass_effect(_window: &tauri::WebviewWindow, _is_dark: bool) {}
