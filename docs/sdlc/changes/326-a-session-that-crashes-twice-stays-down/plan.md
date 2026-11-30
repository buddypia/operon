# Plan: retry a repeat crash with a growing pause, then stop and say so

- **Spec**: `./spec.md`
- **Approved**: 2026-11-30
- **Status**: done

## Files that change

| File | Change |
|---|---|
| `src/config.rs` | `AUTO_RESTORE_MAX_RETRIES`, `AUTO_RESTORE_STABLE_SECONDS` / `AUTO_RESTORE_STABLE` |
| `src/app.rs` | two in-memory maps on `OperonApp`; poll schedules instead of dropping; frame logic runs due retries |
| `src/app/relaunch.rs` | streak, pause, ready, record, clear, schedule, run-scheduled; resize-gone path schedules |
| `src/i18n_tables.rs` | the give-up sentence in every table |
| `src/tests.rs` | the four `auto_restore_326_*` tests |
| `README.md`, `README.ja.md`, `README.ko.md` | the cooldown sentence becomes the retry schedule |
| `docs/features/session-lifecycle/spec.md`, `brief.md` | behaviour line 13, the cooldown line, change history |
| `docs/sdlc/changes/326-…/` | records, `verification.yaml`, `mutations.py` |

## Order of work

1. Constants and the two maps (compiles, unused-field warnings aside).
2. Write the four tests; watch them fail (no scheduling exists).
3. Streak / pause / ready / record / clear in `relaunch.rs`.
4. `schedule_auto_restore` and `run_scheduled_auto_restores`; wire the poll, the
   resize-gone path and the frame logic.
5. The i18n rows.
6. `cargo test --locked auto_restore_326 status_291 pane_288 pane_303`, `make q.fast`.
7. Docs: READMEs and the feature spec and brief.
8. `verification.yaml`, `mutations.py`, review, land, package.

## Risks

| Risk | How it shows up | What catches it |
|---|---|---|
| A scheduled retry undoes the person's stop | a stopped session restarts by itself | requirement 3's test sets the session `Cancelled` and with a pending cancellation before the due time |
| The streak never resets, so a session that crashes once a day gives up | a later crash is scheduled instead of restored | requirement 4's test |
| The existing 291 cooldown test breaks because the first retry is now scheduled | `status_291_auto_restore_cooldown_stops_crash_loop_until_manual_retry` fails | running it in step 6 |
| Per-frame cost | stutter | the run returns at once on an empty map; no I/O in it |

## Proof of completion

- `cargo fmt --check` — no output.
- `cargo clippy --locked -- -D warnings` — no output past the compile lines.
- `cargo test --locked auto_restore_326` — 4 passed; each watched failing before step 3.
- `cargo test --locked status_291 pane_288 pane_303` — all pass.
- In the built app: kill a CLI session's tmux, then again within 15 s; it comes back
  after the pause with the restore toast.

## Departures from the plan

- The craft review found that a scheduled retry was dropped when it could not run
  at its time (a launch under way, tmux missing, or a restore that did not start
  the session), leaving the session down in silence. The run now keeps the entry
  while a launch is under way or tmux is missing, and counts a restore that did not
  start the session as a retry, scheduling the next or giving up with the banner.
  `auto_restore_326_a_retry_that_cannot_run_is_not_lost` pins it (F1); the spec's
  behaviour line for a failed scheduled restore changed to match.
