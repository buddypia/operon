# Plan: Rename and stop a session from its tab on iPhone, with a short … menu

## Goal
1. With full control on iPhone and iPad, a session's tab offers what its Mac tab does: rename, archive, and stop (or restart once it has ended). The shown tab opens the menu on a tap; other tabs and list rows open it on touch and hold.
2. The 「…」 menu of a session is short enough that its last item, 「セッションを停止」, is on the screen in portrait and landscape.

## Files that change

| File | Role |
|---|---|
| `src/remote/protocol.rs`, `src/remote/bridge.rs` | The `rename_session` command: `FullControl` only, audited by session id without the name |
| `src/remote/ui.rs` | Carries the rename out as the Mac's own field does |
| `src/tests.rs` | `remote_434_…`: the rename end to end in the window, and the wiring of the menus |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteProtocol.swift` | Encodes and decodes `rename_session` |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/SessionAction.swift` | Which actions a session offers now |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/SessionActionTests.swift` | Its unit tests |
| `ios/OperonRemoteApp/Views/SessionActions.swift` | The shared menu rows and the questions they ask |
| `ios/OperonRemoteApp/Views/SessionView.swift` | Menus on the tabs; the short 「…」 menu |
| `ios/OperonRemoteApp/Views/WorkspaceRows.swift` | The same menu on a list row |
| `ios/OperonRemoteApp/RemoteConnectionManager.swift` | `canManageSessions`, `renameSession` |
| `ios/OperonRemote.xcodeproj/project.pbxproj` | Registers `SessionActions.swift` |
| `docs/features/settings/spec.md`, `docs/REMOTE_PROTOCOL.md`, `ios/README.md`, `docs/MANUAL*.md`, `CHANGELOG.md` | The behaviour and the command |

## Decisions
- One list, `SessionAction.available`, feeds the tab, the row and 「…」, so that they cannot drift apart.
- A tap opens the menu on the shown tab alone. On another tab a tap still switches to it, which is what a tab is for.
- 「…」 drops what the title, the input dock or its 「＋」 menu already opens: session switching, slash commands, the diff, copy, font size, wrapping, and paste. Read-only draws no dock, so there it keeps the diff, copy and wrapping.
- Stop and restart ask first, as before. Archive does not, because it can be undone and the session keeps running.
- An older Mac app does not know `rename_session` and answers `UNREADABLE_COMMAND`, which the phone already explains as "update both". No version negotiation is added for one command.
- `src/app.rs` is not touched; the rename lives beside the other remote actions in `src/remote/ui.rs`.
