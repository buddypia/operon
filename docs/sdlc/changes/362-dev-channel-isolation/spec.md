# Spec: A development install that runs beside the stable app

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. A process is the development install when its executable is named `OperonDev` or `OPERON_CHANNEL` is `dev`; either is enough and nothing selects the stable install. Pinned by `dev_362_the_install_is_read_from_the_executable_name_or_the_environment`.
2. The suite runs as the stable install unless a test asks otherwise, whatever pane it is run in. Pinned by `dev_362_a_test_is_the_stable_install_unless_it_says_otherwise`.
3. The development install keeps its data in `com.local.operon-dev`, the stable install in `com.local.operon`, and the stable copy of a development file is found beside it. Pinned by `dev_362_each_install_keeps_its_own_data_directory`.
4. The development install imports no earlier build's store and takes no lock outside its own directory. Pinned by `dev_362_what_an_earlier_build_left_is_the_stable_installs`.
5. Every tmux the development install runs, and the command Terminal is asked to run, names the `operon-dev` server; the stable install stays on the default one. Pinned by `dev_362_the_development_install_drives_a_tmux_server_of_its_own`.
6. A development session's pane carries `OPERON_CHANNEL=dev`; a stable session's pane does not. Pinned by `dev_362_a_development_session_says_which_install_started_it`.
7. A hook script hands the event to the script of the same name beside the pane's `OPERON_HOOK_ENDPOINT` when that is another, executable file, and otherwise handles it itself. Pinned by `dev_362_a_hook_script_hands_the_event_to_the_install_that_started_the_pane`.
8. While the stable install's script for a CLI exists and the stable install's hooks are on, the development install neither installs nor removes anything in that CLI's settings files; otherwise it writes as usual, and the stable install never yields. Pinned by `dev_362_leaves_a_settings_file_the_stable_install_holds`.
9. `scripts/package-macos.sh --dev` names the bundle's executable what the app reads as the development install. Pinned by `the_development_bundle_is_named_as_the_app_reads_it`.
10. `scripts/operon-channel.sh dev` packages with `--dev` and opens the development bundle. Pinned by `dev_362_the_channel_cli_builds_and_opens_the_development_install`.
11. `scripts/operon-channel.sh dev` quits only a running development install, never the stable one. A process named `Operon` or `operon` is the install it was started as: `OPERON_CHANNEL=dev` in its environment, the app's own rule, makes a cargo build the development install's to quit and not the stable commands'. Pinned by `dev_362_the_channel_cli_quits_only_the_install_it_is_opening`.
12. A test never installs or removes hooks in the home folder of whoever runs the suite: `apply_hooks` does nothing there in a test build, and the folder is the real one through a link too. Pinned by `dev_362_a_frame_drawn_by_the_suite_leaves_the_homes_hooks_alone` and `dev_362_the_real_home_is_recognised_through_a_link`.
13. No tmux the app runs is handed `OPERON_SESSION`, `OPERON_LAUNCH_TOKEN`, `OPERON_HOOK_ENDPOINT`, `OPERON_HOOK_SOCKET` or `OPERON_EXECUTABLE` from the app's own environment, so a tmux server started by a build that was itself run in another install's pane does not give its panes that pane's identity. Pinned by `dev_362_a_tmux_started_from_a_pane_does_not_inherit_the_panes_identity`.

## Behaviour

- Stable: bundle `Operon.app`, ID `local.operon`, data `com.local.operon`, the default tmux server. Nothing about it changes, so a build from before this change is the stable install.
- Development: bundle `Operon Dev.app`, ID `local.operon.dev`, executable `OperonDev`, its own icon, data `com.local.operon-dev`, tmux server `operon-dev`. It starts empty: projects, sessions, settings, remote pairing and the search model are its own.
- `cargo run` is the stable install; `OPERON_CHANNEL=dev cargo run` is the development install. Its process is named `operon` either way, so `scripts/operon-channel.sh` reads what the process was started with, as the app does: `dev` quits it and the stable commands leave it.
- A development build is usually started from a pane of the stable app. That pane's `OPERON_SESSION` and hook socket are in the build's environment, and a tmux server keeps the environment of whatever started it as the default for every pane: without requirement 13 a pane that sets none of its own — one respawned as a plain shell, as `pane_288_f5_dead_pane_respawn_unsets_removed_hook_and_account_vars` does — shows the `OPERON_SESSION` and launch token of the pane the build was started in, which are what a hook script reports with. Seen in that test's shell on a server started with those variables in the environment, and gone with the removal in place; that the stable install then takes such an event as its own session's is inferred from the script, not observed.
- The CLI settings files hold one Operon entry per event, recognised by script name, so they cannot name both installs. The stable install owns them while it is present with hooks on. A development pane's events still reach the development install: the script reads the pane's own socket, and hands over to the pane's own script when that differs.
- Known limits of requirement 8: stable data left behind after the stable app is deleted still holds the files; if the stable entry is missing, development sessions report by screen until the stable install next starts; the development install's settings screen shows 「フック 導入済み」 while yielding.

## Design

- **NEW** `src/store.rs::Channel`, `channel`, `channel_data_directory`, `stable_data_file`, and `with_test_channel` for tests. The install is read once from `current_exe` and the environment, not from stored data, because it decides which data is read.
- **EXTEND** `src/store.rs::app_data_directory`, `legacy_app_data_files`, `legacy_brand_instance_lock_file`: per install; the last two are empty for the development install.
- **EXTEND** `src/tmux.rs::tmux_command`, `open_tmux`, `session_variables_with_path`: `-L` from `tmux_socket` (`tmux_socket_for`: the suite's server in a test build, the install's otherwise), `forget_pane_identity` on every tmux command, and `OPERON_CHANNEL` in a development pane.
- **EXTEND** `src/tmux/hooks.rs`: `hook_handoff` at the top of every generated script; `stable_install_holds` before any settings file is read or written in the four installers; `suite_would_touch_the_real_home` at the top of `apply_hooks`.
- **EXTEND** `scripts/package-macos.sh --dev`, `scripts/make-icns.sh` (optional master and target), `scripts/operon-channel.sh dev` and its `started_as_dev`, which sorts a process named `Operon` or `operon` by `OPERON_CHANNEL`.

## Policy conformance

| Policy | Applies? | How satisfied |
| --- | --- | --- |
| Local-first, zero runtime network | Yes | No network call is added; the change is paths, a tmux flag and shell text. |
| Approval gate on `store` and `bundle-swap` | Yes | The person's 「進めて」 to the proposal naming both is recorded in `approvals.log`. |
| `unsafe-and-path` untouched | Yes | `src/main.rs` and `src/sys.rs` have no diff; the install is detected in `src/store.rs`. |
| A CLI's settings file belongs to the person | Yes | The development install writes less than before, never more; foreign entries are handled by the unchanged installers. |
| A hook never fails its CLI | Yes | The handoff is one `exec` guarded by `-x`; with no endpoint or no other script the script runs as before. |
| Tests in `src/tests.rs`, README in three languages | Yes | Fourteen tests and one model check added there; the three READMEs gain the same section and `the_readmes_document_the_channel_cli` requires it. |

## Flagged concerns

- **A shared settings file was rewritten during development**: an existing test ran `operon-channel.sh dev` as its example of an unknown subcommand, which after this change built and opened a real development bundle, and that build, under an earlier yield rule that looked for the stable script's path inside each file, rewrote the four hook files to its own scripts. The test now uses `nightly`, both new CLI tests fake the packager and `open`, and the rule no longer reads the file at all.
- **Why the stable entries were not in those files**: two tests that predate this change draw a whole frame, a frame starts the hook install against the real home folder, and a test app finds no CLI installed and so removes every Operon entry. The suite run that opened the development bundle had already emptied the files minutes earlier, which is what the earlier rule read as free to take. Reproduced under a throwaway home, and closed by requirement 12 rather than in those two tests, so the next test that draws a frame is covered too.
- **Sourcing a path from the environment**: the handoff runs a script found beside `OPERON_HOOK_ENDPOINT`. Every script already sources that same path on every event, so a process able to set it could already run code in the hook; the handoff adds no new trust.
- **Reading another process's environment**: `started_as_dev` asks `ps -E` about one process the script already found by name and prints nothing of the answer. `ps` shows no environment for a system binary, so the test stands in for `ps`; the real one was tried by hand against a process started both ways.
- **A shared suite server keeps what started it**: requirement 13 stops this build handing a pane's identity to a server it starts. A `-L operon_suite` server that another worktree's run started from a pane still has it, and `pane_288_f5_dead_pane_respawn_unsets_removed_hook_and_account_vars` fails there until that server ends. Change 363, on its own branch, gives each run of the suite a server of its own; this change does not repeat it.
- **The stable install's script text changes too**: the handoff is in every generated script, so the stable install's next start rewrites its scripts with four more lines. In a stable pane the endpoint is beside the script itself, the paths are equal, and nothing is handed over.

## Acceptance

- The fourteen tests named above and `model_check_362_two_installs_never_share_what_either_owns` pass, with `cargo fmt --check`, `cargo clippy --locked -- -D warnings` and `cargo test --locked`.
- `python3 docs/sdlc/changes/362-dev-channel-isolation/mutations.py` catches every mutation.
- `bash scripts/check-bands.sh`, `bash scripts/check-readiness.sh docs/sdlc/changes/362-dev-channel-isolation` and `bash scripts/check-approvals.sh docs/sdlc/changes/362-dev-channel-isolation` pass.
- A packaged development bundle reports `local.operon.dev`, `Operon Dev` and `OperonDev` in its `Info.plist` and verifies with `codesign`.

## Rejected alternatives

- **A setting in the store that says which install this is**: the store's location is what the answer decides, so it cannot be read from the store.
- **A compile-time feature flag**: two build configurations double the gate's work, and `cargo run` could not be switched without rebuilding.
- **Yield only when a settings file already names the stable script**: this was built first and failed on the real machine; what a shared file contains at one instant is not evidence of who owns it.
- **Two Operon entries per event, one per install**: every event would run two scripts, removal by script name would no longer be exact, and Codex's trust hashes are keyed by entry index.
- **Making `/Applications/Operon.app` the development install**: it changes what the release flow replaces and which data the person's everyday app opens, which is a separate decision from adding a development install.
