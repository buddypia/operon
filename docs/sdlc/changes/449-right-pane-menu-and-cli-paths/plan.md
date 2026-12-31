# Plan: 右ペインのファイルコンテキストメニューと CLI 出力パスの認識・起動を強化する

## Goal
1. Provide a unified, industry-standard right-click context menu for files and directories across every right-pane file surface (file tree, search results, touched terminal files, and changes tab), including opening in Operon, opening in a detached new window (`DetachedDocumentWindow`), opening in a right split, previewing, viewing diffs (including deleted read-only files), revealing in Finder, opening with the default app or external editors, and copying paths or file/folder names.
2. Accurately recognize and resolve relative, absolute, and special-form file paths emitted in CLI output across live `cwd` changes, split panes, pathless sessions, and soft-wrapped terminal rows, and dispatch clicked or selected paths appropriately by file type or reveal them in Finder.

## Files that change

| File | Role |
|---|---|
| `src/app.rs` | `DetachedDocumentWindow`, detached editor caches, `open_document_in_new_window`, `open_document_in_split`, `apply_right_pane_file_action`, `save_document_by_id`, live `cwd` ingestion from `SessionReadings::live_cwds`, and test system-action recording |
| `src/app/screens.rs` | Right-pane context menu wiring on file tree, search results, touched files, and changes tab, plus detached document window rendering and unsaved-buffer close guard |
| `src/app/session_activity.rs` | `update_pane_cwd` feeding live working directory updates from statusline and hook events and invalidating stale path misses |
| `src/app/terminal_output.rs` | Selected-text file actions and screen-bound clamping in `ui_terminal_context_menu` |
| `src/app/terminal_paths.rs` | `resolve_terminal_path_with_cwd_and_scan`, `session_cwd_for`, `invalidate_terminal_path_misses_for`, `(Uuid, String)` negative-miss expiry, `open_clicked_terminal_target_for`, and `dispatch_terminal_path_by_type` |
| `src/i18n_tables.rs` | Sorted `EN_TABLE` and `KO_TABLE` rows for the 11 new `tr(...)` menu and notice labels |
| `src/terminal/engine.rs` | `TerminalEngine::wrapped_row_group`, `WrappedRowGroup`, and `WrappedRowSlice` for soft-wrapped logical lines |
| `src/terminal/render.rs` | Multi-row hover underlines for soft-wrapped terminal links in `paint_terminal_grid` |
| `src/tmux/hook_owner.rs` | `PaneFacts::cwd` field storing each pane's latest known working directory |
| `src/tmux/observer.rs` | `SessionReadings::live_cwds` reporting pane working directory changes across all session types |
| `src/ui/files.rs` | `RightPaneFileAction`, `RightPaneFileContext`, `is_deleted_git_status`, `right_pane_file_actions`, `ui_right_pane_file_context_menu`, and `FileTreeAction::Context` |
| `src/ui/session_tree.rs` | Unified right-pane context menu wiring on touched terminal files and changes tab rows |
| `src/ui/terminal.rs` | Enhanced CLI path parsing (`prefix:path`, UTF-8 paths with particle boundaries, `/@` scopes, quoted/escaped spaced paths, `#L` anchors, `file://localhost/` `%XX` decoding), `extract_selected_terminal_path`, and `resolve_terminal_session_path_with_cwd` |
| `docs/features/files-editor/spec.md` | Behaviour 18, symbols, tests, and Change 449 note for the unified right-pane context menu and detached/split open |
| `docs/features/terminal-pane/spec.md` | Behaviour 9, symbols, tests, and Change 449 note for enhanced CLI path recognition, live `cwd` resolution, wrapped rows, and type-based dispatch |
| `docs/features/status-detection/spec.md` | Behaviour 20 and symbols for `PaneFacts::cwd` and `SessionReadings::live_cwds` |
| `src/tests.rs` | `r1_right_pane_file_actions_matrix`, `r1_right_pane_context_menu_localization_and_surfaces`, `r1_apply_right_pane_file_action_behavior`, `r2_terminal_targets_enhanced_recognition`, `r2_wrapped_terminal_lines_and_grid_hover`, `r2_resolve_terminal_session_path_with_cwd_and_split_panes`, and `r2_open_clicked_terminal_target_for_dispatch_and_context_menu` |

## Decisions
- Shared `RightPaneFileAction` and `ui_right_pane_file_context_menu` keep all four right-pane file surfaces consistent, while detached new windows use an isolated `DetachedDocumentWindow` viewport with its own caches and unsaved-close protection instead of mutating main workspace tabs.
- Soft-wrapped CLI path detection reconstructs logical lines in `TerminalEngine::wrapped_row_group` (bounded to ±8 rows) rather than altering VT scrollback storage, and live `cwd` resolution feeds from `PaneFacts::cwd` / `SessionReadings::live_cwds` with per-session negative-miss invalidation.
- Harmonized click dispatch (`dispatch_terminal_path_by_type`) opens HTML in the browser, external/non-decodable/media/PDF/other files via `open_path_or_reveal`, and in-project code, Markdown, and decodable images inside Operon, matching the terminal context menu actions.
