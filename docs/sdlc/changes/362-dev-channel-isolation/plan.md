# Plan: A development install that runs beside the stable app

- **Spec**: `./spec.md`
- **Status**: approved

## Files that change

| File | Change |
|---|---|
| `src/config.rs` | `DEV_EXECUTABLE_NAME`, `CHANNEL_ENV`, `DEV_CHANNEL_VALUE`, the two data application names, `DEV_TMUX_SOCKET` |
| `src/store.rs` | `Channel`, `channel`, `channel_data_directory`, `stable_data_file`; data directory per install; no legacy import or legacy lock for the development install |
| `src/tmux.rs` | `tmux_socket` behind every tmux command and the Terminal attach script; `OPERON_CHANNEL` in a development pane; no pane identity in the environment of a tmux command |
| `src/tmux/hooks.rs` | `hook_handoff` in every generated script; `stable_install_holds` in the four installers; `apply_hooks` does nothing on the suite runner's own home, by whatever path it is reached |
| `scripts/package-macos.sh` | `--dev`: bundle name, executable name, bundle ID and icon of the development install |
| `scripts/make-icns.sh` | Optional master image and target arguments |
| `scripts/operon-channel.sh` | `dev [--build] [--full] [--no-open]`, a `dev` line in `status`, and a process named `Operon` or `operon` sorted by the `OPERON_CHANNEL` it was started with |
| `assets/operon-dev-icon-1024.png` | The development install's icon |
| `src/tests.rs` | Fourteen tests and a model check; the unknown-subcommand example becomes `nightly`; the README test requires the new commands; the stand-in `lsof` of change 262 is run once before a test times it |
| `README.md`, `README.ja.md`, `README.ko.md`, `CHANGELOG.md` | The development install, in three languages |
| `docs/features/local-data/spec.md` | Data directory, lock and import per install |
| `docs/features/status-detection/spec.md` | The handoff, the yield rule and its limits |

## Order of work

1. Detect the install and separate the data directory, the legacy import and the locks.
2. Give the development install its own tmux server and mark its panes.
3. Make the hook scripts hand over by pane, and make the development install yield the shared settings files.
4. Package and open the development bundle from the scripts.
5. Tests, documents in three languages, feature specs, this record.

## Proof of completion

- `cargo fmt --check`
- `cargo clippy --locked -- -D warnings`
- `cargo test --locked`
- `python3 docs/sdlc/changes/362-dev-channel-isolation/mutations.py`
- `bash scripts/check-bands.sh`
- `bash scripts/check-readiness.sh docs/sdlc/changes/362-dev-channel-isolation`
- `bash scripts/check-approvals.sh docs/sdlc/changes/362-dev-channel-isolation`
- `bash scripts/check-review.sh --index`

## Departures from the plan

- The yield rule was first "the development install leaves a settings file that names the stable script". On the real machine a development build opened by the suite rewrote all four files. The rule became "the stable install is present with hooks on", which does not read the shared file.
- `the_channel_cli_refuses_missing_bundles_and_unknown_subcommands` used `dev` as its unknown subcommand and so ran the real packager once `dev` existed; it now uses `nightly`.
- Not planned: `apply_hooks` refuses the suite runner's own home in a test build. Two older tests draw a frame, which removed every Operon hook entry from the real settings files on each suite run; that is what emptied the files before the development bundle was opened.
- Not planned: `model_check_362_two_installs_never_share_what_either_owns`. The review gate asks a change to `src/store.rs` for a formal model; this one enumerates every order of starting and quitting the two installs.
- Not planned, added when the person asked for what was left to be solved at its cause:
  - Requirement 13. `pane_288_f5_dead_pane_respawn_unsets_removed_hook_and_account_vars` failed whenever the suite's tmux server had been started from inside an Operon pane; the same inheritance reaches a development build run from a stable pane. It passes on a server this build starts with those variables in its environment, and fails there with the removal undone.
  - The channel CLI sorts a cargo build by the environment it was started with, where it had quit a development `cargo run` with the stable install.
  - The home guard compares resolved paths.
  - `ports_262_stop_does_not_take_a_renamed_holder_for_gone` and `ports_262_stop_never_reports_stopped_without_seeing_it_gone` failed once in a whole run and passed alone. Measured on this Mac: the first run of a script written a moment ago takes 0.3 to 1.2 seconds alone and up to 6.4 seconds when eight start together, the second run 0.04 seconds, and `read_listener` gives `lsof` two. `fake_lsof_262` now runs its script once before handing it over.
- Not done here: the suite's sessions outliving a run on the shared `-L operon_suite` server. Change 363, on `fix/363-suite-tmux-release`, gives each run a server of its own and releases it; a second version here would only collide with it.

- **Committing, pushing and opening the PR were decided without the person's
  answer.** Asked twice — the question tool, then the report — and the reply
  was to go on with what was left, which names neither. Decided once by risk:
  the branch and the PR are the person's own repository, closing the PR and
  deleting the branch undo both, nothing is deleted or rewritten, and the merge
  is not part of it — it stays the person's. Opening the development bundle
  beside the stable app was decided the same way; it was quit again and the
  shared settings were compared before and after.
- **Filed, not done here:** #67 (tests start sessions whose command is a real
  agent CLI), #68 (`backlog_346_concurrent_move_here_has_exactly_one_winner`
  saw two winners once), #69 (deadline tests on a loaded machine).
- **The mutation sweep was cut to what CI can re-run.** CI's first run on this
  branch passed the suite (1836 passed, 0 failed) and failed one obligation:
  the sweep, which did not finish in the 900 seconds one obligation gets. A
  mutation in a Rust source rebuilds the whole test binary, about 69 seconds on
  the runner (change 361's run: 6 mutations, 412 seconds), and the 23 mutations
  needed 18 rebuilds. `mutations.py` now runs 14: the five that rebuild nothing
  first, then one for each of R1, R3, R4, R5, R7, R8, R9, R12 and R13. The
  other nine — second ways to break those, and R6 — still run with
  `OPERON_362_EVERY_MUTATION=1`; here that is 23 of 23 in 425 seconds, and the
  14 take 231.
- **Change 363 landed while this branch was in CI, and the two met in
  `tmux_command`.** Merged so that each keeps what it was for: the suite's
  socket is the run's own (`suite_tmux_socket`, change 363) and comes through
  `tmux_socket`/`tmux_socket_for`, which now take and return the name itself;
  `forget_pane_identity` drops the five identity variables in every build, and
  the suite's own block drops only the two account variables on top. Left
  dropping all seven, that block would have hidden a `tmux_command` that no
  longer calls `forget_pane_identity` from every test. Change 363's test still
  asks for all seven, and its mutation of that block is still caught by the
  two. With it merged, `pane_288_f5` passes in a whole run and the suite ran
  clean here: 1842 passed, 0 failed.
