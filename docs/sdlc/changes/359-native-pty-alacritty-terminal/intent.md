# Intent: Native PTY + alacritty_terminal VT grid with text selection, copy/paste, and finished-session selection

- **Status**: approved
- **Opened**: 2026-12-18

## Problem

The person asked:
- 「Operon안에 있는 터미널의 내용 드래그하거나 복사가 안되는데 네이티브로 서포트 안해주냐」
- 「너무 복잡하게 생각하는거 아니야 왜 가상 터미널로 했어  네이티브 터미널로 하면 더 빠르고 좋잖아」
- 「어느게 근본적인 해결책이야  시간이 오래걸려도 퍼포먼스와 안정성,  확장성이 좋은 방식을 선택하고 싶어」
- 「1」 (Option 1 — T3 Code / Orca architecture: keep `tmux` as session persistence daemon, attach visible Active panes over a real PTY into `alacritty_terminal`)
- 「2,3,4다 진행해줘」 (extend selection/copy to finished/inactive sessions, complete docs/SDLC artifacts, and ship via PR + rebuild `/Applications/Operon.app`)

Previously, Active terminal panes polled `tmux capture-pane` snapshots into flat `egui::LayoutJob` rows without a real VT cell grid or text selection engine. Users could not drag-select text across lines/columns, double-click words, triple-click lines, Option-drag rectangular blocks, or copy selections with `⌘C` or a right-click menu.

## Who feels it, and when

- Operon users interacting with coding agents or shells in Active terminal panes who expect standard macOS/terminal drag-selection, copy/paste, smooth scrollbar navigation, and direct low-latency PTY streaming.
- Users reviewing logs of finished or failed sessions who also need drag/word/line/block selection and `⌘C` / context-menu copy without spawning a live PTY.

## Desired outcome

1. Keep `tmux` as the detached session persistence daemon across restarts, while attaching visible `Active` panes through a real kernel PTY (`rustix_openpty::openpty` + `tmux attach-session`) into `alacritty_terminal::Term` with gap-free history seeding (`seed_scrollback`) and outer `tmux` alternate-screen suppression (`TmuxAttachFilter`).
2. Render the live VT cell grid in `src/terminal/render.rs` with cached row `Galley`s, selection highlights, right-edge scrollbar scrubbing, edge auto-scroll, `⌘F` search overlays, `⌘/⌥`-click path/URL links, IME preedit, primary drag / double-click word / triple-click line / Option-block selection, `⌘C` copy, context menu (`コピー` / `すべてコピー` / `貼り付け`), and direct key/paste/resize I/O.
3. Render finished/inactive sessions (`Exited`, `Failed`, `Cancelled`, `Lost`) with retained output via cached static `TerminalEngine` grids so users can drag-select, double/triple-click, Option-block select, scroll, and copy (`⌘C` or context menu) with zero cursor painted.
4. Keep `unsafe_blocks` safely within bands (`total = 5 < propose 6` by using `rustix-openpty` + `std::fs::File`), document the feature and user manuals (`JA`/`EN`/`KO`), pass all SDLC gates, ship via PR + CI merge, and update `/Applications/Operon.app`.

## Constraints this change inherits

- Work only in a feature worktree; never commit on `main`.
- Only permissive local-first crates (`alacritty_terminal` Apache-2.0, `rustix-openpty` Apache-2.0/MIT already in `Cargo.lock`), zero telemetry or runtime network calls.
- User-facing copy in Japanese via `tr`/`tf!` with sorted EN/KO entries in `src/i18n_tables.rs`.
- Draw-path modules (`src/app/*`, `src/ui/*`) stay free of subprocesses (`Command::new`) and filesystem I/O; `.spawn(` stays in `src/exec.rs`; `src/app/screens.rs` stays under 9,500 lines; all `#[test]` functions live in `src/tests.rs`.
- Preserve `SessionStatus::Active` snapshot fallback for unit tests that assert `terminal_pane_render_cache`, and ensure inactive panes (`Exited` / `Failed`) draw zero cursors (`cursor_290`).

## Systems likely affected

`Cargo.toml`, `Cargo.lock`, `src/exec.rs`, `src/terminal.rs`, `src/terminal/engine.rs`, `src/terminal/manager.rs`, `src/terminal/render.rs`, `src/main.rs`, `src/ui/terminal.rs`, `src/app.rs`, `src/app/screens.rs`, `src/app/terminal_output.rs`, `src/i18n_tables.rs`, `src/tests.rs`, `docs/features/index.yaml`, `docs/features/domains.yaml`, `docs/features/terminal-pane/brief.md`, `docs/features/terminal-pane/spec.md`, `docs/MANUAL.md`, `docs/MANUAL.ja.md`, `docs/MANUAL.ko.md`.
