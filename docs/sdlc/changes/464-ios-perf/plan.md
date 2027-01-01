# Plan: iOSアプリの更新・描画・待機のコストを減らす

## Goal
1. The iPhone and iPad app answers at once while agents work: new output, a context meter or a working badge costs the rows that changed, not the screen.
2. Output that scrolled past while the terminal was open stays above, and reading further up does not move when more arrives.

## Files that change

| File | Role |
|---|---|
| `ios/OperonRemote.xcodeproj/project.pbxproj` | Adds `TerminalRowCanvas.swift` to the app target |
| `ios/OperonRemoteApp/OperonRemoteApp.swift` | Hands the manager down with `.environment` |
| `ios/OperonRemoteApp/RemoteConnectionManager.swift` | `@Observable`; reads frames off the main thread; one `SessionSlot` per session and a list without meters; keeps the resume secret of change 459 past `welcome` |
| `ios/OperonRemoteApp/Views/AccountUsageViews.swift` | Reads the manager with `@Environment` |
| `ios/OperonRemoteApp/Views/OwnerLoginView.swift` | Reads the manager with `@Environment` |
| `ios/OperonRemoteApp/Views/PairingView.swift` | Reads the manager with `@Environment` |
| `ios/OperonRemoteApp/Views/RemoteFilePreviewSheet.swift` | Leaves the download to `RemoteFileDownload` |
| `ios/OperonRemoteApp/Views/RootView.swift` | Reads the manager with `@Environment` |
| `ios/OperonRemoteApp/Views/SelectableTextViews.swift` | Replaces only the rows that changed, and keeps the layout of the rest; the conversation text likewise from the first changed run on |
| `ios/OperonRemoteApp/Views/SessionActions.swift` | Reads the manager with `@Environment` |
| `ios/OperonRemoteApp/Views/SessionView.swift` | Split into views that each depend on what they show |
| `ios/OperonRemoteApp/Views/SettingsView.swift` | Reads the manager with `@Environment` |
| `ios/OperonRemoteApp/Views/TerminalRowCanvas.swift` | Draws one layer per visible row, and keeps those that did not change |
| `ios/OperonRemoteApp/Views/WorkspaceMarks.swift` | Turns the arrows of a working session with Core Animation |
| `ios/OperonRemoteApp/Views/WorkspaceRows.swift` | Headings compare equal; a session row reads its own meters |
| `ios/OperonRemoteApp/Views/WorkspaceViews.swift` | Draws only the headings that changed |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/Base64Url.swift` | Decodes straight from the bytes; refuses surplus `=` |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/KitL10n.swift` | Looks a language up once |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteCrypto.swift` | Decrypts from bytes; one sender and one receiver may share a session |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteFileDownload.swift` | Fetches a file four chunks at a time |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteFrame.swift` | Reads one frame from the relay, off the main thread |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/SlashCommands.swift` | Puts an agent's list together once per language |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/TerminalRow.swift` | One styled line, reused while its text stays the same |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/TerminalScreen.swift` | The rows a phone holds, and the difference between two screens |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/TerminalText.swift` | Parses one line at a time |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/WorkspaceColumn.swift` | `withoutMeters` |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/RemoteFileDownloadTests.swift` | Order, limits and failures of a download |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/RemoteFrameTests.swift` | What each frame becomes, and which ones end the connection |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/TerminalScreenTests.swift` | Differences, kept history and paging |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/TerminalTextTests.swift` | Drops the cases that moved to `TerminalScreenTests.swift` |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/WorkspaceColumnTests.swift` | `withoutMeters` ignores the meters alone |
| `docs/features/settings/spec.md` | Line 36: what the phone draws for new output |
| `src/tests.rs` | `remote_464_*`; `remote_425` names the new call |

## Decisions
- Rows are objects that are reused while their text stays the same, over comparing attributed strings, so finding what changed costs one pointer per row.
- `UITextView` keeps selection, links and VoiceOver and a layer per row does the drawing, over a terminal view of our own, which would have to bring all three back.
- The protocol and the Mac stay as they are: a phone with this change talks to every Mac it could talk to before.
- The phone keeps at most 3,000 rows that scrolled past and drops to 500 then, over an open-ended history.
- A reply that grows, a terminal whose every line changes and the first opening stay within three to five times faster: what is left is TextKit and SwiftUI laying out text that is really new.
