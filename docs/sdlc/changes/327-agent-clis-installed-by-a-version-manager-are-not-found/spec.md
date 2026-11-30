# Spec: read the login shell's PATH when opened from Finder

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. Opened outside a terminal, Operon reads `PATH` from the person's login shell
   once, at startup, and puts its entries first, so a CLI installed by mise,
   nvm, asdf, volta, pnpm, bun, or a profile-added folder is found by its plain
   name. Pinned by `login_shell_path_327_is_read_from_the_persons_shell`
   (a fake shell whose profile prints a `PATH=` line to stdout and sets
   `noclobber`, then runs the real script)
   and `login_shell_path_327_parses_only_the_path_record`.
2. The merged `PATH` lists the shell's entries in their order first, then
   entries Operon was started with that the shell lacked, then the four fixed
   folders that exist and are still missing; no entry appears twice. Pinned by
   `login_shell_path_327_merges_shell_first_without_duplicates` and the
   existing `includes_standard_macos_agent_install_locations_in_command_path`.
3. The shell is `$SHELL`, falling back to `/bin/zsh`, run with `-i -l -c`;
   `csh` and `tcsh`, which refuse `-l` beside other flags, run with `-i -c`.
   With `-i -c` csh and tcsh read `.tcshrc`/`.cshrc` but not `.login`. A shell
   that cannot run the POSIX-style redirect in the script (nushell, PowerShell)
   ends in requirement 5's notice.
   Pinned by `login_shell_path_327_uses_flags_each_shell_accepts`.
4. Opened from a terminal (standard input is a terminal), the shell is not run:
   the `PATH` Operon was started with is already the shell's, and the person may
   have set it on purpose. The four fixed folders are appended as today.
   Pinned by `login_shell_path_327_is_skipped_when_started_from_a_terminal`.
5. A shell that cannot be started, writes no usable `PATH`, writes more than
   256 KiB, or runs past 5 seconds — including a profile that leaves a
   background program running with the shell's descriptors — leaves
   `PATH` as it is today (started-with plus the four folders), and the person is
   told once, at startup, in the notice banner. The 5 seconds is a hard bound:
   nothing waits on a pipe a background program could hold. Pinned by
   `login_shell_path_327_failure_keeps_todays_path_and_says_why` and
   `login_shell_path_327_a_profile_daemon_cannot_hold_startup`.
6. A managed agent session runs with the same `PATH` Operon checked the command
   against: the session is created with `PATH` in its environment, so a tmux
   server started earlier by another program cannot run a different `codex`.
   Pinned by `login_shell_path_327_sessions_carry_operons_path`.
7. A launch command whose executable is written as a full path is checked and run
   as written (unchanged behaviour, pinned so it stays). Pinned by
   `login_shell_path_327_a_full_path_is_used_as_written`.

## Behaviour

- Normal case: nothing is shown. Choosing Codex or Antigravity on the launch
  screen starts the same version the terminal runs.
- The shell's `PATH` could not be read (requirement 5): the notice banner, which
  stays until closed, says
  「シェルの PATH を読み取れませんでした（{reason}）。標準の場所（Homebrew など）だけで CLI を探します。」
  where `{reason}` is the error text already produced by `src/exec.rs`
  (timeout, start failure) or 「PATH の出力がありませんでした」.
- A CLI still not found: unchanged — the existing
  「{selected_agent} が PATH 上に見つかりません。インストールしてから、「設定」で「ツールを再確認」を押してください。」
  notice, and 「'{executable}' が PATH 上に見つかりません。」 on a start.
- 「ツールを再確認」 re-reads the folders of the `PATH` taken at startup; a CLI
  installed into a folder the shell gained later needs Operon restarted. Stated
  in the manual's troubleshooting entry.
- Interrupted: the read is bounded by its 5-second timeout and runs before the
  window exists; there is no partial state.

## Design

Placement verdict: **EXTEND** — `configure_command_path` in `src/main.rs`
(feature `app-shell`, spec row 3) already owns `PATH` for the process; it grows
the shell read. Route `modify`.

- `src/config.rs`: `LOGIN_SHELL_FALLBACK = "/bin/zsh"`,
  `LOGIN_SHELL_TIMEOUT = 5 s`, `LOGIN_SHELL_OUTPUT_MAX_BYTES = 256 KiB`,
  `LOGIN_SHELL_ENV_MARKER` (a fixed unlikely string), and
  `LOGIN_SHELL_RESOLVING_VARIABLE = "OPERON_RESOLVING_ENVIRONMENT"` so a profile
  can tell the read apart.
- `src/main.rs`:
  - `configure_command_path() -> Option<String>` returns the failure notice.
  - `login_shell_arguments(shell) -> [..]` and `LOGIN_SHELL_SCRIPT`:
    `/usr/bin/env > "$OPERON_RESOLVING_ENVIRONMENT"`. `env` prints the
    exported `PATH` colon-joined in every shell, fish included; the absolute path
    skips aliases and functions. Profile output on stdout never reaches the
    parser. `env -0` was rejected: not every supported macOS has it.
  - `read_login_shell_path(shell, timeout) -> Result<OsString, String>` creates
    a private directory under the temp directory (UUID name) and names a file
    inside it that does not exist yet — so a profile's `noclobber` cannot refuse
    the redirect — runs the shell with
    `OPERON_RESOLVING_ENVIRONMENT=<that file>` and `DISABLE_AUTO_UPDATE=true`
    (the variable oh-my-zsh reads, as VS Code and `shell-env` set it), reads at
    most 256 KiB back, and removes the file and the directory.
  - A new `src/exec.rs::run_command_silently_with_timeout(command, timeout) ->
    Result<ExitStatus>`: stdin, stdout and stderr null, `try_wait` polled to the
    deadline, kill and reap on timeout. No reader threads, so neither a
    background program holding a descriptor nor an early `?` can leave a thread
    behind.
  - `parse_login_shell_path(bytes) -> Option<String>`: the first line starting
    `PATH=`, non-empty. A multi-line value of another variable could only fake it
    by containing a line that starts `PATH=`; accepted.
  - `merged_command_path(shell, started_with, fixed) -> Vec<PathBuf>`: pure.
  - The existing `unsafe { set_var }` stays one block; its SAFETY comment now
    also says the shell read spawns no thread, so the process is still
    single-threaded when `PATH` is written.
- `main` in `src/main.rs` passes the notice to `OperonApp::new_with_instance_locks`,
  which prepends it to `app.notice` like the migration notice.
- `session_variables` in `src/tmux.rs` appends `("PATH", <process PATH>)`.
- No persisted shape changes. Nothing runs in the draw path.
- External command: program `$SHELL` (or `/bin/zsh`), arguments above, timeout
  5 s, stdio null, result file read up to 256 KiB, once per app start.
- `src/tmux.rs`: a plain terminal (`exec "$SHELL" -l`) recomputes its own `PATH`
  from the profile as before; only agent panes rely on the carried value.

## Policy conformance

| Policy | Applies? | How this change satisfies it |
|---|---|---|
| Colour — a new role means three palette rows plus a `DESIGN.md` entry, and WCAG 2.1 AA against every surface | no | The notice uses the existing banner; no colour. |
| Icons — a new mark means an `ICON_*` constant in `src/glyphs.rs` and an `ICON_VOCABULARY` entry | no | No icon. |
| Identifier SSOT — a string two places must agree on lives in `src/config.rs`, and the round trip is what gets tested | yes | The resolving variable and the script live in `src/config.rs`; the read test runs the real script under `/bin/sh` and puts its file through `parse_login_shell_path`. |
| Durability — see `.claude/skills/durability-invariants/SKILL.md`; schema change means a `STORE_SCHEMA_VERSION` bump | no | Read: no store, cancellation, tmux stop/retry or byte-limit on a scan changes; the new output ceiling is a new child's, stated below. |
| Subprocess safety — new children go through `src/exec.rs`; new launch paths through the gates in `src/agents.rs` | yes | The shell goes through the new `run_command_silently_with_timeout` in `src/exec.rs`, hard-bounded; no launch path or gate changes. |
| Documentation — user-facing docs change in all three languages together | yes | `docs/MANUAL.md`, `.ja.md`, `.ko.md` §1 and troubleshooting; README rows unchanged (they say "on PATH"). |
| Local-first — no telemetry, accounts, cloud calls, or new `unsafe` | yes | No network; the existing `unsafe` block is unchanged in what it does, only its SAFETY comment grows. |
| Budgets — any new scan or output path states its byte and item ceiling | yes | Result file read up to 256 KiB, 5 s, once per start. |

## Flagged concerns

- **A profile that starts a background program holding stdout open.** Raised
  by the evaluator against the first draft, which read through pipes. Answered
  in the design: stdio is null and the result comes through a file, so nothing
  waits on a descriptor; requirement 5's daemon test pins it.
- **PATH approval.** `PATH` resolution is the person's under `unsafe-and-path`.
  Answered by the person on 2026-12-01 (intent): the common approach.
- **Startup time.** Measured 0.08 s for the person's zsh with mise; the ceiling
  is 5 s, before the window opens. Answered: accepted, as VS Code does at 10 s.

## Acceptance

- `cargo test --locked login_shell_path_327` and
  `includes_standard_macos_agent_install_locations_in_command_path` pass.
- Opened from the Dock, the settings page's agent list shows Codex and
  Antigravity as available on the person's machine, and a Codex session runs
  `codex-cli 0.172.0`.

## Rejected alternatives

- A per-agent path field in settings: a configuration step the common tools do
  not ask for; a full path in a custom command already covers it.
- Importing the whole shell environment: brings tokens and unrelated variables
  into every child; only `PATH` decides which binaries run.
- `path_helper` / `/etc/paths`: misses every profile-added folder, which is the
  case reported.
- More fixed folders (mise, nvm, bun...): never complete, and wrong for version
  managers whose folder changes with each version.
