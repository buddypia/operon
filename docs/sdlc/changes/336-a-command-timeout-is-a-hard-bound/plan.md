# Plan: a command timeout is a hard bound

- **Spec**: n/a (`bugfix` route — the finding is below)
- **Approved**: supervised — `subprocess` (src/exec.rs) is medium; `drawing` (src/app.rs) and `text` are low
- **Status**: draft

## The finding

Every external tool Operon runs once — git, tmux, gh, the agent CLIs' probes,
the embedder — goes through `run_command_cancellable` in `src/exec.rs`, and
every one of those calls runs inside a background job keyed in
`background_tasks`. Two gaps let a job's key stay there for good, and a key
that stays is work that can never be asked for again until the app restarts
(the poll, a project's changes, a session's start).

1. **The timeout bounded the child, not the call.** The child's stdout and
   stderr were read by two threads that the call `join`ed after the child
   ended. A program the child starts inherits those pipes, and a pipe does not
   end while any holder keeps it open, so the join waited for the grandchild
   too. A timeout killed the child alone and then waited on whatever it had
   started, for as long as that lived — on main, a 15 s timeout around a
   shell whose sleeper held its output came back after 125 s — and with a
   daemon that never closes its inherited descriptors it would not come back
   at all. The same join followed a normal exit, so a command that exited at
   once but left a holder behind hung the caller just the same.
2. **A job that panicked kept its key.** A key leaves `background_tasks` when
   its job's result arrives, and `spawn_background` sent the result from inside
   the job's thread — a panic unwound past the send, nothing arrived, and the
   key stayed. No panicking job has been seen; this is the latent half.

## The fix

`src/exec.rs`:

- The child leads a process group of its own (`process_group(0)`). Cancel,
  the stdout limit and the timeout kill the group (`killpg(SIGKILL)`), so a
  kill reaches what the child started. One new `unsafe` block, with its
  `// SAFETY:` argument: the group id is an unreaped child's.
- The two stream readers forward chunks over a channel instead of being
  joined, and the call reads them until both end or a deadline: 250 ms after a
  kill (the group's descriptors close with it), or the caller's own deadline
  after a normal exit. A holder that left the group, or a program the child
  left running on purpose, keeps its pipe; it no longer keeps the call. The
  reader thread of such a pipe ends at its next read once nobody listens.
- A reader forwards at most `limit` bytes and the read that crosses it, then
  drops the rest, so the channel cannot buffer without bound before the
  stdout-limit kill lands (the old reader dropped the excess itself).
- The post-exit wait looks at the cancel flag as the poll does.

`src/app.rs`: `spawn_background` runs the job under `catch_unwind`; a panic
becomes `BackgroundResult::JobPanicked { key, message }`, whose arm gives the
key back and says so in a notice (「バックグラウンドの処理が途中で止まりました。
もう一度実行できます: …」).

The notice goes through the existing notice slot; nothing is laid out or
drawn differently, so there is no screen to agree (`screen: n/a`).

## Files that change

| File | Change |
|---|---|
| `src/exec.rs` | process group, group kill, deadline-bounded stream collection |
| `src/app.rs` | `catch_unwind` in `spawn_background`, `JobPanicked` and its arm, `panic_message` |
| `src/i18n_tables.rs` | the notice in EN and KO |
| `src/tests.rs` | `a_timeout_reaches_what_the_command_started`, `a_command_that_exits_while_its_output_is_held_still_answers`, `a_job_that_panics_gives_its_key_back` |
| `CHANGELOG.md` | Fixed entry |
| `docs/sdlc/changes/336-a-command-timeout-is-a-hard-bound/` | state, plan, verification, mutations |

## Risks

| Risk | How it shows up | What catches it |
|---|---|---|
| A caller relied on output a program wrote after the child exited | that output is cut at the caller's deadline instead of awaited | review of every caller (none reads a grandchild's output); the suite's git/tmux/hook tests |
| A program the child starts is meant to outlive a *killed* child | the group kill takes it down | only kill paths kill the group; a normal exit leaves it. tmux's server and git's daemons `setsid` out of the group |
| A child in a background group reads the terminal (Operon run from a shell) | SIGTTIN stops it until the timeout kills the group | the outcome is the same bounded timeout as a prompt nobody answers; an app launched from Finder has no terminal |
| `unsafe_blocks` rises 4 → 5 | `check-bands.sh` names the diagnose tier | recorded in state.yaml; diagnose is read-only, the block carries its SAFETY argument |
| The new tests wait on a loaded machine | a 15 s deadline each | measured: at load 200 the shell took over 2 s to start a sleeper; the bounds sit far from both sides |

## What this change does not do

- `JobPanicked` gives the key back; it does not undo in-flight state a caller
  set before spawning (a launch overlay, a restore modal, `quiet_launches`).
  Those overlays can be dismissed; per-key cleanup is its own change.
- `run_command_silently_with_timeout` (change 327) and `spawn_piped_streaming`
  are unchanged: the first already waits on no pipe, the second's child is
  long-lived and has its own kill path.
