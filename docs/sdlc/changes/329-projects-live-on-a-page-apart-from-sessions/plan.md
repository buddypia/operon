# Plan: a project's detail opens beside the session column, and the projects page goes

- **Spec**: `./spec.md`
- **Approved**: 2026-12-01
- **Status**: approved

## Files that change

| File | Change |
|---|---|
| `src/app.rs` | `Page::Projects` → `Page::Project`; `Page::has_session_column`; `open_project_detail`; the drag reset, `full_width`, banner rule and dispatch read it; `try_add_project_path`, the multi-drop, `import_workspace`, `open_project_worktrees`, `remove_project`, `open_project_session_setup`, `navigate_to_file`, `initial_page`; manual-entry fields removed |
| `src/app/screens.rs` | toolbar without the projects tab; `ui_projects` → `ui_first_launch` + `ui_project_detail` (card list and manual panel deleted, breadcrumb → 「ターミナルに戻る」); `ui_tab_workspace` draws the detail in the centre on `Page::Project`; column name click and heading menu; palette actions |
| `src/app/column_add.rs` | `ColumnAdd::Scan` in `COLUMN_ADD_CHOICES`, applied as `choose_workspace_folder`; `apply_column_project_folder` opens the detail when it came from `Page::Project` |
| `src/app/keymap.rs` | `page.projects` → `open_project_detail` on the chosen project |
| `src/app/toast.rs` | floats on `has_session_column()` |
| `src/app/folder_picker.rs` | `add_project` removed; the `Projects` target's comment |
| `src/tests.rs` | the `project_329_` tests; `Page::Projects` → `Page::Project` in existing tests, each re-read for what it asserted |
| `docs/features/project-list/spec.md`, `brief.md` | no card list, no manual panel; where adding, scanning and removal now live |
| `docs/features/project-overview/spec.md`, `brief.md` | the detail opens on the session page |
| `docs/features/session-column/spec.md`, `brief.md` | a name opens the detail; the scan and removal items |
| `docs/features/keybindings/spec.md`, `brief.md` | what ⌘2 does |
| `docs/features/app-shell/spec.md`, `brief.md` | the toolbar's tabs |
| `docs/features/palette/spec.md`, `brief.md` | where its project actions land, if they say |
| `docs/features/flow.yaml`, `glossary.yaml` | the `projects` page becomes the detail inside `sessions`; ways re-pointed |
| `docs/MANUAL.ja.md`, `docs/MANUAL.md`, `docs/MANUAL.ko.md` | the page list and the ⌘2 row |

## Order of work

1. The rename `Page::Projects` → `Page::Project` across `src/`, with
   `has_session_column` and `open_project_detail`, and the callers in R4/R5:
   compiles, behaviour still draws the old page. Every other `Page::Sessions`
   site is read and left Sessions-only as the spec's R9 lists.
2. Tests for R1–R10 against the new names; they fail on the drawing.
3. Drawing: toolbar, `ui_tab_workspace` centre, `ui_first_launch`,
   `ui_project_detail`, column click and menus, toast, banner, drag reset;
   removal of the card list and manual entry. R1–R10 pass.
4. Existing tests that asserted the projects page: each re-read and moved to
   what it now means (a page assertion becomes `Page::Project`; one that
   pressed the card list presses the column or calls `open_project_detail`).
5. Feature documents, flow, glossary, manuals; `python3
   scripts/capture-screens.py`.
6. `make q.fast`; `cargo test --locked project_329_` and the touched groups
   (`column_319_`, `keymap`, `flow`, `palette`); the app run per
   `.claude/skills/feature-pilot/references/verify-in-the-app.md`.
7. `verification.yaml`, `mutations.py`, verifiers, close.

## Risks

| Risk | How it shows up | What catches it |
|---|---|---|
| A `page == Page::Sessions` check meant "the column is on screen" and now misses `Page::Project` | a column drag cancelled every frame on the detail; a notice pushes the column down | R9's test drags a heading on `Page::Project`; the audit list in step 1 (every `Page::Sessions` site read) |
| The detail's project fights the active tab's session (`select_session` resets `selected_project`) | the detail flips to another project a frame after opening | R2/R4 tests draw two frames and assert the project held |
| The Files tab opened inside the session page adds a workspace tab (`open_document_at` treats `Page::Sessions`) | a tree click on the detail opens a terminal-side tab | `open_document_at` keeps `Page::Sessions` only; R4's file case asserts no workspace tab |
| The detail without a scroll area clips long tabs | content cut at the window's bottom | screenshot of 概要 and 変更 at 1280×800 in the app run |
| A flow or glossary test still names the `Projects` page | `screen_flow_reaches_every_page_and_every_way_resolves` fails | that test, run in step 6 |
| Removing `project_path_input` drops a path a test or keymap used | compile error | the compiler |

## Proof of completion

- `make q.fast` — fmt, clippy and the fast checks pass with no output past the
  compile lines.
- `cargo test --locked project_329_` — `10 passed; 0 failed`.
- `cargo test --locked column_319_`, `keymap`, `flow`, `palette` — no failures.
- The app: the toolbar shows ホーム and セッション; clicking a project name shows
  its detail beside the column; 「ターミナルに戻る」 returns; screenshots in
  `target/verify/`.

## Departures from the plan

Filled in during implementation. What changed, and why the plan was wrong.
