use std::path::{Path, PathBuf};

use crate::models::provider::ProviderId;

/// Abstraction over filesystem and PATH checks for deterministic provider auto-detection.
pub trait FsProbe {
    fn exists(&self, path: &Path) -> bool;
    fn find_in_path(&self, binary_name: &str) -> Option<PathBuf>;
}

/// Environment roots passed into pure provider detection.
#[derive(Debug, Clone)]
pub struct DetectionRoots {
    pub user_profile: PathBuf,
    pub local_app_data: PathBuf,
    pub roaming_app_data: PathBuf,
}

/// Detects all installed AI tools on the local Windows machine in canonical order.
pub fn detect_installed_providers(probe: &dyn FsProbe, roots: &DetectionRoots) -> Vec<ProviderId> {
    ProviderId::ALL
        .into_iter()
        .filter(|id| is_provider_installed(*id, probe, roots))
        .collect()
}

fn is_provider_installed(id: ProviderId, probe: &dyn FsProbe, roots: &DetectionRoots) -> bool {
    match id {
        ProviderId::ClaudeCode => {
            probe.find_in_path("claude.exe").is_some()
                || probe.find_in_path("claude.cmd").is_some()
                || probe.exists(&roots.user_profile.join(r".local\bin\claude.exe"))
                || probe.exists(&roots.roaming_app_data.join(r"npm\claude.cmd"))
                || probe.exists(&roots.user_profile.join(".claude"))
        }
        ProviderId::Antigravity => {
            probe.find_in_path("agy.exe").is_some()
                || probe.find_in_path("agy.cmd").is_some()
                || probe.exists(&roots.user_profile.join(r".gemini\antigravity"))
                || probe.exists(
                    &roots
                        .local_app_data
                        .join(r"Programs\Antigravity\Antigravity.exe"),
                )
        }
        ProviderId::CodexCli => {
            probe.find_in_path("codex.exe").is_some()
                || probe.find_in_path("codex.cmd").is_some()
                || probe.exists(&roots.user_profile.join(".codex"))
        }
        ProviderId::GeminiCli => {
            probe.find_in_path("gemini.exe").is_some()
                || probe.find_in_path("gemini.cmd").is_some()
                || probe.exists(&roots.local_app_data.join(r"Google\Gemini\Gemini.exe"))
                || probe.exists(&roots.roaming_app_data.join("gemini"))
        }
        ProviderId::Cursor => {
            probe.find_in_path("cursor.exe").is_some()
                || probe.exists(&roots.local_app_data.join(r"Programs\cursor\Cursor.exe"))
                || probe.exists(&roots.roaming_app_data.join("Cursor"))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    struct MockFs {
        existing_paths: HashSet<PathBuf>,
        binaries: HashSet<String>,
    }

    impl FsProbe for MockFs {
        fn exists(&self, path: &Path) -> bool {
            self.existing_paths.contains(path)
        }

        fn find_in_path(&self, binary_name: &str) -> Option<PathBuf> {
            if self.binaries.contains(binary_name) {
                Some(PathBuf::from(format!(r"C:\bin\{binary_name}")))
            } else {
                None
            }
        }
    }

    fn test_roots() -> DetectionRoots {
        DetectionRoots {
            user_profile: PathBuf::from(r"C:\Users\tester"),
            local_app_data: PathBuf::from(r"C:\Users\tester\AppData\Local"),
            roaming_app_data: PathBuf::from(r"C:\Users\tester\AppData\Roaming"),
        }
    }

    #[test]
    fn detects_only_installed_providers_in_canonical_order() {
        let mut paths = HashSet::new();
        paths.insert(PathBuf::from(r"C:\Users\tester\.local\bin\claude.exe"));
        paths.insert(PathBuf::from(r"C:\Users\tester\.gemini\antigravity"));
        let probe = MockFs {
            existing_paths: paths,
            binaries: HashSet::new(),
        };

        let detected = detect_installed_providers(&probe, &test_roots());
        assert_eq!(
            detected,
            vec![ProviderId::ClaudeCode, ProviderId::Antigravity]
        );
    }

    #[test]
    fn detects_codex_gemini_cli_and_cursor_when_present() {
        let mut paths = HashSet::new();
        paths.insert(PathBuf::from(r"C:\Users\tester\.codex"));
        paths.insert(PathBuf::from(
            r"C:\Users\tester\AppData\Local\Programs\cursor\Cursor.exe",
        ));
        let mut binaries = HashSet::new();
        binaries.insert("gemini.exe".to_string());
        let probe = MockFs {
            existing_paths: paths,
            binaries,
        };

        let detected = detect_installed_providers(&probe, &test_roots());
        assert_eq!(
            detected,
            vec![
                ProviderId::CodexCli,
                ProviderId::GeminiCli,
                ProviderId::Cursor
            ]
        );
    }

    #[test]
    fn distinguishes_antigravity_from_gemini_cli_when_only_antigravity_exists() {
        let mut paths = HashSet::new();
        paths.insert(PathBuf::from(r"C:\Users\tester\.gemini"));
        paths.insert(PathBuf::from(r"C:\Users\tester\.gemini\antigravity"));
        let probe = MockFs {
            existing_paths: paths,
            binaries: HashSet::new(),
        };

        let detected = detect_installed_providers(&probe, &test_roots());
        assert_eq!(detected, vec![ProviderId::Antigravity]);
    }

    #[test]
    fn detects_npm_claude_cmd_installations() {
        let mut paths = HashSet::new();
        paths.insert(PathBuf::from(
            r"C:\Users\tester\AppData\Roaming\npm\claude.cmd",
        ));
        let probe = MockFs {
            existing_paths: paths,
            binaries: HashSet::new(),
        };

        let detected = detect_installed_providers(&probe, &test_roots());
        assert_eq!(detected, vec![ProviderId::ClaudeCode]);
    }

    #[test]
    fn detects_google_gemini_desktop_when_installed() {
        let mut paths = HashSet::new();
        paths.insert(PathBuf::from(
            r"C:\Users\tester\AppData\Local\Google\Gemini\Gemini.exe",
        ));
        let probe = MockFs {
            existing_paths: paths,
            binaries: HashSet::new(),
        };

        let detected = detect_installed_providers(&probe, &test_roots());
        assert_eq!(detected, vec![ProviderId::GeminiCli]);
    }
}
