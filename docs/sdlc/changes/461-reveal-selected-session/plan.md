# Plan: Bring a session's row to the top of the session column when going to it from elsewhere

## Goal
1. Going to a session from outside the left column — its tab, the crumb's session step, a notification, ⌘J, the palette, a row of Home, the waiting list or 履歴, a tab step, ⇧⌘T — brings its row, selected, to the top of the column.
2. The last rows of the column and a short column get there too, and so does a row a fold or a filter was hiding.
3. A row pressed in the column itself stays where it is.

## Files that change

| File | Role |
|---|---|
| `docs/features/home/spec.md` | Home's rows go through `go_to_session` |
| `docs/features/needs-you/spec.md` | A waiting row and a notification bring the row to the top |
| `docs/features/session-column/spec.md` | Item 27, and what items 10 and 22 now say |
| `src/app.rs` | `column_top_session`, the session the column keeps room for |
| `src/app/screens.rs` | The column's room below the row, the tab press, the callers of `go_to_session` |
| `src/app/session_crumb.rs` | `reveal_row`; the crumb's session step clears a hiding filter |
| `src/app/session_order.rs` | `go_to_session`, `reveal_tab_in_column` |
| `src/app/waiting_reply.rs` | A waiting row goes through `go_to_session` |
| `src/tests.rs` | `column_461_*`; `session_254_selection_follows_navigation` scrolls back to the row above the one a tab brought to the top |

## Decisions
- Always the top, over scrolling only when the row is out of sight: that is what was asked for, and it is one place to look.
- Room is added below the row, over letting the scroll stop at the column's end, where the last rows would never reach the top. It is kept until another row is asked for, because taking it back would scroll the column by itself.
- The column's own rows and count chips do not scroll it: the row would leave the pointer after the first press, and the second press of a double-click would rename another session.
- Closing or dropping a tab and starting a session do not scroll the column: none of them goes to a session by name.
