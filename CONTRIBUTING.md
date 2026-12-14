# Contributing to QuotaPulse

Bug reports, provider adapter fixes, taskbar layout edge cases, and localization improvements (`EN` / `PL`) are welcome.

## How to Report a Bug

Because Windows taskbar geometry and AI CLI storage paths vary across setups, please use the [Bug Report template](.github/ISSUE_TEMPLATE/bug_report.md) and include:
1. **Windows version, Display Language, and Regional Format** (e.g. Windows 11 24H2, Display Language `en-US`, Regional Format `pl-PL`).
2. **Taskbar edge & alignment** (`Bottom`/`Top`/`Left`/`Right`, Centered vs. Left-aligned icons) and your `Taskbar side` setting (`Auto` / `Left` / `Near tray`).
3. **QuotaPulse version & build type** (visible in **Settings -> Version**, NSIS installer vs. Portable `.exe`).
4. **Screenshot** of the taskbar strip or flyout if reporting clipping, DPI scaling, or Clear Glass rendering issues.

## Design & Architecture Guidelines

When proposing UI changes, provider integrations, or pull requests:
1. **Keep the taskbar strip glanceable:** Only icons, `5h` percentage, stacked `5h` + `7d` micro-bars, and subtle attention state (`Working` / `Needs input`) belong in the native taskbar strip.
2. **Preserve 4-layer separation:** Keep OS-free detection, parsers, semver comparison, and layout math inside `src-tauri/src/domain/` with deterministic unit tests; keep Win32 APIs and filesystem/network adapters inside `src-tauri/src/io/`.
3. **100% Local-First & Read-Only:** Never collect telemetry or mutate third-party state databases (open SQLite caches such as Cursor read-only). Optional Claude Code hooks must remain reversible with atomic backups.
4. **Verify before opening a PR:** Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` in `src-tauri/`, and `npx tsc --noEmit --noUnusedLocals --noUnusedParameters`.

## Reporting Security Issues

Do not open a public issue for security vulnerabilities (such as OAuth token handling, updater download verification, or arbitrary process execution). Follow [SECURITY.md](SECURITY.md) to report them privately.
