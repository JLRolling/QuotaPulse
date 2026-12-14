#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::io::{Read, Write};
#[cfg(target_os = "linux")]
use std::os::unix::fs::PermissionsExt;
#[cfg(target_os = "linux")]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(target_os = "linux")]
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::sync::Mutex;

#[cfg(target_os = "linux")]
static SOCKET_PATH_GUARD: Mutex<Option<PathBuf>> = Mutex::new(None);
#[cfg(target_os = "linux")]
static SINGLETON_LISTENER: Mutex<Option<UnixListener>> = Mutex::new(None);

#[cfg(target_os = "linux")]
fn socket_path() -> PathBuf {
    let base = dirs::runtime_dir()
        .or_else(|| {
            std::env::var_os("XDG_RUNTIME_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("quotapulse.sock")
}

/// Acquires the Linux per-user Unix socket singleton; if already running, signals `TOGGLE`.
#[cfg(target_os = "linux")]
pub fn acquire_or_activate_existing() -> bool {
    let path = socket_path();
    if let Ok(mut stream) = UnixStream::connect(&path) {
        let _ = stream.write_all(b"TOGGLE\n");
        let _ = stream.flush();
        return false;
    }

    let _ = fs::remove_file(&path);
    match UnixListener::bind(&path) {
        Ok(listener) => {
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
            *SOCKET_PATH_GUARD.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
            *SINGLETON_LISTENER.lock().unwrap_or_else(|e| e.into_inner()) = Some(listener);
            true
        }
        Err(_) => true,
    }
}

/// Starts listening on the Linux singleton Unix socket for `TOGGLE` commands from new launches.
#[cfg(target_os = "linux")]
pub fn start_single_instance_listener<F>(on_toggle: F)
where
    F: Fn() + Send + Sync + 'static,
{
    let listener = SINGLETON_LISTENER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let Some(listener) = listener else {
        return;
    };

    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut buf = [0u8; 32];
            let mut reader = stream;
            if let Ok(n) = reader.read(&mut buf) {
                if std::str::from_utf8(&buf[..n])
                    .is_ok_and(|msg| msg.trim().eq_ignore_ascii_case("TOGGLE"))
                {
                    on_toggle();
                }
            }
        }
    });
}

/// Removes the Linux singleton Unix socket before restart/exit.
#[cfg(target_os = "linux")]
pub fn release_singleton() {
    if let Some(path) = SOCKET_PATH_GUARD
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    {
        let _ = fs::remove_file(path);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn acquire_or_activate_existing() -> bool {
    true
}

#[cfg(not(target_os = "linux"))]
pub fn start_single_instance_listener<F>(_on_toggle: F)
where
    F: Fn() + Send + Sync + 'static,
{
}

#[cfg(not(target_os = "linux"))]
pub fn release_singleton() {}
