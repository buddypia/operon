# Plan: HTML と Web ページをセッションと同じタブで開き、専用ページを無くす

## Goal
1. A local HTML file or a URL opened inside Operon is a tab in the row of the project's sessions and files, over the tab in front. It has the same ×, ⌘W, ⇧⌘T, drag and split as the others, and closing it returns to the tab it was opened from. The Browser page and its button in the top bar are gone.
2. ⌘4 opens an empty page tab ready for an address. ⌘L, ⌘F, ⌘R, ⌘[, ⌘] and Esc act on a page only while its tab is in front, and a split shows two pages side by side.
3. A page belongs to one project: it is in that project's row, opens once per file there, and goes when the project is removed.
4. With the keyboard inside a page's native view, the workspace's tab chords still reach Operon and act on that page's pane.

## Files that change

| File | Role |
|---|---|
| `CHANGELOG.md` | Say that the Browser page is gone and pages are tabs. |
| `docs/features/app-shell/spec.md` | `Page` has no browser; native views are shown and hidden one by one. |
| `docs/features/files-editor/spec.md` | HTML and web pages open in a tab of the workspace. |
| `docs/features/flow.yaml` | The browser is a panel of the session page, reached from home, the palette and a terminal. |
| `docs/features/keybindings/spec.md` | `page.browser` opens a tab; the fixed page chords need its tab in front. |
| `docs/features/terminal-pane/spec.md` | Behaviour 22: the third kind of tab. |
| `src/app.rs` | Drop `Page::Browser`; hold several native view requests; close a removed project's pages. |
| `src/app/browser.rs` | `ui_browser_tab`, `show_browser_tab`, `open_blank_browser_tab`, `close_browser_tab`, and one native view per page on screen. |
| `src/app/file_viewer.rs` | A preview's links open in its own project's row. |
| `src/app/keymap.rs` | ⌘4 opens an empty page tab; page chords act on the tab in front. |
| `src/app/screens.rs` | Draw the tab, its icon, title and page; a native view with the keyboard brings its pane to the front. |
| `src/app/session_order.rs` | Project, activate, close and reopen for a page tab. |
| `src/app/terminal_output.rs` | ⌘F is the terminal's only when a session is in front. |
| `src/app/terminal_paths.rs` | Open a path or URL in the project of its session. |
| `src/app/topbar.rs` | Remove the 「ブラウザ」 button. |
| `src/i18n_tables.rs` | Remove the message only that button used. |
| `src/sys.rs` | Hide one native view, say which has the keyboard, and hand the tab chords back to Operon. |
| `src/ui/file_viewer.rs` | Remove the inner tab strip; the navigation bar wraps in a narrow pane. |
| `src/ui/session_tree.rs` | `WorkspaceTab::Browser`. |
| `src/viewer/browser.rs` | A page has a project; close, reopen, one tab per file and project. |
| `src/tests.rs` | Four `browser_465_*` tests; the older browser tests use the tab. |

## Decisions
- A third `WorkspaceTab` kind, over keeping a page with a tab strip of its own: closing, reopening, stepping, splitting, dragging and the way back already exist for tabs, and a page could not stand beside the session that wrote it.
- `page.browser` keeps its id and ⌘4, over a new id: a keymap file names the id, and an unknown one is refused.
- One native view per page on screen, each shown and hidden by itself, over one for the whole window: a split shows two.
- The pane in front follows the native view that has the keyboard. A click inside one never reaches egui, and ⌘W would close the tab of another pane. This needs a window, so it was checked in the built application with real AppKit events and not by a unit test.
- A relaunch does not restore pages: the saved layout names sessions and documents, and a page's scroll and form state would be lost anyway. Left for when someone asks.
- An HTML file in a window of its own shows its text: the native view is a child of the main window and was laid over that one.
## Departures from the plan
- The evaluator of the screen found that the find bar did not wrap: in a split it widened the left pane by about 100 points and its native page covered the right one. The find bar wraps now, and a native page is cut to its pane, which a short pane also needed. A fifth test, `browser_465_a_small_pane_keeps_its_page_and_find_bar_inside`, failed before the fix.
