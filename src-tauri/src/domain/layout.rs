use crate::config::constants::{
    FLYOUT_BASE_HEIGHT_PX, FLYOUT_GAP_ABOVE_TASKBAR_PX, FLYOUT_PROVIDER_HEADER_PX, FLYOUT_WIDTH_PX,
    FLYOUT_WINDOW_ROW_PX, PILL_BASE_PADDING_PX, PILL_HEIGHT_PX, PILL_LEFT_MARGIN_PX,
    PILL_SLOT_WIDTH_PX,
};

/// Physical screen rectangle in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Computes physical `(x, y, width, height)` for the bottom-left taskbar pill across DPI scales.
pub fn compute_pill_rect(
    taskbar_rect: PixelRect,
    provider_count: usize,
    scale_factor: f64,
) -> PixelRect {
    let scale = scale_factor.max(0.5);
    let slots = provider_count.max(1) as f64;
    let width = ((PILL_BASE_PADDING_PX + slots * PILL_SLOT_WIDTH_PX) * scale).round() as i32;
    let height = (PILL_HEIGHT_PX * scale).round() as i32;
    let x = taskbar_rect.x + (PILL_LEFT_MARGIN_PX * scale).round() as i32;
    let y = taskbar_rect.y + ((taskbar_rect.height - height) / 2);

    PixelRect {
        x,
        y,
        width,
        height,
    }
}

/// Computes local client-area `(x, y, width, height)` for the pill embedded inside `Shell_TrayWnd`.
pub fn compute_pill_local_rect(
    taskbar_height: i32,
    provider_count: usize,
    scale_factor: f64,
) -> PixelRect {
    let scale = scale_factor.max(0.5);
    let slots = provider_count.max(1) as f64;
    let width = ((PILL_BASE_PADDING_PX + slots * PILL_SLOT_WIDTH_PX) * scale).round() as i32;
    let height = (PILL_HEIGHT_PX * scale).round() as i32;
    let x = (PILL_LEFT_MARGIN_PX * scale).round() as i32;
    let y = (taskbar_height - height) / 2;

    PixelRect {
        x,
        y,
        width,
        height,
    }
}

/// Computes physical `(x, y, width, height)` for the flyout popover directly above the left pill.
pub fn compute_flyout_rect(
    taskbar_rect: PixelRect,
    provider_count: usize,
    total_windows_count: usize,
    scale_factor: f64,
) -> PixelRect {
    let scale = scale_factor.max(0.5);
    let width = (FLYOUT_WIDTH_PX * scale).round() as i32;
    let body_height = if provider_count == 0 {
        126.0
    } else {
        (provider_count as f64 * FLYOUT_PROVIDER_HEADER_PX)
            + (total_windows_count as f64 * FLYOUT_WINDOW_ROW_PX)
    };
    let logical_height = FLYOUT_BASE_HEIGHT_PX + body_height;
    let height = (logical_height * scale).round() as i32;
    let x = taskbar_rect.x + (PILL_LEFT_MARGIN_PX * scale).round() as i32;
    let gap = (FLYOUT_GAP_ABOVE_TASKBAR_PX * scale).round() as i32;
    let y = taskbar_rect.y - gap - height;

    PixelRect {
        x,
        y,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_pill_on_bottom_left_taskbar_at_100_and_150_dpi() {
        let taskbar_100 = PixelRect {
            x: 0,
            y: 1032,
            width: 1920,
            height: 48,
        };
        let pill_100 = compute_pill_rect(taskbar_100, 2, 1.0);
        assert_eq!(pill_100.x, 10);
        assert_eq!(pill_100.height, 32);
        assert_eq!(pill_100.y, 1040);
        assert!(pill_100.width >= 150 && pill_100.width <= 180);

        let taskbar_150 = PixelRect {
            x: 0,
            y: 2088,
            width: 3840,
            height: 72,
        };
        let pill_150 = compute_pill_rect(taskbar_150, 2, 1.5);
        assert_eq!(pill_150.x, 15);
        assert_eq!(pill_150.height, 48);
        assert_eq!(pill_150.y, 2100);
    }

    #[test]
    fn computes_local_pill_rect_inside_shell_tray_wnd() {
        let local_100 = compute_pill_local_rect(48, 2, 1.0);
        assert_eq!(local_100.x, 10);
        assert_eq!(local_100.y, 8);
        assert_eq!(local_100.height, 32);
        assert_eq!(local_100.width, 160);
    }

    #[test]
    fn anchors_flyout_cleanly_above_taskbar_on_left() {
        let taskbar = PixelRect {
            x: 0,
            y: 1032,
            width: 1920,
            height: 48,
        };
        let flyout = compute_flyout_rect(taskbar, 2, 5, 1.0);
        assert_eq!(flyout.x, 10);
        assert_eq!(flyout.y + flyout.height, 1022);
        assert_eq!(flyout.width, 328);
        assert!(flyout.height >= 280);
    }

    #[test]
    fn reserves_empty_state_height_when_zero_providers_detected() {
        let taskbar = PixelRect {
            x: 0,
            y: 1032,
            width: 1920,
            height: 48,
        };
        let flyout = compute_flyout_rect(taskbar, 0, 0, 1.0);
        assert!(flyout.height >= 210);
    }
}
