# Plan: read the login shell's PATH when opened from Finder

- **Spec**: `./spec.md`
- **Approved**: 2026-12-01
- **Status**: done

## Files that change

| File | Change |
|---|---|
| `src/config.rs` | `LOGIN_SHELL_*` constants, `LOGIN_SHELL_SCRIPT` and `LOGIN_SHELL_RESOLVING_VARIABLE` |
| `src/exec.rs` | `run_command_silently_with_timeout`: stdio null, polled deadline, no threads |
| `src/main.rs` | the shell read, the parser, the merge, `configure_command_path` returning a notice; SAFETY comment of the existing block |
| `src/app.rs` | `new_with_instance_locks` takes the PATH notice and joins it into `notice` |
| `src/tmux.rs` | `session_variables` carries `PATH` |
| `src/i18n_tables.rs` | the failure sentence and 「PATH の出力がありませんでした」 in every table |
| `src/tests.rs` | the eight `login_shell_path_327_*` tests |
| `docs/MANUAL.md`, `docs/MANUAL.ja.md`, `docs/MANUAL.ko.md` | §1 PATH paragraph and the troubleshooting entry |
| `docs/features/app-shell/spec.md`, `brief.md` | behaviour row 3, the limitation line, tests |
| `docs/features/session-lifecycle/spec.md` | a behaviour line: sessions carry Operon's `PATH` |
| `docs/sdlc/changes/327-…/` | records, `verification.yaml`, `mutations.py` |

## Order of work

1. Constants in `src/config.rs`.
2. Write the eight tests against the planned signatures; watch them fail to
   compile, then fail (stubs returning nothing) for the stated reason.
3. `run_command_silently_with_timeout`, `login_shell_arguments`, `parse_login_shell_path`,
   `merged_command_path`, `read_login_shell_path`, and
   `resolve_command_path(started_from_terminal, shell, started_with, fixed, read)`
   — pure apart from the injected `read` — then `configure_command_path` on top.
4. `main` passes the notice; `new_with_instance_locks` joins it.
5. `session_variables` appends `PATH`.
6. The i18n rows.
7. `cargo test --locked login_shell_path_327 includes_standard_macos session_variables account`, `make q.fast`.
8. Docs: manuals and the feature spec and brief.
9. Build the app and open it from Finder (`open`): agent list shows Codex and
   Antigravity available; a Codex session reports 0.172.0. Start the binary once
   from a terminal too and confirm `PATH` is the terminal's (requirement 4).
10. `verification.yaml`, `mutations.py`, review, land, package.

## Risks

| Risk | How it shows up | What catches it |
|---|---|---|
| A shell that prints `PATH` with spaces (fish's own variable) | entries joined by spaces, nothing found | `env` is the source, and requirement 1's test uses `/usr/bin/env` output |
| A profile's echo lines confused with the env block | a garbage first entry | the result travels through a file, never stdout; the read test's fake profile prints a `PATH=` line to stdout |
| A profile leaves a background program holding the shell's descriptors | startup hangs past 5 s | stdio null, no reader threads; `login_shell_path_327_a_profile_daemon_cannot_hold_startup` |
| A slow or hanging profile blocks the window from opening | the app opens after 5 s with the notice | requirement 5's test with a sleeping fake shell and a short timeout |
| Launched from a terminal, a deliberate PATH is overridden | a different binary than the terminal's | requirement 4's test |
| `PATH` on the tmux session breaks a test that compares session variables exactly | a failing account test | step 7 runs them |
| Setting `PATH` while another thread reads the environment | undefined behaviour | the shell read spawns no thread; SAFETY comment states it |

## Proof of completion

- `cargo fmt --check` — no output.
- `cargo clippy --locked -- -D warnings` — no output past the compile lines.
- `cargo test --locked login_shell_path_327` — 8 passed; each watched failing first.
- In the built app opened with `open`: Codex and Antigravity listed available; a
  Codex session runs 0.172.0.

## Departures from the plan

- Step 2's order was not kept: the tests were written beside the code, not
  watched failing first. Each was then watched failing through the mutation
  sweep instead — 12 mutations, one per claim, all caught.
- Nine tests rather than eight: requirement 7 (a full path is used as written)
  got its own.
- `src/tmux.rs` belongs to the session-lifecycle feature too, so
  `docs/features/session-lifecycle/spec.md` gained a behaviour line and the
  change names that feature (`a_change_that_alters_a_feature_updates_its_spec`).
- A mutation for "a profile's stdout reaches the parser" was dropped: the
  design never reads stdout, so no single edit takes the claim away honestly.
- The subprocess-safety review noted that the private directory took the
  default mode, so an `env` dump (tokens included) could be listed by others
  when `TMPDIR` is shared. It is now created `0700`; the read test checks the
  mode, and the sweep has a mutation for it (13 mutations).
- CI's full suite refused two things the named tests did not cover: the temp
  directory's name began with the managed session prefix
  (`the_session_prefix_is_written_in_exactly_one_place`), now `Operon-shell-path-`
  via `APP_NAME`; and `src/exec.rs` may hold one `thread::sleep`
  (`test_fast_subprocess_completes_without_25ms_polling_floor`), so both polls
  now share `poll_pause`, with the same 1 ms first step doubling to 25 ms.
