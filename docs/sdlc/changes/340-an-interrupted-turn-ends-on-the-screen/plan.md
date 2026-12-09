# Plan: an interrupted turn ends on the screen

- **Spec**: n/a (`bugfix` route — the finding is below)
- **Approved**: 2026-12-09 (the person's 「333 承認。他も承認するから全て進めて」, approvals.log)
- **Status**: approved

## The finding

While a CLI's hooks report for a session, `session_activity_notifications`
skips the screen reading for it (`continue`). The only way back to the screen
is `HOOK_STALE_AFTER_SECONDS`: thirty minutes with no hook post at all.

Claude Code sends no `Stop` hook when the person interrupts a turn (Esc), and
a CLI that dies mid-turn sends nothing. The last reading the hooks gave is
then `Working` (`UserPromptSubmit`, `PreToolUse` or `PostToolUse`). So the
row reads 作業中, sits in the working filter and counts toward the working
tiles for half an hour, while the pane shows an idle prompt.

## The fix

`hooked_turn_ended_on_screen` in `src/tmux/hooks.rs` decides, per poll, whether
the screen has shown that a hooked turn is over:

- only when the hooks' state is `Working`;
- only when no hook post has arrived for
  `HOOK_WORKING_SCREEN_GRACE_SECONDS` (15 s, in `src/config.rs`). A prompt can
  still be on screen when the turn's first event lands;
- only when the screen reads `Idle` on `ACTIVITY_CONFIRMATIONS` polls in a row,
  the count the screen already needs to settle on idle. Any other reading
  starts the count again.

When it says yes, the app drops the hook state and the screen takes over.
The tracker is left settled on `Idle`, so the handover announces nothing.
The person interrupted the turn, and a turn that died was not finished.

`AwaitingInput` is left alone: a question the hooks reported is answered by
the next hook post, not closed by the screen. An `Idle` hook state needs no
release.

## Files that change

- `src/tmux/hooks.rs`, `src/config.rs`, `src/app.rs`
- `src/tests.rs`, `CHANGELOG.md`, and this change's records

## Verification

- `hook_340_an_interrupted_turn_ends_on_the_screen`, which drives
  `UserPromptSubmit` through `apply_hook_event` and screen readings through
  `session_activity_notifications`, checks four things:
  - a Working that has just arrived is not ended by an idle prompt;
  - after a quiet minute, idle with a working reading in between is not
    enough;
  - two idle readings in a row end it: the hook state is gone, the row reads
    idle, and no notice is sent then or on the next poll;
  - a reported permission question is not ended.
- Failing first: with main's `src/app.rs`, `src/tmux/hooks.rs` and
  `src/config.rs`, the test fails because the hook state is still Working. The
  test names nothing the fix adds, so it builds against main.
- `mutations.py` breaks each condition in turn: the grace, the count, the
  reset, the Working check, the settled tracker, and the app's removal.

## Risks

- A screen classifier that reads a working pane as idle on two polls in a row
  would end a live turn early. The next working reading takes the row back,
  and the turn's own `Stop` still notifies, because its `UserPromptSubmit`
  or tool event restores the hook state first.
- `src/app.rs` is 9499 lines with this change on main's tree, under the 9500
  cap. It merges main after 339, which brings it to about 9058.

## What this change does not do

- It does not shorten `HOOK_STALE_AFTER_SECONDS`, which still governs every
  other hook state.
