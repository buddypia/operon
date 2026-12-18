# Plan: Native PTY + alacritty_terminal VT grid with text selection, copy/paste, and finished-session selection

- **Spec**: `./spec.md`
- **Status**: approved

## Files that change

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Add `alacritty_terminal = "0.26"` and `rustix-openpty = "0.2"` |
| `src/exec.rs` | Add `PtyChild` and `spawn_pty_streaming` using `rustix-openpty`, `File` I/O, `tcsetwinsize`, and 1 `pre_exec` `unsafe` block |
| `src/terminal.rs`, `src/terminal/engine.rs`, `src/terminal/manager.rs`, `src/terminal/render.rs` | Add VT engine, `TmuxAttachFilter`, async PTY + static finished-session manager, grid painter, selection/scrollbar interaction |
| `src/main.rs`, `src/ui/terminal.rs`, `src/app.rs` | Declare `terminal` module, wire `pty_terminals` / `terminal_grid_cache` / `terminal_click_trackers` / `terminal_context_menu` and `on_exit` shutdown |
| `src/app/terminal_output.rs`, `src/app/screens.rs` | Add `try_ui_vt_terminal_pane`, `ui_live_pty_terminal_pane`, and `ui_terminal_context_menu`; keep `screens.rs` < 9,500 lines |
| `src/i18n_tables.rs` | Add sorted JA/EN/KO entries for selection copy, copy all, and paste |
| `src/tests.rs` | Add 10 `terminal_359_*` unit & live tmux PTY integration tests |
| `docs/features/terminal-pane/spec.md`, `docs/features/app-shell/spec.md`, `docs/features/terminal-pane/brief.md`, `docs/features/index.yaml`, `docs/features/domains.yaml`, `docs/MANUAL.md`, `docs/MANUAL.ja.md`, `docs/MANUAL.ko.md` | Update feature index, domain module list, brief/specs, and JA/EN/KO manuals |

## Order of work

1. Add PTY spawning in `src/exec.rs` (`rustix-openpty` + single `unsafe` block) and core `src/terminal/*` VT engine, manager, and renderer.
2. Wire live Active panes and finished/inactive static VT selection/copy (with cursor suppressed on inactive panes) into `src/app/terminal_output.rs` and `src/app/screens.rs`, plus `src/i18n_tables.rs`.
3. Add comprehensive tests in `src/tests.rs`, update feature/user documentation and SDLC artifacts (`359-native-pty-alacritty-terminal`), verify all local & CI gates, merge PR, and rebuild `/Applications/Operon.app`.

## Proof of completion

- `cargo fmt --check`
- `cargo clippy --locked -- -D warnings`
- `ulimit -n 4096 && cargo test --locked`
- `python3 docs/sdlc/changes/359-native-pty-alacritty-terminal/mutations.py`
- `bash scripts/check-bands.sh`
- `bash scripts/check-readiness.sh docs/sdlc/changes/359-native-pty-alacritty-terminal`
- `bash scripts/check-approvals.sh docs/sdlc/changes/359-native-pty-alacritty-terminal`
- `bash scripts/check-review.sh --index`
- `bash scripts/check-landing.sh HEAD origin/main`
