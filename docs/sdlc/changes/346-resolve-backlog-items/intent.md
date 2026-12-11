# Intent: resolve all open backlog items (#3–#15) with root-cause fixes

- **Status**: approved
- **Opened**: 2026-12-12

## Problem

The person asked: `백로그를 전부 근본적인 해결책으로 해결해줘`

Thirteen open GitHub backlog issues (#3–#15) remained across four areas of Operon:

1. **SDLC & backlog tooling (#3, #4, #5, #6)**:
   - #3: No machine gate verified that remaining follow-up work was recorded before closing a change.
   - #4: Eventual consistency on GitHub issue listings allowed concurrently registered duplicate titles in `scripts/backlog.py` to survive.
   - #5: `scripts/backlog.py`'s `move_here` deleted main's claim without re-checking `claims_on`, allowing two linked worktrees racing on `claim NUMBER` to both hold the item.
   - #6: `scripts/check-review.sh` computed single-commit digests while merges/landing checked the cumulative branch diff, causing multi-commit branches to fail at landing time.
2. **Product map & visual catalog (#7, #8, #9, #12, #14)**:
   - #9, #12, #14: `change_map_page` in `src/tests.rs` wrote a 19 MB `map.html` into `CARGO_MANIFEST_DIR`, causing accidental commits.
   - #8: XSS safety of `scripts/change-map/page.js` was checked only by code reading, never by rendering hostile strings into a DOM.
   - #7: The product map catalog showed colors, glyphs, and keybindings, but no real-app screenshots of `src/ui/widgets.rs` controls across the three themes.
3. **App UX & persistence (#13, #15)**:
   - #13: Folder picker sort order and hidden-folder visibility lived only in memory and reset on app restart.
   - #15: `ColumnAdd::Scan` opened `rfd::FileDialog` directly with no testable seam to verify reaching `import_workspace`.
4. **Runtime PATH reload & hung CLI recovery (#10, #11)**:
   - #11: Startup `configure_command_path` used `unsafe { std::env::set_var("PATH", ...) }`, so 「ツールを再確認」 could not re-read the login shell's `PATH` for newly added tool directories without restarting Operon.
   - #10: Automatic restore reacted only to dead panes or vanished tmux sessions; a CLI frozen or OS-stopped while alive stayed stuck indefinitely.

## Who feels it, and when

- Operon users installing CLIs into new profile directories, restarting the app after customizing the folder picker, scanning workspaces from the session column, or encountering a frozen CLI pane.
- Contributors and agents closing changes, claiming/filing backlog items concurrently, landing multi-commit branches, inspecting widgets in the product map, or running `cargo test`.

## Desired outcome

Every one of the 13 open backlog issues (#3–#15) is fixed at its root cause, guarded by automated tests and mutation checks, with zero new `unsafe` blocks (removing the sole `std::env::set_var` call reduces `unsafe_blocks` by 1) and zero regressions across the full test suite.

## Constraints this change inherits

- macOS only; Rust `eframe`/`egui` 0.37 immediate-mode GUI.
- Local-first; zero new crates; zero per-frame filesystem or subprocess I/O on draw paths.
- Backward-compatible store deserialization (`Store::folder_picker_view` with field-level lenient fallback).
- All `#[test]` functions live in `src/tests.rs`; user-facing strings use `tr`/`tf!` with sorted EN/KO entries in `src/i18n_tables.rs`.
- `scripts/check-review.sh` keeps zero bypasses and passes `the_review_gate_has_no_bypass`.

## Systems likely affected

`scripts/backlog.py`, `scripts/check-review.sh`, `.claude/hooks/gate-merge.sh`, `docs/sdlc/templates/state.yaml`, `scripts/verify-app.py`, `scripts/capture-screens.py`, `scripts/change-map.py`, `scripts/change-map/page.js`, `scripts/change-map/page.css`, `docs/images/catalog/`, `src/ui/widgets.rs`, `src/main.rs`, `src/exec.rs`, `src/store.rs`, `src/tmux.rs`, `src/transcript.rs`, `src/app.rs`, `src/app/folder_picker.rs`, `src/app/relaunch.rs`, `src/config.rs`, `src/i18n_tables.rs`, `src/tests.rs`, `docs/MANUAL.md`, `docs/MANUAL.ja.md`, `docs/MANUAL.ko.md`, `docs/features/app-shell/spec.md`, `docs/features/project-list/spec.md`, `docs/features/local-data/spec.md`, `docs/features/session-lifecycle/spec.md`, `docs/features/status-detection/spec.md`.
