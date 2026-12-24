# Intent: The core runtime waits on nothing it does not need

- **Status**: approved
- **Opened**: 2026-12-22

## Problem

The person asked:

- 「전체적으로 퍼포먼스와 확장성, 효율성을 최대한 내도록 근본적으로 코어인프라를 바꿔줘. 한국어/일본어/영어가 자유롭게 입력되고 버그가 없어야 해.」

Operon asks tmux, git, `ps` and the agents' transcripts the same questions over and over, and pays for a new process each time. Measured on the person's Mac against the running application, one `capture-pane` as a child takes 33.0 ms in the middle and 54.9 ms at the 99th percentile; the same question over an open control-mode connection takes 0.29 ms and 0.46 ms. With 40 sessions open, 8 of them writing, the application starts 24.8 processes a second and wakes 313 times a second. The cost grows with the number of sessions, also with those in which nothing happens.

Typing has faults of its own. Text and keys reached tmux by different routes, so they could arrive out of order; Escape waited half a second inside tmux; Ctrl+B and any other tmux prefix never reached the program; a composition half typed when the keyboard moved on was lost or went to the wrong place.

## Who feels it, and when

- Anyone with more than a handful of sessions: fan, battery, and a window that answers late while agents work.
- Anyone typing Korean or Japanese into a terminal pane, or switching between those and English.
- Anyone reading back through a long output while the agent goes on writing.

## Desired outcome

1. What Operon spends follows what happens in the sessions, not how many there are.
2. No frame waits on a process, on tmux or on a program that has stopped reading.
3. Korean, Japanese and English arrive in the program exactly as typed and in the order typed, with every key.
4. What a pane shows, keeps and finds is what tmux has, also through a flood of output.
5. When the fast way is not there, the old way answers, with the same result.

## Constraints this change inherits

- Work only in a worktree; never commit on `main`.
- `src/main.rs`, `src/sys.rs`, `src/store.rs`, `src/models.rs`, `Cargo.toml` and `Cargo.lock` are paused surfaces and are not edited here.
- No new crate and no new `unsafe` block.
- The person's tmux settings and the sessions that are running are left as they are.
- All `#[test]` functions live in `src/tests.rs`.

## Systems likely affected

`src/tmux.rs`, `src/tmux/`, `src/terminal/`, `src/ui/terminal.rs`, `src/text_input.rs`, `src/exec.rs`, `src/git.rs`, `src/meter.rs`, `src/cli.rs`, `src/remote.rs`, `src/app.rs`, `src/app/`, `docs/features/status-detection/spec.md`, `docs/features/terminal-pane/spec.md`.
