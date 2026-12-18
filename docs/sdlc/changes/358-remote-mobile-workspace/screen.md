# Screen: the iPhone app's workspace tree and terminal

- **Status**: approved

No Mac screen changes. The iPhone app (`ios/OperonRemoteApp/`) replaces its tab bar with one navigation stack:

1. **Home** (`HomeView`): connection badge; 「承認・入力待ち」 sessions; 「未分類」; 「グループ」 rows with project count and waiting badge; 「グループ外のプロジェクト」. Toolbar: settings (gear) and, in Full Control, **+** → 「グループを作成」 / 「プロジェクトを追加」.
2. **Group** (`GroupView`): its projects in column order; **+** adds a project into the group.
3. **Project** (`ProjectView`): its sessions with state badges; 「新しいセッション」 lists the Mac's launch choices (ターミナル, Claude Code, Codex, …) with a spinner while starting and the Mac's refusal under them.
4. **Session** (`SessionView`): full-height coloured terminal following the newest line (「最新へ」 when scrolled back); bottom bar with the key bar, a keyboard toggle for direct typing, and a text field that sends with Enter. Below Full Control the bar shows approval buttons and a prompt field instead. Toolbar menu: sibling sessions, 「会話と差分」 sheet, line wrap, font size.
5. Creating a group or a project opens a half-height sheet with one field; the created item opens on success.
