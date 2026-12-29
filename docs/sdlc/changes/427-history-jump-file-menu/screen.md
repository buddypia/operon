# Screen: history prompt jump, file-type action menu, and remote file preview

- **Status**: approved

UI surfaces changed or added by change 427 across Dark, Light, and High-Contrast themes in Japanese, English, and Korean:

1. **Right-pane conversation history timeline (`src/app/screens.rs`, `src/app/terminal_output.rs`)**:
   - Clicking a prompt card scrolls normal-screen panes to the matching user input line or jumps alternate-screen CLIs that track the mouse, showing an active highlight on the selected turn.
   - When a prompt is no longer visible in the CLI's screen buffer, a brief localized notice informs the user without sending raw keystrokes.

2. **Terminal file-type action menu card (`src/app/terminal_paths.rs`, `src/glyphs.rs`, `src/terminal/render.rs`)**:
   - Single plain click on a resolved path opens a floating card clamped to the viewport displaying the file-type icon, localized kind badge (`HTML`, `動画`, `画像`, `音声`, `PDF`/`文書`, `Markdown`, `コード`, `ファイル`), and path (with optional `:line`).
   - Action rows adapt to `TerminalFileKind` and project membership (`ブラウザで開く`, `動画ソフトで再生`, `オーディオプレーヤーで再生`, `Operon でプレビュー`, `Operon で編集` / `Operon で開く`, `既定のアプリで開く`, `Finder で表示`, `パスをコピー`), keeping double/triple-click selection and `⌘/⌥+click` immediate open intact.

3. **iOS remote file browsing & preview (`ios/OperonRemoteApp/Views/SessionView.swift`, `RemoteFilePreviewSheet.swift`)**:
   - Tapping linkified paths in terminal output or opening the session Files sheet shows a kind-aware action menu and a dedicated preview sheet supporting sandboxed non-JS `WKWebView` HTML (with Preview/Source toggle), zoomable images, `PDFKit`, `AVKit` video/audio playback, line-numbered code view, expiring clipboard copy, and share sheet.
   - Loading displays byte progress and errors offer Retry/Close; temporary files are removed on dismiss and biometric lock.

4. **Relay Web PWA file browsing & preview (`relay/public/index.html`, `styles.css`, `app.js`, `terminal-files.js`)**:
   - Adds a Files toolbar button, searchable session Files modal, safe linkified terminal paths, kind-aware action menu, and preview modal using `<iframe sandbox="">` / `referrerpolicy="no-referrer"` for HTML and managed `blob:` URLs revoked on close.
