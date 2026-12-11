# Spec: resolve all open backlog items (#3–#15) with root-cause fixes

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. (#3) `docs/sdlc/templates/state.yaml` defines `remaining` (`pending | none | filed`), and changes `>= 346` cannot close as `done` unless `remaining` is `none` or `filed`, enforced by `scripts/check-review.sh`, `.claude/hooks/gate-merge.sh`, and `every_change_from_346_records_remaining_work`. Pinned by `every_change_from_346_records_remaining_work`, `backlog_346_remaining_work_gate_blocks_done_without_record`.
2. (#4) `scripts/backlog.py` closes unclaimed higher-numbered open duplicate issues with the same normalized title on `list` and `claim` (`dedupe_open_items`), pointing to the earliest issue, while leaving actively claimed duplicates undisturbed. Pinned by `backlog_346_duplicate_open_titles_converge_on_list_and_claim`.
3. (#5) `scripts/backlog.py::move_here` verifies after posting that its claim is the earliest among new contenders before deleting the main copy's claim; any losing worktree withdraws its own comment and exits 3. Pinned by `backlog_346_concurrent_move_here_has_exactly_one_winner`.
4. (#6) `scripts/check-review.sh` computes the cumulative merge-base branch digest on multi-commit branches using the same `EXCLUDE` and normalization, accepts it directly (widening surface checks to the whole branch), warns with the branch digest when only the single-commit digest is recorded, and judges `verification.yaml`-only commits against `main`. Pinned by `backlog_346_multi_commit_branch_digest_is_shown_and_accepted`.
5. (#7) `src/ui/widgets.rs` provides `ui_widget_catalog_showcase`, `src/main.rs` supports `OPERON_WIDGET_CATALOG_THEME`, `scripts/capture-screens.py` (`--widgets`) photographs the real app across `dark`, `light`, and `high-contrast` into `docs/images/catalog/`, and `scripts/change-map.py` + `scripts/change-map/page.js` render those three theme photos in the catalog. Pinned by `backlog_346_widget_catalog_renders_in_all_three_themes_and_map`.
6. (#8) Rendering a product map containing hostile HTML/JS payloads across features, domains, glossary, flow, changes, and backlog items produces zero injected DOM elements, inline `on*` handlers, or `javascript:` URLs in rendered DOM output. Pinned by `backlog_346_product_map_renders_hostile_strings_without_injecting_dom`.
7. (#9, #12, #14) `change_map_page` in `src/tests.rs` writes its HTML output to a unique temporary directory and removes it afterward, never writing `map.html` into the repository checkout root. Pinned by `backlog_346_change_map_page_never_writes_to_checkout_root`.
8. (#10) Multi-signal hang detection (`parse_pane_process_health`, `evaluate_session_hang`, `OperonApp::apply_hang_observations`) distinguishes genuinely frozen or OS-stopped (`T`/`Z`) CLIs from legitimately long turns (screen output, CPU ticks, active child processes, hook events, transcript growth, or `Idle`/`AwaitingInput`), automatically restoring recoverable hung sessions through existing backoff/streak limits and warning without killing unrecoverable ones. Pinned by `backlog_346_hung_cli_detection_and_safe_auto_restore`.
9. (#11) Command search `PATH` is held in thread-safe app state (`RUNTIME_COMMAND_PATH`) with zero `std::env::set_var` calls; 「ツールを再確認」 re-reads the login shell's `PATH` on a background thread so `tool_available`, tmux `session_variables`, and `src/exec.rs` child spawns find CLIs in newly added folders without restarting Operon. Pinned by `backlog_346_recheck_tools_reloads_login_shell_path_without_restart`.
10. (#13) `FolderPickerView` (`sort` and `show_hidden`) is persisted in `Store::folder_picker_view` with field-level lenient deserialization so older stores default cleanly, future unknown sort keys never corrupt the store, and settings survive app restarts. Pinned by `model_check_backlog_346_folder_picker_view_survives_saves_downgrades_and_relaunches`.
11. (#15) `FolderPickerTarget::WorkspaceScan` routes `choose_workspace_folder` (including `ColumnAdd::Scan`) through the in-app folder picker so submitting a workspace folder reaches `import_workspace` and is directly verified by tests. Pinned by `backlog_346_column_scan_opens_picker_and_imports_workspace`.

## Behaviour

- Closing a change `>= 346` without settling `remaining` (`none` or `filed`) is blocked by both `scripts/check-review.sh` and `.claude/hooks/gate-merge.sh`.
- Concurrent backlog duplicates converge to the lowest issue number on `list` and `claim`, and concurrent `move_here` handoffs have at most one winner.
- Multi-commit branches can land on the first CI run by recording the cumulative branch digest, or are explicitly guided to update it before merge.
- Product map catalog renders real-app 3-theme screenshots of `src/ui/widgets.rs` and escapes hostile inputs across all views; tests leave no `map.html` in the checkout root.
- 「ツールを再確認」 reloads login shell `PATH` live; folder picker sort/hidden preferences persist across restarts; column workspace scan uses the in-app folder picker; hung CLIs are detected without false-killing long turns and safely recovered.

## Design

- Store `RUNTIME_COMMAND_PATH` in `OnceLock<RwLock<Option<OsString>>>` (`src/main.rs`), removing `unsafe { std::env::set_var("PATH", ...) }`, and inject it in `src/exec.rs` only when callers did not specify `PATH` explicitly (preserving clean inherited `PATH` for `read_login_shell_path`).
- Reuse one `/bin/ps -t <device> -o pid=,ppid=,pgid=,tpgid=,stat=,time=,comm=` helper in `src/tmux.rs` for both foreground CLI detection and hang health, keeping `subprocess_sites` unchanged and moving `transcript_file_stamp` into `src/transcript.rs` to keep draw-path modules free of filesystem I/O.
- Persist `Store::folder_picker_view` via `lenient_folder_picker_view` mirroring Change 307's `diff_layout` pattern.
- Reuse `FolderPicker` with `FolderPickerTarget::WorkspaceScan` for `choose_workspace_folder`.
- Launch the real binary with `OPERON_WIDGET_CATALOG_THEME` from `scripts/capture-screens.py` (`--widgets`) to capture `docs/images/catalog/{dark,light,high-contrast}.jpg` + `widgets.json`.

## Policy conformance

| Policy | Applies? | How satisfied |
|---|---|---|
| Local-first (no telemetry/cloud) | Yes | All PATH probes, process health reads, store writes, and widget captures are strictly local; `backlog.py` uses existing `gh` workflow only. |
| Budgeted subprocesses (`src/exec.rs`) | Yes | Every subprocess goes through `src/exec.rs`; `subprocess_sites` does not grow (`pane_device_processes` replaces `foreground_cli_on`'s `/bin/ps`). |
| Draw-path isolation | Yes | `transcript_file_stamp` lives in `src/transcript.rs`; `refresh_command_path` and `pane_device_processes` run exclusively on background threads. |
| Backward-compatible local JSON | Yes | `Store::folder_picker_view` uses `#[serde(default, deserialize_with = "lenient_folder_picker_view")]` and is verified by `exhaustive_check`. |
| High-risk `paused` surfaces (`store`, `unsafe-and-path`, `gate-configuration`) | Yes | User explicitly instructed resolving all backlog items at root cause; recorded in `approvals.log`, backed by `formal-model` and `empirical-mutation`. |
| `drawing` surface screen approval | Yes | `./screen.md` specifies the widget catalog showcase and `WorkspaceScan` picker title; approved in `approvals.log`. |

## Flagged concerns

- **Parallel test interference on global `RUNTIME_COMMAND_PATH`**: Resolved by keeping pure `*_in_path` / `*_with_path` functions alongside the global store, serializing the live-refresh test under a dedicated mutex with a Drop reset guard, and retaining inherited `PATH` directories during the override so concurrent tests invoking `node`/`python3`/`git` are unaffected.
- **False-positive kills of long active CLI turns**: Resolved by requiring ALL of (zero screen hash change, zero foreground CPU delta, no active child process, zero hook update, zero transcript change, AND valid process health telemetry) while `Working` for `HANG_DETECT_SECONDS` (300 s), or 3 consecutive OS-confirmed `T`/`Z` polls; unrecoverable sessions without transcripts are never killed and only emit a one-time warning.
- **`check-review.sh` bypass invariants**: Resolved by preserving every pinned single-commit check in `the_review_gate_has_no_bypass`, pinning `REVIEW_BRANCH_DIGEST_LINE` with identical `EXCLUDE` and `sed` normalization, and widening surface/subprocess checks to the full branch diff whenever `branch_digest` is accepted.

## Acceptance

- All 11 `backlog_346_*` / `model_check_backlog_346_*` tests and `every_change_from_346_records_remaining_work` pass, plus the entire 1,730-test suite (`cargo test --locked`).
- `cargo fmt --check`, `cargo clippy --locked -- -D warnings`, `bash scripts/check-bands.sh`, `bash scripts/check-approvals.sh`, `bash scripts/check-readiness.sh`, `bash scripts/check-review.sh --index --all`, `bash scripts/check-landing.sh`, and `python3 docs/sdlc/changes/346-resolve-backlog-items/mutations.py` all pass.

## Rejected alternatives

- Keeping `unsafe { std::env::set_var("PATH", ...) }` and asking users to restart Operon: rejected because it leaves #11 unresolved and keeps an unnecessary `unsafe` block.
- Killing live CLI sessions based solely on screen inactivity without process-table/CPU/child/transcript signals: rejected because legitimately long turns (builds, tests, silent tool calls) would suffer false-positive kills.
- Mocking `rfd::FileDialog` with a test-only callback for `ColumnAdd::Scan`: rejected in favor of `FolderPickerTarget::WorkspaceScan`, which unifies UX with the in-app folder picker while keeping Finder one click away and making the real code path directly testable.
