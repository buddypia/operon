# Spec: Native PTY + alacritty_terminal VT grid with text selection, copy/paste, and finished-session selection

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. `TerminalEngine` parses xterm/VT ANSI sequences into an `alacritty_terminal` cell grid with 256-color/truecolor styling, CJK wide-character column spacing, and bounded scrollback history. Pinned by `terminal_359_vt_engine_parses_truecolor_wide_chars_and_scrollback`.
2. `TerminalEngine::seed_scrollback` ingests `tmux capture-pane` ANSI history cleanly above row `0` with zero blank gap for both short and multi-screen histories. Pinned by `terminal_359_seed_scrollback_stitches_without_gap_for_short_and_long_history`.
3. `TmuxAttachFilter` suppresses outer `tmux attach-session` alternate-screen private mode toggles (`?1049`, `?47`, `?1047`) so primary scrollback stays navigable while regular terminal content renders cleanly. Pinned by `terminal_359_outer_alt_screen_suppressed_keeps_scrollback`.
4. Simple primary-button drag selection accurately extracts multiline ASCII and CJK wide-character text without wide-spacer artifacts. Pinned by `terminal_359_simple_drag_selection_extracts_multiline_and_wide_chars`.
5. Double-click semantic word selection and triple-click line selection extract trimmed words and full lines cleanly. Pinned by `terminal_359_semantic_double_click_and_triple_click_line_selection`.
6. Option-drag (`SelectionType::Block`) extracts rectangular column slices across multiple rows. Pinned by `terminal_359_block_selection_extracts_column_rectangle`.
7. `encode_terminal_key_bytes` and `encode_terminal_paste_bytes` preserve `Shift+Enter` newline semantics (Change 264), `TermMode::APP_CURSOR` sequences, `Ctrl`/`Alt` chords, line-ending normalization to `\r`, and `TermMode::BRACKETED_PASTE` sanitization/framing. Pinned by `terminal_359_key_and_paste_encoding_handles_shift_enter_app_cursor_ctrl_and_bracketed_paste`.
8. `terminal_vt_events` translates `egui::Event::Copy` without emitting PTY bytes and suppresses the confirmation `Enter` during active IME composition/commit (Change 014). Pinned by `terminal_359_vt_events_detects_copy_and_preserves_ime_enter_suppression`.
9. `spawn_pty_streaming` + `PtyTerminalManager` attach a real PTY to a live `tmux` session via `tmux attach-session`, stream echoed output and accept keystrokes, and detach cleanly on shutdown without killing the underlying `tmux` session. Pinned by `terminal_359_pty_attaches_to_real_tmux_streams_output_accepts_input_and_detaches_cleanly`.
10. Finished/inactive sessions with retained output render via cached static VT grids (`PtyTerminalManager::ensure_static`) supporting drag, double-click, and block selection plus `⌘C` / context-menu copy across unchanged frames with `draw_cursor = false` (`caret_anchor = None`). Pinned by `terminal_359_finished_session_supports_drag_selection_and_copy_without_cursor`.

## Behaviour

- `PtyTerminalManager` keeps `tmux` as the persistent backend session owner; closing or hiding a pane drops the PTY master (`SIGHUP` to `tmux attach-session`), leaving the background `tmux` session and agent process untouched.
- Alternate-screen CLI wheel scrolling continues to probe inner `tmux` alternate/mouse flags (`probe_inner_mouse` on a background thread) and forwards wheel events (`terminal_vt_wheel_bytes`), whereas normal-screen panes scroll `alacritty_terminal`'s local scrollback directly.
- Non-live `Active` panes in unit tests continue to fall back to `ui_terminal_pane` + `TerminalPaneRenderCache` so snapshot render-cache invariants stay intact.

## Design

- **NEW** `src/exec.rs::{PtyChild, spawn_pty_streaming}`: opens a kernel PTY pair via `rustix_openpty::openpty` (atomic/explicit `FD_CLOEXEC`, `IUTF8` input mode), clones stdio safely for child stdin/stdout/stderr, runs `setsid` + `ioctl(0, TIOCSCTTY, 0)` inside one `unsafe` `pre_exec` block, and exposes safe `File`-backed read/write and `rustix::termios::tcsetwinsize` resize.
- **NEW** `src/terminal/{mod.rs, engine.rs, manager.rs, render.rs}`: encapsulates `alacritty_terminal::Term` + `TmuxAttachFilter`, async background PTY attach/read/paste/probe lifecycle, static finished-session VT cache (`StaticTerminalPane`), and row-galley cached `egui` cell-grid rendering and pointer interaction.
- **EXTEND** `src/app/terminal_output.rs` and `src/app/screens.rs`: route visible `Active` live PTY panes and finished static-VT panes through `try_ui_vt_terminal_pane` + `ui_live_pty_terminal_pane` + `ui_terminal_context_menu` while keeping `src/app/screens.rs` under 9,500 lines and free of `Command::new(`.
- **EXTEND** `src/i18n_tables.rs`: add sorted JA/EN/KO translations for `"すべてコピー"`, `"貼り付け"`, and `"選択範囲をコピーしました。"`.

## Policy conformance

| Policy | Applies? | How satisfied |
| --- | --- | --- |
| Local-first, zero runtime network | Yes | `alacritty_terminal` and `rustix-openpty` run completely offline on the local macOS PTY and `tmux` socket. |
| Approval gate on `dependencies` and `unsafe-and-path` | Yes | Explicit person approvals logged in `approvals.log` for adding `alacritty_terminal`/`rustix-openpty` and touching `src/main.rs` (`unsafe_blocks` total kept at 5 < propose 6). |
| Draw-path isolation (`src/app/*`, `src/ui/*`) | Yes | Clipboard `pbpaste`, `tmux attach-session`, and `tmux display-message` mouse probes run on background threads in `src/terminal/manager.rs`; draw code touches zero processes or files. |
| Subprocess ownership (`src/exec.rs`) | Yes | Only `src/exec.rs` invokes `.spawn(` / `pre_exec`; every worker thread uses `std::thread::spawn` and joins cleanly on shutdown. |

## Flagged concerns

- **Outer tmux alternate screen**: `tmux attach-session` emits `?1049h` for the client display, which would clear primary scrollback if forwarded verbatim; `TmuxAttachFilter` intercepts `?1049`/`?47`/`?1047` so scrollback stays intact while `probe_inner_mouse` still detects inner fullscreen programs (`vim`, `less`, etc.) for wheel forwarding.
- **`unsafe_blocks` control band**: `docs/sdlc/bands.yaml` sets `propose` at `6`; using `rustix_openpty::openpty`, `std::fs::File` read/write, and `rustix::termios::tcsetwinsize` eliminates 6 raw `libc` `unsafe` blocks in `src/exec.rs` so total `unsafe_blocks` stays at `5` (below `propose`).
- **Finished-session cursor and cache invariants**: Existing `terminal_pane_render_cache_*` tests expect `SessionStatus::Active` synthetic test panes without a live PTY to use `ui_terminal_pane`, while `cursor_290` asserts inactive (`Exited` / `Failed`) panes draw zero cursors; scoping static VT engines to `!has_live && status != SessionStatus::Active` with `draw_cursor = false` satisfies both constraints.

## Acceptance

- All 10 `terminal_359_*` tests pass, alongside all `cursor_290`, `terminal_pane_render_cache`, and `perf_322` tests.
- `cargo fmt --check`, `cargo clippy --locked -- -D warnings`, `ulimit -n 4096 && cargo test --locked`, `bash scripts/check-bands.sh`, `bash scripts/check-readiness.sh`, `bash scripts/check-approvals.sh`, `python3 docs/sdlc/changes/359-native-pty-alacritty-terminal/mutations.py` (6/6 caught), and `bash scripts/check-landing.sh HEAD origin/main` all pass cleanly.

## Rejected alternatives

- **Scraping tmux captures with an `egui` overlay selection (`capture-pane` diffing)**: fragile across wrapped lines, full-screen TUIs, wide CJK glyphs, and color runs, with polling latency rather than real PTY streaming.
- **Replacing `tmux` completely with custom PTY session persistence**: would drop `tmux` background daemon survival across Operon restarts and crash recovery without a separate session-server daemon.
