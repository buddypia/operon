# Spec: retry a repeat crash with a growing pause, then stop and say so

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. A session that goes down again (`Lost` or `Failed`) while its last automatic
   restore is still inside its pause is not dropped: it is scheduled, and when the
   pause has passed the frame tick restores it in the same tab and shows the
   existing 「強制終了されたセッションを自動で復元しました: {name}」 toast.
   Pinned by `auto_restore_326_repeat_crash_is_retried_after_its_pause`.
2. The pause after the n-th automatic restore of one streak is
   `AUTO_RESTORE_COOLDOWN_SECONDS × 2^(n-1)`: 15, 30, 60, 120, 240 seconds. After
   `AUTO_RESTORE_MAX_RETRIES` (5) retries beyond the first restore, a further crash
   is not scheduled; the person gets a persistent notice naming the session.
   Pinned by `auto_restore_326_pause_doubles_and_gives_up_after_five_retries`.
3. A scheduled retry is dropped when, by its time, the session is no longer `Lost`
   or `Failed` (the person started, resumed, stopped or removed it), when a
   cancellation is pending for it, or when the person started or resumed it by
   hand (which also clears the streak). Pinned by
   `auto_restore_326_a_handled_session_drops_its_scheduled_retry`.
4. A crash that comes `AUTO_RESTORE_STABLE_SECONDS` (300) or more after the last
   automatic restore starts a new streak: it is restored at once and counts as the
   first. Pinned by `auto_restore_326_a_stable_run_starts_a_new_streak`.

## Behaviour

- First crash: unchanged — restored at once, toast
  「強制終了されたセッションを自動で復元しました: {name}」.
- Crash inside the pause: the session shows as stopped (`Failed`/`Lost`, in 要対応,
  tab kept so its error output can be read), exactly as today; when the pause ends
  it is restored with the same toast. No new message while it waits.
- Crash after the fifth retry: no further retry. Persistent banner
  (`notice`, not brief):
  「{name} は自動復元のあとも繰り返し終了したため、自動での復元を止めました。「再試行」か「再開」を押すと再開できます。」
- 「再試行」/「再開」 by hand: unchanged, and clears the streak and any scheduled
  retry.
- App quit while a retry is scheduled: nothing is persisted for it; the next start
  takes the session through the existing start-up relaunch of open `Lost`/`Failed`
  tabs (change 303).
- A scheduled retry that cannot start the session — its conversation cannot be
  reopened, the launch is refused, or the store write fails — counts as one of its
  retries: it is scheduled again after the next pause, or past the last it stops
  with the banner above. A launch still under way when the pause ends keeps the
  retry waiting for it; so does tmux being unavailable. Pinned by
  `auto_restore_326_a_retry_that_cannot_run_is_not_lost` (found in review).

## Design

Placement: **EXTEND** `src/app/relaunch.rs`, which owns automatic restore and the
cooldown (feature `session-lifecycle`, changes 288, 291, 303).

- `src/config.rs`: `AUTO_RESTORE_MAX_RETRIES: u32 = 5`,
  `AUTO_RESTORE_STABLE_SECONDS: u64 = 300`, next to `AUTO_RESTORE_COOLDOWN_SECONDS`.
- `src/app.rs` `OperonApp`: `auto_restore_streak: HashMap<Uuid, u32>` and
  `scheduled_auto_restore: HashMap<Uuid, Instant>` beside `last_auto_restore`.
  In-memory only; no persisted shape changes.
- `src/app/relaunch.rs`:
  - `auto_restore_streak_at(id, now) -> u32`: 0 with no last restore or when
    `now - last ≥ AUTO_RESTORE_STABLE`, else the recorded streak.
  - `auto_restore_pause(streak) -> Duration`: `AUTO_RESTORE_COOLDOWN × 2^(streak-1)`.
  - `auto_restore_ready` becomes: streak 0, or `now - last ≥ pause(streak)`, and
    streak ≤ `AUTO_RESTORE_MAX_RETRIES`.
  - `record_auto_restore` sets the streak to `streak_at + 1` and drops a scheduled
    entry; pruning covers both new maps.
  - `clear_auto_restore_cooldown` also clears streak and schedule.
  - `schedule_auto_restore(id, name, now)`: streak > max → persistent notice;
    else `scheduled_auto_restore[id] = last + pause(streak)`.
  - `run_scheduled_auto_restores(now)`: returns at once when the map is empty;
    otherwise takes the due entries, keeps those still `Lost`/`Failed`, not
    launching, without a pending cancellation, not a setup session, with tmux, and
    `can_auto_recover_session`, and hands them to `restore_forced_sessions`.
  - `auto_restore_after_resize_gone`: not first look and not ready → schedule.
- `src/app.rs` `apply_session_poll`: a non-first-look crash that can restore but is
  not ready is scheduled (today it is dropped). The frame logic calls
  `run_scheduled_auto_restores(Instant::now())` beside `start_ready_queued_sessions`.
  The map holds only crashed sessions, so the per-frame cost is an empty-map check.
- `src/i18n_tables.rs`: the give-up sentence in every table.

No external command, no background thread, no scan.

## Policy conformance

| Policy | Applies? | How this change satisfies it |
|---|---|---|
| Colour — a new role means three palette rows plus a `DESIGN.md` entry, and WCAG 2.1 AA against every surface | no | The give-up text uses the existing notice banner; no colour is named. |
| Icons — a new mark means an `ICON_*` constant in `src/glyphs.rs` and an `ICON_VOCABULARY` entry | no | No icon. |
| Identifier SSOT — a string two places must agree on lives in `src/config.rs`, and the round trip is what gets tested | yes | The retry ceiling and stable window are constants in `src/config.rs`; the tests read them rather than restating 5 or 300. |
| Durability — see `.claude/skills/durability-invariants/SKILL.md`; schema change means a `STORE_SCHEMA_VERSION` bump | yes | No persisted shape changes. A scheduled retry skips a session with a pending cancellation and one the person stopped (not `Lost`/`Failed`), so a stop is never undone; the restore itself goes through the existing persist-then-launch path. |
| Subprocess safety — new children go through `src/exec.rs`; new launch paths through the gates in `src/agents.rs` | no | No new child; the restore reuses `relaunch_lost_session_attempt` and its launch gates. |
| Documentation — user-facing docs change in all three languages together | yes | `README.md`, `README.ja.md` and `README.ko.md` each say a repeat crash stops at a 15-second cooldown; all three change together to the retry schedule. The feature's `brief.md` and `spec.md` are updated. |
| Local-first — no telemetry, accounts, cloud calls, or new `unsafe` | no | None added. |
| Budgets — any new scan or output path states its byte and item ceiling | no | No scan or output path; the schedule holds at most one entry per session. |

## Flagged concerns

- **Weakens the crash-loop protection** — answered by the person on 2026-11-30
  (「変える (Recommended)」); the loop stays bounded at five retries over about
  eight minutes.

## Acceptance

- `cargo test --locked auto_restore_326` passes the four named tests, and
  `status_291` / `pane_288` / `pane_303` stay green.
- In the built app, killing a CLI session's tmux twice within fifteen seconds brings
  it back after the pause with the restore toast.

## Rejected alternatives

- Unbounded retries — a CLI that crashes on start would loop for ever and spend the
  person's quota.
- Persisting the schedule — the start-up relaunch already restores open
  `Lost`/`Failed` tabs, so a second record would only drift.
- Detecting hung CLIs — no signal tells a hang from a long turn (intent, not in scope).
