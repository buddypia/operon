# Plan: one tmux listing per poll

- **Spec**: n/a (`refactor` route — what each session reads as does not change)
- **Approved**: 2026-12-09 (the person's 「333 承認。他も承認するから全て進めて」, approvals.log)
- **Status**: approved

## The finding

`request_session_poll` runs every two seconds while any session is live. For
each one it asked tmux on its own:

- `tmux list-panes -t <name>` for liveness (`tmux_observation`);
- for an agent that is alive, `tmux capture-pane` for its screen;
- for a terminal that is alive, a second `tmux list-panes -t <name>` for its
  device, then `ps -t <device>` (`tmux_foreground_cli`).

Each process goes through `run_command_with_timeout`, which starts two reader
threads. With twenty agent sessions that is forty processes and a hundred
threads every tick, counted from the code. That cost is spent while the app
sits idle, and it scales with the number of sessions.

The audit's verifier refuted part of the original claim. The screen capture
cannot be skipped for sessions with fresh hooks, because it also feeds the
conversation preview in the session list. The control-mode streams cover only
the terminals on screen, not liveness. What stands is the per-session
liveness call. One `list-panes -a` answers it for every session at once.

## The change

`src/tmux.rs`:

- `tmux_panes()` runs one `tmux list-panes -a` with the format
  `window_active, pane_dead, pane_dead_status, pane_tty, session_name`. The
  name comes last, so a name holding a tab stays whole.
- `tmux_panes_result(success, stdout, stderr)` keeps each session's panes in
  its current window, since that is what `list-panes -t <name>` lists.
- `TmuxPanes::observation(name)` reads those panes through the existing
  `parse_tmux_observation`. A session the listing does not name is `Gone`,
  which is what `can't find session` meant. A refused listing reads for every
  session the way `tmux_error_state` reads it for one: no server running is
  `Gone`, a permission error is `Unknown`, and a timeout is `Unknown`.
- `TmuxPanes::device(name)` is the first pane's device, read through the
  existing `pane_device`.
- `foreground_cli_on(device)` is the `ps` half of `tmux_foreground_cli`.
  `tmux_foreground_cli` stays for its test only (`#[cfg(test)]`).

`src/app.rs`: the poll's job reads the listing once and hands it to the
per-session workers. They still capture each live agent's screen.

Per tick, the poll starts one `list-panes`, then a `capture-pane` per live
agent and a `ps` per live terminal. Before, it started one or two
`list-panes` per session on top of those.

One difference, and it is a correction: the name is matched exactly. tmux's
`-t <name>` falls back to a window of that name, or to a session whose name
begins with it. Managed names are a prefix plus eight hex digits, so this did
not bite them. A terminal adopted under any other name could have been read
from another session.

## Files that change

- `src/tmux.rs`, `src/app.rs`
- `docs/features/status-detection/spec.md`: an invariant, the symbols and the
  decision
- `src/tests.rs`, `CHANGELOG.md`, and this change's records

## Verification

- `poll_344_one_listing_reads_every_session`, a pure test, feeds a listing to
  `tmux_panes_result` and checks:
  - a live, a dead (exit 2) and a missing session;
  - a session whose current window is dead while another of its windows
    lives, read as dead, as `list-panes -t` reads it;
  - a name holding a tab, and a name that is only a prefix of a live one;
  - the device;
  - a refused listing, with no server (`Gone`) and with a permission error
    (`Unknown`);
  - that `request_session_poll` calls `tmux_panes()` once, and neither
    `tmux_observation` nor `tmux_foreground_cli`.
- `poll_344_the_listing_agrees_with_tmux_per_session` runs on the suite's own
  tmux server (`-L operon_suite`). For a live, a dead and a gone session, the
  listing's reading equals `tmux_observation`'s, and the live terminal's
  device equals what `list-panes -t` names. CI has no tmux, so there the test
  returns at once. Locally it runs.
- The poll's existing tests (`session_poll`, `status_291`, `pane_288`,
  `every_terminal`, `unstarted_308`, `session_activity`, relaunch, lost and
  exited) still pass. Their tests did not change.
- `mutations.py` makes these mistakes one at a time:
  - counts every window;
  - reads a missing session as unknown;
  - ignores a refused listing;
  - cuts the name at a tab;
  - goes back to a call per session.

  Each must turn the pure test red. None needs tmux, so CI can rerun them.

## Risks

- One slow or hung `list-panes -a` now delays every session's reading. Before,
  only that session's reading waited. Both are bounded at five seconds, and
  the poll waited for its slowest session anyway.
- The listing includes sessions that are not Operon's. Only names Operon asks
  about are read.

## What this change does not do

- It keeps the screen capture per session, because the preview needs it.
- It adds no launch epoch to poll results. The race the audit raised there is
  unproven.
- It leaves `run_command_with_timeout`'s reader threads alone.
