# Spec: a project's detail opens beside the session column, and the projects page goes

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. `Page::Projects` becomes `Page::Project`: the session page's layout — the
   left column and its docks — with the chosen project's detail in the centre
   instead of the terminals. The toolbar draws ホーム and セッション only;
   セッション reads as current on both `Page::Sessions` and `Page::Project`, and
   pressing it goes to `Page::Sessions`. Pinned by
   `project_329_the_toolbar_has_no_projects_tab`.
2. Clicking a project's name in the column does what it does today
   (`select_workspace_project`) and then sets `Page::Project`, so the centre
   shows that project's detail with the tab it was on. Pinned by
   `project_329_a_name_in_the_column_opens_its_detail`.
3. The detail keeps its header (name, path, 「削除…」, Finder) and its seven
   tabs as today, above them a 「ターミナルに戻る」 that sets `Page::Sessions`;
   the breadcrumb 「← プロジェクト / name」 goes, there being no list to go back
   to. Clicking a session row in the column also returns to `Page::Sessions`
   (unchanged: `open_session_in_terminal`). Pinned by
   `project_329_back_to_the_terminal_from_the_detail`.
4. Every way that set `Page::Projects` with a project now opens that project's
   detail through one function, `open_project_detail(id)`, which makes it the
   workspace's project (`switch_workspace_project`) and sets `Page::Project`:
   ⌘2 / the palette's 「プロジェクトを開く」 (on the column's chosen project,
   else the first), the palette's project row, a project added or re-added
   (`try_add_project_path`), the session menu's 「worktree」
   (`open_project_worktrees`), and the history grid's 「プロジェクトを開く」.
   The `FolderPickerTarget::Projects` target stays (⌘O, the palette, the
   first-launch button) and lands through `try_add_project_path`. A project
   added from the column's picker (`apply_column_project_folder`) lands on
   `Page::Sessions` as today, except from `Page::Project`, where it opens the
   added project's detail. A file opened while away from the session page
   (`navigate_to_file`, and the palette's file row, which sets the page itself
   first) sets `Page::Project` on the Files tab, as it set `Page::Projects`. A
   keymap file binding `page.projects` keeps working. The toolbar's "press the
   current tab to return to the card list" goes with the tab. Pinned by
   `project_329_every_way_in_opens_the_detail_on_the_session_page`.
5. Several folders dropped at once, and a workspace scan into an empty list,
   land on `Page::Sessions` (they landed on the card list), with the same
   notices. Pinned by
   `project_329_several_folders_land_on_the_session_page`.
6. `Page::Project` with no project chosen chooses the column's project, else
   the first; with no project at all it shows today's first-launch block —
   「まずはプロジェクトを開いてください」, 「プロジェクトフォルダを選択…」,
   「ワークスペースをスキャン…」, the drag hint, and 「最初のセッションを始める前に」
   with its two rows — and `initial_page` returns `Page::Project` for an empty
   store as it returned `Page::Projects`. Pinned by
   `project_329_no_project_shows_the_first_launch_block`.
7. The column's + and its empty-space menu offer, below 「新しいセッション…」 and
   「プロジェクトを追加…」, 「ワークスペースをスキャン…」
   (`choose_workspace_folder`). Pinned by
   `project_329_the_column_menu_offers_a_scan`.
8. A project heading's right-click menu offers, below its two items,
   「プロジェクトを削除」, which opens that project's detail with the removal
   confirmation showing (`pending_project_removal`); the confirmation and what
   removal does are unchanged. A removed project leaves `Page::Project` for
   `Page::Sessions` while any project remains. Pinned by
   `project_329_a_heading_offers_removal_through_the_detail`.
9. On `Page::Project` the column behaves as on `Page::Sessions`: a drag of a
   row or a heading, or of a dock edge, is not cancelled by the page check
   that cancels drags elsewhere, and notices and the durability warning float
   in the corner rather than pushing the column down. The inspector docks are
   hidden there, as under 「履歴」. Pinned by
   `project_329_the_column_works_the_same_beside_the_detail`.
   The `Page::Sessions` checks that mean "the terminals are on screen" stay
   `Page::Sessions` only, there being no terminal on the detail: the tab
   chords (`keymap.rs`), the tab activated after a close and
   `is_session_on_screen` (`session_order.rs`) — so a session that finishes
   while the detail shows stays unread — `open_document_at` and
   `navigate_to_file`'s workspace-tab branches (`app.rs`), and `ui_editor`'s
   check that draws `ui_editor_tabs` off `Page::Sessions` (`screens.rs`), so the
   detail's Files tab keeps its own document strip.
10. The card list and the 「パスを手入力」 panel are gone, with
    `show_manual_project_entry`, `project_path_input` and `add_project`. A
    card's own Finder and × go with it; the detail's header keeps both.
    Pinned by `project_329_the_card_list_and_manual_entry_are_gone`, a source
    check that the card id `project-row` and 「パスを手入力」 are drawn nowhere.

## Behaviour

Laid out in `screen.md`. No new string: every word below exists in
`src/i18n_tables.rs` today.

- Toolbar: 「ホーム」, 「セッション」; 「プロジェクト」 is no longer a tab there
  (it stays the column's heading and the palette's word).
- Detail: 「ターミナルに戻る」, then the header and tabs as today.
- Column menus: 「新しいセッション…」, 「プロジェクトを追加…」,
  「ワークスペースをスキャン…」; heading menu adds 「プロジェクトを削除」.
- Empty: the first-launch block as today, now beside the column's
  「プロジェクトがありません」 and its 「プロジェクトを追加…」.
- Notices are today's: 「プロジェクトを追加しました。」,
  「そのプロジェクトは追加済みのため、開きました。」, the scan and the drop
  counts, 「プロジェクトの記録を削除しました。ファイルは残っています。」, and a
  removal refused while sessions run or a worktree operation is going.
- A removal that cannot be saved restores the store as today and stays on the
  detail.
- Too long: the detail scrolls inside the centre (its own vertical scroll
  area), except the Files tab, which scrolls its tree and text itself as it
  does now at full width.

## Design

Placement: `EXTEND` — the session page (`session-column`, `src/app/screens.rs`
`ui_tab_workspace`, `ui_workspace_projects`) grows the detail that
`project-list` / `project-overview` (`ui_projects`) drew on its own page. The
history view (`session_library_open`) is the precedent for a centre that
replaces the terminals.

- `src/app.rs`: `Page::Projects` → `Page::Project` (doc: the session page with
  a project's detail in the centre). `Page::has_session_column()` answers for
  `Sessions | Project`; the drag reset before the central panel, `full_width`
  and the banner rule read it. `open_project_detail(id)`. `remove_project`
  leaves `Page::Project` for `Page::Sessions` when projects remain.
  `open_project_session_setup` treats `Page::Project` as `Page::Sessions`.
  The manual-entry fields go.
- `src/app/screens.rs`: toolbar without the projects tab. `ui_projects` splits
  into `ui_first_launch` (the block kept) and `ui_project_detail` (header and
  tabs, with 「ターミナルに戻る」 in place of the breadcrumb); the card list and
  manual panel are deleted. `ui_tab_workspace` on `Page::Project` hides the
  inspector, skips selecting the active tab's session, and draws the detail in
  the centre: Files directly, the other tabs in a vertical `ScrollArea`.
  Heading menu gains the removal item; name click sets `Page::Project`.
- `src/app/column_add.rs`: `ColumnAdd::Scan`, in `COLUMN_ADD_CHOICES`.
- `src/app/keymap.rs`: `page.projects` calls `open_project_detail`.
- `src/app/toast.rs`: floats on `has_session_column()`.
- `src/app/folder_picker.rs`: `add_project` goes.
- No persisted shape, no background task, no external command. The draw path
  gains no allocation per row: the detail draws what `ui_projects` drew.

## Policy conformance

| Policy | Applies? | How this change satisfies it |
|---|---|---|
| Colour — a new role means three palette rows plus a `DESIGN.md` entry, and WCAG 2.1 AA against every surface | read `.claude/rules/palette-and-glyphs.md` | No new role; the detail and column keep theirs. |
| Icons — a new mark means an `ICON_*` constant in `src/glyphs.rs` and an `ICON_VOCABULARY` entry | yes | No new mark; the toolbar drops `ICON_PROJECT`'s tab, which stays used by the first-launch hint and elsewhere. |
| Identifier SSOT — a string two places must agree on lives in `src/config.rs`, and the round trip is what gets tested | read `.claude/rules/identifiers.md` | The keymap id `page.projects` stays in its one table; every way in calls `open_project_detail`, so the page and workspace project are set in one place. |
| Durability — see `.claude/skills/durability-invariants/SKILL.md`; schema change means a `STORE_SCHEMA_VERSION` bump | yes, read | No store shape; removal and registration keep their write and rollback. |
| Subprocess safety — new children go through `src/exec.rs`; new launch paths through the gates in `src/agents.rs` | no new child | The scan uses the existing `rfd` dialog and import. |
| Documentation — user-facing docs change in all three languages together | yes | `docs/MANUAL.ja.md`, `docs/MANUAL.md`, `docs/MANUAL.ko.md` where they name the projects page or ⌘2; `docs/features/` briefs and specs of `project-list`, `project-overview`, `session-column`, `keybindings`, `app-shell`, `palette` where they say so; `flow.yaml` and `glossary.yaml`. |
| Local-first — no telemetry, accounts, cloud calls, or new `unsafe` | yes | None added. |
| Budgets — any new scan or output path states its byte and item ceiling | no new scan | The workspace scan keeps its depth and count ceilings. |
| Type scale and buttons — `DESIGN.md` typography and Controls | yes | 「ターミナルに戻る」 is a `quiet_button` (the action beside a heading); menu items are `quiet_button` as the column's are. |

## Flagged concerns

- **A person used to ⌘2 for the card list** — answered: ⌘2 keeps its id and
  label 「プロジェクトを開く」 and opens a project, the list being the column.
- **Typing a scan path** — answered: the macOS dialog takes ⌘⇧G; the folder
  sheet (317) takes a typed project path, so 「パスを手入力」 duplicated both.

## Acceptance

- `make q.fast` passes; `cargo test --locked project_329_` passes the ten tests
  above, and the tests that asserted `Page::Projects` assert `Page::Project`.
- `python3 scripts/capture-screens.py` photographs the detail beside the
  column, and `verify-app.py` shows the toolbar without プロジェクト.

## Rejected alternatives

- A centre-mode enum replacing `session_library_open`: cleaner, but rewrites
  fifty test sites for a state this change does not need to touch.
- Keeping a name click as "choose only" and opening the detail from an icon:
  the person agreed to the name opening it; an icon crowds a heading that
  already holds a disclosure, counts and a +.
- Moving ⌘3 to ⌘2: breaks the habit for the page used most.
