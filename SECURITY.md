# Security Policy

## Reporting a Vulnerability

If you discover a security vulnerability (for example: OAuth credential leakage, unsafe handling of external tool files, or an issue in the GitHub Releases self-updater), please do **not** open a public issue.

Instead, report it privately via GitHub Security Advisories (**Security > Advisories > Report a vulnerability**).

## Scope

- **Provider credentials & local caches:** Read-only parsing of local Claude Code OAuth usage caches, Antigravity daemon RPC metadata, Codex/Gemini CLI local state, and read-only SQLite reads from Cursor `state.vscdb`.
- **Self-updater (`src-tauri/src/io/updater.rs`, `domain/updater.rs`):** Strict HTTPS origin verification pinned to `https://github.com/JLRolling/QuotaPulse/`, release asset selection, download size limits (`45 MiB`), and PE `MZ` header checks prior to launching NSIS `/P /UPDATE` or the portable swapper.
- **Claude Code hooks integration:** Atomic settings edits preserving `.quotapulse.bak` backups and clean removal when disabled.
- **Win32 IPC & WebView2 CSP:** Restricted Tauri IPC commands (`src-tauri/src/ipc/commands.rs`) and `tauri.conf.json` Content Security Policy.
