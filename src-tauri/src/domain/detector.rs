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

/// Target operating system for provider path and binary resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    Windows,
    Linux,
}

impl TargetOs {
    /// Returns the compile-time target OS (`Windows` or `Linux`).
    pub const fn current() -> Self {
        if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Windows
        }
    }
}

/// Executable resolution mode for launching an unopened AI tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchTarget {
    GuiApp(PathBuf),
    TerminalCli(PathBuf),
}

fn find_any_in_path(probe: &dyn FsProbe, names: &[&str]) -> Option<PathBuf> {
    names.iter().find_map(|name| probe.find_in_path(name))
}

fn first_existing(probe: &dyn FsProbe, candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| probe.exists(p)).cloned()
}

/// Resolves the preferred launch executable for an installed provider on the active OS.
pub fn resolve_launch_target(
    id: ProviderId,
    probe: &dyn FsProbe,
    roots: &DetectionRoots,
) -> Option<LaunchTarget> {
    resolve_launch_target_for_os(id, probe, roots, TargetOs::current())
}

/// Resolves the preferred launch executable for an installed provider on `os`.
pub fn resolve_launch_target_for_os(
    id: ProviderId,
    probe: &dyn FsProbe,
    roots: &DetectionRoots,
    os: TargetOs,
) -> Option<LaunchTarget> {
    match os {
        TargetOs::Windows => resolve_windows_launch(id, probe, roots),
        TargetOs::Linux => resolve_linux_launch(id, probe, roots),
    }
}

fn resolve_windows_launch(
    id: ProviderId,
    probe: &dyn FsProbe,
    roots: &DetectionRoots,
) -> Option<LaunchTarget> {
    match id {
        ProviderId::ClaudeCode => {
            if let Some(cli) = find_any_in_path(probe, &["claude.exe", "claude.cmd"]) {
                return Some(LaunchTarget::TerminalCli(cli));
            }
            if let Some(cli) = first_existing(
                probe,
                &[
                    roots
                        .user_profile
                        .join(".local")
                        .join("bin")
                        .join("claude.exe"),
                    roots.roaming_app_data.join("npm").join("claude.cmd"),
                ],
            ) {
                return Some(LaunchTarget::TerminalCli(cli));
            }
            let desktop = roots
                .local_app_data
                .join("AnthropicClaude")
                .join("claude.exe");
            probe
                .exists(&desktop)
                .then_some(LaunchTarget::GuiApp(desktop))
        }
        ProviderId::Antigravity => {
            let gui = roots
                .local_app_data
                .join("Programs")
                .join("Antigravity")
                .join("Antigravity.exe");
            if probe.exists(&gui) {
                return Some(LaunchTarget::GuiApp(gui));
            }
            find_any_in_path(probe, &["agy.exe", "agy.cmd"]).map(LaunchTarget::TerminalCli)
        }
        ProviderId::CodexCli => find_any_in_path(probe, &["codex.exe", "codex.cmd"])
            .or_else(|| {
                let npm = roots.roaming_app_data.join("npm").join("codex.cmd");
                probe.exists(&npm).then_some(npm)
            })
            .map(LaunchTarget::TerminalCli),
        ProviderId::GeminiCli => {
            let desktop = roots
                .local_app_data
                .join("Google")
                .join("Gemini")
                .join("Gemini.exe");
            if probe.exists(&desktop) {
                return Some(LaunchTarget::GuiApp(desktop));
            }
            find_any_in_path(probe, &["gemini.exe", "gemini.cmd"])
                .or_else(|| {
                    let npm = roots.roaming_app_data.join("npm").join("gemini.cmd");
                    probe.exists(&npm).then_some(npm)
                })
                .map(LaunchTarget::TerminalCli)
        }
        ProviderId::Cursor => {
            let gui = roots
                .local_app_data
                .join("Programs")
                .join("cursor")
                .join("Cursor.exe");
            if probe.exists(&gui) {
                return Some(LaunchTarget::GuiApp(gui));
            }
            probe.find_in_path("cursor.exe").map(LaunchTarget::GuiApp)
        }
        ProviderId::Ollama => {
            let candidates = [
                roots
                    .local_app_data
                    .join("Programs")
                    .join("Ollama")
                    .join("ollama app.exe"),
                roots
                    .local_app_data
                    .join("Programs")
                    .join("Ollama")
                    .join("ollama.exe"),
            ];
            if let Some(gui) = first_existing(probe, &candidates) {
                return Some(LaunchTarget::GuiApp(gui));
            }
            probe
                .find_in_path("ollama.exe")
                .map(LaunchTarget::TerminalCli)
        }
    }
}

fn resolve_linux_launch(
    id: ProviderId,
    probe: &dyn FsProbe,
    roots: &DetectionRoots,
) -> Option<LaunchTarget> {
    let local_bin = roots.user_profile.join(".local").join("bin");
    let npm_bin = roots.user_profile.join(".npm-global").join("bin");

    match id {
        ProviderId::ClaudeCode => probe
            .find_in_path("claude")
            .or_else(|| first_existing(probe, &[local_bin.join("claude"), npm_bin.join("claude")]))
            .map(LaunchTarget::TerminalCli),
        ProviderId::Antigravity => {
            if let Some(gui) = first_existing(
                probe,
                &[
                    PathBuf::from("/usr/bin/antigravity"),
                    PathBuf::from("/opt/Antigravity/antigravity"),
                    local_bin.join("antigravity"),
                ],
            )
            .or_else(|| probe.find_in_path("antigravity"))
            {
                return Some(LaunchTarget::GuiApp(gui));
            }
            probe
                .find_in_path("agy")
                .or_else(|| {
                    let bin = local_bin.join("agy");
                    probe.exists(&bin).then_some(bin)
                })
                .map(LaunchTarget::TerminalCli)
        }
        ProviderId::CodexCli => probe
            .find_in_path("codex")
            .or_else(|| first_existing(probe, &[local_bin.join("codex"), npm_bin.join("codex")]))
            .map(LaunchTarget::TerminalCli),
        ProviderId::GeminiCli => probe
            .find_in_path("gemini")
            .or_else(|| first_existing(probe, &[local_bin.join("gemini"), npm_bin.join("gemini")]))
            .map(LaunchTarget::TerminalCli),
        ProviderId::Cursor => probe
            .find_in_path("cursor")
            .or_else(|| {
                first_existing(
                    probe,
                    &[
                        PathBuf::from("/usr/bin/cursor"),
                        PathBuf::from("/opt/cursor/cursor"),
                        local_bin.join("cursor"),
                    ],
                )
            })
            .map(LaunchTarget::GuiApp),
        ProviderId::Ollama => probe
            .find_in_path("ollama")
            .or_else(|| {
                first_existing(
                    probe,
                    &[
                        PathBuf::from("/usr/local/bin/ollama"),
                        PathBuf::from("/usr/bin/ollama"),
                        local_bin.join("ollama"),
                    ],
                )
            })
            .map(LaunchTarget::TerminalCli),
    }
}

/// Detects all installed AI tools on the active OS in canonical order.
pub fn detect_installed_providers(probe: &dyn FsProbe, roots: &DetectionRoots) -> Vec<ProviderId> {
    detect_installed_providers_for_os(probe, roots, TargetOs::current())
}

/// Detects all installed AI tools on `os` in canonical order.
pub fn detect_installed_providers_for_os(
    probe: &dyn FsProbe,
    roots: &DetectionRoots,
    os: TargetOs,
) -> Vec<ProviderId> {
    ProviderId::ALL
        .into_iter()
        .filter(|id| is_provider_installed(*id, probe, roots, os))
        .collect()
}

fn is_provider_installed(
    id: ProviderId,
    probe: &dyn FsProbe,
    roots: &DetectionRoots,
    os: TargetOs,
) -> bool {
    if os == TargetOs::Linux {
        let local_bin = roots.user_profile.join(".local").join("bin");
        let npm_bin = roots.user_profile.join(".npm-global").join("bin");
        return match id {
            ProviderId::ClaudeCode => {
                probe.find_in_path("claude").is_some()
                    || probe.exists(&local_bin.join("claude"))
                    || probe.exists(&npm_bin.join("claude"))
                    || probe.exists(&roots.user_profile.join(".claude"))
            }
            ProviderId::Antigravity => {
                find_any_in_path(probe, &["agy", "antigravity"]).is_some()
                    || probe.exists(&roots.user_profile.join(".gemini").join("antigravity"))
                    || probe.exists(&PathBuf::from("/usr/bin/antigravity"))
                    || probe.exists(&PathBuf::from("/opt/Antigravity/antigravity"))
            }
            ProviderId::CodexCli => {
                probe.find_in_path("codex").is_some()
                    || probe.exists(&local_bin.join("codex"))
                    || probe.exists(&npm_bin.join("codex"))
                    || probe.exists(&roots.user_profile.join(".codex"))
            }
            ProviderId::GeminiCli => {
                probe.find_in_path("gemini").is_some()
                    || probe.exists(&local_bin.join("gemini"))
                    || probe.exists(&npm_bin.join("gemini"))
                    || probe.exists(&roots.roaming_app_data.join("gemini"))
            }
            ProviderId::Cursor => {
                probe.find_in_path("cursor").is_some()
                    || probe.exists(&PathBuf::from("/usr/bin/cursor"))
                    || probe.exists(&PathBuf::from("/opt/cursor/cursor"))
                    || probe.exists(&roots.roaming_app_data.join("Cursor"))
            }
            ProviderId::Ollama => {
                probe.find_in_path("ollama").is_some()
                    || probe.exists(&PathBuf::from("/usr/local/bin/ollama"))
                    || probe.exists(&PathBuf::from("/usr/bin/ollama"))
                    || probe.exists(&roots.user_profile.join(".ollama"))
            }
        };
    }

    match id {
        ProviderId::ClaudeCode => {
            find_any_in_path(probe, &["claude.exe", "claude.cmd"]).is_some()
                || probe.exists(
                    &roots
                        .user_profile
                        .join(".local")
                        .join("bin")
                        .join("claude.exe"),
                )
                || probe.exists(&roots.roaming_app_data.join("npm").join("claude.cmd"))
                || probe.exists(&roots.user_profile.join(".claude"))
        }
        ProviderId::Antigravity => {
            find_any_in_path(probe, &["agy.exe", "agy.cmd"]).is_some()
                || probe.exists(&roots.user_profile.join(".gemini").join("antigravity"))
                || probe.exists(
                    &roots
                        .local_app_data
                        .join("Programs")
                        .join("Antigravity")
                        .join("Antigravity.exe"),
                )
        }
        ProviderId::CodexCli => {
            find_any_in_path(probe, &["codex.exe", "codex.cmd"]).is_some()
                || probe.exists(&roots.user_profile.join(".codex"))
        }
        ProviderId::GeminiCli => {
            find_any_in_path(probe, &["gemini.exe", "gemini.cmd"]).is_some()
                || probe.exists(
                    &roots
                        .local_app_data
                        .join("Google")
                        .join("Gemini")
                        .join("Gemini.exe"),
                )
                || probe.exists(&roots.roaming_app_data.join("gemini"))
        }
        ProviderId::Cursor => {
            probe.find_in_path("cursor.exe").is_some()
                || probe.exists(
                    &roots
                        .local_app_data
                        .join("Programs")
                        .join("cursor")
                        .join("Cursor.exe"),
                )
                || probe.exists(&roots.roaming_app_data.join("Cursor"))
        }
        ProviderId::Ollama => {
            probe.find_in_path("ollama.exe").is_some()
                || probe.exists(
                    &roots
                        .local_app_data
                        .join("Programs")
                        .join("Ollama")
                        .join("ollama app.exe"),
                )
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
                Some(PathBuf::from("mock-bin").join(binary_name))
            } else {
                None
            }
        }
    }

    fn test_roots() -> DetectionRoots {
        let user_profile = PathBuf::from("tester-home");
        DetectionRoots {
            local_app_data: user_profile.join("AppData").join("Local"),
            roaming_app_data: user_profile.join("AppData").join("Roaming"),
            user_profile,
        }
    }

    #[test]
    fn detects_only_installed_providers_in_canonical_order() {
        let roots = test_roots();
        let mut paths = HashSet::new();
        paths.insert(
            roots
                .user_profile
                .join(".local")
                .join("bin")
                .join("claude.exe"),
        );
        paths.insert(roots.user_profile.join(".gemini").join("antigravity"));
        let probe = MockFs {
            existing_paths: paths,
            binaries: HashSet::new(),
        };

        let detected = detect_installed_providers_for_os(&probe, &roots, TargetOs::Windows);
        assert_eq!(
            detected,
            vec![ProviderId::ClaudeCode, ProviderId::Antigravity]
        );
    }

    #[test]
    fn detects_codex_gemini_cli_and_cursor_when_present() {
        let roots = test_roots();
        let mut paths = HashSet::new();
        paths.insert(roots.user_profile.join(".codex"));
        paths.insert(
            roots
                .local_app_data
                .join("Programs")
                .join("cursor")
                .join("Cursor.exe"),
        );
        let mut binaries = HashSet::new();
        binaries.insert("gemini.exe".to_string());
        let probe = MockFs {
            existing_paths: paths,
            binaries,
        };

        let detected = detect_installed_providers_for_os(&probe, &roots, TargetOs::Windows);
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
        let roots = test_roots();
        let mut paths = HashSet::new();
        paths.insert(roots.user_profile.join(".gemini"));
        paths.insert(roots.user_profile.join(".gemini").join("antigravity"));
        let probe = MockFs {
            existing_paths: paths,
            binaries: HashSet::new(),
        };

        let detected = detect_installed_providers_for_os(&probe, &roots, TargetOs::Windows);
        assert_eq!(detected, vec![ProviderId::Antigravity]);
    }

    #[test]
    fn detects_npm_claude_cmd_installations() {
        let roots = test_roots();
        let mut paths = HashSet::new();
        paths.insert(roots.roaming_app_data.join("npm").join("claude.cmd"));
        let probe = MockFs {
            existing_paths: paths,
            binaries: HashSet::new(),
        };

        let detected = detect_installed_providers_for_os(&probe, &roots, TargetOs::Windows);
        assert_eq!(detected, vec![ProviderId::ClaudeCode]);
    }

    #[test]
    fn detects_google_gemini_desktop_when_installed() {
        let roots = test_roots();
        let mut paths = HashSet::new();
        paths.insert(
            roots
                .local_app_data
                .join("Google")
                .join("Gemini")
                .join("Gemini.exe"),
        );
        let probe = MockFs {
            existing_paths: paths,
            binaries: HashSet::new(),
        };

        let detected = detect_installed_providers_for_os(&probe, &roots, TargetOs::Windows);
        assert_eq!(detected, vec![ProviderId::GeminiCli]);
    }

    #[test]
    fn resolves_gui_or_terminal_launch_targets_for_providers() {
        let roots = test_roots();
        let mut paths = HashSet::new();
        let agy_gui = roots
            .local_app_data
            .join("Programs")
            .join("Antigravity")
            .join("Antigravity.exe");
        let gemini_gui = roots
            .local_app_data
            .join("Google")
            .join("Gemini")
            .join("Gemini.exe");
        let claude_cli = roots
            .user_profile
            .join(".local")
            .join("bin")
            .join("claude.exe");
        paths.insert(agy_gui.clone());
        paths.insert(gemini_gui.clone());
        paths.insert(claude_cli.clone());
        let mut binaries = HashSet::new();
        binaries.insert("codex.cmd".to_string());
        let probe = MockFs {
            existing_paths: paths,
            binaries,
        };

        assert_eq!(
            resolve_launch_target_for_os(
                ProviderId::Antigravity,
                &probe,
                &roots,
                TargetOs::Windows
            ),
            Some(LaunchTarget::GuiApp(agy_gui))
        );
        assert_eq!(
            resolve_launch_target_for_os(ProviderId::GeminiCli, &probe, &roots, TargetOs::Windows),
            Some(LaunchTarget::GuiApp(gemini_gui))
        );
        assert_eq!(
            resolve_launch_target_for_os(ProviderId::ClaudeCode, &probe, &roots, TargetOs::Windows),
            Some(LaunchTarget::TerminalCli(claude_cli))
        );
        assert_eq!(
            resolve_launch_target_for_os(ProviderId::CodexCli, &probe, &roots, TargetOs::Windows),
            Some(LaunchTarget::TerminalCli(
                PathBuf::from("mock-bin").join("codex.cmd")
            ))
        );
        assert_eq!(
            resolve_launch_target_for_os(ProviderId::Cursor, &probe, &roots, TargetOs::Windows),
            None
        );
    }

    #[test]
    fn detects_linux_providers_and_resolves_linux_launch_targets() {
        let roots = DetectionRoots {
            user_profile: PathBuf::from("/home/tester"),
            local_app_data: PathBuf::from("/home/tester/.local/share"),
            roaming_app_data: PathBuf::from("/home/tester/.config"),
        };
        let claude_bin = roots.user_profile.join(".local").join("bin").join("claude");
        let mut paths = HashSet::new();
        paths.insert(claude_bin.clone());
        paths.insert(roots.user_profile.join(".gemini").join("antigravity"));
        paths.insert(roots.user_profile.join(".codex"));
        paths.insert(roots.roaming_app_data.join("Cursor"));
        paths.insert(roots.user_profile.join(".ollama"));
        let mut binaries = HashSet::new();
        binaries.insert("gemini".to_string());
        binaries.insert("ollama".to_string());

        let probe = MockFs {
            existing_paths: paths,
            binaries,
        };

        let detected = detect_installed_providers_for_os(&probe, &roots, TargetOs::Linux);
        assert_eq!(
            detected,
            vec![
                ProviderId::ClaudeCode,
                ProviderId::Antigravity,
                ProviderId::CodexCli,
                ProviderId::GeminiCli,
                ProviderId::Cursor,
                ProviderId::Ollama,
            ]
        );

        assert_eq!(
            resolve_launch_target_for_os(ProviderId::ClaudeCode, &probe, &roots, TargetOs::Linux),
            Some(LaunchTarget::TerminalCli(claude_bin))
        );
        assert_eq!(
            resolve_launch_target_for_os(ProviderId::Ollama, &probe, &roots, TargetOs::Linux),
            Some(LaunchTarget::TerminalCli(
                PathBuf::from("mock-bin").join("ollama")
            ))
        );
    }
}
