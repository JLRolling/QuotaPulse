## Summary
<!-- Briefly describe what this PR changes and why -->

## Type of Change
- [ ] Bug fix
- [ ] Feature / Provider adapter
- [ ] UI / Clear Glass / Taskbar layout
- [ ] Documentation / Localization (`en` / `pl`)

## Verification Checklist
- [ ] `cargo fmt --check` passes inside `src-tauri/`
- [ ] `cargo clippy --all-targets -- -D warnings` passes inside `src-tauri/`
- [ ] `cargo nextest run` / `cargo test` passes with new unit tests for domain logic
- [ ] `npx tsc --noEmit --noUnusedLocals --noUnusedParameters` passes
- [ ] No private tokens, caches, or telemetry added
