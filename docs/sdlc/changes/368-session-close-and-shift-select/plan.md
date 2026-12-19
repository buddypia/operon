# Plan — Change 368: Hover × on session rows, pinned Shift+drag selection

## Goal
1. A session row in the left column shows a × while the pointer is on it; a
   click closes that row's tab, as the row menu's 閉じる does (not on a pinned
   row, a row being renamed, or during a drag).
2. A Shift+drag in the terminal makes a pinned selection: the program's
   redraws (line erase, screen clear) no longer drop it, and ⌘C / コピー copy
   the text it covered when the drag ended. A plain drag is unchanged.

## Files that change

| File | Role |
|---|---|
| `src/ui/widgets.rs` | `session_row_close_button` |
| `src/app/screens.rs` | Row surface shared by fill, marks and ×; × wired into `close_row` |
| `src/terminal/engine.rs` | `PinnedSelection`, `start_pinned_selection`, `finish_selection`, restore after `feed` |
| `src/terminal/render.rs` | `start_drag_selection` (Shift → pinned), `finish_selection` on drag stop |
| `src/tests.rs` | Four new tests; selection-colour spelling count 5 → 4 |
| `docs/features/session-column/spec.md` | Requirement 11: hover × |
| `docs/features/terminal-pane/spec.md` | Requirement 18: pinned Shift+drag selection |
