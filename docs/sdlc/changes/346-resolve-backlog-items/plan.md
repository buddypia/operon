# Plan: resolve all open backlog items (#3–#15)

- **Spec**: `./spec.md`
- **Status**: approved

## Files that change

| File | Change |
|---|---|
| `scripts/backlog.py` | Add `dedupe_open_items` for `list`/`claim` (#4); verify `claims_on` winner order inside `move_here` before deleting main's claim (#5). |
| `docs/sdlc/templates/state.yaml` | Add `remaining: "pending"` and `sets.remaining: "pending none filed"` (#3). |
| `.claude/hooks/gate-merge.sh` | Block merging `done` changes `>= 346` unless `remaining` is `none` or `filed` (#3). |
| `scripts/check-review.sh` | Block closing `done` changes `>= 346` without settled `remaining` (#3); compute/show/accept cumulative branch digest on multi-commit branches and judge `verification.yaml`-only commits against `main` (#6). |
| `src/ui/widgets.rs` | Add `WIDGET_CATALOG_THEME_ENV`, `parse_widget_catalog_theme`, and `ui_widget_catalog_showcase` (#7). |
| `scripts/verify-app.py` | Accept optional `extra_env` in `launch` for widget showcase capture (#7). |
| `scripts/capture-screens.py` | Add `--widgets` mode capturing `docs/images/catalog/{dark,light,high-contrast}.jpg` + `widgets.json` (#7). |
| `docs/images/catalog/dark.jpg`, `docs/images/catalog/light.jpg`, `docs/images/catalog/high-contrast.jpg`, `docs/images/catalog/widgets.json` | Real-app widget catalog captures across all three themes (#7). |
| `scripts/change-map.py`, `scripts/change-map/page.js`, `scripts/change-map/page.css` | Read and render 3-theme widget catalog photos in カタログ (#7). |
| `src/main.rs` | Add `RUNTIME_COMMAND_PATH` (`set_command_path`, `current_command_path`, `refresh_command_path`, `refresh_command_path_with`), remove `unsafe { std::env::set_var("PATH", ...) }` (#11), and add `OPERON_WIDGET_CATALOG_THEME` showcase entrypoint (#7). |
| `src/exec.rs` | Inject `current_command_path_override()` into child commands when caller did not explicitly set `PATH` (#11). |
| `src/store.rs` | Add `Store::folder_picker_view` with `lenient_folder_picker_view` (#13); route `tool_available` through `current_command_path()` (#11). |
| `src/tmux.rs` | Route `session_variables` through `current_command_path()` (#11); unify `/bin/ps` inspection (`pane_device_processes`, `parse_pane_process_health`, `inspect_pane_device`) (#10). |
| `src/transcript.rs` | Add `transcript_file_stamp` for background hang checks (#10). |
| `src/config.rs` | Add `HANG_DETECT_SECONDS`, `HANG_DETECT_TIMEOUT`, `HANG_OS_FREEZE_CONFIRMATIONS` (#10). |
| `src/app/relaunch.rs` | Add `HangTracker`, `evaluate_session_hang`, and `OperonApp::apply_hang_observations` (#10). |
| `src/app/folder_picker.rs` | Add `FolderPickerTarget::WorkspaceScan` (#15); persist `FolderPickerView` on sort/hidden toggle (#13). |
| `src/app.rs` | Initialize `folder_picker_view` from `store` (#13); refresh `PATH` in `request_tool_status` (#11); collect/apply `hang_samples` in `SessionPoll` (#10). |
| `src/i18n_tables.rs` | Add sorted EN/KO translations for hung-session restore/warning messages (#10). |
| `docs/MANUAL.md`, `docs/MANUAL.ja.md`, `docs/MANUAL.ko.md` | Update troubleshooting copy to reflect live PATH reload on 「ツールを再確認」 (#11). |
| `docs/features/app-shell/spec.md`, `docs/features/project-list/spec.md`, `docs/features/session-column/spec.md`, `docs/features/local-data/spec.md`, `docs/features/session-lifecycle/spec.md`, `docs/features/status-detection/spec.md`, `docs/features/history-handoff/spec.md` | Document updated behaviour and pinning tests. |
| `src/tests.rs` | Fix `change_map_page` temp output (#9/#12/#14); add tests for #3–#15 including `model_check_backlog_346_*` and `every_change_from_346_records_remaining_work`. |

## Steps

1. Fix `scripts/backlog.py` (#4, #5), `docs/sdlc/templates/state.yaml` + `.claude/hooks/gate-merge.sh` (#3), and `scripts/check-review.sh` (#3, #6).
2. Fix `change_map_page` temp output (#9, #12, #14), implement widget catalog showcase & 3-theme real-app capture (#7), and add DOM XSS rendering test (#8).
3. Add `FolderPickerTarget::WorkspaceScan` (#15) and persist `Store::folder_picker_view` with lenient fallback (#13).
4. Replace startup `set_var("PATH", ...)` with `RUNTIME_COMMAND_PATH` and wire live refresh into 「ツールを再確認」 (#11), updating all 3 manuals.
5. Implement multi-signal hang detection and safe auto-restore (#10) with sorted i18n rows.
6. Run `scripts/capture-screens.py` (`--widgets`), verify full test suite, clippy, fmt, bands, approvals, readiness, mutation sweep, and landing check.

## Proof of completion

- `cargo fmt --check`
- `cargo clippy --locked -- -D warnings`
- `cargo test --locked`
- `bash scripts/check-bands.sh`
- `bash scripts/check-approvals.sh docs/sdlc/changes/346-resolve-backlog-items`
- `bash scripts/check-readiness.sh docs/sdlc/changes/346-resolve-backlog-items`
- `python3 docs/sdlc/changes/346-resolve-backlog-items/mutations.py`
- `bash scripts/check-review.sh --index --all`
- `bash scripts/check-landing.sh HEAD main`
