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

/// Executable resolution mode for launching an unopened AI tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchTarget {
    GuiApp(PathBuf),
    TerminalCli(PathBuf),
}

/// Resolves the preferred launch executable for an installed provider.
pub fn resolve_launch_target(
    id: ProviderId,
    probe: &dyn FsProbe,
    roots: &DetectionRoots,
) -> Option<LaunchTarget> {
    match id {
        ProviderId::ClaudeCode => {
            if let Some(cli) = probe
                .find_in_path("claude.exe")
                .or_else(|| probe.find_in_path("claude.cmd"))
            {
                return Some(LaunchTarget::TerminalCli(cli));
            }
            let local_cli = roots.user_profile.join(r".local\bin\claude.exe");
            if probe.exists(&local_cli) {
                return Some(LaunchTarget::TerminalCli(local_cli));
            }
            let npm_cli = roots.roaming_app_data.join(r"npm\claude.cmd");
            if probe.exists(&npm_cli) {
                return Some(LaunchTarget::TerminalCli(npm_cli));
            }
            let desktop = roots.local_app_data.join(r"AnthropicClaude\claude.exe");
            probe
                .exists(&desktop)
                .then_some(LaunchTarget::GuiApp(desktop))
        }
        ProviderId::Antigravity => {
            let gui = roots
                .local_app_data
                .join(r"Programs\Antigravity\Antigravity.exe");
            if probe.exists(&gui) {
                return Some(LaunchTarget::GuiApp(gui));
            }
            probe
                .find_in_path("agy.exe")
                .or_else(|| probe.find_in_path("agy.cmd"))
                .map(LaunchTarget::TerminalCli)
        }
        ProviderId::CodexCli => probe
            .find_in_path("codex.exe")
            .or_else(|| probe.find_in_path("codex.cmd"))
            .or_else(|| {
                let npm = roots.roaming_app_data.join(r"npm\codex.cmd");
                probe.exists(&npm).then_some(npm)
            })
            .map(LaunchTarget::TerminalCli),
        ProviderId::GeminiCli => {
            let desktop = roots.local_app_data.join(r"Google\Gemini\Gemini.exe");
            if probe.exists(&desktop) {
                return Some(LaunchTarget::GuiApp(desktop));
            }
            probe
                .find_in_path("gemini.exe")
                .or_else(|| probe.find_in_path("gemini.cmd"))
                .or_else(|| {
                    let npm = roots.roaming_app_data.join(r"npm\gemini.cmd");
                    probe.exists(&npm).then_some(npm)
                })
                .map(LaunchTarget::TerminalCli)
        }
        ProviderId::Cursor => {
            let gui = roots.local_app_data.join(r"Programs\cursor\Cursor.exe");
            if probe.exists(&gui) {
                return Some(LaunchTarget::GuiApp(gui));
            }
            probe.find_in_path("cursor.exe").map(LaunchTarget::GuiApp)
        }
        ProviderId::Ollama => {
            let gui = roots.local_app_data.join(r"Programs\Ollama\ollama app.exe");
            if probe.exists(&gui) {
                return Some(LaunchTarget::GuiApp(gui));
            }
            let local_exe = roots.local_app_data.join(r"Programs\Ollama\ollama.exe");
            if probe.exists(&local_exe) {
                return Some(LaunchTarget::GuiApp(local_exe));
            }
            probe
                .find_in_path("ollama.exe")
                .map(LaunchTarget::TerminalCli)
        }
    }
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
        ProviderId::Ollama => {
            probe.find_in_path("ollama.exe").is_some()
                || probe.exists(&roots.local_app_data.join(r"Programs\Ollama\ollama app.exe"))
                || probe.exists(&roots.user_profile.join(".ollama"))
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

    #[test]
    fn resolves_gui_or_terminal_launch_targets_for_providers() {
        let mut paths = HashSet::new();
        paths.insert(PathBuf::from(
            r"C:\Users\tester\AppData\Local\Programs\Antigravity\Antigravity.exe",
        ));
        paths.insert(PathBuf::from(
            r"C:\Users\tester\AppData\Local\Google\Gemini\Gemini.exe",
        ));
        paths.insert(PathBuf::from(r"C:\Users\tester\.local\bin\claude.exe"));
        let mut binaries = HashSet::new();
        binaries.insert("codex.cmd".to_string());
        let probe = MockFs {
            existing_paths: paths,
            binaries,
        };
        let roots = test_roots();

        assert_eq!(
            resolve_launch_target(ProviderId::Antigravity, &probe, &roots),
            Some(LaunchTarget::GuiApp(PathBuf::from(
                r"C:\Users\tester\AppData\Local\Programs\Antigravity\Antigravity.exe"
            )))
        );
        assert_eq!(
            resolve_launch_target(ProviderId::GeminiCli, &probe, &roots),
            Some(LaunchTarget::GuiApp(PathBuf::from(
                r"C:\Users\tester\AppData\Local\Google\Gemini\Gemini.exe"
            )))
        );
        assert_eq!(
            resolve_launch_target(ProviderId::ClaudeCode, &probe, &roots),
            Some(LaunchTarget::TerminalCli(PathBuf::from(
                r"C:\Users\tester\.local\bin\claude.exe"
            )))
        );
        assert_eq!(
            resolve_launch_target(ProviderId::CodexCli, &probe, &roots),
            Some(LaunchTarget::TerminalCli(PathBuf::from(
                r"C:\bin\codex.cmd"
            )))
        );
        assert_eq!(
            resolve_launch_target(ProviderId::Cursor, &probe, &roots),
            None
        );
    }
}
