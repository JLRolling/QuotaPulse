/// Default polling interval in seconds for provider quotas and attention state.
pub const DEFAULT_REFRESH_INTERVAL_SECS: u32 = 15;

/// Minimum allowed polling interval in seconds.
pub const MIN_REFRESH_INTERVAL_SECS: u32 = 5;

/// Maximum allowed polling interval in seconds.
pub const MAX_REFRESH_INTERVAL_SECS: u32 = 300;

/// Fast polling interval in milliseconds for Windows taskbar/fullscreen geometry checks.
pub const TASKBAR_WATCH_INTERVAL_MS: u64 = 1500;

/// Time-to-live in seconds before a `Working` signal decays back to `Idle`.
pub const WORKING_STATE_TTL_SECS: i64 = 120;

/// Tighter working TTL in seconds for local Ollama inference heuristics.
pub const OLLAMA_WORKING_TTL_SECS: i64 = 20;

/// Time-to-live in seconds before a stale `NeedsInput` hook signal expires.
pub const NEEDS_INPUT_TTL_SECS: i64 = 600;

/// Quota percentage thresholds triggering visual warning and exhausted states.
pub const QUOTA_WARNING_THRESHOLD_PCT: f64 = 80.0;
pub const QUOTA_EXHAUSTED_THRESHOLD_PCT: f64 = 99.5;

/// Windows taskbar window class name.
pub const SHELL_TRAY_WND_CLASS: &str = "Shell_TrayWnd";

/// Native layered child strip window class name and custom messages.
pub const TASKBAR_STRIP_CLASS: &str = "QuotaPulse.Taskbar.Strip";
pub const WM_APP_ACTIVATE_FLYOUT: u32 = 0x8002;

/// Registry Run key path for Windows autostart.
pub const WINDOWS_RUN_REG_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Registry value name for QuotaPulse autostart.
pub const AUTOSTART_VALUE_NAME: &str = "QuotaPulse";

/// Tauri flyout and Linux floating strip window labels.
pub const FLYOUT_WINDOW_LABEL: &str = "flyout";
pub const STRIP_WINDOW_LABEL: &str = "strip";

/// Logical pill dimensions per detected provider slot.
pub const PILL_SLOT_WIDTH_PX: f64 = 74.0;
pub const ACTIVITY_SLOT_WIDTH_PX: f64 = 32.0;
pub const ACTIVITY_VERTICAL_SLOT_HEIGHT_PX: f64 = 28.0;
pub const PILL_BASE_PADDING_PX: f64 = 12.0;
pub const PILL_HEIGHT_PX: f64 = 32.0;
pub const PILL_LEFT_MARGIN_PX: f64 = 10.0;

/// Logical flyout dimensions.
pub const FLYOUT_WIDTH_PX: f64 = 328.0;
pub const FLYOUT_BASE_HEIGHT_PX: f64 = 94.0;
pub const FLYOUT_EMPTY_BODY_HEIGHT_PX: f64 = 212.0;
pub const FLYOUT_SETTINGS_EXTRA_PX: f64 = 220.0;
pub const FLYOUT_UPDATE_EXTRA_PX: f64 = 40.0;
pub const FLYOUT_PROVIDER_HEADER_PX: f64 = 53.0;
pub const FLYOUT_ACTIVITY_ROW_PX: f64 = 40.0;
pub const FLYOUT_DETAIL_ROW_PX: f64 = 20.0;
pub const FLYOUT_WINDOW_ROW_PX: f64 = 26.0;
pub const FLYOUT_GAP_ABOVE_TASKBAR_PX: f64 = 10.0;
