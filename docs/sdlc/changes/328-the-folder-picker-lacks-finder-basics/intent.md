# Intent: the folder picker lacks what a Finder user reaches for, and cancelling Finder loses the picker

- **Status**: approved
- **Opened**: 2026-12-01

## Problem

The person's request, verbatim (2026-12-01):

> プロジェクトフォルダを開く機能が使いづらい。Finderのことを考えて、ソートとかできないと使いづらいだろう。Finderで基本よく使う機能は必要だと思う。そして、Finderで選ぶをキャンセルしたらまた元のプロジェクトフォルダを開くに戻るようにして

Shown a layout and asked whether to go on with it, they answered
「この画面で進める (推奨)」 (2026-12-01). The layout they approved is
`screen.md`: a sidebar of usual places and the places of registered
projects, name and modified-date columns that sort, click to select and
double-click to go in, back and forward, a hidden-folder toggle, and the keys
listed there.

Today the sheet 「プロジェクトフォルダを開く」 lists folder names in one fixed
order (by name), shows nothing about when a folder changed, opens a folder on a
single click (so a click cannot mean "this one"), has no way back to the folder
just left, no shortcut to the usual places or to where the person's projects
live, and shows hidden folders only when a name starting with `.` is typed.
None of the keys a Finder user expects (↑↓, ⌘↑, ⌘↓, ⌘[, ⌘], ⌘⇧.) does
anything. And pressing 「Finder で選ぶ…」 then cancelling the macOS dialog
leaves the person with no sheet at all: the path they had typed is gone and
they start over.

## Who feels it, and when

- Every time a person adds a project or picks one in 新しいセッション and the
  folder is not one they can type from memory: they look for the folder they
  touched most recently, or walk back up after going one level too deep.
- Every time a person tries the macOS dialog, changes their mind and cancels.

## Desired outcome

- The listed folders can be put in name or modified-date order, either way
  round, and the order stays while the application runs.
- A click marks a folder and 「開く」 / Enter opens the marked one; a
  double-click goes into it. The keyboard alone can mark, go in, go up, go back
  and forward, and show hidden folders.
- One click reaches the home folder, Desktop, Documents, Downloads, or a folder
  that holds one of the person's projects.
- Cancelling the macOS dialog reached through 「Finder で選ぶ…」 puts the
  person back in the sheet with the path they had.

## Constraints this change inherits

- `eframe`/`egui` 0.37 immediate-mode GUI: no file-system call in a draw path.
- User-facing text is Japanese with rows in every language table.
- macOS asks the person before an application reads Desktop, Documents,
  Downloads or a mounted volume: only a folder the person clicked or typed into
  is listed.
- The listing keeps its stated ceiling.
- No persisted shape changes.

## Systems likely affected

`src/app/folder_picker.rs`, `src/app.rs` (state), `src/glyphs.rs`,
`src/i18n_tables.rs`, the feature documents for `project-list`.

## Open questions

None. The layout was answered by the person above.

## Not in scope

- Remembering the sort order or the hidden-folder choice across launches (no
  persisted shape change).
- Files in the list, icon or column views, tags, search across folders,
  rename, delete, or drag out of the list.
- Wall-clock dates: the crate has no local-time source, so the date column says
  how long ago, as the rest of the application does.
