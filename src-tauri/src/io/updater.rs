use std::fs;
#[cfg(any(windows, target_os = "linux"))]
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::config::settings::app_data_dir;
#[cfg(windows)]
use crate::domain::updater::paths_match_windows_dir;
#[cfg(any(windows, target_os = "linux"))]
use crate::domain::updater::{is_trusted_release_url, verify_sha256_hex, verify_sha256_reader};
use crate::domain::updater::{parse_github_release_for_target, InstallKind, UpdatePlatform};
use crate::io::platform::release_singleton;
use crate::models::app_state::UpdateInfo;

const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/JLRolling/QuotaPulse/releases/latest";
const UPDATE_CHECK_TTL: Duration = Duration::from_secs(6 * 3600);
#[cfg(windows)]
const MAX_DOWNLOAD_BYTES: usize = 45 * 1024 * 1024;
#[cfg(target_os = "linux")]
const MAX_DOWNLOAD_BYTES: usize = 120 * 1024 * 1024;
const OLD_BACKUP_SUFFIX: &str = ".old";

struct UpdateCache {
    checked_at: Instant,
    update: Option<UpdateInfo>,
}

static UPDATE_CACHE: Mutex<Option<UpdateCache>> = Mutex::new(None);
static UPDATER_HTTP_CLIENT: std::sync::OnceLock<Option<reqwest::blocking::Client>> =
    std::sync::OnceLock::new();

fn shared_updater_client() -> Result<&'static reqwest::blocking::Client, String> {
    UPDATER_HTTP_CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs(60))
                .build()
                .ok()
        })
        .as_ref()
        .ok_or_else(|| "http client init failed".to_string())
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct AutoUpdateAttemptState {
    last_attempted_version: String,
    attempts: u32,
}

/// Prepared, hash-verified update payload ready for application.
pub struct StagedUpdate {
    pub is_installer: bool,
    pub staged_path: PathBuf,
    #[cfg(windows)]
    _lock_handle: Option<fs::File>,
}

fn updates_dir() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("updates"))
}

fn attempt_state_path() -> Option<PathBuf> {
    updates_dir().map(|d| d.join("attempt_state.json"))
}

fn clean_stale_files_in(dir: &Path, prefix: &str) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with(prefix)
            && (name_str.ends_with("-setup.exe") || name_str.ends_with("-portable.exe"))
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Removes leftover `.old` portable backups and old downloaded update installers on startup.
pub fn cleanup_stale_update_artifacts() {
    if let Ok(exe_path) = std::env::current_exe() {
        let old_backup = PathBuf::from(format!("{}{OLD_BACKUP_SUFFIX}", exe_path.display()));
        if old_backup.is_file() {
            let _ = fs::remove_file(old_backup);
        }
        if let Some(dir) = exe_path.parent() {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.starts_with("QuotaPulse-") && name.ends_with(".new") {
                        let _ = fs::remove_file(entry.path());
                    }
                }
            }
        }
    }
    clean_stale_files_in(&std::env::temp_dir(), "QuotaPulse-");
    if let Some(dir) = updates_dir() {
        let current_setup = format!("QuotaPulse-{}-setup.exe", env!("CARGO_PKG_VERSION"));
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("QuotaPulse-") && name != current_setup {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }
}

/// Returns whether automatic background installation is allowed for `version` (max 1 auto-attempt).
pub fn should_auto_apply_version(version: &str) -> bool {
    let Some(path) = attempt_state_path() else {
        return false;
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return true;
    };
    let Ok(state) =
        serde_json::from_str::<AutoUpdateAttemptState>(raw.trim_start_matches('\u{feff}'))
    else {
        return true;
    };
    if state.last_attempted_version == version {
        state.attempts == 0
    } else {
        true
    }
}

/// Persists an automatic update attempt so a failing update cannot trigger a restart loop.
pub fn record_auto_update_attempt(version: &str) {
    let Some(dir) = updates_dir() else {
        return;
    };
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let state_path = dir.join("attempt_state.json");
    let current = fs::read_to_string(&state_path)
        .ok()
        .and_then(|r| {
            serde_json::from_str::<AutoUpdateAttemptState>(r.trim_start_matches('\u{feff}')).ok()
        })
        .unwrap_or_default();
    let attempts = if current.last_attempted_version == version {
        current.attempts.saturating_add(1)
    } else {
        1
    };
    let next = AutoUpdateAttemptState {
        last_attempted_version: version.to_string(),
        attempts,
    };
    if let Ok(json) = serde_json::to_string(&next) {
        let tmp = dir.join("attempt_state.json.tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &state_path);
        }
    }
}

/// Detects whether QuotaPulse runs as Portable, Per-User NSIS, or Per-Machine (`Program Files`) NSIS.
#[cfg(windows)]
pub fn detect_install_kind() -> InstallKind {
    use std::ffi::c_void;
    use windows::core::w;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
    };

    let Ok(exe_path) = std::env::current_exe() else {
        return InstallKind::Portable;
    };
    let Some(exe_dir) = exe_path.parent() else {
        return InstallKind::Portable;
    };

    let exe_dir_str = exe_dir.to_string_lossy();
    let queries = [
        (
            w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\QuotaPulse"),
            w!("InstallLocation"),
        ),
        (w!(r"Software\quotapulse\QuotaPulse"), w!("")),
    ];

    for (root, kind) in [
        (HKEY_LOCAL_MACHINE, InstallKind::PerMachine),
        (HKEY_CURRENT_USER, InstallKind::PerUser),
    ] {
        for (subkey, val_name) in queries {
            let mut buf = [0u16; 512];
            let mut size: u32 = std::mem::size_of_val(&buf) as u32;
            let ok = unsafe {
                RegGetValueW(
                    root,
                    subkey,
                    val_name,
                    RRF_RT_REG_SZ,
                    None,
                    Some(buf.as_mut_ptr().cast::<c_void>()),
                    Some(&mut size),
                )
                .is_ok()
            };
            if ok && size >= 2 {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                let reg_val = String::from_utf16_lossy(&buf[..len]);
                if paths_match_windows_dir(&reg_val, &exe_dir_str) {
                    return kind;
                }
            }
        }
    }

    if exe_dir.join("uninstall.exe").is_file() {
        let lower = exe_dir_str.to_ascii_lowercase();
        if lower.contains(r"\program files") {
            InstallKind::PerMachine
        } else {
            InstallKind::PerUser
        }
    } else {
        InstallKind::Portable
    }
}

#[cfg(target_os = "linux")]
pub fn detect_install_kind() -> InstallKind {
    if std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty()) {
        InstallKind::Portable
    } else {
        InstallKind::PerMachine
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn detect_install_kind() -> InstallKind {
    InstallKind::Portable
}

fn current_update_platform() -> UpdatePlatform {
    #[cfg(windows)]
    {
        if is_nsis_installed() {
            UpdatePlatform::WindowsInstaller
        } else {
            UpdatePlatform::WindowsPortable
        }
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty()) {
            UpdatePlatform::LinuxAppImage
        } else {
            UpdatePlatform::LinuxDeb
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        UpdatePlatform::WindowsPortable
    }
}

/// Returns `true` when QuotaPulse runs from an NSIS installation directory.
pub fn is_nsis_installed() -> bool {
    detect_install_kind() != InstallKind::Portable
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

    let client = shared_updater_client()?;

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
    let info = parse_github_release_for_target(&body, current, current_update_platform());

    let mut guard = UPDATE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(UpdateCache {
        checked_at: Instant::now(),
        update: info.clone(),
    });
    Ok(info)
}

#[cfg(any(windows, target_os = "linux"))]
fn download_and_verify_bytes(info: &UpdateInfo, expected_magic: &[u8]) -> Result<Vec<u8>, String> {
    if !is_trusted_release_url(&info.download_url) {
        return Err("untrusted release download URL rejected".to_string());
    }
    let expected_sha = info
        .sha256
        .as_deref()
        .ok_or_else(|| "missing SHA-256 digest in release metadata".to_string())?;

    let client = shared_updater_client()?;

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
    if bytes.len() < 64 * 1024 || !bytes.starts_with(expected_magic) {
        return Err("downloaded payload is not a valid executable".to_string());
    }
    if !verify_sha256_hex(&bytes, expected_sha) {
        return Err("downloaded update failed SHA-256 integrity check".to_string());
    }

    Ok(bytes)
}

/// Opens `path` read-only with `FILE_SHARE_READ` only (no concurrent write/delete/rename), verifies
/// SHA-256 through that same handle and returns it so the verified file cannot be swapped before launch.
#[cfg(windows)]
fn open_read_locked_and_verify(path: &Path, expected_sha: &str) -> Option<fs::File> {
    use std::io::Seek;
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_SHARE_READ: u32 = 1;

    let mut file = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .ok()?;
    let ok = verify_sha256_reader(&mut file, expected_sha).ok()?;
    if !ok {
        return None;
    }
    file.rewind().ok()?;
    Some(file)
}

/// Downloads, SHA-256 verifies, and stages the update without prompting UAC or mutating the active binary.
#[cfg(windows)]
pub fn stage_verified_update(info: &UpdateInfo) -> Result<StagedUpdate, String> {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_SHARE_READ: u32 = 1;

    let expected_sha = info
        .sha256
        .as_deref()
        .ok_or_else(|| "missing SHA-256 digest in release metadata".to_string())?;

    if info.is_installer {
        let dir = updates_dir()
            .ok_or_else(|| "cannot resolve QuotaPulse updates directory".to_string())?;
        fs::create_dir_all(&dir).map_err(|e| format!("failed creating updates dir: {e}"))?;
        let setup_path = dir.join(format!("QuotaPulse-{}-setup.exe", info.version));

        if setup_path.is_file() {
            if let Some(locked) = open_read_locked_and_verify(&setup_path, expected_sha) {
                return Ok(StagedUpdate {
                    is_installer: true,
                    staged_path: setup_path,
                    _lock_handle: Some(locked),
                });
            }
            let _ = fs::remove_file(&setup_path);
        }

        let bytes = download_and_verify_bytes(info, b"MZ")?;
        let tmp_path = dir.join(format!("QuotaPulse-{}-setup.exe.tmp", info.version));
        let _ = fs::remove_file(&tmp_path);
        {
            let mut tmp_file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp_path)
                .map_err(|e| format!("failed creating staged setup file: {e}"))?;
            tmp_file
                .write_all(&bytes)
                .map_err(|e| format!("failed writing setup file: {e}"))?;
            tmp_file
                .flush()
                .map_err(|e| format!("failed flushing setup file: {e}"))?;
        }
        fs::rename(&tmp_path, &setup_path).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            format!("failed committing staged setup file: {e}")
        })?;

        let locked = open_read_locked_and_verify(&setup_path, expected_sha).ok_or_else(|| {
            let _ = fs::remove_file(&setup_path);
            "staged setup failed post-write SHA-256 verification".to_string()
        })?;

        return Ok(StagedUpdate {
            is_installer: true,
            staged_path: setup_path,
            _lock_handle: Some(locked),
        });
    }

    let current_exe =
        std::env::current_exe().map_err(|e| format!("cannot locate current executable: {e}"))?;
    let exe_dir = current_exe
        .parent()
        .ok_or_else(|| "executable has no parent directory".to_string())?;
    let staged_path = exe_dir.join(format!("QuotaPulse-{}.new", info.version));
    let _ = fs::remove_file(&staged_path);

    let bytes = download_and_verify_bytes(info, b"MZ")?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(FILE_SHARE_READ)
        .open(&staged_path)
        .map_err(|e| format!("failed staging portable update: {e}"))?;
    file.write_all(&bytes)
        .map_err(|e| format!("failed writing portable update: {e}"))?;
    let _ = file.flush();

    Ok(StagedUpdate {
        is_installer: false,
        staged_path,
        _lock_handle: Some(file),
    })
}

/// Applies a verified staged update and releases the singleton mutex right before exiting.
#[cfg(windows)]
pub fn apply_staged_update(mut staged: StagedUpdate) -> Result<(), String> {
    if staged.is_installer {
        let kind = detect_install_kind();
        if kind == InstallKind::PerUser {
            let launched = std::process::Command::new(&staged.staged_path)
                .env("__COMPAT_LAYER", "RunAsInvoker")
                .args(["/P", "/R", "/UPDATE"])
                .spawn();
            drop(staged._lock_handle.take());
            launched.map_err(|e| format!("failed launching user-scope NSIS updater: {e}"))?;
            release_singleton();
            return Ok(());
        }

        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::core::{w, PCWSTR};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let wide_path: Vec<u16> = OsStr::new(&staged.staged_path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let hinst = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide_path.as_ptr()),
                w!("/P /R /UPDATE"),
                None,
                SW_SHOWNORMAL,
            )
        };
        drop(staged._lock_handle.take());
        if (hinst.0 as isize) <= 32 {
            return Err(format!(
                "failed launching NSIS updater (ShellExecute code {})",
                hinst.0 as isize
            ));
        }
        release_singleton();
        return Ok(());
    }

    drop(staged._lock_handle.take());
    let current_exe =
        std::env::current_exe().map_err(|e| format!("cannot locate current executable: {e}"))?;
    let backup_exe = PathBuf::from(format!("{}{OLD_BACKUP_SUFFIX}", current_exe.display()));
    let _ = fs::remove_file(&backup_exe);

    fs::rename(&current_exe, &backup_exe)
        .map_err(|e| format!("failed moving running executable aside: {e}"))?;
    if let Err(err) = fs::rename(&staged.staged_path, &current_exe) {
        let _ = fs::rename(&backup_exe, &current_exe);
        return Err(format!("failed placing new portable executable: {err}"));
    }

    release_singleton();
    if let Err(err) = std::process::Command::new(&current_exe).spawn() {
        return Err(format!("updated executable failed to restart: {err}"));
    }
    Ok(())
}

/// Downloads, verifies, and applies a Windows release update immediately.
#[cfg(windows)]
pub fn download_and_install_update(info: &UpdateInfo) -> Result<(), String> {
    let staged = stage_verified_update(info)?;
    apply_staged_update(staged)
}

#[cfg(target_os = "linux")]
pub fn cleanup_stale_update_artifacts() {
    if let Some(appimage) = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()) {
        let appimage_path = PathBuf::from(appimage);
        let backup = PathBuf::from(format!("{}{OLD_BACKUP_SUFFIX}", appimage_path.display()));
        if backup.is_file() {
            let _ = fs::remove_file(backup);
        }
    }
}

/// Stages and SHA-256 verifies an AppImage update on Linux.
#[cfg(target_os = "linux")]
pub fn stage_verified_update(info: &UpdateInfo) -> Result<StagedUpdate, String> {
    use std::os::unix::fs::PermissionsExt;

    let appimage_env = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty());
    let Some(appimage_os) = appimage_env else {
        return Err(format!(
            "Install the verified .deb package from {}",
            info.release_url
        ));
    };
    if info.is_installer {
        return Err(format!(
            "Install the verified .deb package from {}",
            info.release_url
        ));
    }

    let appimage_path = PathBuf::from(appimage_os);
    let parent = appimage_path
        .parent()
        .ok_or_else(|| "AppImage path has no parent directory".to_string())?;
    let staged_path = parent.join(format!("QuotaPulse-{}.AppImage.new", info.version));
    let _ = fs::remove_file(&staged_path);

    let bytes = download_and_verify_bytes(info, b"\x7fELF")?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staged_path)
        .map_err(|e| format!("failed staging AppImage update: {e}"))?;
    file.write_all(&bytes)
        .map_err(|e| format!("failed writing AppImage update: {e}"))?;
    file.flush()
        .map_err(|e| format!("failed flushing AppImage update: {e}"))?;
    fs::set_permissions(&staged_path, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("failed setting executable permission on AppImage: {e}"))?;

    let expected_sha = info
        .sha256
        .as_deref()
        .ok_or_else(|| "missing SHA-256 digest".to_string())?;
    let mut verify_file = fs::File::open(&staged_path)
        .map_err(|e| format!("failed reopening staged AppImage: {e}"))?;
    if !verify_sha256_reader(&mut verify_file, expected_sha)
        .map_err(|e| format!("failed verifying staged AppImage: {e}"))?
    {
        let _ = fs::remove_file(&staged_path);
        return Err("staged AppImage failed post-write SHA-256 check".to_string());
    }

    Ok(StagedUpdate {
        is_installer: false,
        staged_path,
    })
}

/// Atomically swaps the running AppImage with the verified staged AppImage and restarts.
#[cfg(target_os = "linux")]
pub fn apply_staged_update(staged: StagedUpdate) -> Result<(), String> {
    let appimage_os = std::env::var_os("APPIMAGE")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "not running from an AppImage".to_string())?;
    let target = PathBuf::from(appimage_os);
    let backup = PathBuf::from(format!("{}{OLD_BACKUP_SUFFIX}", target.display()));
    let _ = fs::remove_file(&backup);

    fs::rename(&target, &backup)
        .map_err(|e| format!("failed moving running AppImage aside: {e}"))?;
    if let Err(err) = fs::rename(&staged.staged_path, &target) {
        let _ = fs::rename(&backup, &target);
        return Err(format!("failed placing new AppImage: {err}"));
    }

    release_singleton();
    if let Err(err) = std::process::Command::new(&target).spawn() {
        return Err(format!("updated AppImage failed to restart: {err}"));
    }
    Ok(())
}

/// Downloads, verifies, and applies a Linux AppImage update (or points `.deb` users to release).
#[cfg(target_os = "linux")]
pub fn download_and_install_update(info: &UpdateInfo) -> Result<(), String> {
    if info.is_installer {
        let _ = std::process::Command::new("xdg-open")
            .arg(&info.release_url)
            .spawn();
        return Err(format!(
            "Opened release page for .deb update: {}",
            info.release_url
        ));
    }
    let staged = stage_verified_update(info)?;
    apply_staged_update(staged)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn cleanup_stale_update_artifacts() {}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn stage_verified_update(_info: &UpdateInfo) -> Result<StagedUpdate, String> {
    Err("self-update is only supported on Windows and Linux AppImage".to_string())
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn apply_staged_update(_staged: StagedUpdate) -> Result<(), String> {
    Err("self-update is only supported on Windows and Linux AppImage".to_string())
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn download_and_install_update(_info: &UpdateInfo) -> Result<(), String> {
    Err("self-update is only supported on Windows and Linux AppImage".to_string())
}
