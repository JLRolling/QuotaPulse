use std::fs;
use std::io::Read;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::domain::updater::{is_trusted_release_url, parse_github_release};
use crate::models::app_state::UpdateInfo;

const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/JLRolling/QuotaPulse/releases/latest";
const UPDATE_CHECK_TTL: Duration = Duration::from_secs(6 * 3600);
const MAX_DOWNLOAD_BYTES: usize = 45 * 1024 * 1024;

struct UpdateCache {
    checked_at: Instant,
    update: Option<UpdateInfo>,
}

static UPDATE_CACHE: Mutex<Option<UpdateCache>> = Mutex::new(None);

/// Detects whether QuotaPulse is currently running from an NSIS installation directory.
#[cfg(windows)]
pub fn is_nsis_installed() -> bool {
    use std::ffi::c_void;
    use std::path::PathBuf;
    use windows::core::w;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
    };

    let Ok(exe_path) = std::env::current_exe() else {
        return false;
    };
    let Some(exe_dir) = exe_path.parent() else {
        return false;
    };

    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut buf = [0u16; 512];
        let mut size: u32 = std::mem::size_of_val(&buf) as u32;
        let ok = unsafe {
            RegGetValueW(
                root,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\QuotaPulse"),
                w!("InstallLocation"),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast::<c_void>()),
                Some(&mut size),
            )
            .is_ok()
        };
        if ok && size >= 2 {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let inst_dir = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
            if inst_dir == exe_dir {
                return true;
            }
        }
    }
    false
}

#[cfg(not(windows))]
pub fn is_nsis_installed() -> bool {
    false
}

/// Checks GitHub Releases for a newer QuotaPulse version (`force = true` bypasses 6h cache).
pub fn check_for_updates(force: bool) -> Result<Option<UpdateInfo>, String> {
    if !force {
        let guard = UPDATE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = guard.as_ref() {
            if cached.checked_at.elapsed() < UPDATE_CHECK_TTL {
                return Ok(cached.update.clone());
            }
        }
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(6))
        .build()
        .map_err(|e| format!("http client init failed: {e}"))?;

    let resp = client
        .get(LATEST_RELEASE_API_URL)
        .header("Accept", "application/vnd.github+json")
        .header(
            "User-Agent",
            concat!("QuotaPulse/", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .map_err(|e| format!("update check request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "GitHub API returned HTTP {}",
            resp.status().as_u16()
        ));
    }

    let body = resp
        .text()
        .map_err(|e| format!("failed to read release payload: {e}"))?;
    let current = env!("CARGO_PKG_VERSION");
    let info = parse_github_release(&body, current, is_nsis_installed());

    let mut guard = UPDATE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(UpdateCache {
        checked_at: Instant::now(),
        update: info.clone(),
    });
    Ok(info)
}

/// Downloads the verified Windows release binary and initiates self-update + restart.
#[cfg(windows)]
pub fn download_and_install_update(info: &UpdateInfo) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    if !is_trusted_release_url(&info.download_url) {
        return Err("untrusted release download URL rejected".to_string());
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("download client init failed: {e}"))?;

    let resp = client
        .get(&info.download_url)
        .header(
            "User-Agent",
            concat!("QuotaPulse/", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .map_err(|e| format!("update download failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "release asset returned HTTP {}",
            resp.status().as_u16()
        ));
    }

    let mut bytes = Vec::new();
    let mut limited = resp.take((MAX_DOWNLOAD_BYTES + 1) as u64);
    limited
        .read_to_end(&mut bytes)
        .map_err(|e| format!("failed reading update binary: {e}"))?;
    if bytes.len() > MAX_DOWNLOAD_BYTES {
        return Err("downloaded binary exceeds maximum safe size".to_string());
    }
    if bytes.len() < 64 * 1024 || &bytes[0..2] != b"MZ" {
        return Err("downloaded payload is not a valid Windows executable".to_string());
    }

    if info.is_installer {
        let setup_path =
            std::env::temp_dir().join(format!("QuotaPulse-{}-setup.exe", info.version));
        fs::write(&setup_path, &bytes).map_err(|e| format!("failed writing setup file: {e}"))?;
        Command::new(&setup_path)
            .args(["/P", "/UPDATE"])
            .spawn()
            .map_err(|e| format!("failed launching NSIS updater: {e}"))?;
        return Ok(());
    }

    let current_exe =
        std::env::current_exe().map_err(|e| format!("cannot locate current executable: {e}"))?;
    let staged = current_exe.with_extension("exe.new");
    fs::write(&staged, &bytes).map_err(|e| format!("failed staging portable update: {e}"))?;

    let pid = std::process::id();
    let ps_cmd = format!(
        "Wait-Process -Id {pid} -ErrorAction SilentlyContinue; \
         Start-Sleep -Milliseconds 250; \
         Move-Item -LiteralPath '{}' -Destination '{}' -Force; \
         Start-Process -FilePath '{}'",
        staged.display().to_string().replace('\'', "''"),
        current_exe.display().to_string().replace('\'', "''"),
        current_exe.display().to_string().replace('\'', "''"),
    );

    Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("failed launching portable self-swapper: {e}"))?;

    Ok(())
}

#[cfg(not(windows))]
pub fn download_and_install_update(_info: &UpdateInfo) -> Result<(), String> {
    Err("self-update is only supported on Windows in this release".to_string())
}
