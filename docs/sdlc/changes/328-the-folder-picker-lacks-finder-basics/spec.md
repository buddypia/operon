# Spec: the folder picker sorts, selects, goes back, offers usual places, and survives a cancelled Finder

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

Every test is in `src/tests.rs`.

1. A listing carries, for each child folder, its name and its modification
   time (seconds since the epoch; none when the disk will not say). A
   symlink's time is its target's. — `folder_328_listing_carries_modified_times`
2. The rows are in name order (ignoring case) or modified order, ascending or
   descending. Clicking the column heading 「名前」 or 「変更日」 orders by it;
   clicking the heading already in use turns the direction round. A new key
   starts ascending for 名前 and descending (newest first) for 変更日. Equal
   times, and folders with no time, fall back to name order; folders with no
   time go last. The order is kept on the application, so a sheet opened again
   while it runs uses it. — `folder_328_rows_sort_by_name_or_modified`
3. A click on a row selects that folder and changes nothing else: the field,
   the listing and the projects stay. Enter and 「開く」 then open the selected
   folder (added, or given to the launch sheet or the column, exactly as an
   opened typed folder is). Editing the field clears the selection, and Enter
   opens the typed path again. — `folder_328_a_click_selects_and_enter_opens_it`
4. A double-click on a row, or ⌘↓ with a row selected, goes into that folder:
   the field becomes its path ending in `/` and it is listed.
   — `folder_328_double_click_and_command_down_go_in`
5. ↓ selects the next row (the first when none is selected) and ↑ the previous
   (the last when none is); neither moves past the ends. ⌘↑ goes to the folder
   above, as 「上のフォルダへ」 does. A selection moved off the visible rows
   scrolls into view. — `folder_328_arrow_keys_move_the_selection`
6. Going into a folder, going up, a sidebar place and a dropped folder are
   remembered: 「戻る」 / ⌘[ returns to the folder before, 「進む」 / ⌘] goes
   forward again, and a new move after going back drops what was ahead. Typing
   and Tab are not moves. Either button is off when there is nothing that way.
   — `folder_328_back_and_forward_retrace_moves`
7. The sidebar lists, under 「よく使う場所」, ホーム, デスクトップ, 書類 and
   ダウンロード (the home folder and its `Desktop`, `Documents`,
   `Downloads`), and, under 「プロジェクトの場所」, the folders that hold a
   registered project: distinct, newest project first, at most six, excluding
   the home folder and the four usual places; the heading is not drawn when
   there are none. With no home folder there are no usual places. Clicking one
   lists it. The place being listed is drawn selected. Nothing is read from
   disk to build the sidebar. — `folder_328_sidebar_lists_usual_and_project_places`
8. 「隠しフォルダを表示」 and ⌘⇧. show folders whose names start with `.`
   without typing a `.`; turned off, they are listed only for a partial that
   starts with `.`, as before. The choice is kept on the application like the
   order, and changing it lists the folder again.
   — `folder_328_hidden_folders_show_on_request`
9. Cancelling the macOS dialog reached through 「Finder で選ぶ…」 brings the
   sheet back with the field's text, its listing, its selection and its
   history, and says nothing: `apply_finder_folder_choice` restores the picker
   on `None` and never calls the three `apply_*` handlers with it. Those
   handlers (`apply_project_folder_choice`, `apply_launch_project_folder`,
   `apply_column_project_folder`) keep their behaviour for `None`, and the
   string 「プロジェクトの選択をキャンセルしました。」 keeps its rows, held by
   `native_folder_picker_result_adds_a_project_and_cancel_is_non_mutating`.
   Choosing a folder there does what the dialog did before (the sheet stays
   closed). — `folder_328_a_cancelled_finder_returns_to_the_sheet`
10. While a conversion is open in the field, or the creation question shows,
    or a folder is being made, none of the new keys acts.
    — `folder_328_new_keys_wait_for_the_ime_and_the_question`

## Behaviour

`screen.md` draws it. The sheet is 820px wide; the left 180px is the sidebar.

- **Toolbar row** above the field: 「戻る」 (‹), 「進む」 (›), then the field
  as before. The location row under it keeps 「上のフォルダへ」 and the path.
- **Sidebar**: headings 「よく使う場所」 and 「プロジェクトの場所」 (muted);
  rows ホーム, デスクトップ, 書類, ダウンロード with their icons, then each
  project place by its folder name with its full path as the tooltip.
- **Column headings** over the list: 「名前」 at the left and 「変更日」 at the
  right; the one in use carries ▲ (ascending) or ▼ (descending).
- **Rows**: folder icon and name; at the right, muted, how long ago it changed
  (「たった今」, 「{p0}分前」, 「{p0}時間前」, 「{p0}日前」, the application's
  existing words), blank when unknown. The selected row is drawn selected.
- **Under the list**: the checkbox 「隠しフォルダを表示」, then the ceiling note
  when there is one.
- **Footer** unchanged. The primary button is 「開く」 and on whenever a row is
  selected; otherwise it is as in change 317.
- **Keys**: ↑ ↓ select, ⌘↓ goes in, ⌘↑ goes up, ⌘[ back, ⌘] forward,
  ⌘⇧. hidden folders; Enter, Esc and Tab as before (Enter opens the selected
  row first).
- **Empty / loading / denied / too large**: the lines of change 317, unchanged.
  Sorting a listing cut at the ceiling sorts the entries read; the note still
  says the listing was cut.
- **Protected folders**: a sidebar place is listed only when clicked, so macOS
  asks about Desktop, Documents or Downloads only after the person points at
  it. Opening the sheet lists the start folder only, as before.
- **Interrupted**: closing the sheet drops its history, selection and listing;
  the order and the hidden-folder choice stay until the application quits.
- **Finder**: cancelling the dialog returns to the sheet silently (requirement
  9); the notice 「プロジェクトの選択をキャンセルしました。」 is no longer
  reached from it (the handler that shows it is unchanged).

## Design

**Placement: `EXTEND`** of `project-list`: `src/app/folder_picker.rs` (change
317) grows; `docs/features/project-list/spec.md` behaviour of the picker is
where it lives today.

- `FolderEntry { name: String, modified: Option<u64> }`;
  `FolderListing::names` becomes `entries: Vec<FolderEntry>` and gains
  `hidden: bool`. `list_folder(text, home, limit, show_hidden)` reads the time
  from the entry's metadata (the target's for a symlink) on the background
  thread. `folder_completion` takes the entries.
- `FolderSortKey { Name, Modified }`, `FolderSort { key, descending }`,
  `FolderPickerView { sort, show_hidden }` held as
  `OperonApp::folder_picker_view` (in memory, default 名前 ascending, hidden
  off). `sorted_folder_rows(entries, sort) -> Vec<usize>` is pure.
- `FolderPicker` gains `rows: Vec<FolderRow { name, label, age }>` (replacing
  `Vec<String>`; built when a listing arrives or the view changes),
  `selected: Option<String>` (a name, so a re-sort keeps it), `back` and
  `forward: Vec<String>` (field texts), `places: Vec<FolderPlace>` (built once
  when the sheet opens, by the pure `folder_picker_places(projects, home)`),
  and `scroll_to` / scroll bookkeeping for requirement 5.
- New handlers: `folder_picker_select(row)`, `folder_picker_move(step)`,
  `folder_picker_descend_selected()`, `folder_picker_back()`,
  `folder_picker_forward()`, `folder_picker_go_to_place(index)`,
  `folder_picker_sort_by(key)`, `folder_picker_toggle_hidden()`, and
  `navigate_folder_picker(text)` (the history-keeping form of
  `set_folder_picker_input`). `submit_folder_picker` opens the selected row
  first. `choose_folder_in_finder` hands its answer to
  `apply_finder_folder_choice(picker, selection)`, which restores the picker on
  `None`.
- `src/glyphs.rs`: `ICON_HISTORY_BACK` (`CARET_LEFT`), `ICON_HISTORY_FORWARD`
  (`CARET_RIGHT`), `ICON_SORT_ASCENDING` (`CARET_UP`), `ICON_SORT_DESCENDING`
  (`CARET_DOWN`), `ICON_PLACE_HOME` (`HOUSE`), `ICON_PLACE_DESKTOP`
  (`DESKTOP`), `ICON_PLACE_DOCUMENTS` (`FILE_TEXT`), `ICON_PLACE_DOWNLOADS`
  (`DOWNLOAD_SIMPLE`), each in `ICON_VOCABULARY`.
- `src/i18n_tables.rs`: rows for every new string.
- **Draw path**: reads `FolderPicker` and `folder_picker_view` only. Rows use
  `egui::Button::selectable(..).right_text(..)` at `CONTROL_HEIGHT_SMALL`
  inside `ScrollArea::show_rows`; only visible rows are built per frame.
- **No persisted shape changes. No external command. No new dependency.**

## Policy conformance

| Policy | Applies? | How this change satisfies it |
|---|---|---|
| Colour — a new role means three palette rows plus a `DESIGN.md` entry, and WCAG 2.1 AA against every surface | no new role | `text_muted`, `text_strong`, `raised`, `border`, and egui's selection (which the theme sets to `row_selected`); `.claude/rules/palette-and-glyphs.md` read. |
| Icons — a new mark means an `ICON_*` constant in `src/glyphs.rs` and an `ICON_VOCABULARY` entry | yes | Eight constants with vocabulary entries, listed in Design; held by `every_icon_resolves_from_the_bundled_icon_font`. |
| Identifier SSOT — a string two places must agree on lives in `src/config.rs`, and the round trip is what gets tested | no | No identifier crosses a boundary; the place folder names (`Desktop`, `Documents`, `Downloads`) are read in one function. |
| Durability — see `.claude/skills/durability-invariants/SKILL.md`; schema change means a `STORE_SCHEMA_VERSION` bump | yes, budget rule | No store change. The listing ceiling `FOLDER_PICKER_ENTRY_LIMIT` is unchanged and still counted on the open handle; one more metadata call per listed folder runs inside it on the background thread. |
| Subprocess safety — new children go through `src/exec.rs`; new launch paths through the gates in `src/agents.rs` | no | No child process; the `rfd` dialog is the existing call. |
| Documentation — user-facing docs change in all three languages together | yes | `docs/MANUAL.ja.md`, `docs/MANUAL.md`, `docs/MANUAL.ko.md` describe sorting, selection, keys, places and the Finder return; `docs/features/project-list/spec.md` and `brief.md`. |
| Local-first — no telemetry, accounts, cloud calls, or new `unsafe` | yes | Local reads only; no `unsafe` (the date column is relative for that reason). |
| Budgets — any new scan or output path states its byte and item ceiling | yes | No new scan: the same 5 000-entry listing; the sidebar reads nothing; at most six project places. |

## Flagged concerns

- **A click no longer goes into a folder** (change 317 R9) — answered by the person's approval of the layout, which says 「クリック=選択 / ダブルクリック・⌘↓=中へ」; `folder_317_rows_descend_and_tab_completes` is updated to double-click.
- **Clicking デスクトップ / 書類 / ダウンロード may make macOS ask once** — answered: acceptable, because the person pointed at it, the rule of change 317.

## Acceptance

- `cargo test --locked folder_328_` passes (the ten tests above) and
  `cargo test --locked folder_317_` still passes.
- `make q.fast` passes; `bash scripts/check-bands.sh` shows nothing new at
  propose.
- In the built application: the sheet looks as `screen.md` draws it; headings
  sort; a click selects and Enter opens it; a double-click goes in; ⌘[ goes
  back; a sidebar place lists; 「Finder で選ぶ…」 then cancel returns to the
  sheet with the path kept.

## Rejected alternatives

- **Persisting the order and hidden choice** — a persisted shape change for a
  preference; left as a backlog item.
- **Wall-clock dates** — needs a date library (a paused surface) or `unsafe`
  `localtime_r`; relative times are the application's own convention.
- **Selecting a row by writing its path into the field** — the field would
  then filter the list down to that one row.
- **A sidebar that checks which places exist** — a disk read for every open,
  and on macOS the four always exist.
