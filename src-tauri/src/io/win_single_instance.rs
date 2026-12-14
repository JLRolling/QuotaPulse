#[cfg(windows)]
use std::sync::atomic::{AtomicIsize, Ordering};

#[cfg(windows)]
static SINGLETON_MUTEX_HANDLE: AtomicIsize = AtomicIsize::new(0);

/// Acquires the per-session Windows singleton mutex. If an instance is already running,
/// signals its taskbar strip to toggle the flyout and returns `false`.
#[cfg(windows)]
pub fn acquire_or_activate_existing() -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, LPARAM, WPARAM,
    };
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW, PostMessageW};

    use crate::config::constants::{
        SHELL_TRAY_WND_CLASS, TASKBAR_STRIP_CLASS, WM_APP_ACTIVATE_FLYOUT,
    };

    unsafe {
        let Ok(handle) = CreateMutexW(
            None,
            false,
            w!("Local\\dev.quotapulse.QuotaPulse.Singleton"),
        ) else {
            return true;
        };

        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);

            let tray_class: Vec<u16> = OsStr::new(SHELL_TRAY_WND_CLASS)
                .encode_wide()
                .chain(Some(0))
                .collect();
            let strip_class: Vec<u16> = OsStr::new(TASKBAR_STRIP_CLASS)
                .encode_wide()
                .chain(Some(0))
                .collect();

            if let Ok(tray_hwnd) = FindWindowW(PCWSTR(tray_class.as_ptr()), PCWSTR::null()) {
                if let Ok(strip_hwnd) = FindWindowExW(
                    Some(tray_hwnd),
                    None,
                    PCWSTR(strip_class.as_ptr()),
                    PCWSTR::null(),
                ) {
                    let _ = PostMessageW(
                        Some(strip_hwnd),
                        WM_APP_ACTIVATE_FLYOUT,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
            return false;
        }

        SINGLETON_MUTEX_HANDLE.store(handle.0 as isize, Ordering::Release);
        true
    }
}

#[cfg(not(windows))]
pub fn acquire_or_activate_existing() -> bool {
    true
}

/// Releases the held Windows singleton mutex so a newly launched updated binary can acquire it cleanly.
#[cfg(windows)]
pub fn release_singleton_mutex() {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};

    let raw = SINGLETON_MUTEX_HANDLE.swap(0, Ordering::AcqRel);
    if raw != 0 {
        unsafe {
            let _ = CloseHandle(HANDLE(raw as *mut c_void));
        }
    }
}

#[cfg(not(windows))]
pub fn release_singleton_mutex() {}
