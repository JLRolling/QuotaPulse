#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use windows::Win32::Foundation::HWND;
#[cfg(windows)]
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_NONE, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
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

#[cfg(windows)]
#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[cfg(windows)]
#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut c_void,
    cb_data: usize,
}

#[cfg(windows)]
const WCA_ACCENT_POLICY: u32 = 19;
#[cfg(windows)]
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

/// Applies custom low-alpha Clear Glass Acrylic via `SetWindowCompositionAttribute`,
/// avoiding Windows 11 `DWMSBT_TRANSIENTWINDOW`'s heavy opaque luminosity veil.
#[cfg(windows)]
unsafe fn apply_clear_acrylic_composition(hwnd: HWND, is_dark: bool) {
    type SetWindowCompositionAttributeFn =
        unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> i32;

    let Ok(user32) = GetModuleHandleW(windows::core::w!("user32.dll")) else {
        return;
    };
    let Some(proc) = GetProcAddress(user32, windows::core::s!("SetWindowCompositionAttribute"))
    else {
        return;
    };
    let set_wca: SetWindowCompositionAttributeFn = std::mem::transmute(proc);

    // ABGR packed u32: ultra-low alpha tint (0x18 = ~9.4%) for crisp transparent Clear Glass.
    let gradient_color: u32 = if is_dark { 0x1820_1810 } else { 0x26FC_FAF6 };
    let mut policy = AccentPolicy {
        accent_state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
        accent_flags: 2,
        gradient_color,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttribData {
        attrib: WCA_ACCENT_POLICY,
        pv_data: (&mut policy as *mut AccentPolicy).cast::<c_void>(),
        cb_data: std::mem::size_of::<AccentPolicy>(),
    };
    let _ = set_wca(hwnd, &mut data);
}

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

/// Applies Clear Glass backdrop to the flyout window while stripping Win32 caption chrome.
#[cfg(windows)]
pub fn apply_clear_glass_effect(window: &tauri::WebviewWindow, is_dark: bool) {
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    unsafe {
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

        // Disable Windows 11's heavy system backdrop so custom low-alpha Clear Glass shines through.
        let none_backdrop = DWMSBT_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&none_backdrop as *const _) as *const c_void,
            std::mem::size_of_val(&none_backdrop) as u32,
        );

        let dark_flag: i32 = i32::from(is_dark);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_flag as *const i32) as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );

        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner as *const _) as *const c_void,
            std::mem::size_of_val(&corner) as u32,
        );

        apply_clear_acrylic_composition(hwnd, is_dark);
    }
}

#[cfg(not(windows))]
pub fn apply_clear_glass_effect(_window: &tauri::WebviewWindow, _is_dark: bool) {}
