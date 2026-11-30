# Intent: a session that crashes twice in a row stays down

- **Status**: approved
- **Opened**: 2026-11-30

## Problem

The person asked, in their words: 「強制的に終了したりAIのCLIが止まったら各CLIで
自動でresumeを実行し復元できる仕組みになっていますか？セッションIDを控えるなりにして
絶対復元できるようにしたい」 — when a session is force-killed or its agent CLI
stops, is it resumed automatically in each CLI, and can it be made to always come
back, by keeping the session ID or otherwise.

A survey of the running app answered most of it yes: every CLI's conversation ID
is kept in the store as soon as the CLI reports it, and a crash during a run, or a
terminal found gone at the next start, is resumed in the same tab. One case gives
up for good: a session that goes down again within fifteen seconds of being
brought back is left stopped, and nothing tries it again until the person presses
「再試行」 or restarts the app. A crash that recurs once — a network blip, a CLI
update landing mid-run, a machine waking from sleep — leaves the work stopped
while the person is away.

## Who feels it, and when

Someone running several agents unattended. One agent's CLI crashes, is resumed,
and crashes again a few seconds later for a passing reason. They come back to find
it stopped in 要対応, though a later attempt would have worked.

## Desired outcome

A session that crashes again soon after an automatic restore is tried again by
itself, after a pause that grows each time, and comes back without the person's
help when the cause has passed. Only a session that keeps crashing stops being
retried, and the person is told so in a notice that names it and says how to
bring it back.

The person chose the schedule when asked on 2026-11-30: retries after 15, 30, 60,
120 and 240 seconds — five at most — then stop and say so (「変える (Recommended)」).

## Constraints this change inherits

- macOS only; `eframe`/`egui` 0.37 immediate-mode GUI: no blocking work per frame.
- User-facing text is Japanese; code, comments, and docs are English.
- A stop the person asked for, and a pending cancellation, are never undone by an
  automatic restore (durability invariants).

## Systems likely affected

`src/app/relaunch.rs` (restore and cooldown), `src/app.rs` (the session poll and
the frame tick), `src/config.rs`, `src/i18n_tables.rs`.

## Open questions

None open; the schedule was the person's answer.

## Not in scope

- A CLI that hangs without exiting: nothing tells a long think from a hang, and
  killing it would lose the work this change exists to keep.
- A session with no conversation yet, and two unrecorded sessions in one folder
  that cannot be told apart: both are refused on purpose, so a wrong conversation
  is never opened.
- Retrying across an app restart: the start-up relaunch already takes those.
