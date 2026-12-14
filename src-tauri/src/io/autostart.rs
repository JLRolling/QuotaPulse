#[cfg(windows)]
use std::ffi::OsStr;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

#[cfg(windows)]
use crate::config::constants::{AUTOSTART_VALUE_NAME, WINDOWS_RUN_REG_PATH};

/// Updates `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` for QuotaPulse autostart.
#[cfg(windows)]
pub fn set_windows_autostart(enabled: bool) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    // Resolve executable path before opening the registry handle to avoid leaking HKEY on error.
    let quoted_exe = if enabled {
        let exe_path = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
        Some(format!("\"{}\"", exe_path.display()))
    } else {
        None
    };

    let subkey: Vec<u16> = OsStr::new(WINDOWS_RUN_REG_PATH)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let value_name: Vec<u16> = OsStr::new(AUTOSTART_VALUE_NAME)
        .encode_wide()
        .chain(Some(0))
        .collect();

    unsafe {
        let mut hkey = HKEY::default();
        let open_err = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut hkey,
        );
        if open_err != ERROR_SUCCESS {
            return Err(format!("RegOpenKeyExW failed: {:?}", open_err));
        }

        let result = if let Some(quoted) = quoted_exe {
            let wide_val: Vec<u16> = OsStr::new(&quoted).encode_wide().chain(Some(0)).collect();
            let bytes = std::slice::from_raw_parts(
                wide_val.as_ptr() as *const u8,
                wide_val.len() * std::mem::size_of::<u16>(),
            );
            let err = RegSetValueExW(
                hkey,
                PCWSTR(value_name.as_ptr()),
                Some(0),
                REG_SZ,
                Some(bytes),
            );
            if err == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("RegSetValueExW failed: {:?}", err))
            }
        } else {
            let err = RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()));
            if err == ERROR_SUCCESS || err == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!("RegDeleteValueW failed: {:?}", err))
            }
        };

        let _ = RegCloseKey(hkey);
        result
    }
}

/// Updates `~/.config/autostart/quotapulse.desktop` on Linux.
#[cfg(target_os = "linux")]
pub fn set_windows_autostart(enabled: bool) -> Result<(), String> {
    use std::fs;

    let config_dir =
        dirs::config_dir().ok_or_else(|| "cannot resolve XDG config directory".to_string())?;
    let autostart_dir = config_dir.join("autostart");
    let desktop_path = autostart_dir.join("quotapulse.desktop");

    if !enabled {
        if desktop_path.exists() {
            fs::remove_file(&desktop_path)
                .map_err(|e| format!("failed to remove XDG autostart entry: {e}"))?;
        }
        return Ok(());
    }

    let exec_path = std::env::var_os("APPIMAGE")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
        .ok_or_else(|| "cannot resolve QuotaPulse executable path".to_string())?;

    fs::create_dir_all(&autostart_dir)
        .map_err(|e| format!("failed to create autostart dir: {e}"))?;
    let contents = crate::domain::linux_bar::render_autostart_desktop(&exec_path);
    let tmp = desktop_path.with_extension("desktop.tmp");
    fs::write(&tmp, contents).map_err(|e| format!("failed to write autostart entry: {e}"))?;
    fs::rename(&tmp, &desktop_path).map_err(|e| format!("failed to commit autostart entry: {e}"))
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn set_windows_autostart(_enabled: bool) -> Result<(), String> {
    Ok(())
}
