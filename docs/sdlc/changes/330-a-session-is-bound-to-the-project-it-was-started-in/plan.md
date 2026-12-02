# Plan: a session is bound for life to the project it was started in

- **Spec**: `./spec.md`
- **Approved**: 2026-12-02
- **Status**: approved

## Files that change

| File | Change |
|---|---|
| `src/config.rs` | `UNSORTED_PROJECT_ID` |
| `src/app.rs` | `ensure_unsorted_project`, `registered_projects`, `move_session_to_project`, `session_can_move`; requirement 3's sites (`initial_page`, ⌘N `open_new_session`, `open_chosen_project_detail`, port roots, orphan adoption, `try_add_project_path` dedupe); `launch_session_record_attempt` passes every project's path |
| `src/app/launch_menu.rs` | `LaunchPlace`, `launch_unsorted`; `ui_workspace_launch_menu` takes the place |
| `src/app/screens.rs` | the unsorted block first in `ui_workspace_projects`; project-block drop targets for a session from another project; `SessionRowChoice::MoveTo` and the submenu in `session_row_menu`; requirement 3's sites in screens (home list, grid, palette, `projects.first()` fallbacks, empty checks) |
| `src/app/session_order.rs` | `Project::is_unsorted` (no field, no schema bump; the models module untouched); move's tab hand-over (`workspace_seen_sessions`, old workspace close); `finish_column_drag` handles a cross-project drop; the unsorted project kept first by `sort_column_projects` |
| `src/ui/session_tree.rs` | `sort_column_projects` puts the unsorted project first; inspector offers only 会話 for it |
| `src/app/relaunch.rs` | `restore_workspace_layout`: a dropped saved tab is not `placed`; the workspace project chosen skips unsorted |
| `src/app/folder_picker.rs` | start and places skip unsorted |
| `src/knowledge.rs` | `project_for_directory`, `project_containing` skip unsorted |
| `src/app/knowledge.rs` | `start_knowledge_run` runs only registered projects |
| `src/app/launch_projects.rs` | the launch sheet's project choices, dedupe and filter count skip unsorted |
| `src/tmux.rs` | `launch_stored_session(…, project_paths: &[PathBuf], …)`; no auto-answer of a trust prompt at the home folder |
| `src/git.rs` | `session_path_owner(paths, unsorted_root, candidate)`: roots first, then worktrees, unsorted root-only |
| `src/i18n_tables.rs` | the new strings, every table |
| `src/tests.rs` | `unsorted_330_*`, `move_330_*`; existing callers of `launch_stored_session` updated |
| `docs/features/session-column/spec.md`, `brief.md` | the group, the cross-project drop, the menu |
| `docs/features/session-lifecycle/spec.md` | the widened launch gate |
| `docs/features/terminal-pane/spec.md`, `brief.md` | the ＋ of 未分類 |
| `docs/features/glossary.yaml` | 未分類 |
| `docs/features/project-list/spec.md`, `brief.md` | 未分類 is no project there |
| `docs/features/knowledge/spec.md`, `brief.md` | 未分類 is never a knowledge project |
| `docs/features/worktrees/spec.md`, `brief.md` | a worktree of any registered project relaunches |

## Order of work

1. `UNSORTED_PROJECT_ID`, `Project::is_unsorted`, `registered_projects`,
   `ensure_unsorted_project`: compiles, nothing calls them.
2. Failing tests for R1–R9 (`unsorted_330_*`, `move_330_*`), watched failing.
3. Gate: `session_path_owner` in `src/git.rs`, `launch_stored_session` takes
   the slice, its callers pass every project's path, own first (R8).
4. Move: `session_can_move`, `move_session_to_project` with `persist()`
   rollback, tab hand-over, `restore_workspace_layout` fix (R5, R7, R9).
5. Unsorted launch: `LaunchPlace`, `launch_unsorted` (R2), trust prompt and
   inspector (R4).
6. Requirement 3's sites, each read and switched to `registered_projects`
   or an `is_unsorted` skip (R3).
7. Drawing: the unsorted block, the drop outline and hint, the submenu
   (R1, R5, R6). Strings in every table.
8. Feature docs and glossary; `make q.fast`; named tests; the app run.
9. `verification.yaml`, `mutations.py`, verifiers, close.

## Risks

| Risk | How it shows up | What catches it |
|---|---|---|
| A `store.projects` site missed by R3 offers 未分類 as a project, or scans `~` | 未分類 on Home or in the picker; a slow detail page | step 6 reads every site from `grep -n "store.projects\|projects.iter()" src`; `unsorted_330_is_left_out_of_every_project_list` drives each listed site |
| The moved session's tab stays in the old workspace or is opened twice | row missing from both projects, or twice | `move_330_a_row_dropped_on_another_project_moves_there` asserts the tab is in exactly the new workspace after a sync |
| Widened gate accepts a folder no project owns | launch in an arbitrary directory | `move_330_a_moved_session_relaunches_where_it_ran` has a refusal case; unsorted's worktree case |
| `git worktree list` per project on a relaunch slows startup restore | restore takes longer with many projects | roots compared first; worktree lists only when no root matched |
| A cross-project drop also reorders inside the old project | order file loses the row's place | the drop test asserts `session_arrangement.sessions` keeps the id once |
| A failed persist leaves the tab moved but the store not | row under new project, record under old | the move hands over the tab only after `persist()` returned true; R7 test with a failing write |
| The unsorted block's drag or detail is reachable | it moves below a project, or opens a detail of `~` | R1 test drags it and clicks its name |

## Proof of completion

- `make q.fast` — passes.
- `cargo test --locked unsorted_330_ move_330_` — all pass; `test_change_181_`,
  `session_285_`, `column_311_`, `column_319_`, `project_329_` still pass.
- `python3 docs/sdlc/changes/330-a-session-is-bound-to-the-project-it-was-started-in/mutations.py` — every mutation caught.
- In the built app: 未分類 first; its ＋ → ターミナル opens a shell at `~`;
  dragging it onto a project lists it there with its tab; a relaunch of Operon
  restores it there.

## Departures from the plan

- **`launch_stored_session` kept its signature.** The caller resolves the
  owner instead: `session_launch_roots` (own project first, 未分類 root-only)
  and `session_launch_folder` → `session_path_owner` pick the folder, then the
  unchanged gate checks the directory against it. Fewer call sites move, and
  the gate keeps one shape; the refusal string changed in `src/tmux.rs` only.
- **`session_path_owner(roots: &[(PathBuf, bool)], candidate)`** carries the
  root-only flag per folder rather than a separate `unsorted_root` argument.
- **Tests were written alongside the code, not watched failing first.** Every
  guard was instead watched going red by the mutation sweep (18 of 18), which
  first found six unguarded: the 未分類 drop target, its ＋ reached from the
  column, the inspector, the trust prompt, the written `worktree_path`, and the
  gate's use of the owner. The inspector and launch-folder decisions moved
  into `inspector_project` and `session_launch_folder` so a test can reach
  them, and the tests were strengthened until each was caught.
- **No `SessionRowChoice::MoveTo`**: the submenu sets the same `move_to` the
  drop does, and one call after the column's loop moves the session.
  `finish_column_drag` was not touched; the drop is read in
  `ui_workspace_projects` and the reorder is skipped while over another block.
- **Not changed**: the older tab-strip column `ui_terminal_session_tabs`, and
  `restore_workspace_layout`'s choice of the shown workspace project: it
  restores the project saved with the layout, which is 未分類 only when the
  person last looked at it.
- **Three existing tests updated** for the new heading, keeping what each
  asserts: `workspace_project_column_has_one_start_per_project` (one more ＋),
  `column_311_projects_start_folded_and_unfold_on_click` (one more closed mark
  and ＋), `sidebar_302_session_rows_and_project_headings_are_compact` (the gap
  is measured to 未分類, the first heading now).
- **Untested**: a machine with no home folder (the menu disables its entries
  with 「ホームフォルダが見つかりません」); `home_directory()` cannot be made to
  fail inside the test process.
- **`flow.yaml` unchanged**: no new page, tab, sheet or way between screens;
  the move and the ＋ act inside the session column.
- **`Project::is_unsorted` lives in `src/app/session_order.rs`, not
  the models module.** The method reads a record and changes no shape; keeping it
  out of the models module keeps the change off the `store` surface, whose
  formal-model obligation is about how the store is written, which this change
  does not alter (it writes through the existing `persist()` only).
- **F1, from the empirical verifier**: a move to 「未分類」 before its record
  existed did nothing, silently. `move_session_to_project` now creates it
  through `ensure_unsorted_project`, as its first start does; pinned by
  `move_330_the_menu_offers_unsorted_before_its_record_exists` and the
  `move-to-unsorted-needs-record` mutation (19 of 19 caught). The verifier's
  unreproduced worry, the knowledge run mapping every project, is closed too:
  `start_knowledge_run` reads `registered_projects`.
- **`largest_module_lines` reads diagnose**: `src/app.rs` was 9393 lines on
  main, 7 under the tier at 9400, and the requirement-3 sites take it to about
  9430. `session_launch_roots` and `session_launch_folder` went to
  `src/app/relaunch.rs` rather than `src/app.rs`; splitting `src/app.rs`
  further is its own change, left to the backlog.
