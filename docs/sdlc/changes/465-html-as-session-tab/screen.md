# Screen: an HTML file or a web page as a tab beside the sessions

- **Status**: approved

Written after the code, from the built application (Dark, Japanese, 1280×820 and 760×540) and from `ui_browser_tab`, `ui_browser_view` and the tab row in `src/app/screens.rs`.

1. **Top bar**: ホーム and セッション only. The 「ブラウザ」 button is gone, and there is no page of its own to go to.
2. **Tab**: in the same row as sessions and files, drawn by the same code: the globe mark, the file name, the page's title or 「新しいタブ」, and the ×. The tab in front has the same fill and underline as a session's. Hovering gives the address.
3. **Page**: under the tab row, a navigation bar (back, forward, reload, the address, zoom out, 100%, zoom in, find, open in the outside browser), then the page itself to the edges of the pane. There is no second row of tabs inside it.
4. **Width**: the bar is one line when the pane is wide enough. In a narrow pane it wraps to two or three lines and the address keeps at least 120 points, so no control is cut off at 760×540 with two pages side by side. The find bar (⌘F) wraps the same way.
5. **Empty page (⌘4)**: the address is empty, shows its example and has the keyboard; the body is the compass and 「上のバーに URL を入力すると Web ページやローカル HTML を表示します。」.
6. **Split**: each pane has its own tab row, bar and page, and both pages show at once. A page stays inside its own pane; in a pane too short for it (less than 32 points left) the native page is hidden instead of covering the tabs below.
7. **Overlays**: the native page is hidden while the palette or a dialog is open and on ホーム, so it never covers them.
8. **No project**: ⌘4 opens nothing and the notice says 「先にプロジェクトを選んでください。」.

Colours, type sizes and marks are the existing ones in all three themes; nothing new was added to the palette.
