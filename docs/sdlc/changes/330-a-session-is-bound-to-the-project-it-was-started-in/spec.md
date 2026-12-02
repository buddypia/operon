# Spec: a session is bound for life to the project it was started in

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. **The 「未分類」 group.** The session column draws a 「未分類」 group first, above
   every project, whether or not any session has been started there. It
   folds and unfolds like a project, but its heading is not a drag handle,
   no project can be dropped above it, and it opens no project detail and
   offers no removal. Pinned by `unsorted_330_the_group_heads_the_column`.
2. **A casual start.** The group's ＋ opens the same menu as a tab strip's ＋
   (`WORKSPACE_LAUNCH_CHOICES`: ターミナル, Claude Code, Codex, Antigravity).
   A choice starts that session at once in the home folder, filed under the
   unsorted project, which is created on that first start if the store does
   not hold it yet. An agent whose remembered options need the sheet opens
   the sheet, as the tab strip's ＋ does. Pinned by
   `unsorted_330_a_terminal_starts_in_the_home_folder_without_a_project`.
3. **The unsorted project is not a project anywhere else.** It is left out of
   every iteration of `store.projects` that offers, counts, or opens a
   project: the home page's project list, the session grid
   (`ui_session_grid`), the command palette's project results, the folder
   picker's start and places, the first-launch and empty-project checks,
   every `projects.first()` fallback (⌘N, the project detail, the workspace
   project `restore_workspace_layout` chooses), port ownership,
   `project_for_directory` and `project_containing`, and orphan-terminal
   adoption. Lookups by id (a session's own project, broadcast) keep finding
   it. Adding the home folder
   as a project adds a real project rather than finding this one. Pinned by
   `unsorted_330_is_left_out_of_every_project_list`.
4. **No scan of the home folder.** A session in the unsorted project offers only
   its 会話 view in the inspector (no files, no changes), and its launch never
   answers a folder-trust prompt on the person's behalf. Pinned by
   `unsorted_330_a_home_folder_session_scans_nothing`.
5. **Moving by drag.** Dragging a session row over another project's block (the
   unsorted group included) outlines that block; releasing there moves the
   session: its `project_id` becomes that project, its `worktree_path` is set
   to the folder it runs in when it was empty, its tab leaves the old
   project's workspace and opens in the new one's, its pin is kept, and the
   store is written. Dropping inside its own project still reorders. Pinned by
   `move_330_a_row_dropped_on_another_project_moves_there`.
6. **Moving by menu.** The row's right-click menu (and its `···`) offers
   「プロジェクトへ移動」, a submenu of every other project with 「未分類」 first,
   doing what requirement 5 does. Pinned by
   `move_330_the_row_menu_moves_to_a_chosen_project`.
7. **What does not move.** A session running in a git worktree — its `branch`
   is set, or its `worktree_path` is set and is not the folder of any
   registered project, the unsorted one included — is not moved, with
   the notice 「worktree で動いているセッションは移せません。」. A failed store write
   leaves the session where it was, with the store's own notice. Pinned by
   `move_330_a_worktree_session_stays`.
8. **A moved session relaunches.** The launch gate accepts a working directory
   that is the folder or a git worktree of **any** registered project, the
   session's own checked first and every folder compared before any
   `git worktree list` runs. The unsorted project accepts only its own folder,
   never a worktree under it (the home folder may itself be a repository).
   A directory no project owns — e.g. the project a session was moved out of
   has since been removed — is still refused,
   now with 「作業ディレクトリが、登録済みのどのプロジェクトのフォルダでも Git worktree でもありません。」.
   Pinned by `move_330_a_moved_session_relaunches_where_it_ran`.
9. **The tab survives a relaunch.** A saved tab whose session now belongs to
   another project is not counted as placed, so the session gets a tab in its
   own project's workspace. Pinned by
   `move_330_a_moved_session_keeps_a_tab_after_a_relaunch`.

## Behaviour

Column, top to bottom (screen in `./screen.md`):

- 「未分類」 heading: the project heading's own shape and marks, with the name 「未分類」, its count chips, and ＋ hovered 「ターミナルや AI を起動」.
  Hover on the name: 「プロジェクトに属さないセッション · ホームフォルダで動きます」.
  Folding works as for a project; it is unfolded the first time it holds a
  session.
- A row being dragged over another block outlines that block with a 2 px
  `accent` stroke at `RADIUS_CONTROL`; the hover hint becomes 「{project} に移動」.
  Over its own block the existing insertion line shows.
- After a move: the notice 「{session} を {project} に移しました。」
  (`notice_briefly`); the column shows the row under the new project, and the
  new project unfolds.

States:

- No session in 未分類: the heading with 「0 件」 and its ＋; unfolded it says
  「開いているセッションはありません」, as a project does.
- Home folder unreadable (`home_directory()` is `None`): the ＋ menu's entries
  are disabled with the hover 「ホームフォルダが見つかりません」, and nothing is
  created.
- tmux missing: the entries are disabled as on a tab strip's ＋.
- Worktree session dragged elsewhere: no outline on other blocks; a menu
  choice gives the notice in requirement 7.
- Store write fails: the move is undone in memory; the store's notice says so.

## Design

**Placement verdict: `EXTEND`** — `session-column` (`ui_workspace_projects`
in `src/app/screens.rs`, `src/app/session_order.rs`) grows a group and a drop
target; `session-lifecycle` (`launch_stored_session` in `src/tmux.rs`) widens which
registered folder a launch accepts; `terminal-pane` (`src/app/launch_menu.rs`)
gains a launch into a named project. Earlier decisions read:
`python3 scripts/change-map.py --find session_order` → change 181 (「a session
never changes project」, the restriction this change lifts deliberately), 285,
311, 319, 329.

- `src/config.rs`: `UNSORTED_PROJECT_ID: Uuid` (a fixed v4 literal) — the one
  place the id lives.
- `Project::is_unsorted(&self) -> bool`, comparing the id, beside
  `registered_projects` in `src/app/session_order.rs`; `src/models.rs` is untouched. No
  field added; the store's shape and `STORE_SCHEMA_VERSION` are unchanged. An
  older Operon reads the record as an ordinary project named 未分類 at `~`.
- `src/app/session_order.rs`: `ensure_unsorted_project() -> Option<Uuid>`
  (creates it with `home_directory()` and `tr("未分類")`, persisting);
  `move_session_to_project(session, target) -> bool`, a refusal said in the
  notice; `session_can_move`; `registered_projects(&[Project])`, an iterator
  that skips the unsorted project, used at the sites in requirement 3.
- `src/app/launch_menu.rs`: `launch_unsorted(agent)` — the + menu's choice,
  started in the unsorted project's folder; `ui_workspace_launch_menu` takes a
  `LaunchPlace` (`Pane(Option<Uuid>)` or `Unsorted`).
- `src/app/screens.rs`: the unsorted block drawn first; project-block drop
  targets for `ColumnDrag::Session` from another project; the row menu's
  submenu. Both set one `move_to`, acted on after the column's loop.
- `src/app/session_order.rs`: the move removes the session's tab from the old
  workspace and from `workspace_seen_sessions`, so the next
  `sync_workspace_live_sessions` opens it in the new project's workspace;
  `sort_column_projects` keeps the unsorted project first.
- `restore_workspace_layout` in `src/app/relaunch.rs`: a dropped saved tab is
  not added to `placed`.
- `src/git.rs`: `session_path_owner(roots: &[(PathBuf, bool)], candidate)`
  returns the registered folder that owns a working directory: every root
  compared first, then `git worktree list` for roots not marked root-only (the
  unsorted folder). `src/app.rs`: `session_launch_roots` lists every project's
  folder, the session's own first, and `session_launch_folder` hands the owner
  to `launch_stored_session` in `src/tmux.rs`, whose signature and gate are
  unchanged, and clears auto-answering of trust prompts at the home folder.
- `src/ui/session_tree.rs`: `inspector_project` offers only 会話 for a
  session at the home folder.

No new child process: `is_allowed_session_path` already runs
`git worktree list` through `src/exec.rs`; the change can run it once per
registered project on the failure path of a relaunch, off the draw path
(launches already run there).

## Policy conformance

| Policy | Applies? | How this change satisfies it |
|---|---|---|
| Colour | yes | The outline uses `palette.accent`, an existing role; no new colour. |
| Icons | no | The heading reuses the project heading's existing marks; no new glyph (icons in menus are change 331). |
| Identifier SSOT | yes | `UNSORTED_PROJECT_ID` lives once in `src/config.rs`; `Project::is_unsorted` is the only comparison. |
| Durability | yes | No shape change, no schema bump. The move and the creation go through `persist()` with the previous store restored on failure (`.claude/skills/durability-invariants/SKILL.md`, "write then swap"). |
| Subprocess safety | yes | No new `Command::new`; launches still pass `is_safe_agent_command` / `is_safe_agent_option` and the path gate, which is widened only to registered projects. |
| Documentation | yes | `docs/features/session-column`, `session-lifecycle`, `terminal-pane` spec and brief; glossary gains 未分類. |
| Local-first | yes | Nothing leaves the machine; no `unsafe`. |
| Budgets | yes | No new scan: the unsorted project is excluded from every scan of a project's folder (requirement 3, 4). |

## Flagged concerns

- **An older Operon after a downgrade** reads 未分類 as an ordinary project at
  `~`: its detail page would run `git status` there and its ports view
  `git worktree list`, both failing fast on a folder that is not a
  repository; its knowledge index runs only when the person enables it.
  Accepted: a downgrade is rare and nothing is written or lost.

- **Change 181 decided a session never changes project.** Its reason was
  that a row dropped elsewhere had nowhere to go; the person asked for exactly
  the move (intent), and the store already keeps the working directory apart
  from the project, so the decision is reversed here, not worked around.
- **The launch gate is widened.** It still refuses any folder no registered
  project owns; it no longer requires the session's own project to own it.
  Answered: that is the meaning of 「所属だけ移す」 the person chose.

## Acceptance

- `cargo test --locked unsorted_330_ move_330_` passes, plus the existing
  `test_change_181_`, `session_285_`, `column_311_`, `column_319_`,
  `project_329_` groups.
- In the built app: the column starts with 未分類; its ＋ → ターミナル opens a
  shell at `~` in a pane; dragging that row onto a project lists it there and
  its tab opens in that project's workspace; quitting and reopening Operon
  restores it under the new project.

## Rejected alternatives

- `Session.project_id: Option<Uuid>` — a shape change an older Operon cannot
  read back (it fails on `null`), for the same outcome.
- `cd` into the new project on a move — the person chose 「所属だけ移す」.
- Moving worktree sessions too — merge and PR act on the branch by name in the
  session's project, so a moved one would merge in the wrong repository.
- A terminal with no record — not restorable, and not what was chosen.
