# Screen: one set of parts, one set of words

- **Status**: approved

What changes on the screens of the Mac app in its three themes and three languages, and of the iPhone and web clients. The rules are in `DESIGN.md`; this is what a person sees of them.

1. **Dialogs** (`src/ui/dialog.rs`, `src/app/dialogs.rs`): every sheet and confirmation over the page is 560px wide (the folder picker 820px) and stands in one place, with a title, a cross and a footer with 「キャンセル」 left of the action. The filled button is the answer. Esc closes one dialog at a time, and nothing behind a dialog takes a key. The launch progress sheet is gone; only a launch that failed is told.
2. **Notices** (`src/app/toast.rs`): the mark, the words and the cross share a row. A failure is red and stays, a warning is amber and stays, and what went well fades.
3. **Buttons and menus** (`src/ui/widgets.rs`): an icon on its own is a square of the control height. A menu button is its name and a caret, and in a narrow row the name is cut and the caret stays. The pull-downs of one card have one width.
4. **Selection**: a selected row, tab, chip or agent has the same fill, edge and text in every list.
5. **Danger** (on the Mac): what stops or deletes is red in its word and its icon at rest: on a page, in a list row, on a card and in a menu. Outside a dialog, a stop that interrupts nothing is not (「停止」 of an idle session, 「使っていないセッションを停止…」, which opens the list of them, 「収集を止める」); in a dialog the answer that stops or deletes always is. Deleting an account and clearing every note ask first.
6. **Top bar** (`src/app/topbar.rs`): where a login has a quota, its chip says how much of it is left at every width, never how much is used. As the window narrows the bar leaves out details, keys and then words, a login that does not fit is counted in 「+N」 (at 760px that count can be all that is left), and nothing runs over the tabs.
7. **Narrow window (760×540)**: a fact that does not fit its line goes to the next line whole. The headers of terminals, projects and the editor shorten or fold. The columns beside a terminal make room for it, and the terminal's last line and 「最新へ」 are inside the window.
8. **Editor and diffs**: a long line stays on one row beside its number and scrolls sideways, and in a side-by-side diff both columns scroll together.
9. **Words**: a sentence ends with 「。」 and a label does not, a number stands apart from its unit, and Latin letters stand apart from Japanese. English and Korean follow.
10. **iPhone and web** (`ios/OperonRemoteApp`, `relay/public`): the Mac's dark colours and state colours, the same words, names and order of agents, 44 pt targets, sheets that close on the right, and nothing pressed while the Mac is away is lost without a word: what sends to it is disabled or answers that it is not connected, and a session, its terminal or its detail opened meanwhile is read once it is back.
