# Intent: a phone remote that types into the terminal correctly and walks the workspace like Operon

- **Status**: approved
- **Opened**: 2026-12-18

## Problem

The person asked:
- 「iPhoneのリモートアプリが貧弱すぎる。ターミナルも正しく操作できないし、グループ -> プロジェクト -> セッションなどOperonのアプリのように自由に移動や作成もできるようにしたい。特に今ターミナル操作が正しくできていない」

What was wrong, read off the code of change 350:

- The host turned a cursor key (`ESC [ A`) into Escape followed by the typed text `[A`, so ↑/↓ in an agent's menu cancelled it and typed garbage. Every Ctrl chord but Ctrl+C was dropped.
- After any reconnect (the phone locks, the network changes) the host held no terminal subscription and the phone never asked again: the terminal froze.
- The terminal opened at the top of the scrollback and never followed new output; colours and the highlighted menu row were stripped.
- Text had to be typed into a field and sent without Enter; there was no way to type key by key.
- 「80×24」 resized the Mac's own tmux window, which the Mac window then fought.
- The phone showed one flat list of sessions; it could not see groups or projects, nor start anything.

## Desired outcome

1. Keys typed on the phone reach the pane as the same keys a terminal would send: cursor keys, Ctrl and Alt chords, Home/End/PgUp/PgDn, Shift+Tab, and literal text including Japanese.
2. The terminal stays live across reconnects, follows the newest line, shows colours, and can be typed into directly (software or hardware keyboard), with a key bar for keys a phone keyboard lacks.
3. The phone navigates group → project → session in the Mac column's order, and in Full Control can create a group, add a project folder (into a group), and start a session of any launch choice the Mac can start.

## Constraints this change inherits

- Change 350's permission tiers: workspace changes start programs, so they need Full Control like raw input.
- The bridge thread never touches the store; the window carries out workspace actions with its own launch paths and answers.
- Older hosts and phones keep working: every new field is optional on the wire.

## Systems likely affected

`src/remote/protocol.rs`, `src/remote/bridge.rs`, `src/remote/ui.rs`, `src/app.rs`, `src/app/launch_menu.rs`, `src/app/project_groups.rs`, `src/i18n_tables.rs`, `src/tests.rs`, `ios/`, `docs/REMOTE_PROTOCOL.md`, `CHANGELOG.md`.
