<p align="center">
  <img src="docs/images/banner.jpg" alt="QuotaPulse — Minimalist Windows 11 Taskbar AI Quota Monitor" width="100%" />
</p>

<h1 align="center">
  <img src="docs/images/logo.png" alt="QuotaPulse Logo" width="32" valign="middle" />
  &nbsp;QuotaPulse
</h1>

<p align="center">
  <strong>Minimalist Clear Glass Windows 11 taskbar monitor for AI quotas and agent attention.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/platform-Windows%2011-0078D4?style=flat-square" alt="Windows 11" />
  <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%20v2-DEA584?style=flat-square" alt="Rust + Tauri v2" />
  <img src="https://img.shields.io/badge/license-MIT-22C55E?style=flat-square" alt="MIT License" />
</p>

---

## Why QuotaPulse?

Existing AI usage meters often clutter your screen with token charts, burn-rate graphs, and 30-day billing dashboards. **QuotaPulse** strips everything down to three calm, glanceable signals embedded directly in the **bottom-left corner of the Windows 11 taskbar**:

1. **Auto-detected AI tools only** — Automatically detects installed tools (`Claude Code`, `Antigravity`, `Codex CLI`, `Gemini CLI`, `Cursor`) and shows only what exists on your PC.
2. **Dual `5h` + `7d` quota clarity** — The taskbar pill displays only app icons, the primary `5h` percentage, and two ultra-thin stacked micro-bars (top: `5h` rolling window, bottom: `7d` weekly limit). Click to open the Clear Glass flyout with full pool breakdowns and reset countdowns.
3. **Agent attention (`Needs input`)** — A static indicator dot appears on an app's taskbar icon when an AI agent waits for your decision or approval. Clicking that provider in the flyout focuses its window immediately.

---

## Visual Preview

| Taskbar Pill & Flyout (`5h` + `7d`) | Attention Indicator (`Needs input`) |
| :---: | :---: |
| ![QuotaPulse Main Preview](docs/images/preview-main.jpg) | ![QuotaPulse Attention Preview](docs/images/preview-compact.jpg) |

### Design Principles
* **Native Taskbar Integration (All 4 Edges & Alignments):** Embedded directly as a transparent `WS_CHILD` (`GdiPlus` + `UpdateLayeredWindow`) inside `Shell_TrayWnd` across **Bottom, Top, Left, and Right** taskbars. In **Auto** mode it detects centered vs. left-aligned Windows 11 icons (`TaskbarAl`) and `TrayNotifyWnd` bounds automatically, or lets you pin **Left** vs. **Near tray** in Settings.
* **True Clear Glass & Theme Sync:** Uses Windows 11 DWM blur-behind + rounded corners, Fluent cursor-tracking hover highlights, smooth flyout transitions, and automatically inherits Windows **Light/Dark** mode, **Accent Color**, and **OS UI language** (`pl`/`en`).
* **Intentional Empty & Active States:** Subtle breathing activity pulse while agents work, clear attention badge when waiting for input, and a built-in rescan view when no active AI tools are detected.

---

## Quick Start

### Run or Install (Windows 11 x64)
* **Interactive Installer (`QuotaPulse_*_x64-setup.exe`):** Choose per-user or all-users mode, select a custom install directory, configure Start Menu folder, and optionally create a Desktop shortcut.
* **Portable Binary (`QuotaPulse.exe`):** Double-click `release/QuotaPulse.exe` without installation — the minimalist strip appears on your Windows 11 taskbar.
* Click the strip to open the Clear Glass flyout, toggle **Start with Windows**, **AI agent status & input alerts**, or **Taskbar side** (`Auto` / `Left` / `Near tray`) in Settings (gear icon).
* Right-click the QuotaPulse icon in the system tray to show/hide or **Quit**.

### Build from Source
Requirements: **Rust (stable)**, **Node.js 20+**, **Windows 11 SDK / MSVC Build Tools**.

```powershell
npm install
npm run tauri build -- --no-bundle
```

The optimized binary is generated at `src-tauri/target/release/quotapulse.exe`.

---

## Architecture

QuotaPulse follows a strict 4-layer modular architecture with type-safe Rust-to-TypeScript bindings via `tauri-specta` (`src/bindings.ts`):

```text
src-tauri/src/
├── config/      # Constants & atomic JSON settings (%LOCALAPPDATA%\QuotaPulse)
├── models/      # ProviderSnapshot, QuotaWindow, ThemeTokens, AppSnapshot
├── domain/      # Pure, OS-free logic (auto-detection, parsers, attention FSM, multi-DPI layout)
├── io/          # Win32 Shell_TrayWnd parenting, DWM Clear Glass, UISettings, read-only provider adapters
└── ipc/         # Tauri v2 typed commands & events
src/             # Zero-framework TypeScript & static Clear Glass CSS (pill + flyout)
```

### Privacy & Local-First Guarantee
* External SQLite databases (`Cursor/state.vscdb`) and session transcripts are opened strictly **read-only**.
* Claude OAuth credentials (`~/.claude/.credentials.json`) are read locally only to query Anthropic's official usage endpoint and are never stored, logged, or transmitted to any third party.
* `~/.claude/settings.json` is never modified unless you explicitly enable **Claude Code hooks** in Settings (a one-time `.quotapulse.bak` backup is created first, and only QuotaPulse-tagged entries are merged/removed).

---

## Development & Verification

```powershell
# Rust formatting, strict Clippy lints, and unit tests
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# TypeScript typecheck and Vite bundle
cd ..
npm run build
```

---

## License

MIT License — see [LICENSE](LICENSE).
