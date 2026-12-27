# Plan: フォルダなしプロジェクトの作成と後からのフォルダ関連付け

## Goal
1. Create projects by name without requiring a physical folder on disk (first-launch view, session column `+` / empty-space menu / empty state, group heading menu, new-session launch sheet, and folder picker footer).
2. Run sessions of pathless projects in the home folder (`~`) with repository/folder scanning disabled and `auto_approve` forced off, while still allowing move, rename, appearance, and grouping.
3. Link a real directory later via 「フォルダを関連付け…」 from the project detail header, tab placeholders, and sidebar heading menu, rejecting non-directories and duplicates, clearing stale per-project caches, and preserving relaunch compatibility for older `~` sessions.

## Files that change

| File | Role |
|---|---|
| `src/glyphs.rs` | Add `ICON_ADD_PATHLESS_PROJECT` (`icons::FOLDER_DASHED`) and register in `ICON_VOCABULARY`. |
| `src/app/pathless_project.rs` | New module: `PathlessProjectTarget`, `PathlessProjectSheet`, IME-safe modal creation sheet, `register_pathless_project`, `apply_pathless_project_for_target`, pathless overview & tab placeholders, `ui_launch_location_row` (extracted from `screens.rs`), and `add_project_path` / `try_add_project_path` / `add_dropped_folders` (moved from `app.rs`). |
| `src/app/session_order.rs` | `Project::{has_folder, is_pathless, folder_path, launch_directory, path_summary}`, `folder_projects`, updated `session_can_move`, `session_runs_at_home`, and `move_session_to_project`. |
| `src/app/relaunch.rs` | `session_launch_roots` maps pathless projects to `(home, true)` and keeps `(home, true)` fallback after linking; `session_workspace_path` uses `launch_directory`. |
| `src/app/launch_menu.rs` | `workspace_pane_place` skips folder inheritance for pathless projects; `workspace_agent_launch_with_model` uses `launch_directory`. |
| `src/app/launch_projects.rs` | `LaunchProjectPick::NewPathless`, `link_project_folder`, duplicate checks via `folder_projects`, drop/show guards while pathless sheet is open, `import_workspace` / `finish_workspace_import` (moved from `app.rs`), and `launch_parallel_arena_sessions` (moved from `screens.rs`). |
| `src/app/folder_picker.rs` | `FolderPickerTarget::LinkProject(Uuid)`, footer switch to pathless creation, and `folder_projects` for start/places. |
| `src/app/column_add.rs` | `ColumnAdd::PathlessProject` in `COLUMN_ADD_CHOICES` and `ui_group_add_items`. |
| `src/app/project_rename.rs` | `ProjectHeadingMenuAction::LinkFolder`, hide 「フォルダ名に戻す」 and show 「フォルダを関連付け…」 for pathless projects, guard `reset_project_name_to_folder`. |
| `src/app/keymap.rs` | Include `pathless_project_sheet` in `sheet_holds_typing`. |
| `src/app.rs` | Declare `pathless_project`, add `pathless_project_sheet`, guard folder/Git/file/worktree/PR/skills/rules/CLI/issue handlers, guard checkpoints (`capture_checkpoint`, `restore_checkpoint`, `refresh_checkpoints`) for home-folder sessions, use `launch_directory` for launch/resume/handoff, guard `project_tab_count`. |
| `src/app/screens.rs` | Wire first-launch button, empty-column button, pathless detail routing, launch-form guards (`cached_prompt_templates_for`, GitHub issues, `@` mentions, `ui_launch_location_row`), history CLI project filter, `path_summary` displays, heading menu `LinkFolder`, checkpoint menu guard, arena and hunk guards. |
| `src/app/compare.rs`, `src/app/meter_view.rs`, `src/app/terminal_paths.rs`, `src/app/ports_view.rs`, `src/app/knowledge.rs`, `src/knowledge.rs`, `src/app/agent_snapshot.rs`, `src/ui/session_tree.rs` | Guard empty `project.path` and exclude pathless projects from folder/port/knowledge/inspector/terminal-path scans. |
| `src/i18n_tables.rs` | Sorted `EN_TABLE` and `KO_TABLE` rows for all 17 new Japanese messages. |
| `docs/features/domains.yaml`, `docs/features/index.yaml`, `docs/features/project-list/spec.md`, `docs/features/session-column/spec.md`, `docs/features/new-session/spec.md`, `docs/features/diff-notes/spec.md`, `docs/features/status-detection/spec.md`, `docs/features/terminal-pane/spec.md`, `docs/features/worktrees/spec.md`, `docs/features/knowledge/spec.md`, `docs/MANUAL.ja.md`, `docs/MANUAL.md`, `docs/MANUAL.ko.md`, `CHANGELOG.md` | Register `src/app/pathless_project.rs` and document pathless projects, folder linking, exclusion guards, and user manuals. |
| `src/tests.rs` | Unit and UI tests covering creation, persistence, IME handling, all targets, home-folder execution/isolation, move, folder linking, and UI menus/placeholders. |

## Decisions
- Store pathless projects as ordinary `Project` records with `path: PathBuf::new()` (`"path": ""`) and a normal UUID (`!= UNSORTED_PROJECT_ID`) instead of changing `Project.path` to `Option<PathBuf>` — avoids modifying `paused` surfaces (`src/models.rs`, `src/store.rs`) and remains backwards-compatible with older Operon binaries.
- Put `link_project_folder` in `src/app/launch_projects.rs` beside `register_project_folder` and keep `src/app/pathless_project.rs` strictly draw-path safe (no `fs::`, `Command::new(`, or `Color32` literals).
- Extract `add_project_path` / `try_add_project_path` / `add_dropped_folders`, `import_workspace` / `finish_workspace_import`, `ui_launch_location_row`, and `launch_parallel_arena_sessions` out of `src/app.rs` and `src/app/screens.rs` so both remain below the 9,400-line band ceiling (including after merging change 409).
- Place 「フォルダなしで作成…」 before 「新しいプロジェクト…」 in the launch sheet project picker so `launch_294_project_list_ends_with_new_project` keeps its contract.
