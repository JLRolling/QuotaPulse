<p align="center">
  <img src="docs/images/hero-banner.jpg" alt="QuotaPulse — Clear Glass Windows 11 Taskbar AI Quota Monitor" width="100%" />
</p>

<h1 align="center">
  <img src="docs/images/logo.png" alt="QuotaPulse Logo" width="36" valign="middle" />
  &nbsp;QuotaPulse
</h1>

<p align="center">
  <strong>Minimalist Clear Glass Windows 11 taskbar monitor for Claude Code, Antigravity, Gemini CLI, Codex CLI &amp; Cursor quotas and agent attention.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/platform-Windows%2011%20x64-0078D4?style=flat-square" alt="Windows 11 x64" />
  <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%20v2-DEA584?style=flat-square" alt="Rust + Tauri v2" />
  <img src="https://img.shields.io/badge/installer-NSIS%20%2B%20Portable-2563EB?style=flat-square" alt="NSIS + Portable" />
  <img src="https://img.shields.io/badge/license-MIT-22C55E?style=flat-square" alt="MIT License" />
</p>

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/icons/claude-light.svg" /><source media="(prefers-color-scheme: light)" srcset="docs/images/icons/claude-dark.svg" /><img src="docs/images/icons/claude-light.svg" width="16" height="16" align="absmiddle" alt="Claude Code" /></picture>&nbsp;<strong>Claude Code</strong> &nbsp;&middot;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/icons/antigravity-light.svg" /><source media="(prefers-color-scheme: light)" srcset="docs/images/icons/antigravity-dark.svg" /><img src="docs/images/icons/antigravity-light.svg" width="16" height="16" align="absmiddle" alt="Antigravity" /></picture>&nbsp;<strong>Antigravity</strong> &nbsp;&middot;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/icons/codex-light.svg" /><source media="(prefers-color-scheme: light)" srcset="docs/images/icons/codex-dark.svg" /><img src="docs/images/icons/codex-light.svg" width="16" height="16" align="absmiddle" alt="Codex CLI" /></picture>&nbsp;<strong>Codex CLI</strong> &nbsp;&middot;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/icons/gemini-light.svg" /><source media="(prefers-color-scheme: light)" srcset="docs/images/icons/gemini-dark.svg" /><img src="docs/images/icons/gemini-light.svg" width="16" height="16" align="absmiddle" alt="Gemini CLI" /></picture>&nbsp;<strong>Gemini CLI</strong> &nbsp;&middot;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/icons/cursor-light.svg" /><source media="(prefers-color-scheme: light)" srcset="docs/images/icons/cursor-dark.svg" /><img src="docs/images/icons/cursor-light.svg" width="16" height="16" align="absmiddle" alt="Cursor" /></picture>&nbsp;<strong>Cursor</strong>
</p>

---

**QuotaPulse** is a lightweight (~5.5 MB), local-first Windows 11 taskbar utility built with **Rust**, **Tauri v2**, and native **Win32 `GdiPlus` + DWM Clear Glass**. Instead of cluttered dashboards filled with billing tables and token graphs, QuotaPulse places only two calm metrics per installed AI coding tool directly inside your Windows taskbar: the **5-hour rolling percentage**, stacked **`5h` + `7d` weekly progress bars**, and a live **agent attention badge** (`Working` / `Needs input`).

---

## Real Screenshots

| Clear Glass Flyout (`Claude` + `Antigravity`) | Settings (OS Auto-Locale &amp; Taskbar Alignment) |
| :---: | :---: |
| <img src="docs/images/preview-flyout.png" alt="QuotaPulse Clear Glass Flyout Screenshot" width="380" /> | <img src="docs/images/preview-settings.png" alt="QuotaPulse Settings Screenshot" width="380" /> |

<p align="center">
  <strong>Native Transparent Taskbar Strip (<code>5h</code> % + stacked <code>5h</code> / <code>7d</code> bars + live activity pulse)</strong><br/><br/>
  <img src="docs/images/preview-taskbar.png" alt="QuotaPulse Windows 11 Taskbar Strip" width="460" />
</p>

<p align="center">
  <strong>Idle &amp; Live Polling Footprint (<code>0% CPU</code> &middot; <code>6.0 MB</code> native core &middot; <code>114 MB</code> total with WebView2)</strong><br/><br/>
  <img src="docs/images/preview-footprint.png" alt="QuotaPulse Windows Task Manager Footprint" width="520" />
</p>

---

## Supported AI Coding Tools & Data Sources

| Provider | Auto-Detection | Quota Windows | Activity / Attention Detection |
| :--- | :--- | :--- | :--- |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/icons/claude-light.svg" /><source media="(prefers-color-scheme: light)" srcset="docs/images/icons/claude-dark.svg" /><img src="docs/images/icons/claude-light.svg" width="16" height="16" align="absmiddle" alt="Claude Code" /></picture>&nbsp;**Claude Code** | `claude.exe`, `claude.cmd`, `~/.claude`, `CLAUDE_CONFIG_DIR` | OAuth `/api/oauth/usage` + persistent cache (`5h`, `7d Weekly`) + `statusline` hook | Process/node detection, session mtime, BOM-safe hooks (`Needs input`, `Working`) |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/icons/antigravity-light.svg" /><source media="(prefers-color-scheme: light)" srcset="docs/images/icons/antigravity-dark.svg" /><img src="docs/images/icons/antigravity-light.svg" width="16" height="16" align="absmiddle" alt="Antigravity" /></picture>&nbsp;**Antigravity** | `agy.exe`, `~/.gemini/antigravity`, LocalAppData | Local daemon RPC (`Gemini 5h`, `Gemini 7d`, `Partner 7d`) + CLI fallback | Live daemon activity & brain approval status (`Working`, `Needs input`) |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/icons/gemini-light.svg" /><source media="(prefers-color-scheme: light)" srcset="docs/images/icons/gemini-dark.svg" /><img src="docs/images/icons/gemini-light.svg" width="16" height="16" align="absmiddle" alt="Gemini" /></picture>&nbsp;**Gemini Desktop / CLI** | `Gemini.exe` (`%LOCALAPPDATA%\Google\Gemini`), `%APPDATA%\gemini`, `gemini.exe` | Local activity / cached telemetry (`--` when no % API) | Running app/CLI + `~/.gemini/tmp` &amp; `%APPDATA%\gemini` mtime |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/icons/codex-light.svg" /><source media="(prefers-color-scheme: light)" srcset="docs/images/icons/codex-dark.svg" /><img src="docs/images/icons/codex-light.svg" width="16" height="16" align="absmiddle" alt="Codex CLI" /></picture>&nbsp;**Codex CLI** | `codex.exe` / `codex.cmd`, `~/.codex` | Local activity / fallback telemetry | Process & `~/.codex` activity tracking |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/icons/cursor-light.svg" /><source media="(prefers-color-scheme: light)" srcset="docs/images/icons/cursor-dark.svg" /><img src="docs/images/icons/cursor-light.svg" width="16" height="16" align="absmiddle" alt="Cursor" /></picture>&nbsp;**Cursor** | `Cursor.exe`, `%APPDATA%\Cursor` | Read-only SQLite `state.vscdb` + workspace activity | Running IDE + workspace mtime tracking |

---

## Key Features

* **True Clear Glass & Windows 11 Theme Sync:** Uses DWM blur-behind + rounded corners without heavy Acrylic luminosity veils, Fluent cursor spotlight hover highlights, and automatically inherits **Light/Dark** polarity (`SystemUsesLightTheme` + `UISettings`), **System Accent Color**, and **multilingual OS display language detection** (with automatic fallback to English).
* **All 4 Taskbar Edges & Alignment Modes:** Embedded natively via `SetParent` (`Shell_TrayWnd`) with zero background box, supporting **Bottom**, **Top**, **Left**, and **Right** taskbars. Automatically detects **Centered** vs **Left-aligned** Windows 11 taskbar icons (`TaskbarAl`) and `TrayNotifyWnd` bounds, or lets you pin **Auto / Left / Near tray** in Settings.
* **Click-to-Focus or Launch Any AI Tool:** Click any detected provider row inside the flyout to bring its running window to focus—or automatically launch it (GUI app or Windows Terminal CLI session) if it isn't open yet.
* **Single-Instance Win32 Guard & Explorer Recovery:** Enforced via a per-session Win32 mutex; launching a second time toggles the active flyout cleanly, and the strip self-recovers after Windows Explorer restarts.
* **Interactive NSIS Installer & Portable Binary:** Choose per-user (`%LOCALAPPDATA%`) or all-users (`Program Files`) mode, custom install directory, Start Menu folder, and Desktop shortcut—or run the standalone portable `.exe` with zero setup.
* **Auto-Update & New Version Detection:** Automatically checks [GitHub Releases](https://github.com/JLRolling/QuotaPulse/releases) every 6 hours (or manually from Settings), surfaces an inline `vX.Y.Z` update banner inside the Clear Glass flyout, and applies 1-click self-updates cleanly for both NSIS installations (`/P /UPDATE`) and standalone portable `.exe` binaries.
* **100% Local-First & Read-Only:** Never collects telemetry. External databases (`Cursor`) are opened read-only; optional Claude Code hooks preserve an atomic `.quotapulse.bak` backup and clean up on disable.

---

## Cross-Platform Roadmap

| Platform | Target Integration | Status |
| :--- | :--- | :--- |
| **Windows 11 x64** | Native `Shell_TrayWnd` Clear Glass strip + DWM blur-behind flyout + NSIS/Portable | **Released (`v0.2.5`)** |
| **Linux (Wayland & X11)** | StatusNotifierItem / AppIndicator tray strip + GTK/Layer-Shell transparent flyout + `.AppImage` / `.deb` | **In Development** |
| **macOS (Apple Silicon & Intel)** | Native Menu Bar (`NSStatusItem`) + Clear Glass Popover (`NSVisualEffectView`) + `.dmg` | **Planned** |

---

## Install or Run (Windows 11 x64)

### Option 1: Interactive Windows Installer (Recommended)
1. Download `QuotaPulse-windows-x64-setup.exe` from [GitHub Releases](https://github.com/JLRolling/QuotaPulse/releases).
2. UI language is detected automatically from your Windows display language (not regional date/number format), with full multilingual support planned for every detected OS locale.
3. Choose **Current User** or **All Users**, pick your installation directory, Start Menu folder, and optional **Desktop shortcut**.
4. Built-in auto-update notifies you inside the flyout whenever a newer release is published and updates in one click.

### Option 2: Portable Executable
1. Download `QuotaPulse-windows-x64-portable.exe` from [GitHub Releases](https://github.com/JLRolling/QuotaPulse/releases).
2. Launch directly — no installation required (1-click in-place self-update supported).

---

## Build from Source

Requirements: **Rust (stable)**, **Node.js 22+**, **Windows 11 SDK / MSVC Build Tools**.

```powershell
npm install

# Build standalone portable executable
npm run tauri build -- --no-bundle

# Build NSIS interactive installer (Windows x64)
npm run tauri build -- --bundles nsis
```

---

## Architecture

QuotaPulse follows a strict 4-layer modular design with compile-time Rust-to-TypeScript IPC bindings (`tauri-specta`):

```text
src-tauri/src/
├── config/      # Constants & atomic JSON settings (%LOCALAPPDATA%\QuotaPulse)
├── models/      # ProviderSnapshot, QuotaWindow, ThemeTokens, AppSnapshot
├── domain/      # OS-free logic: detection, parsers, semver updater, attention FSM, 4-edge layout math
├── io/          # Win32 Shell_TrayWnd strip, embedded vector logos, DWM glass, singleton mutex, locale, adapters
└── ipc/         # Tauri v2 typed commands & live snapshot/theme events
src/             # Zero-dependency TypeScript UI + Clear Glass CSS + embedded SVG brand paths + multilingual i18n
```

---

## FAQ

**How is QuotaPulse different from full AI usage dashboards?**
Full meters render token charts, cost breakdowns, and multi-window dashboards. QuotaPulse renders only glanceable icons, `5h` percentage, stacked `5h` + `7d` micro-bars, and live `Working` / `Needs input` signals directly inside the Windows 11 taskbar.

**Does QuotaPulse support multiple languages and custom Windows install paths?**
Yes. QuotaPulse is built as a multilingual application with automatic OS UI language detection (`GetUserDefaultUILanguage`), and additional language packs are welcome via [CONTRIBUTING.md](CONTRIBUTING.md). The NSIS installer (`installMode: "both"`) also matches your OS display language and lets you select per-user vs. system-wide install, custom target directory, Start Menu folder, and Desktop shortcut.

**Is an internet connection required?**
Local quota/activity monitoring for Antigravity, Cursor, Codex CLI, and Gemini CLI runs purely on localhost/disk. Claude Code queries Anthropic's OAuth usage endpoint (`claude-code` User-Agent) with resilient local disk caching (`%LOCALAPPDATA%\QuotaPulse\events\claude_oauth_cache.json`).

---

## Development & Verification

```powershell
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

cd ..
npm run build
```

---

<p align="center">
  MIT License · Created by <a href="https://github.com/JLRolling">JLRolling</a>
</p>
