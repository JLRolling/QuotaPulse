use crate::config::constants::{
    ACTIVITY_SLOT_WIDTH_PX, ACTIVITY_VERTICAL_SLOT_HEIGHT_PX, FLYOUT_ACTIVITY_ROW_PX,
    FLYOUT_BASE_HEIGHT_PX, FLYOUT_DETAIL_ROW_PX, FLYOUT_EMPTY_BODY_HEIGHT_PX,
    FLYOUT_GAP_ABOVE_TASKBAR_PX, FLYOUT_PROVIDER_HEADER_PX, FLYOUT_SETTINGS_EXTRA_PX,
    FLYOUT_UPDATE_EXTRA_PX, FLYOUT_WIDTH_PX, FLYOUT_WINDOW_ROW_PX, PILL_BASE_PADDING_PX,
    PILL_HEIGHT_PX, PILL_LEFT_MARGIN_PX, PILL_SLOT_WIDTH_PX,
};
use crate::config::settings::TaskbarPlacement;
use crate::models::provider::{DisplayMode, ProviderSnapshot};

/// Physical screen rectangle in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Screen edge hosting the active Windows taskbar (`Shell_TrayWnd`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarEdge {
    Bottom,
    Top,
    Left,
    Right,
}

/// Slot rendering category determining compact vs full-width geometry on the taskbar strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotKind {
    Quota,
    Activity,
}

impl SlotKind {
    pub fn from_provider(provider: &ProviderSnapshot) -> Self {
        match provider.display_mode {
            DisplayMode::Quota => Self::Quota,
            DisplayMode::Activity => Self::Activity,
        }
    }
}

/// Content metrics used to size the flyout window dynamically across Quota and Activity cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FlyoutContentMetrics {
    pub total_providers: usize,
    pub quota_providers: usize,
    pub quota_windows: usize,
    pub activity_providers: usize,
    pub activity_details: usize,
}

/// Summarizes provider display modes and row counts for flyout height calculations.
pub fn flyout_metrics(providers: &[ProviderSnapshot]) -> FlyoutContentMetrics {
    let mut m = FlyoutContentMetrics {
        total_providers: providers.len(),
        ..Default::default()
    };
    for p in providers {
        match p.display_mode {
            DisplayMode::Quota => {
                m.quota_providers += 1;
                m.quota_windows += p.windows.len();
            }
            DisplayMode::Activity => {
                m.activity_providers += 1;
                if p.detail_label
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty())
                {
                    m.activity_details += 1;
                }
            }
        }
    }
    m
}

/// Full taskbar & monitor geometry used for orientation-aware strip and flyout placement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TaskbarGeometry {
    pub taskbar: PixelRect,
    pub monitor: PixelRect,
    pub edge: TaskbarEdge,
    pub is_centered: bool,
    pub tray_notify: Option<PixelRect>,
    pub taskbar_buttons: Option<PixelRect>,
    pub scale: f64,
}

/// Determines which monitor edge hosts the Windows taskbar.
pub fn infer_taskbar_edge(taskbar: PixelRect, monitor: PixelRect) -> TaskbarEdge {
    if taskbar.width >= taskbar.height {
        let mid_y = taskbar.y + taskbar.height / 2;
        let mon_mid_y = monitor.y + monitor.height / 2;
        if mid_y < mon_mid_y {
            TaskbarEdge::Top
        } else {
            TaskbarEdge::Bottom
        }
    } else {
        let mid_x = taskbar.x + taskbar.width / 2;
        let mon_mid_x = monitor.x + monitor.width / 2;
        if mid_x < mon_mid_x {
            TaskbarEdge::Left
        } else {
            TaskbarEdge::Right
        }
    }
}

/// Computes horizontal pixel widths per provider slot; shared by layout and GDI+ rendering.
pub fn slot_widths(slots: &[SlotKind], scale_factor: f64) -> Vec<f32> {
    let s = scale_factor.max(0.5) as f32;
    if slots.is_empty() {
        return vec![(PILL_SLOT_WIDTH_PX as f32) * s];
    }
    slots
        .iter()
        .map(|kind| match kind {
            SlotKind::Quota => (PILL_SLOT_WIDTH_PX as f32) * s,
            SlotKind::Activity => (ACTIVITY_SLOT_WIDTH_PX as f32) * s,
        })
        .collect()
}

/// Computes vertical pixel heights per provider slot on Left/Right taskbars.
pub fn slot_heights(slots: &[SlotKind], scale_factor: f64) -> Vec<f32> {
    let s = scale_factor.max(0.5) as f32;
    if slots.is_empty() {
        return vec![36.0 * s];
    }
    slots
        .iter()
        .map(|kind| match kind {
            SlotKind::Quota => 36.0 * s,
            SlotKind::Activity => (ACTIVITY_VERTICAL_SLOT_HEIGHT_PX as f32) * s,
        })
        .collect()
}

/// Computes initial local client-area `(x, y, width, height)` for the strip embedded inside `Shell_TrayWnd`.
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

/// Computes local client-area `(x, y, width, height)` inside `Shell_TrayWnd` across all
/// 4 screen edges (`Bottom`, `Top`, `Left`, `Right`), Win11 alignment modes, and user overrides.
pub fn compute_strip_local_rect(
    geom: &TaskbarGeometry,
    slots: &[SlotKind],
    placement: TaskbarPlacement,
) -> PixelRect {
    let scale = geom.scale.max(0.5);
    let margin = (PILL_LEFT_MARGIN_PX * scale).round() as i32;
    let gap = (8.0 * scale).round() as i32;

    match geom.edge {
        TaskbarEdge::Bottom | TaskbarEdge::Top => {
            let widths = slot_widths(slots, scale);
            let sum_widths: f64 = widths.iter().map(|&w| f64::from(w)).sum();
            let width = ((PILL_BASE_PADDING_PX * scale) + sum_widths).round() as i32;
            let height = ((PILL_HEIGHT_PX * scale).round() as i32).min(geom.taskbar.height.max(16));
            let y = ((geom.taskbar.height - height) / 2).max(0);

            let tray_left_local = geom
                .tray_notify
                .map(|tr| tr.x - geom.taskbar.x)
                .unwrap_or_else(|| geom.taskbar.width - (220.0 * scale).round() as i32);

            let resolved = match placement {
                TaskbarPlacement::Left => TaskbarPlacement::Left,
                TaskbarPlacement::BeforeTray => TaskbarPlacement::BeforeTray,
                TaskbarPlacement::Auto => {
                    if !geom.is_centered {
                        TaskbarPlacement::BeforeTray
                    } else if let Some(btns) = geom.taskbar_buttons {
                        let btns_left_local = btns.x - geom.taskbar.x;
                        if margin + width + gap <= btns_left_local {
                            TaskbarPlacement::Left
                        } else {
                            TaskbarPlacement::BeforeTray
                        }
                    } else {
                        TaskbarPlacement::Left
                    }
                }
            };

            let x = match resolved {
                TaskbarPlacement::Left => margin,
                TaskbarPlacement::BeforeTray | TaskbarPlacement::Auto => {
                    (tray_left_local - gap - width).max(margin)
                }
            };

            PixelRect {
                x,
                y,
                width,
                height,
            }
        }
        TaskbarEdge::Left | TaskbarEdge::Right => {
            let width = (geom.taskbar.width - (4.0 * scale).round() as i32).max(36);
            let heights = slot_heights(slots, scale);
            let sum_heights: f64 = heights.iter().map(|&h| f64::from(h)).sum();
            let height = ((8.0 * scale) + sum_heights).round() as i32;
            let x = ((geom.taskbar.width - width) / 2).max(0);

            let tray_top_local = geom
                .tray_notify
                .map(|tr| tr.y - geom.taskbar.y)
                .unwrap_or_else(|| geom.taskbar.height - (180.0 * scale).round() as i32);

            let y = match placement {
                TaskbarPlacement::Left => margin,
                TaskbarPlacement::BeforeTray | TaskbarPlacement::Auto => {
                    (tray_top_local - gap - height).max(margin)
                }
            };

            PixelRect {
                x,
                y,
                width,
                height,
            }
        }
    }
}

/// Computes physical screen `(x, y, width, height)` for the flyout popover anchored to the strip
/// across all 4 taskbar edges, clamped within the active monitor work bounds.
pub fn compute_flyout_rect_for_strip(
    geom: &TaskbarGeometry,
    strip_local: PixelRect,
    metrics: &FlyoutContentMetrics,
    settings_open: bool,
    has_update_banner: bool,
) -> PixelRect {
    let scale = geom.scale.max(0.5);
    let width = (FLYOUT_WIDTH_PX * scale).round() as i32;
    let body_height = if metrics.total_providers == 0 {
        FLYOUT_EMPTY_BODY_HEIGHT_PX
    } else {
        (metrics.quota_providers as f64 * FLYOUT_PROVIDER_HEADER_PX)
            + (metrics.quota_windows as f64 * FLYOUT_WINDOW_ROW_PX)
            + (metrics.activity_providers as f64 * FLYOUT_ACTIVITY_ROW_PX)
            + (metrics.activity_details as f64 * FLYOUT_DETAIL_ROW_PX)
    };
    // Keep HWND height fixed whenever settings fit inside the current body so toggling
    // the settings accordion never triggers a DWM/WebView2 resize jump.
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
    let logical_height = FLYOUT_BASE_HEIGHT_PX + effective_body + update_extra;
    let gap = (FLYOUT_GAP_ABOVE_TASKBAR_PX * scale).round() as i32;
    let edge_pad = (8.0 * scale).round() as i32;
    let taskbar_band = match geom.edge {
        TaskbarEdge::Bottom | TaskbarEdge::Top => geom.taskbar.height,
        TaskbarEdge::Left | TaskbarEdge::Right => 0,
    };
    let max_height = (geom.monitor.height - taskbar_band - gap - edge_pad * 2).max(160);
    let height = ((logical_height * scale).round() as i32).min(max_height);

    let strip_screen_x = geom.taskbar.x + strip_local.x;
    let strip_screen_y = geom.taskbar.y + strip_local.y;
    let mon_left = geom.monitor.x + edge_pad;
    let mon_right = (geom.monitor.x + geom.monitor.width - width - edge_pad).max(mon_left);
    let mon_top = geom.monitor.y + edge_pad;
    let mon_bottom = (geom.monitor.y + geom.monitor.height - height - edge_pad).max(mon_top);

    let (raw_x, raw_y) = match geom.edge {
        TaskbarEdge::Bottom => {
            let align_right =
                strip_screen_x + strip_local.width / 2 > geom.monitor.x + geom.monitor.width / 2;
            let fx = if align_right {
                strip_screen_x + strip_local.width - width
            } else {
                strip_screen_x
            };
            (fx, geom.taskbar.y - gap - height)
        }
        TaskbarEdge::Top => {
            let align_right =
                strip_screen_x + strip_local.width / 2 > geom.monitor.x + geom.monitor.width / 2;
            let fx = if align_right {
                strip_screen_x + strip_local.width - width
            } else {
                strip_screen_x
            };
            (fx, geom.taskbar.y + geom.taskbar.height + gap)
        }
        TaskbarEdge::Left => (
            geom.taskbar.x + geom.taskbar.width + gap,
            strip_screen_y + strip_local.height - height,
        ),
        TaskbarEdge::Right => (
            geom.taskbar.x - gap - width,
            strip_screen_y + strip_local.height - height,
        ),
    };

    let x = match geom.edge {
        TaskbarEdge::Bottom | TaskbarEdge::Top => raw_x.clamp(mon_left, mon_right),
        TaskbarEdge::Left | TaskbarEdge::Right => raw_x,
    };
    let y = raw_y.clamp(mon_top, mon_bottom);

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
    use crate::models::provider::{AgentAttentionState, ProviderId};

    #[test]
    fn computes_local_pill_rect_inside_shell_tray_wnd() {
        let local_100 = compute_pill_local_rect(48, 2, 1.0);
        assert_eq!(local_100.x, 10);
        assert_eq!(local_100.y, 8);
        assert_eq!(local_100.height, 32);
        assert_eq!(local_100.width, 160);
    }

    #[test]
    fn computes_compact_activity_slot_widths_and_flyout_metrics() {
        let widths = slot_widths(&[SlotKind::Quota, SlotKind::Activity], 1.0);
        assert_eq!(widths.len(), 2);
        assert!((widths[0] - 74.0).abs() < 0.01);
        assert!((widths[1] - 32.0).abs() < 0.01);

        let providers = vec![
            ProviderSnapshot {
                id: ProviderId::ClaudeCode,
                name: "Claude".to_string(),
                attention: AgentAttentionState::Idle,
                primary_percent: Some(25.0),
                weekly_percent: None,
                windows: vec![],
                data_source: "claude-oauth".to_string(),
                can_focus_window: false,
                display_mode: DisplayMode::Quota,
                detail_label: None,
            },
            ProviderSnapshot {
                id: ProviderId::Ollama,
                name: "Ollama".to_string(),
                attention: AgentAttentionState::Working,
                primary_percent: None,
                weekly_percent: None,
                windows: vec![],
                data_source: "ollama-ps".to_string(),
                can_focus_window: false,
                display_mode: DisplayMode::Activity,
                detail_label: Some("qwen2.5-coder:7b · 4.7 GB".to_string()),
            },
        ];
        let m = flyout_metrics(&providers);
        assert_eq!(m.total_providers, 2);
        assert_eq!(m.quota_providers, 1);
        assert_eq!(m.activity_providers, 1);
        assert_eq!(m.activity_details, 1);
    }

    #[test]
    fn handles_auto_left_and_top_vertical_taskbar_orientations() {
        let monitor = PixelRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let left_aligned_bottom = TaskbarGeometry {
            taskbar: PixelRect {
                x: 0,
                y: 1032,
                width: 1920,
                height: 48,
            },
            monitor,
            edge: TaskbarEdge::Bottom,
            is_centered: false,
            tray_notify: Some(PixelRect {
                x: 1700,
                y: 1032,
                width: 220,
                height: 48,
            }),
            taskbar_buttons: Some(PixelRect {
                x: 48,
                y: 1032,
                width: 600,
                height: 48,
            }),
            scale: 1.0,
        };
        let two_quota = [SlotKind::Quota, SlotKind::Quota];
        let metrics = FlyoutContentMetrics {
            total_providers: 2,
            quota_providers: 2,
            quota_windows: 4,
            activity_providers: 0,
            activity_details: 0,
        };

        let auto_left =
            compute_strip_local_rect(&left_aligned_bottom, &two_quota, TaskbarPlacement::Auto);
        assert!(auto_left.x + auto_left.width <= 1700);
        assert!(auto_left.x >= 1500);
        let flyout_right =
            compute_flyout_rect_for_strip(&left_aligned_bottom, auto_left, &metrics, false, false);
        let flyout_with_banner =
            compute_flyout_rect_for_strip(&left_aligned_bottom, auto_left, &metrics, false, true);
        assert_eq!(flyout_with_banner.height - flyout_right.height, 40);
        assert_eq!(
            flyout_right.x + flyout_right.width,
            auto_left.x + auto_left.width
        );
        assert!(flyout_right.y + flyout_right.height < 1032);

        let top_bar = TaskbarGeometry {
            taskbar: PixelRect {
                x: 0,
                y: 0,
                width: 1920,
                height: 48,
            },
            monitor,
            edge: TaskbarEdge::Top,
            is_centered: true,
            tray_notify: None,
            taskbar_buttons: None,
            scale: 1.0,
        };
        let top_strip = compute_strip_local_rect(&top_bar, &two_quota, TaskbarPlacement::Auto);
        let top_flyout = compute_flyout_rect_for_strip(&top_bar, top_strip, &metrics, false, false);
        assert!(top_flyout.y > 48);

        let left_edge_bar = TaskbarGeometry {
            taskbar: PixelRect {
                x: 0,
                y: 0,
                width: 56,
                height: 1080,
            },
            monitor,
            edge: TaskbarEdge::Left,
            is_centered: false,
            tray_notify: Some(PixelRect {
                x: 0,
                y: 900,
                width: 56,
                height: 180,
            }),
            taskbar_buttons: None,
            scale: 1.0,
        };
        let vert_strip =
            compute_strip_local_rect(&left_edge_bar, &two_quota, TaskbarPlacement::Auto);
        assert!(vert_strip.width <= 56);
        assert!(vert_strip.y + vert_strip.height <= 900);
        let vert_flyout =
            compute_flyout_rect_for_strip(&left_edge_bar, vert_strip, &metrics, false, false);
        assert!(vert_flyout.x > 56);
        assert!(vert_flyout.y >= 8);
    }

    #[test]
    fn sizes_empty_state_without_clipping_and_clamps_tall_flyout_on_high_dpi() {
        let geom_1x = TaskbarGeometry {
            taskbar: PixelRect {
                x: 0,
                y: 1032,
                width: 1920,
                height: 48,
            },
            monitor: PixelRect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            edge: TaskbarEdge::Bottom,
            is_centered: true,
            tray_notify: None,
            taskbar_buttons: None,
            scale: 1.0,
        };
        let empty_rect = compute_flyout_rect_for_strip(
            &geom_1x,
            compute_pill_local_rect(48, 0, 1.0),
            &FlyoutContentMetrics::default(),
            false,
            false,
        );
        assert!(
            empty_rect.height >= 300,
            "empty flyout must fit header + description + button + footer"
        );

        let geom_225 = TaskbarGeometry {
            taskbar: PixelRect {
                x: 0,
                y: 1350,
                width: 2560,
                height: 90,
            },
            monitor: PixelRect {
                x: 0,
                y: 0,
                width: 2560,
                height: 1440,
            },
            edge: TaskbarEdge::Bottom,
            is_centered: true,
            tray_notify: None,
            taskbar_buttons: None,
            scale: 2.25,
        };
        let six_quota = FlyoutContentMetrics {
            total_providers: 6,
            quota_providers: 6,
            quota_windows: 14,
            activity_providers: 0,
            activity_details: 0,
        };
        let tall = compute_flyout_rect_for_strip(
            &geom_225,
            compute_pill_local_rect(90, 6, 2.25),
            &six_quota,
            true,
            true,
        );
        assert!(tall.y >= 18);
        assert!(tall.y + tall.height <= 1350);

        let four_providers = FlyoutContentMetrics {
            total_providers: 4,
            quota_providers: 2,
            quota_windows: 5,
            activity_providers: 2,
            activity_details: 0,
        };
        let closed_4 = compute_flyout_rect_for_strip(
            &geom_225,
            compute_pill_local_rect(90, 4, 2.25),
            &four_providers,
            false,
            false,
        );
        let open_4 = compute_flyout_rect_for_strip(
            &geom_225,
            compute_pill_local_rect(90, 4, 2.25),
            &four_providers,
            true,
            false,
        );
        assert_eq!(
            closed_4, open_4,
            "settings toggle must not resize a tall flyout"
        );

        let one_activity = FlyoutContentMetrics {
            total_providers: 1,
            quota_providers: 0,
            quota_windows: 0,
            activity_providers: 1,
            activity_details: 0,
        };
        let closed_1 = compute_flyout_rect_for_strip(
            &geom_1x,
            compute_pill_local_rect(48, 1, 1.0),
            &one_activity,
            false,
            false,
        );
        let open_1 = compute_flyout_rect_for_strip(
            &geom_1x,
            compute_pill_local_rect(48, 1, 1.0),
            &one_activity,
            true,
            false,
        );
        assert!(open_1.height > closed_1.height);
        assert_eq!(
            open_1.height,
            (FLYOUT_BASE_HEIGHT_PX + FLYOUT_SETTINGS_EXTRA_PX).round() as i32
        );
    }
}
