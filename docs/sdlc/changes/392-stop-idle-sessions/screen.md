# Screen: the sheet that stops unused sessions

- **Status**: approved by the person on 2026-12-24, from these two pictures

`sheet.png` (Japanese, five sessions, one unticked) and `sheet-long-list.png`
(English, 20 sessions), both at 760×540, the smallest the window gets: the real
`ui_idle_stop_sheet` with the bundled fonts, rasterized at 2x by a scratch
software renderer from made-up sessions. They are not captures of the built
application, which `scripts/verify-app.py` could not drive (accessibility
permission denied). The dark and light themes, the three languages and the empty
list were looked at the same way.

1. **Opening it**: 「使っていないセッションを停止…」 in the command palette (⌘K).
2. **The sheet**: what is listed and what is not, the count with 「すべて選択」 /
   「選択を解除」, and one row per session with its box, agent, title, project and
   how long ago it last answered, longest first. Everyone is ticked on opening. A
   click on the box or the title toggles a row.
3. **The buttons**: 「キャンセル」 (or Esc) closes it; 「N 件を停止」 stops the ticked
   ones, and is disabled at 0. The list scrolls and the buttons stay.
4. **Nobody is idle**: 「停止できるセッションはありません」.
