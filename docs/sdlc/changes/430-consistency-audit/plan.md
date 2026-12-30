# Plan: the documents, the screens and what they do say the same thing

## Goal
1. Every page, sheet and menu is drawn with one set of parts: one selected look, one dialog, one notice, one menu button, square icon buttons, one width to a card's pull-downs. `DESIGN.md` names each part and the app draws nothing else.
2. In the smallest window (760×540) and in all three languages nothing is cut, covered or folded where it could stand whole, and the terminal's last line is inside the window.
3. One word for one thing, one order and one name for each agent, one title for a session, one count for a heading and its tile — on the Mac, the iPhone, the web app and the command line.
4. A failure is told as a failure with its whole reason. A setting that could not be saved goes back, and a comparison that is still being read does not say there is no change.
5. Deleting an account, clearing every note and switching agents' danger flags on ask first, and a stop is red wherever it stands unless the session is idle.
6. The dialog in front takes the keys: no shortcut reaches the page behind it.
7. Switching the status hooks off removes what Operon wrote, and a session started that way still knows which session it is.
8. The manual, the README in three languages, the feature catalogue, the protocol and the client READMEs describe what the code does.
9. The web app speaks the reader's language, installs with its own icon, keeps its pairing when the Mac only closes the connection, and asks nothing of a Mac that is away.

## Files that change

| File | Role |
|---|---|
| `.github/ISSUE_TEMPLATE/bug_report.yml` | The five supported CLIs by the names the app uses, in the app's order |
| `.github/PULL_REQUEST_TEMPLATE.md` | The records a change carries today |
| `CHANGELOG.md` | What a person notices of this change, and the unreleased entries in one form |
| `CONTRIBUTING.ja.md` | What the app does and how it is worked on, the same in three languages |
| `CONTRIBUTING.ko.md` | What the app does and how it is worked on, the same in three languages |
| `CONTRIBUTING.md` | What the app does and how it is worked on, the same in three languages |
| `DESIGN.md` | The rules the screens now share: one selected look, square icon buttons, dialogs, notices, the narrow window, words and full stops |
| `README.ja.md` | What the app does and how it is worked on, the same in three languages |
| `README.ko.md` | What the app does and how it is worked on, the same in three languages |
| `README.md` | What the app does and how it is worked on, the same in three languages |
| `THIRD_PARTY_NOTICES.md` | The libraries and fonts the app carries today |
| `docs/MANUAL.ja.md` | Every control by its name on the screen, the same in three languages |
| `docs/MANUAL.ko.md` | Every control by its name on the screen, the same in three languages |
| `docs/MANUAL.md` | Every control by its name on the screen, the same in three languages |
| `docs/REMOTE_PROTOCOL.md` | The messages, limits and states the code speaks |
| `docs/features/README.md` | How the catalogue is kept today |
| `docs/features/agents-cli/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/agents-cli/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/app-shell/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/app-shell/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/diff-notes/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/diff-notes/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/domains.yaml` | The new modules, and the rules each domain holds |
| `docs/features/files-editor/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/files-editor/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/flow.yaml` | The names of the controls as drawn, and the screens that had no entry |
| `docs/features/git-changes/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/git-changes/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/glossary.yaml` | One word for one thing, with what each is called in English and Korean |
| `docs/features/history-handoff/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/history-handoff/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/home/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/home/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/index.yaml` | The files and the summary of every feature as they are |
| `docs/features/keybindings/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/keybindings/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/knowledge/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/knowledge/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/local-data/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/local-data/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/needs-you/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/needs-you/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/new-session/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/new-session/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/palette/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/palette/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/project-list/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/project-list/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/project-overview/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/project-overview/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/session-column/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/session-column/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/session-lifecycle/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/session-lifecycle/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/settings/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/settings/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/status-detection/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/status-detection/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/terminal-pane/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/terminal-pane/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/features/worktrees/brief.md` | What the feature is for, in the words the screens use |
| `docs/features/worktrees/spec.md` | The behaviour as built, each rule with the tests that hold it |
| `docs/images/01-home.png` | Retaken |
| `docs/images/02-needs-you.png` | Retaken |
| `docs/images/03-session-claude.png` | Retaken |
| `docs/images/04-diff.png` | Retaken |
| `docs/images/05-palette.png` | Retaken |
| `docs/images/06-new-session.png` | Retaken |
| `docs/images/07-split.png` | Retaken |
| `ios/OperonRemoteApp/Info.plist` | Permission reasons in the words of the screens that ask |
| `ios/OperonRemoteApp/RemoteConnectionManager.swift` | Messages in the shared words |
| `ios/OperonRemoteApp/Theme.swift` | The Mac's dark tokens, one state colour table, 44 pt targets and the shared parts |
| `ios/OperonRemoteApp/Views/AccountUsageViews.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/NavigationPad.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/OwnerLoginView.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/PairingView.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/QRScannerView.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/RadialActionMenu.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/RemoteFilePreviewSheet.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/RootView.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/SessionActions.swift` | The word for a folder |
| `ios/OperonRemoteApp/Views/SessionView.swift` | Nothing that asks the Mac is pressable while it is away; the shared parts |
| `ios/OperonRemoteApp/Views/SettingsView.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/SlashCommandSheet.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/WorkspaceFilters.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/WorkspaceMarks.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/WorkspaceRows.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteApp/Views/WorkspaceViews.swift` | The shared parts, tokens and words |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/AccountUsageFormatting.swift` | The Mac's words, order and states |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/AuthClient.swift` | The Mac's words, order and states |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/Base64Url.swift` | The Mac's words, order and states |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/ConnectionWatch.swift` | The Mac's words, order and states |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteCrypto.swift` | The Mac's words, order and states |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/SessionStatus.swift` | The Mac's words, order and states |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/SlashCommands.swift` | The Mac's words, order and states |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/WorkspaceColumn.swift` | The Mac's words, order and states |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/AccountUsageTests.swift` | Tests of the client |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/ConnectionWatchTests.swift` | Tests of the client |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/SecurityHardeningTests.swift` | Tests of the client |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/SessionStatusTests.swift` | Tests of the client |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/WorkspaceColumnTests.swift` | Tests of the client |
| `ios/README.md` | What the phone app does, and how it is built and tested |
| `relay/README.md` | What the relay and the web app do, and the commands that check them |
| `relay/public/app.js` | Three languages, the Mac's title rule, and no request while the Mac is away |
| `relay/public/apple-touch-icon.png` | New: the app's icon |
| `relay/public/connection-watch.js` | Only the Mac's word `revoked` ends a pairing; quitting or switching off does not |
| `relay/public/i18n.js` | New: the web app's words in Japanese, English and Korean |
| `relay/public/icon-192.png` | New: the app's icon |
| `relay/public/icon-512.png` | New: the app's icon |
| `relay/public/index.html` | Labels, targets and the page's language |
| `relay/public/login.js` | The sign-in page's words in three languages |
| `relay/public/manifest.webmanifest` | The app's icons |
| `relay/public/styles.css` | The Mac's dark tokens and state colours |
| `relay/public/sw.js` | The new files in the cache |
| `relay/public/terminal-files.js` | The words of the file menu in three languages |
| `relay/src/auth.ts` | The sign-in and locked pages in the reader's language |
| `relay/src/index.ts` | Serves the new files before sign-in; pages in the reader's language |
| `relay/tests/auth.test.mjs` | Tests of the client |
| `relay/tests/connection_watch.test.mjs` | Tests of the client |
| `relay/tests/file_preview.test.mjs` | Tests of the client |
| `relay/tests/i18n.test.mjs` | Tests of the client |
| `scripts/change-map.py` | Reads what a module is from its own first comment, since CLAUDE.md no longer lists them |
| `scripts/check-embedding-fidelity.sh` | The name of the settings page it points to |
| `src/agents.rs` | Full CLI names, quotes and 「推論の深さ」; an unused question about terminals removed; the width of an agent's chip |
| `src/agents/accounts.rs` | Deleting an account asks first; one colour for its dot and its chip |
| `src/app.rs` | Shortcuts wait behind a dialog; failures are told as failures; the hooks' state; launch failures only |
| `src/app/account_usage.rs` | The usage popup on the shared parts, inside the window |
| `src/app/agent_send.rs` | The shared parts and words |
| `src/app/agent_snapshot.rs` | The shared parts and words |
| `src/app/auto_cleanup.rs` | The shared parts and words |
| `src/app/broadcast.rs` | The shared dialog; the title every page uses |
| `src/app/column_add.rs` | The shared parts and words |
| `src/app/compare.rs` | A comparison still being read does not say there is no change; the shared menu |
| `src/app/dialogs.rs` | New: the questions of the app, moved out of app.rs onto the shared dialog |
| `src/app/folder_picker.rs` | The shared dialog; headings over their columns |
| `src/app/idle_stop.rs` | The shared dialog; the title every page uses |
| `src/app/keymap.rs` | The shared parts and words |
| `src/app/knowledge.rs` | The shared parts and words |
| `src/app/launch_menu.rs` | The shared parts and words |
| `src/app/launch_projects.rs` | The shared parts and words |
| `src/app/meter_view.rs` | Usage says what is left at every width; what a hooks pass wrote is kept |
| `src/app/model_picker.rs` | The shared parts and words |
| `src/app/pathless_project.rs` | The shared dialog; a renamed project keeps its name |
| `src/app/ports_view.rs` | The shared parts and words |
| `src/app/project_appearance.rs` | The shared dialog and tabs |
| `src/app/project_groups.rs` | The shared parts and words |
| `src/app/project_rename.rs` | The shared parts and words |
| `src/app/relaunch.rs` | Its words and its notices as failures |
| `src/app/screens.rs` | Every page on the shared parts; the terminal ends inside the smallest window |
| `src/app/session_crumb.rs` | The shared parts and words |
| `src/app/session_order.rs` | The heading counts as the tiles do |
| `src/app/terminal_output.rs` | The shared parts and words |
| `src/app/terminal_paths.rs` | The shared parts and words |
| `src/app/toast.rs` | One notice with a mark, a tone and a way out |
| `src/app/topbar.rs` | New: the top bar, which says less before it runs over itself |
| `src/app/waiting_reply.rs` | The shared parts and words |
| `src/app/working_time.rs` | The shared parts and words |
| `src/cli.rs` | Full stops, and 「フォルダ」 |
| `src/config.rs` | One order of the agents; the widths of the settings' pull-downs |
| `src/exec.rs` | The ellipsis |
| `src/files.rs` | Its words |
| `src/git.rs` | The branch of an unpushed worktree, what a PR would carry, and one reading of the working tree; words |
| `src/git/comments.rs` | The shared parts and words |
| `src/git/setup.rs` | The shared parts and words |
| `src/glyphs.rs` | Icons for paste, phones, unread and the side panel |
| `src/history.rs` | 「フォルダ」, and the whole reason of a failed snapshot |
| `src/i18n.rs` | A language detail nothing drew removed; the example of `tf!` |
| `src/i18n_tables.rs` | The English and Korean rows of every changed message |
| `src/knowledge.rs` | The shared parts and words |
| `src/knowledge/embed.rs` | The shared parts and words |
| `src/meter.rs` | A one-line label nothing drew any more removed |
| `src/remote.rs` | The shared parts and words |
| `src/remote/agent_view.rs` | A coloured pane still has a preview |
| `src/remote/bridge.rs` | The title and the state every client shows |
| `src/remote/config.rs` | The shared parts and words |
| `src/remote/ui.rs` | The shared parts; a setting that was not kept is not shown as kept |
| `src/theme.rs` | The colours by the names DESIGN.md gives them; a readable account colour in every theme |
| `src/tmux.rs` | Words; a CLI's name from the one table; the comment about hooks that are off |
| `src/tmux/control.rs` | Why `operon agents send` refuses |
| `src/tmux/hooks.rs` | A session knows itself with the hooks off; what a pass wrote comes back to the app |
| `src/ui/dialog.rs` | New: one dialog with one width, one place, one footer and one rule for its keys |
| `src/ui/diff.rs` | One bar moves both columns; a fact goes to the next line whole |
| `src/ui/files.rs` | The shared rows |
| `src/ui/knowledge_map.rs` | The legend's marks stay with their words |
| `src/ui/markdown_view.rs` | The shared parts and words |
| `src/ui/mod.rs` | The new module |
| `src/ui/session_tree.rs` | The columns beside terminals make room for them |
| `src/ui/terminal.rs` | A pane shows every column tmux is told |
| `src/ui/widgets.rs` | The shared parts: menu, choice, fields, banners, labels, square icon buttons |
| `src/util.rs` | Numbers stand apart from their units |
| `src/tests.rs` | The guards of the rules above (`*_430_*`), and the older tests brought to the new words |

## Decisions
- The parts are the source and the document follows them by test (`design_md_documents_exactly_what_the_app_paints`, `design_430_the_spacing_and_radii_are_the_documents`). Rejected: a second list of allowed values, which would drift.
- A pane's narrowest grid is 36 columns, not 20. At 20 every column always shows, but the state of an agent is then read from lines that no longer hold their marks when the status hooks are off.
- The columns beside a terminal give way before the terminal does, down to 180 px each, and never disappear on their own.
- An idle session's 「停止」 keeps the plain colour: it ends nothing that is running.
- The progress sheet of a launch is gone. The terminal opens at once, so only a failure is told, on the shared dialog; its four tests (`the_launch_footer_never_paints_status_under_its_action`, `the_launch_modal_draws_its_footer_through_the_shared_widget`, `the_launch_modal_names_what_it_is_doing`, `the_launch_modal_renders_folder_and_handles_error_state`) went with it, and `the_launch_modal_names_what_did_not_start` holds what is left. `agent_requires_visible_terminal` had no caller but its test, `opens_a_visible_terminal_for_claude_only`, and both are gone.
- The web app's language follows the browser. The iPhone app stays Japanese.
- Not changed, because a person decides there: messages of `src/store.rs`, `src/models.rs` and `src/sys.rs` that still say 「ディレクトリ」 or 「キャンセル」, and the font licences `scripts/package-macos.sh` would have to copy. They are #167 and #168.
- The pictures under `docs/images/screens` and `docs/images/catalog` are of an earlier build. Taking them needs two macOS permissions the session did not have; `flow.yaml` says so where a control's name differs, and #166 takes them again.
