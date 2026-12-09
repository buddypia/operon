# Plan: sends to a pane leave the frame

- **Spec**: n/a (`bugfix` route — the finding is below)
- **Approved**: 2026-12-09 (the person's 「333 承認。他も承認するから全て進めて」, approvals.log)
- **Status**: approved

## The finding

Typed input reaches a pane off the frame (`queue_terminal_input`, through
`spawn_background`). Four clicks that hand text to an agent's pane did not:

- `send_diff_comments`: review notes' 「セッションにまとめて送る」;
- `fix_commit_failure_with_ai`: a commit failure's 「AI で修正」. It also read
  the branch with `git` on the frame to build the prompt;
- `send_editor_context_to_agent`: the editor's 「エージェントに送る」 for an
  excerpt;
- `send_recent_terminal_error_to_agent`: the pane menu's
  「直近のエラーをエージェントに送る」.

Each called `tmux_send_input` on the frame. That runs one `tmux send-keys`
(the text, then Enter) with a five-second bound. A tmux server under
load, or one that has stopped answering, held the whole window for up to five
seconds per click: no repaint, no input, no other pane.

## The fix

`src/app/agent_send.rs` holds one path for all four:

- `send_to_agent(session, tmux name, what, text)` runs the text and Enter
  through `spawn_background` under a new key, `BackgroundKey::AgentSend(session)`.
  The text is a closure, so the commit-fix prompt reads `git` off the frame
  too. A second click while a send to the same pane is in flight is the same
  click twice and starts nothing, as `spawn_background` already does for every
  key.
- `AgentSend` says what was sent (review notes with their project and count,
  the commit fix, a code excerpt, a terminal error), so the answer can say so.
- `finish_agent_send` handles `BackgroundResult::AgentInputSent`: it gives the
  key back and sets the notice each click set before, word for word. Review
  notes are marked sent, and saved, only when tmux took them, as before.

The key names no session for repaint purposes, so the answer repaints the
window even when the pane is not on screen. Review notes are often sent from
the changes panel with the agent's pane hidden.

## Files that change

- `src/app/agent_send.rs` (new), `src/app.rs`, `src/app/screens.rs`
- `docs/features/index.yaml`, `docs/features/domains.yaml`,
  `docs/features/terminal-pane/spec.md`: the new module belongs to
  terminal-pane and to the sessions domain, and the spec says what a send does
- `src/tests.rs`, `CHANGELOG.md`, and this change's records

## Verification

- `sends_342_a_click_returns_before_tmux_answers` clicks all four against a
  session whose pane does not exist. Each click returns with no notice set,
  and the refusal arrives as the notice later. The review note tmux refused
  is not marked sent. The test names only what main already has, so it builds
  against main.
- `sends_342_an_answer_says_what_was_sent` drives `finish_agent_send`: the key
  comes back on a failure, a refused note stays unsent, a taken note is marked
  sent, and each kind of send says what it sent.
- Failing first: with main's `src/app.rs` and `src/app/screens.rs`, and the
  second test set aside because it names the new API, the first test fails at
  the review note's click: the notice is already set when the click returns.
- `mutations.py` sends on the frame again, marks notes sent on a failure,
  never marks them, keeps the key, and drops the answer. Each must turn a test
  red. No mutation needs tmux: CI has none, and the test needs only tmux's
  refusal, which a missing tmux gives too.

## Risks

- The notice now comes a moment after the click instead of with it. A send
  that tmux takes at once answers on the next frame.
- `src/app.rs` loses lines (9053 on main, 9035 with this change), and
  `src/app/screens.rs` is 9399, both under the 9500 cap.

## What this change does not do

- It does not change what is sent or how tmux types it.
- It leaves the broadcast to waiting agents (`src/app/broadcast.rs`) alone:
  that already goes through `queue_terminal_input`.
