# Plan: stop the sessions unused for a day, all at once

## Goal
1. 「使っていないセッションを停止…」 in the command palette (⌘K) lists every
   project's agents whose last answer is 24 hours old or more, longest unused
   first, all ticked, and one press stops the ticked ones.
2. Nothing is lost by it: each conversation can be resumed from the history, and
   whatever a stop could break is not listed.

Why: on 2026-12-24 one Mac held 193 sessions unused for a day out of 251, each
an agent CLI with its own memory. Stopping them one row at a time is what kept
them there.

## Files that change

| File | Role |
|---|---|
| `src/app/idle_stop.rs` | The list, the stop, its record, the sheet (new) |
| `src/app.rs` | The sheet's state, `BackgroundKey::IdleStop` and its result; a single stop waits for the one under way |
| `src/app/screens.rs` | The palette row |
| `src/app/keymap.rs` | The page's shortcuts wait behind the sheet |
| `src/meter.rs` | `SessionMeter::last_turn_at`, from the records it already reads |
| `src/i18n_tables.rs` | English and Korean copy |
| `src/tests.rs` | `idle_392_` tests |
| `docs/features/session-lifecycle/spec.md` | Behaviour 19 |
| `docs/features/palette/spec.md` | The action row |
| `docs/features/status-detection/spec.md` | When the last answer was written |
| `docs/features/session-lifecycle/brief.md`, `docs/features/palette/brief.md`, `docs/features/index.yaml`, `docs/features/domains.yaml` | The feature map |
| `docs/MANUAL.md`, `docs/MANUAL.ja.md`, `docs/MANUAL.ko.md`, `CHANGELOG.md` | For the person using it |

## Decisions
- The age is the last answer's own timestamp in the transcript, not the file's
  time or the terminal's: a restart of the Mac touches both, and every session
  would look used that day.
- It is read by the meter as it totals usage, so no file is read for this. The
  meter reads Claude Code and Codex, so the others are not listed; the sheet
  says which it lists.
- A person presses the button. Operon cannot tell which old session still
  matters, so there is no timer and no setting for one.
- Everyone is ticked on opening, unlike the broadcast sheet: a stop can be
  undone from the history, a line typed into an agent cannot.
- Every cancellation is written with one save before tmux is touched, and one
  background task ends the terminals one after another: 193 saves and 193
  `tmux` processes at once would stall the machine the stop is meant to help.
