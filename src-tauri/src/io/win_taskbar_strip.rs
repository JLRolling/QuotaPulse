use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use crate::config::constants::{TASKBAR_STRIP_CLASS, WM_APP_ACTIVATE_FLYOUT};
use crate::domain::layout::{
    compute_pill_local_rect, compute_strip_local_rect, slot_heights, slot_widths, PixelRect,
    SlotKind, TaskbarEdge,
};
use crate::domain::quota_status::{
    format_strip_tooltip, provider_quota_severity, quota_severity_for_percent, QuotaSeverity,
};
use crate::io::provider_logos::{
    ANTIGRAVITY_POLYS, CLAUDE_POLYS, CODEX_POLYS, CURSOR_POLYS, GEMINI_POLYS, OLLAMA_POLYS,
};
use crate::io::win_taskbar::{is_fullscreen_active, query_taskbar_geometry, query_taskbar_info};
use crate::models::app_state::AppSnapshot;
use crate::models::provider::{AgentAttentionState, DisplayMode, ProviderId, ProviderSnapshot};

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use windows::core::{w, PCWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC,
    SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
#[cfg(windows)]
use windows::Win32::Graphics::GdiPlus::{
    FillModeAlternate, FontStyleBold, GdipAddPathPolygon, GdipCreateBitmapFromScan0,
    GdipCreateFont, GdipCreateFontFamilyFromName, GdipCreatePath, GdipCreatePen1,
    GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteFont, GdipDeleteFontFamily, GdipDeleteGraphics,
    GdipDeletePath, GdipDeletePen, GdipDeleteStringFormat, GdipDisposeImage, GdipDrawEllipse,
    GdipDrawLine, GdipDrawString, GdipFillEllipse, GdipFillPath, GdipFillRectangle,
    GdipGetImageGraphicsContext, GdipGraphicsClear, GdipSetSmoothingMode, GdipSetStringFormatAlign,
    GdipSetStringFormatLineAlign, GdipSetTextRenderingHint, GdipStringFormatGetGenericTypographic,
    GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, GpBitmap, GpFont, GpFontFamily,
    GpGraphics, GpImage, GpPath, GpPen, GpSolidFill, GpStringFormat, PointF, RectF,
    SmoothingModeAntiAlias, StringAlignmentCenter, StringAlignmentNear, TextRenderingHintAntiAlias,
    UnitPixel,
};
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(windows)]
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
#[cfg(windows)]
use windows::Win32::System::Threading::GetCurrentThreadId;
#[cfg(windows)]
use windows::Win32::UI::Controls::{
    TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_SETMAXTIPWIDTH,
    TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowExW, GetCursorPos,
    GetMessageW, GetParent, GetWindowRect, IsWindow, IsWindowVisible, KillTimer, LoadCursorW,
    PostMessageW, PostThreadMessageW, RegisterClassExW, RegisterWindowMessageW, SendMessageW,
    SetParent, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage,
    UnregisterClassW, UpdateLayeredWindow, GWL_STYLE, HWND_TOP, IDC_HAND, MSG, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA,
    WM_APP, WM_LBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const WM_APP_RENDER: u32 = WM_APP + 1;
const WM_APP_RECREATE: u32 = WM_APP + 3;
const TASKBAR_WATCH_CLASS: &str = "QuotaPulse.Taskbar.Watch";
const ANIM_TIMER_ID: usize = 2;
const ANIM_FRAME_MS: u32 = 65;
const ANIM_STEPS: u32 = 28;
const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;

struct StripPayload {
    snapshot: AppSnapshot,
    tray_hwnd_raw: isize,
    rect: PixelRect,
    scale: f64,
    fullscreen: bool,
    vertical: bool,
}

/// Click callback wired from Tauri to toggle the flyout popover.
pub struct StripCallbacks {
    pub on_click: Box<dyn Fn() + Send + Sync>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StripProviderKey {
    id: ProviderId,
    display_mode: DisplayMode,
    attention: AgentAttentionState,
    primary_tenths: Option<i32>,
    weekly_tenths: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StripRenderKey {
    providers: Vec<StripProviderKey>,
    accent_hex: String,
    is_dark: bool,
    rect: PixelRect,
    fullscreen: bool,
    taskbar_is_dark: bool,
}

impl StripRenderKey {
    fn from_payload(payload: &StripPayload, taskbar_is_dark: bool) -> Self {
        let round_tenths = |v: Option<f64>| v.map(|x| (x.clamp(0.0, 100.0) * 10.0).round() as i32);
        Self {
            providers: payload
                .snapshot
                .providers
                .iter()
                .map(|p| StripProviderKey {
                    id: p.id,
                    display_mode: p.display_mode,
                    attention: p.attention,
                    primary_tenths: round_tenths(p.primary_percent),
                    weekly_tenths: round_tenths(p.weekly_percent),
                })
                .collect(),
            accent_hex: payload.snapshot.theme.accent_hex.clone(),
            is_dark: payload.snapshot.theme.is_dark,
            rect: payload.rect,
            fullscreen: payload.fullscreen,
            taskbar_is_dark,
        }
    }
}

fn has_animated_slot(providers: &[ProviderSnapshot]) -> bool {
    providers.iter().any(|p| {
        if p.attention == AgentAttentionState::Working {
            return true;
        }
        if p.display_mode != DisplayMode::Quota {
            return false;
        }
        provider_quota_severity(p) == QuotaSeverity::Exhausted
            || quota_severity_for_percent(p.primary_percent) == QuotaSeverity::Warning
    })
}

static STRIP_HWND: AtomicIsize = AtomicIsize::new(0);
static TOOLTIP_HWND: AtomicIsize = AtomicIsize::new(0);
static ATTACHED_TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static STRIP_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static WM_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static LAST_BRIDGE_PRESENT: AtomicBool = AtomicBool::new(false);
static LAST_RECREATE_EPOCH_MS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
static ANIM_ACTIVE: AtomicBool = AtomicBool::new(false);
static ANIM_PHASE: AtomicU32 = AtomicU32::new(0);
static LATEST_PAYLOAD: Mutex<Option<Arc<StripPayload>>> = Mutex::new(None);
static LAST_RENDER_STATE: Mutex<Option<StripRenderKey>> = Mutex::new(None);
static LAST_STRIP_RECT: Mutex<Option<PixelRect>> = Mutex::new(None);
static LAST_TOOLTIP_TEXT: Mutex<Option<String>> = Mutex::new(None);
static CALLBACKS: Mutex<Option<StripCallbacks>> = Mutex::new(None);

#[cfg(windows)]
unsafe fn update_strip_tooltip(strip_hwnd: HWND, payload: &StripPayload) {
    let tip_raw = TOOLTIP_HWND.load(Ordering::Acquire);
    if tip_raw == 0 {
        return;
    }
    let tip_hwnd = HWND(tip_raw as *mut c_void);
    if !IsWindow(Some(tip_hwnd)).as_bool() {
        return;
    }
    let now_secs = chrono::Utc::now().timestamp();
    let text = format_strip_tooltip(
        &payload.snapshot.providers,
        &payload.snapshot.locale,
        now_secs,
    );
    {
        let mut last = LAST_TOOLTIP_TEXT.lock().unwrap_or_else(|e| e.into_inner());
        if last.as_deref() == Some(text.as_str()) {
            return;
        }
        *last = Some(text.clone());
    }
    let mut wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let ti = TTTOOLINFOW {
        cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
        uFlags: TTF_IDISHWND | TTF_SUBCLASS,
        hwnd: strip_hwnd,
        uId: strip_hwnd.0 as usize,
        lpszText: windows::core::PWSTR(wide.as_mut_ptr()),
        ..Default::default()
    };
    let _ = SendMessageW(
        tip_hwnd,
        TTM_UPDATETIPTEXTW,
        Some(WPARAM(0)),
        Some(LPARAM(&ti as *const _ as isize)),
    );
}

#[cfg(windows)]
unsafe fn create_strip_tooltip(strip_hwnd: HWND, hinstance: windows::Win32::Foundation::HINSTANCE) {
    let Ok(tip_hwnd) = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        TOOLTIPS_CLASSW,
        PCWSTR::null(),
        WS_POPUP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
        0,
        0,
        0,
        0,
        Some(strip_hwnd),
        None,
        Some(hinstance),
        None,
    ) else {
        return;
    };
    let _ = SendMessageW(
        tip_hwnd,
        TTM_SETMAXTIPWIDTH,
        Some(WPARAM(0)),
        Some(LPARAM(420)),
    );
    let mut init_text: Vec<u16> = "QuotaPulse"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let ti = TTTOOLINFOW {
        cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
        uFlags: TTF_IDISHWND | TTF_SUBCLASS,
        hwnd: strip_hwnd,
        uId: strip_hwnd.0 as usize,
        lpszText: windows::core::PWSTR(init_text.as_mut_ptr()),
        ..Default::default()
    };
    let _ = SendMessageW(
        tip_hwnd,
        TTM_ADDTOOLW,
        Some(WPARAM(0)),
        Some(LPARAM(&ti as *const _ as isize)),
    );
    TOOLTIP_HWND.store(tip_hwnd.0 as isize, Ordering::Release);
    *LAST_TOOLTIP_TEXT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(windows)]
pub fn is_cursor_over_strip() -> bool {
    let raw = STRIP_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return false;
    }
    let hwnd = HWND(raw as *mut c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() || !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        let mut pt = POINT::default();
        let mut rect = windows::Win32::Foundation::RECT::default();
        if GetCursorPos(&mut pt).is_err() || GetWindowRect(hwnd, &mut rect).is_err() {
            return false;
        }
        pt.x >= rect.left && pt.x < rect.right && pt.y >= rect.top && pt.y < rect.bottom
    }
}

#[cfg(windows)]
fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let clean = hex.trim_start_matches('#');
    if clean.len() == 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(96);
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(205);
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(255);
        return (r, g, b);
    }
    (96, 205, 255)
}

#[cfg(windows)]
const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[cfg(windows)]
unsafe fn draw_provider_icon(
    g: *mut GpGraphics,
    id: ProviderId,
    x: f32,
    y: f32,
    s: f32,
    color: u32,
) {
    let polys = match id {
        ProviderId::ClaudeCode => CLAUDE_POLYS,
        ProviderId::Antigravity => ANTIGRAVITY_POLYS,
        ProviderId::CodexCli => CODEX_POLYS,
        ProviderId::GeminiCli => GEMINI_POLYS,
        ProviderId::Cursor => CURSOR_POLYS,
        ProviderId::Ollama => OLLAMA_POLYS,
    };

    let mut path: *mut GpPath = std::ptr::null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path).0 != 0 || path.is_null() {
        return;
    }

    let icon_size = 14.0 * s;
    for poly in polys {
        let pts: Vec<PointF> = poly
            .iter()
            .map(|(nx, ny)| PointF {
                X: x + nx * icon_size,
                Y: y + ny * icon_size,
            })
            .collect();
        if pts.len() >= 3 {
            let _ = GdipAddPathPolygon(path, pts.as_ptr(), pts.len() as i32);
        }
    }

    let mut brush: *mut GpSolidFill = std::ptr::null_mut();
    if GdipCreateSolidFill(color, &mut brush).0 == 0 && !brush.is_null() {
        let _ = GdipFillPath(g, brush.cast(), path);
        let _ = GdipDeleteBrush(brush.cast());
    }
    let _ = GdipDeletePath(path);
}

#[cfg(windows)]
struct StripDrawStyle {
    height: f32,
    scale: f32,
    phase: f32,
    text_color: u32,
    accent_rgb: (u8, u8, u8),
    accent_color: u32,
    accent_muted_color: u32,
    track_color: u32,
    attention_color: u32,
    warning_rgb: (u8, u8, u8),
    warning_color: u32,
    warning_muted_color: u32,
    danger_rgb: (u8, u8, u8),
    danger_color: u32,
    danger_muted_color: u32,
    font: *const GpFont,
    fmt: *const GpStringFormat,
}

#[cfg(windows)]
struct CachedStripText {
    scale_bits: u32,
    family: *mut GpFontFamily,
    font: *mut GpFont,
    fmt: *mut GpStringFormat,
}

#[cfg(windows)]
struct CachedStripSurface {
    width: i32,
    height: i32,
    mem_dc: HDC,
    hbmp: HBITMAP,
    old_bmp: HGDIOBJ,
    gp_bmp: *mut GpBitmap,
    gp_graphics: *mut GpGraphics,
}

#[cfg(windows)]
impl CachedStripSurface {
    unsafe fn drop_resources(&mut self) {
        if !self.gp_graphics.is_null() {
            let _ = GdipDeleteGraphics(self.gp_graphics);
            self.gp_graphics = std::ptr::null_mut();
        }
        if !self.gp_bmp.is_null() {
            let _ = GdipDisposeImage(self.gp_bmp.cast::<GpImage>());
            self.gp_bmp = std::ptr::null_mut();
        }
        if !self.mem_dc.is_invalid() {
            if !self.old_bmp.is_invalid() {
                SelectObject(self.mem_dc, self.old_bmp);
                self.old_bmp = HGDIOBJ::default();
            }
            if !self.hbmp.is_invalid() {
                let _ = DeleteObject(self.hbmp.into());
                self.hbmp = HBITMAP::default();
            }
            let _ = DeleteDC(self.mem_dc);
            self.mem_dc = HDC::default();
        }
    }
}

#[cfg(windows)]
std::thread_local! {
    static STRIP_TEXT_CACHE: std::cell::RefCell<Option<CachedStripText>> =
        const { std::cell::RefCell::new(None) };
    static STRIP_SURFACE_CACHE: std::cell::RefCell<Option<CachedStripSurface>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(windows)]
unsafe fn release_cached_surface() {
    STRIP_SURFACE_CACHE.with(|cell| {
        if let Some(mut surface) = cell.borrow_mut().take() {
            surface.drop_resources();
        }
    });
}

#[cfg(windows)]
unsafe fn borrow_cached_text(scale: f32) -> (*const GpFont, *const GpStringFormat) {
    let bits = scale.to_bits();
    STRIP_TEXT_CACHE.with(|cell| {
        let mut slot = cell.borrow_mut();
        let needs_init = slot.as_ref().is_none_or(|c| c.scale_bits != bits);
        if needs_init {
            if let Some(old) = slot.take() {
                if !old.font.is_null() {
                    let _ = GdipDeleteFont(old.font);
                }
                if !old.fmt.is_null() {
                    let _ = GdipDeleteStringFormat(old.fmt);
                }
                if !old.family.is_null() {
                    let _ = GdipDeleteFontFamily(old.family);
                }
            }
            let mut family: *mut GpFontFamily = std::ptr::null_mut();
            let fam_res = GdipCreateFontFamilyFromName(
                w!("Segoe UI Variable Text"),
                std::ptr::null_mut(),
                &mut family,
            );
            if fam_res.0 != 0 || family.is_null() {
                let _ =
                    GdipCreateFontFamilyFromName(w!("Segoe UI"), std::ptr::null_mut(), &mut family);
            }
            let mut font: *mut GpFont = std::ptr::null_mut();
            if !family.is_null() {
                let _ = GdipCreateFont(family, 12.0 * scale, FontStyleBold.0, UnitPixel, &mut font);
            }
            let mut fmt: *mut GpStringFormat = std::ptr::null_mut();
            if GdipStringFormatGetGenericTypographic(&mut fmt).0 == 0 && !fmt.is_null() {
                let _ = GdipSetStringFormatAlign(fmt, StringAlignmentNear);
                let _ = GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
            }
            *slot = Some(CachedStripText {
                scale_bits: bits,
                family,
                font,
                fmt,
            });
        }
        let cached = slot.as_ref().unwrap();
        (cached.font.cast_const(), cached.fmt.cast_const())
    })
}

#[cfg(windows)]
unsafe fn release_cached_text() {
    STRIP_TEXT_CACHE.with(|cell| {
        if let Some(old) = cell.borrow_mut().take() {
            if !old.font.is_null() {
                let _ = GdipDeleteFont(old.font);
            }
            if !old.fmt.is_null() {
                let _ = GdipDeleteStringFormat(old.fmt);
            }
            if !old.family.is_null() {
                let _ = GdipDeleteFontFamily(old.family);
            }
        }
    });
}

#[cfg(windows)]
unsafe fn draw_empty_slot(g: *mut GpGraphics, slot_w: f32, style: &StripDrawStyle) {
    let s = style.scale;
    let pad_x = if slot_w < 60.0 * s { 4.0 * s } else { 8.0 * s };
    let top_y = ((style.height - 24.0 * s) / 2.0).max(2.0 * s);

    // Muted QuotaPulse diamond icon matching active slot proportions.
    let cx = pad_x + 7.5 * s;
    let cy = top_y + 7.0 * s;
    let r = 5.5 * s;
    let mut pen: *mut GpPen = std::ptr::null_mut();
    if GdipCreatePen1(style.track_color, 1.35 * s, UnitPixel, &mut pen).0 == 0 && !pen.is_null() {
        let _ = GdipDrawLine(g, pen, cx, cy - r, cx + r, cy);
        let _ = GdipDrawLine(g, pen, cx + r, cy, cx, cy + r);
        let _ = GdipDrawLine(g, pen, cx, cy + r, cx - r, cy);
        let _ = GdipDrawLine(g, pen, cx - r, cy, cx, cy - r);
        let _ = GdipDeletePen(pen);
    }

    let wide: Vec<u16> = "--".encode_utf16().collect();
    let mut text_brush: *mut GpSolidFill = std::ptr::null_mut();
    if GdipCreateSolidFill(style.text_color, &mut text_brush).0 == 0 && !text_brush.is_null() {
        let rect = RectF {
            X: pad_x + 19.0 * s,
            Y: top_y - 0.5 * s,
            Width: (slot_w - pad_x * 2.0 - 18.0 * s).max(16.0 * s),
            Height: 16.0 * s,
        };
        let _ = GdipDrawString(
            g,
            PCWSTR(wide.as_ptr()),
            wide.len() as i32,
            style.font,
            &rect,
            style.fmt,
            text_brush.cast(),
        );
        let _ = GdipDeleteBrush(text_brush.cast());
    }

    let bar_x = pad_x;
    let bar_w = (slot_w - pad_x * 2.0).max(12.0 * s);
    let bar1_y = top_y + 17.5 * s;
    let bar1_h = (2.5 * s).max(2.0);
    let bar2_y = bar1_y + bar1_h + (1.5 * s).max(1.0);
    let bar2_h = (1.5 * s).max(1.0);

    let mut track_brush: *mut GpSolidFill = std::ptr::null_mut();
    if GdipCreateSolidFill(style.track_color, &mut track_brush).0 == 0 && !track_brush.is_null() {
        let _ = GdipFillRectangle(g, track_brush.cast(), bar_x, bar1_y, bar_w, bar1_h);
        let _ = GdipFillRectangle(g, track_brush.cast(), bar_x, bar2_y, bar_w, bar2_h);
        let _ = GdipDeleteBrush(track_brush.cast());
    }
}

#[cfg(windows)]
unsafe fn draw_slot(
    g: *mut GpGraphics,
    provider: &ProviderSnapshot,
    slot_x: f32,
    slot_y: f32,
    slot_w: f32,
    slot_h: f32,
    style: &StripDrawStyle,
) {
    let s = style.scale;
    let pad_x = if slot_w < 60.0 * s { 4.0 * s } else { 8.0 * s };
    let top_y = slot_y + ((slot_h - 24.0 * s) / 2.0).max(2.0 * s);

    let slot_sev = provider_quota_severity(provider);
    let p5_sev = quota_severity_for_percent(provider.primary_percent);
    let p7_sev = quota_severity_for_percent(provider.weekly_percent);
    let wave = ((style.phase * std::f32::consts::TAU).sin() * 0.5 + 0.5).clamp(0.0, 1.0);

    let icon_color = if slot_sev == QuotaSeverity::Exhausted {
        (style.text_color & 0x00FF_FFFF) | (195u32 << 24)
    } else {
        style.text_color
    };
    draw_provider_icon(g, provider.id, slot_x + pad_x, top_y, s, icon_color);

    if slot_sev == QuotaSeverity::Exhausted {
        // Calm breathing coral-red halo around the icon to signal an exhausted quota until reset.
        let alpha = (65.0 + 125.0 * wave) as u8;
        let (dr, dg, db) = style.danger_rgb;
        let ring_col = argb(alpha, dr, dg, db);
        let mut ring_pen: *mut GpPen = std::ptr::null_mut();
        if GdipCreatePen1(ring_col, 1.25 * s, UnitPixel, &mut ring_pen).0 == 0
            && !ring_pen.is_null()
        {
            let pad = 2.0 * s;
            let _ = GdipDrawEllipse(
                g,
                ring_pen,
                slot_x + pad_x - pad,
                top_y - pad,
                14.0 * s + pad * 2.0,
                14.0 * s + pad * 2.0,
            );
            let _ = GdipDeletePen(ring_pen);
        }
    }

    match provider.attention {
        AgentAttentionState::NeedsInput => {
            let mut dot_brush: *mut GpSolidFill = std::ptr::null_mut();
            if GdipCreateSolidFill(style.attention_color, &mut dot_brush).0 == 0
                && !dot_brush.is_null()
            {
                let _ = GdipFillEllipse(
                    g,
                    dot_brush.cast(),
                    slot_x + pad_x + 11.5 * s,
                    top_y - 1.0 * s,
                    5.0 * s,
                    5.0 * s,
                );
                let _ = GdipDeleteBrush(dot_brush.cast());
            }
        }
        AgentAttentionState::Working => {
            // Smooth breathing accent dot while the AI agent is actively generating.
            let alpha = (95.0 + 160.0 * wave) as u8;
            let (ar, ag, ab) = style.accent_rgb;
            let dot_col = argb(alpha, ar, ag, ab);
            let mut dot_brush: *mut GpSolidFill = std::ptr::null_mut();
            if GdipCreateSolidFill(dot_col, &mut dot_brush).0 == 0 && !dot_brush.is_null() {
                let _ = GdipFillEllipse(
                    g,
                    dot_brush.cast(),
                    slot_x + pad_x + 11.5 * s,
                    top_y - 1.0 * s,
                    4.5 * s,
                    4.5 * s,
                );
                let _ = GdipDeleteBrush(dot_brush.cast());
            }
        }
        AgentAttentionState::Idle => {}
    }

    let pct_text = match provider.primary_percent {
        Some(v) => format!("{}%", v.clamp(0.0, 100.0).round() as i32),
        None => "--".to_string(),
    };
    let pct_color = match slot_sev {
        QuotaSeverity::Exhausted => style.danger_color,
        QuotaSeverity::Warning => style.warning_color,
        QuotaSeverity::Normal => style.text_color,
    };
    let wide: Vec<u16> = pct_text.encode_utf16().collect();
    let mut text_brush: *mut GpSolidFill = std::ptr::null_mut();
    if GdipCreateSolidFill(pct_color, &mut text_brush).0 == 0 && !text_brush.is_null() {
        let rect = RectF {
            X: slot_x + pad_x + 19.0 * s,
            Y: top_y - 0.5 * s,
            Width: slot_w - pad_x * 2.0 - 18.0 * s,
            Height: 16.0 * s,
        };
        let _ = GdipDrawString(
            g,
            PCWSTR(wide.as_ptr()),
            wide.len() as i32,
            style.font,
            &rect,
            style.fmt,
            text_brush.cast(),
        );
        let _ = GdipDeleteBrush(text_brush.cast());
    }

    // Dual-stacked micro-bars directly beneath the icon & percentage with zero background container.
    let bar_x = slot_x + pad_x;
    let bar_w = (slot_w - pad_x * 2.0).max(12.0 * s);
    let bar1_y = top_y + 17.5 * s;
    let bar1_h = (2.5 * s).max(2.0);
    let bar2_y = bar1_y + bar1_h + (1.5 * s).max(1.0);
    let bar2_h = (1.5 * s).max(1.0);

    let mut track_brush: *mut GpSolidFill = std::ptr::null_mut();
    if GdipCreateSolidFill(style.track_color, &mut track_brush).0 == 0 && !track_brush.is_null() {
        let _ = GdipFillRectangle(g, track_brush.cast(), bar_x, bar1_y, bar_w, bar1_h);
        let _ = GdipFillRectangle(g, track_brush.cast(), bar_x, bar2_y, bar_w, bar2_h);
        let _ = GdipDeleteBrush(track_brush.cast());
    }

    if let Some(p5) = provider.primary_percent {
        let fill_w = bar_w * ((p5.clamp(0.0, 100.0) as f32) / 100.0);
        if fill_w > 0.5 {
            let bar1_col = match p5_sev {
                QuotaSeverity::Exhausted => {
                    let (dr, dg, db) = style.danger_rgb;
                    argb((175.0 + 80.0 * wave) as u8, dr, dg, db)
                }
                QuotaSeverity::Warning => style.warning_color,
                QuotaSeverity::Normal => style.accent_color,
            };
            let mut b: *mut GpSolidFill = std::ptr::null_mut();
            if GdipCreateSolidFill(bar1_col, &mut b).0 == 0 && !b.is_null() {
                let _ = GdipFillRectangle(g, b.cast(), bar_x, bar1_y, fill_w, bar1_h);
                let _ = GdipDeleteBrush(b.cast());
            }
            if p5_sev == QuotaSeverity::Warning
                && provider.attention != AgentAttentionState::Working
            {
                // Soft warm pulse overlay when 5h quota approaches limit (>= 80%).
                let (wr, wg, wb) = style.warning_rgb;
                let glow_col = argb(
                    (55.0 + 115.0 * wave) as u8,
                    wr.saturating_add(30),
                    wg.saturating_add(45),
                    wb.saturating_add(60),
                );
                let mut gb: *mut GpSolidFill = std::ptr::null_mut();
                if GdipCreateSolidFill(glow_col, &mut gb).0 == 0 && !gb.is_null() {
                    let _ = GdipFillRectangle(g, gb.cast(), bar_x, bar1_y, fill_w, bar1_h);
                    let _ = GdipDeleteBrush(gb.cast());
                }
            }
        }
    }

    if provider.attention == AgentAttentionState::Working {
        // Subtle sweeping luminous pulse across the 5h track while the agent is actively working.
        let pulse_w = (bar_w * 0.28).max(8.0 * s);
        let travel = bar_w - pulse_w;
        let pulse_x = bar_x + travel * style.phase;
        let pulse_col = argb(210, 225, 246, 255);
        let mut pb: *mut GpSolidFill = std::ptr::null_mut();
        if GdipCreateSolidFill(pulse_col, &mut pb).0 == 0 && !pb.is_null() {
            let _ = GdipFillRectangle(g, pb.cast(), pulse_x, bar1_y, pulse_w, bar1_h);
            let _ = GdipDeleteBrush(pb.cast());
        }
    }

    if let Some(p7) = provider.weekly_percent {
        let fill_w = bar_w * ((p7.clamp(0.0, 100.0) as f32) / 100.0);
        if fill_w > 0.5 {
            let bar2_col = match p7_sev {
                QuotaSeverity::Exhausted => style.danger_muted_color,
                QuotaSeverity::Warning => style.warning_muted_color,
                QuotaSeverity::Normal => style.accent_muted_color,
            };
            let mut b: *mut GpSolidFill = std::ptr::null_mut();
            if GdipCreateSolidFill(bar2_col, &mut b).0 == 0 && !b.is_null() {
                let _ = GdipFillRectangle(g, b.cast(), bar_x, bar2_y, fill_w, bar2_h);
                let _ = GdipDeleteBrush(b.cast());
            }
        }
    }
}

#[cfg(windows)]
unsafe fn draw_activity_slot(
    g: *mut GpGraphics,
    provider: &ProviderSnapshot,
    slot_x: f32,
    slot_y: f32,
    slot_w: f32,
    slot_h: f32,
    style: &StripDrawStyle,
) {
    let s = style.scale;
    let icon_size = 14.0 * s;
    let ix = slot_x + (slot_w - icon_size) * 0.5;
    let iy = slot_y + (slot_h - icon_size) * 0.5;

    let icon_color = match provider.attention {
        AgentAttentionState::Idle => (style.text_color & 0x00FF_FFFF) | (145u32 << 24),
        AgentAttentionState::Working | AgentAttentionState::NeedsInput => style.text_color,
    };
    draw_provider_icon(g, provider.id, ix, iy, s, icon_color);

    match provider.attention {
        AgentAttentionState::Working => {
            let wave = ((style.phase * std::f32::consts::TAU).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            let alpha = (85.0 + 155.0 * wave) as u8;
            let (ar, ag, ab) = style.accent_rgb;
            let ring_col = argb(alpha, ar, ag, ab);
            let mut ring_pen: *mut GpPen = std::ptr::null_mut();
            if GdipCreatePen1(ring_col, 1.4 * s, UnitPixel, &mut ring_pen).0 == 0
                && !ring_pen.is_null()
            {
                let pad = 3.5 * s;
                let _ = GdipDrawEllipse(
                    g,
                    ring_pen,
                    ix - pad,
                    iy - pad,
                    icon_size + pad * 2.0,
                    icon_size + pad * 2.0,
                );
                let _ = GdipDeletePen(ring_pen);
            }
        }
        AgentAttentionState::NeedsInput => {
            let mut dot_brush: *mut GpSolidFill = std::ptr::null_mut();
            if GdipCreateSolidFill(style.attention_color, &mut dot_brush).0 == 0
                && !dot_brush.is_null()
            {
                let _ = GdipFillEllipse(
                    g,
                    dot_brush.cast(),
                    ix + icon_size - 2.0 * s,
                    iy - 1.5 * s,
                    5.0 * s,
                    5.0 * s,
                );
                let _ = GdipDeleteBrush(dot_brush.cast());
            }
        }
        AgentAttentionState::Idle => {}
    }
}

#[cfg(windows)]
unsafe fn attach_to_tray(hwnd: HWND, tray_hwnd: HWND) {
    if tray_hwnd.0.is_null() {
        return;
    }
    if GetParent(hwnd).ok() != Some(tray_hwnd) {
        let child_style = (WS_CHILD.0 | WS_VISIBLE.0 | WS_CLIPSIBLINGS.0) as isize;
        let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, child_style);
        let _ = SetParent(hwnd, Some(tray_hwnd));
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
}

#[cfg(windows)]
unsafe fn read_taskbar_is_dark(fallback: bool) -> bool {
    let mut value: u32 = u32::from(!fallback);
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = RegGetValueW(
        HKEY_CURRENT_USER,
        w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
        w!("SystemUsesLightTheme"),
        RRF_RT_REG_DWORD,
        None,
        Some((&mut value as *mut u32).cast::<c_void>()),
        Some(&mut size),
    );
    if status.is_ok() {
        value == 0
    } else {
        fallback
    }
}

/// Static frames identical to the last drawn one can be skipped; animation ticks never are.
fn should_skip_render<T: PartialEq>(
    last: Option<&T>,
    next: &T,
    anim_tick: bool,
    any_working: bool,
) -> bool {
    !anim_tick && !any_working && last == Some(next)
}

/// Recreates the taskbar child strip when missing, reparented to a new `Shell_TrayWnd`,
/// or when the Windows 11 XAML `DesktopWindowContentBridge` initializes after logon.
fn should_recreate_strip(
    strip_valid: bool,
    attached_tray: isize,
    current_tray: isize,
    prev_bridge_present: bool,
    current_bridge_present: bool,
) -> bool {
    if !strip_valid {
        return true;
    }
    if attached_tray != 0 && current_tray != 0 && attached_tray != current_tray {
        return true;
    }
    !prev_bridge_present && current_bridge_present
}

#[cfg(windows)]
unsafe fn has_xaml_content_bridge(tray_hwnd: HWND) -> bool {
    FindWindowExW(
        Some(tray_hwnd),
        None,
        w!("Windows.UI.Composition.DesktopWindowContentBridge"),
        PCWSTR::null(),
    )
    .is_ok()
}

#[cfg(windows)]
unsafe fn is_taskbar_ready(tray_hwnd: HWND) -> bool {
    IsWindowVisible(tray_hwnd).as_bool()
        && FindWindowExW(Some(tray_hwnd), None, w!("TrayNotifyWnd"), PCWSTR::null()).is_ok()
}

#[cfg(windows)]
fn request_strip_recreate(force: bool) {
    let now_ms = chrono::Utc::now().timestamp_millis();
    let prev = LAST_RECREATE_EPOCH_MS.load(Ordering::Acquire);
    if now_ms - prev < 3_000 {
        return;
    }
    LAST_RECREATE_EPOCH_MS.store(now_ms, Ordering::Release);
    let tid = STRIP_THREAD_ID.load(Ordering::Acquire);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_APP_RECREATE, WPARAM(usize::from(force)), LPARAM(0));
        }
    }
}

#[cfg(windows)]
unsafe fn render_layered_strip(hwnd: HWND, payload: &StripPayload, anim_tick: bool) {
    if payload.fullscreen {
        *LAST_RENDER_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if ANIM_ACTIVE.swap(false, Ordering::AcqRel) {
            let _ = KillTimer(Some(hwnd), ANIM_TIMER_ID);
        }
        let _ = ShowWindow(hwnd, SW_HIDE);
        return;
    }

    let any_animated = has_animated_slot(&payload.snapshot.providers);
    if any_animated && !ANIM_ACTIVE.swap(true, Ordering::AcqRel) {
        let _ = SetTimer(Some(hwnd), ANIM_TIMER_ID, ANIM_FRAME_MS, None);
    } else if !any_animated && ANIM_ACTIVE.swap(false, Ordering::AcqRel) {
        let _ = KillTimer(Some(hwnd), ANIM_TIMER_ID);
    }

    let target_parent = HWND(payload.tray_hwnd_raw as *mut c_void);
    attach_to_tray(hwnd, target_parent);

    let taskbar_is_dark = read_taskbar_is_dark(payload.snapshot.theme.is_dark);
    let pending_cache_key = if !anim_tick && !any_animated {
        let last_guard = LAST_RENDER_STATE.lock().unwrap_or_else(|e| e.into_inner());
        let next_key = StripRenderKey::from_payload(payload, taskbar_is_dark);
        if should_skip_render(last_guard.as_ref(), &next_key, anim_tick, any_animated) {
            return;
        }
        Some(next_key)
    } else {
        None
    };

    let w = payload.rect.width.max(1);
    let h = payload.rect.height.max(1);
    let s = payload.scale.max(0.5) as f32;
    let phase = (ANIM_PHASE.load(Ordering::Relaxed) % ANIM_STEPS) as f32 / (ANIM_STEPS as f32);

    let rect_changed = {
        let mut guard = LAST_STRIP_RECT.lock().unwrap_or_else(|e| e.into_inner());
        if *guard == Some(payload.rect) {
            false
        } else {
            *guard = Some(payload.rect);
            true
        }
    };
    if rect_changed || !IsWindowVisible(hwnd).as_bool() {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOP),
            payload.rect.x,
            payload.rect.y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }

    let ulw_res = STRIP_SURFACE_CACHE.with(|cell| {
        let mut slot = cell.borrow_mut();
        let needs_alloc = slot
            .as_ref()
            .is_none_or(|surf| surf.width != w || surf.height != h);
        if needs_alloc {
            if let Some(mut old) = slot.take() {
                old.drop_resources();
            }
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            if mem_dc.is_invalid() {
                ReleaseDC(None, screen_dc);
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(hbmp) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(mem_dc);
                ReleaseDC(None, screen_dc);
                return None;
            };
            let old_bmp = SelectObject(mem_dc, hbmp.into());
            ReleaseDC(None, screen_dc);

            let mut gp_bmp: *mut GpBitmap = std::ptr::null_mut();
            if GdipCreateBitmapFromScan0(
                w,
                h,
                w * 4,
                PIXEL_FORMAT_32BPP_PARGB,
                Some(bits.cast::<u8>()),
                &mut gp_bmp,
            )
            .0 != 0
                || gp_bmp.is_null()
            {
                SelectObject(mem_dc, old_bmp);
                let _ = DeleteObject(hbmp.into());
                let _ = DeleteDC(mem_dc);
                return None;
            }
            let mut gp_graphics: *mut GpGraphics = std::ptr::null_mut();
            if GdipGetImageGraphicsContext(gp_bmp.cast::<GpImage>(), &mut gp_graphics).0 != 0
                || gp_graphics.is_null()
            {
                let _ = GdipDisposeImage(gp_bmp.cast::<GpImage>());
                SelectObject(mem_dc, old_bmp);
                let _ = DeleteObject(hbmp.into());
                let _ = DeleteDC(mem_dc);
                return None;
            }
            let _ = GdipSetSmoothingMode(gp_graphics, SmoothingModeAntiAlias);
            let _ = GdipSetTextRenderingHint(gp_graphics, TextRenderingHintAntiAlias);
            *slot = Some(CachedStripSurface {
                width: w,
                height: h,
                mem_dc,
                hbmp,
                old_bmp,
                gp_bmp,
                gp_graphics,
            });
        }

        let surf = slot.as_ref()?;
        let g = surf.gp_graphics;
        // Alpha = 1 (0.4%) keeps the strip completely transparent while catching clicks across gaps.
        let _ = GdipGraphicsClear(g, 0x0100_0000);

        let is_dark = taskbar_is_dark;
        let accent_rgb = parse_hex_rgb(&payload.snapshot.theme.accent_hex);
        let (ar, ag, ab) = accent_rgb;
        let text_col = if is_dark {
            argb(244, 255, 255, 255)
        } else {
            argb(235, 15, 23, 42)
        };
        let divider_col = if is_dark {
            argb(38, 255, 255, 255)
        } else {
            argb(36, 15, 23, 42)
        };
        let track_col = if is_dark {
            argb(46, 255, 255, 255)
        } else {
            argb(40, 15, 23, 42)
        };
        let accent_col = argb(255, ar, ag, ab);
        let accent_muted_col = argb(135, ar, ag, ab);
        let warning_rgb = if is_dark {
            (245, 158, 11)
        } else {
            (217, 119, 6)
        };
        let danger_rgb = if is_dark {
            (239, 68, 68)
        } else {
            (220, 38, 38)
        };
        let attention_col = argb(255, warning_rgb.0, warning_rgb.1, warning_rgb.2);
        let warning_col = attention_col;
        let warning_muted_col = argb(190, warning_rgb.0, warning_rgb.1, warning_rgb.2);
        let danger_col = argb(255, danger_rgb.0, danger_rgb.1, danger_rgb.2);
        let danger_muted_col = argb(205, danger_rgb.0, danger_rgb.1, danger_rgb.2);

        let (font, fmt) = borrow_cached_text(s);

        let slots: Vec<SlotKind> = payload
            .snapshot
            .providers
            .iter()
            .map(SlotKind::from_provider)
            .collect();

        let draw_style = StripDrawStyle {
            height: h as f32,
            scale: s,
            phase,
            text_color: text_col,
            accent_rgb,
            accent_color: accent_col,
            accent_muted_color: accent_muted_col,
            track_color: track_col,
            attention_color: attention_col,
            warning_rgb,
            warning_color: warning_col,
            warning_muted_color: warning_muted_col,
            danger_rgb,
            danger_color: danger_col,
            danger_muted_color: danger_muted_col,
            font,
            fmt,
        };

        if payload.snapshot.providers.is_empty() {
            draw_empty_slot(g, w as f32, &draw_style);
        } else if payload.vertical {
            let heights = slot_heights(&slots, payload.scale);
            let mut sy = 4.0 * s;
            for (idx, provider) in payload.snapshot.providers.iter().enumerate() {
                let sh = heights.get(idx).copied().unwrap_or(36.0 * s);
                if idx > 0 {
                    let mut div_pen: *mut GpPen = std::ptr::null_mut();
                    if GdipCreatePen1(divider_col, 1.0, UnitPixel, &mut div_pen).0 == 0
                        && !div_pen.is_null()
                    {
                        let _ = GdipDrawLine(g, div_pen, 6.0 * s, sy, (w as f32) - 6.0 * s, sy);
                        let _ = GdipDeletePen(div_pen);
                    }
                }
                match provider.display_mode {
                    DisplayMode::Quota => {
                        draw_slot(g, provider, 0.0, sy, w as f32, sh, &draw_style)
                    }
                    DisplayMode::Activity => {
                        draw_activity_slot(g, provider, 0.0, sy, w as f32, sh, &draw_style)
                    }
                }
                sy += sh;
            }
        } else {
            let widths = slot_widths(&slots, payload.scale);
            let mut sx = 6.0 * s;
            for (idx, provider) in payload.snapshot.providers.iter().enumerate() {
                let sw = widths.get(idx).copied().unwrap_or(74.0 * s);
                if idx > 0 {
                    let mut div_pen: *mut GpPen = std::ptr::null_mut();
                    if GdipCreatePen1(divider_col, 1.0, UnitPixel, &mut div_pen).0 == 0
                        && !div_pen.is_null()
                    {
                        let _ = GdipDrawLine(g, div_pen, sx, 6.0 * s, sx, (h as f32) - 6.0 * s);
                        let _ = GdipDeletePen(div_pen);
                    }
                }
                match provider.display_mode {
                    DisplayMode::Quota => {
                        draw_slot(g, provider, sx, 0.0, sw, h as f32, &draw_style)
                    }
                    DisplayMode::Activity => {
                        draw_activity_slot(g, provider, sx, 0.0, sw, h as f32, &draw_style)
                    }
                }
                sx += sw;
            }
        }

        let sz = SIZE { cx: w, cy: h };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        let _ = GdiFlush();
        Some(UpdateLayeredWindow(
            hwnd,
            None,
            None,
            Some(&sz),
            Some(surf.mem_dc),
            Some(&pt_src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        ))
    });

    match ulw_res {
        Some(Ok(())) => {
            if let Some(key) = pending_cache_key {
                *LAST_RENDER_STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(key);
            }
        }
        Some(Err(_)) => {
            *LAST_RENDER_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *LAST_STRIP_RECT.lock().unwrap_or_else(|e| e.into_inner()) = None;
            request_strip_recreate(true);
        }
        None => {
            *LAST_RENDER_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }
}

#[cfg(windows)]
fn clone_latest_payload() -> Option<Arc<StripPayload>> {
    LATEST_PAYLOAD
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

#[cfg(windows)]
unsafe extern "system" fn strip_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONUP | WM_APP_ACTIVATE_FLYOUT => {
            if let Ok(guard) = CALLBACKS.lock() {
                if let Some(cb) = guard.as_ref() {
                    (cb.on_click)();
                }
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == ANIM_TIMER_ID => {
            ANIM_PHASE.fetch_add(1, Ordering::Relaxed);
            if let Some(payload) = clone_latest_payload() {
                render_layered_strip(hwnd, &payload, true);
            }
            LRESULT(0)
        }
        WM_APP_RENDER => {
            if let Some(payload) = clone_latest_payload() {
                update_strip_tooltip(hwnd, &payload);
                render_layered_strip(hwnd, &payload, false);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(windows)]
unsafe extern "system" fn taskbar_watch_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let created_msg = WM_TASKBAR_CREATED.load(Ordering::Acquire);
    if created_msg != 0 && msg == created_msg {
        request_strip_recreate(true);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
unsafe fn destroy_existing_strip() {
    let tip_raw = TOOLTIP_HWND.swap(0, Ordering::AcqRel);
    if tip_raw != 0 {
        let tip = HWND(tip_raw as *mut c_void);
        if IsWindow(Some(tip)).as_bool() {
            let _ = DestroyWindow(tip);
        }
    }
    let prev_raw = STRIP_HWND.swap(0, Ordering::AcqRel);
    if prev_raw != 0 {
        let prev = HWND(prev_raw as *mut c_void);
        if IsWindow(Some(prev)).as_bool() {
            let _ = KillTimer(Some(prev), ANIM_TIMER_ID);
            let _ = DestroyWindow(prev);
        }
    }
    ATTACHED_TRAY_HWND.store(0, Ordering::Release);
    ANIM_ACTIVE.store(false, Ordering::Release);
    *LAST_RENDER_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *LAST_STRIP_RECT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *LAST_TOOLTIP_TEXT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    release_cached_surface();
}

#[cfg(windows)]
unsafe fn create_and_attach_strip(
    hinstance: windows::Win32::Foundation::HINSTANCE,
) -> Option<HWND> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    let (tray_hwnd, taskbar_rect, scale) = query_taskbar_info()?;
    destroy_existing_strip();

    let rect = compute_pill_local_rect(taskbar_rect.height, 1, scale);
    let class_name: Vec<u16> = OsStr::new(TASKBAR_STRIP_CLASS)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let child_style = WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS;
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_NOACTIVATE,
        PCWSTR(class_name.as_ptr()),
        w!("QuotaPulse Strip"),
        child_style,
        rect.x,
        rect.y,
        rect.width,
        rect.height,
        Some(tray_hwnd),
        None,
        Some(hinstance),
        None,
    )
    .or_else(|_| {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE,
            PCWSTR(class_name.as_ptr()),
            w!("QuotaPulse Strip"),
            WS_POPUP,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            None,
            None,
            Some(hinstance),
            None,
        )
    })
    .ok()?;

    if hwnd.0.is_null() {
        return None;
    }

    attach_to_tray(hwnd, tray_hwnd);
    let _ = SetWindowPos(
        hwnd,
        Some(HWND_TOP),
        rect.x,
        rect.y,
        rect.width,
        rect.height,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );

    ATTACHED_TRAY_HWND.store(tray_hwnd.0 as isize, Ordering::Release);
    LAST_BRIDGE_PRESENT.store(has_xaml_content_bridge(tray_hwnd), Ordering::Release);
    STRIP_HWND.store(hwnd.0 as isize, Ordering::Release);
    create_strip_tooltip(hwnd, hinstance);
    let _ = PostMessageW(Some(hwnd), WM_APP_RENDER, WPARAM(0), LPARAM(0));
    Some(hwnd)
}

/// Spawns the dedicated Win32 layered taskbar strip child thread attached to `Shell_TrayWnd`.
#[cfg(windows)]
pub fn start_taskbar_strip(callbacks: StripCallbacks) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    {
        let mut guard = CALLBACKS.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(callbacks);
    }

    std::thread::spawn(|| unsafe {
        STRIP_THREAD_ID.store(GetCurrentThreadId(), Ordering::Release);
        WM_TASKBAR_CREATED.store(
            RegisterWindowMessageW(w!("TaskbarCreated")),
            Ordering::Release,
        );

        let mut gdip_token: usize = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        let _ = GdiplusStartup(&mut gdip_token, &input, std::ptr::null_mut());

        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class_name: Vec<u16> = OsStr::new(TASKBAR_STRIP_CLASS)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(strip_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let watch_class_name: Vec<u16> = OsStr::new(TASKBAR_WATCH_CLASS)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let watch_wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(taskbar_watch_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(watch_class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&watch_wc);
        let watch_hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            PCWSTR(watch_class_name.as_ptr()),
            w!("QuotaPulse Taskbar Watch"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .ok();

        for attempt in 0..12u32 {
            let ready = query_taskbar_info()
                .is_some_and(|(tray, _, _)| is_taskbar_ready(tray) || attempt >= 11);
            if ready && create_and_attach_strip(hinstance.into()).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_APP_RECREATE {
                let force = msg.wParam.0 != 0;
                let current_raw = STRIP_HWND.load(Ordering::Acquire);
                let valid =
                    current_raw != 0 && IsWindow(Some(HWND(current_raw as *mut c_void))).as_bool();
                if force || !valid {
                    let _ = create_and_attach_strip(hinstance.into());
                }
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        destroy_existing_strip();
        if let Some(wh) = watch_hwnd {
            if IsWindow(Some(wh)).as_bool() {
                let _ = DestroyWindow(wh);
            }
        }
        release_cached_surface();
        release_cached_text();
        let _ = UnregisterClassW(PCWSTR(watch_class_name.as_ptr()), Some(hinstance.into()));
        let _ = UnregisterClassW(PCWSTR(class_name.as_ptr()), Some(hinstance.into()));
        GdiplusShutdown(gdip_token);
    });
}

#[cfg(not(windows))]
pub fn start_taskbar_strip(_callbacks: StripCallbacks) {}

/// Schedules a redraw/reposition of the transparent native taskbar strip.
#[cfg(windows)]
pub fn update_taskbar_strip(snapshot: &AppSnapshot, flyout_window: Option<&tauri::WebviewWindow>) {
    let fullscreen = is_fullscreen_active();
    if fullscreen {
        if let Some(flyout) = flyout_window {
            let _ = flyout.hide();
        }
    }

    let Some((tray_hwnd, geom)) = query_taskbar_geometry() else {
        return;
    };
    let slots: Vec<SlotKind> = snapshot
        .providers
        .iter()
        .map(SlotKind::from_provider)
        .collect();
    let rect = compute_strip_local_rect(&geom, &slots, snapshot.settings.taskbar_placement);
    let vertical = matches!(geom.edge, TaskbarEdge::Left | TaskbarEdge::Right);

    {
        let mut guard = LATEST_PAYLOAD.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(Arc::new(StripPayload {
            snapshot: snapshot.clone(),
            tray_hwnd_raw: tray_hwnd.0 as isize,
            rect,
            scale: geom.scale,
            fullscreen,
            vertical,
        }));
    }

    let raw_hwnd = STRIP_HWND.load(Ordering::Acquire);
    unsafe {
        let strip_valid = raw_hwnd != 0 && IsWindow(Some(HWND(raw_hwnd as *mut c_void))).as_bool();
        let bridge_present = has_xaml_content_bridge(tray_hwnd);
        let needs_recreate = should_recreate_strip(
            strip_valid,
            ATTACHED_TRAY_HWND.load(Ordering::Acquire),
            tray_hwnd.0 as isize,
            LAST_BRIDGE_PRESENT.load(Ordering::Acquire),
            bridge_present,
        );
        if needs_recreate {
            request_strip_recreate(true);
        } else {
            let _ = PostMessageW(
                Some(HWND(raw_hwnd as *mut c_void)),
                WM_APP_RENDER,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

#[cfg(not(windows))]
pub fn update_taskbar_strip(
    _snapshot: &AppSnapshot,
    _flyout_window: Option<&tauri::WebviewWindow>,
) {
}

#[cfg(test)]
mod render_skip_tests {
    use super::{should_recreate_strip, should_skip_render};

    #[test]
    fn fullscreen_clear_forces_redraw_of_identical_frame() {
        let frame = (1u8, true);
        let mut last: Option<(u8, bool)> = None;

        assert!(!should_skip_render(last.as_ref(), &frame, false, false));
        last = Some(frame);
        assert!(should_skip_render(last.as_ref(), &frame, false, false));

        last = None;
        assert!(!should_skip_render(last.as_ref(), &frame, false, false));
        last = Some(frame);
        assert!(should_skip_render(last.as_ref(), &frame, false, false));
    }

    #[test]
    fn animation_ticks_and_working_state_never_skip() {
        let frame = (1u8, true);
        assert!(!should_recreate_strip(true, 100, 100, true, true));
        assert!(!should_skip_render(Some(&frame), &frame, true, false));
        assert!(!should_skip_render(Some(&frame), &frame, false, true));
    }

    #[test]
    fn recreates_strip_on_invalid_hwnd_tray_change_or_xaml_bridge_appearance() {
        assert!(should_recreate_strip(false, 100, 100, true, true));
        assert!(should_recreate_strip(true, 100, 200, true, true));
        assert!(should_recreate_strip(true, 100, 100, false, true));
        assert!(!should_recreate_strip(true, 100, 100, true, true));
        assert!(!should_recreate_strip(true, 100, 100, false, false));
    }

    #[test]
    fn animation_timer_skips_weekly_only_warning_and_idle_activity() {
        use super::{
            has_animated_slot, AgentAttentionState, DisplayMode, ProviderId, ProviderSnapshot,
        };
        let mk = |mode, attn, p5, p7| ProviderSnapshot {
            id: ProviderId::ClaudeCode,
            name: "Claude".to_string(),
            attention: attn,
            primary_percent: p5,
            weekly_percent: p7,
            windows: vec![],
            data_source: "test".to_string(),
            can_focus_window: false,
            display_mode: mode,
            detail_label: None,
        };
        assert!(!has_animated_slot(&[mk(
            DisplayMode::Quota,
            AgentAttentionState::Idle,
            Some(20.0),
            Some(88.0),
        )]));
        assert!(has_animated_slot(&[mk(
            DisplayMode::Quota,
            AgentAttentionState::Idle,
            Some(85.0),
            Some(30.0),
        )]));
        assert!(has_animated_slot(&[mk(
            DisplayMode::Quota,
            AgentAttentionState::Idle,
            Some(20.0),
            Some(100.0),
        )]));
        assert!(has_animated_slot(&[mk(
            DisplayMode::Activity,
            AgentAttentionState::Working,
            None,
            None,
        )]));
    }
}
