use std::env;
use std::path::{Path, PathBuf};

use crate::domain::detector::{DetectionRoots, FsProbe};

/// Real Windows filesystem and PATH probe.
pub struct WindowsFsProbe;

impl FsProbe for WindowsFsProbe {
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn find_in_path(&self, binary_name: &str) -> Option<PathBuf> {
        let path_var = env::var_os("PATH")?;
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(binary_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }
}

/// Resolves standard Windows profile and AppData directories from environment variables.
pub fn env_detection_roots() -> DetectionRoots {
    let user_profile = dirs::home_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Default"));
    let local_app_data =
        dirs::data_local_dir().unwrap_or_else(|| user_profile.join(r"AppData\Local"));
    let roaming_app_data =
        dirs::config_dir().unwrap_or_else(|| user_profile.join(r"AppData\Roaming"));

    DetectionRoots {
        user_profile,
        local_app_data,
        roaming_app_data,
    }
}
