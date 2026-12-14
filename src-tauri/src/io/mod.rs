pub mod autostart;
pub mod fs_probe;
pub mod linux_desktop;
pub mod linux_locale;
pub mod linux_single_instance;
pub mod linux_theme;
pub mod linux_tray;
pub mod platform;
#[cfg(windows)]
pub mod provider_logos;
pub mod providers;
pub mod updater;
#[cfg(windows)]
pub mod win_locale;
#[cfg(windows)]
pub mod win_single_instance;
#[cfg(windows)]
pub mod win_taskbar;
#[cfg(windows)]
pub mod win_taskbar_strip;
#[cfg(windows)]
pub mod win_theme;
