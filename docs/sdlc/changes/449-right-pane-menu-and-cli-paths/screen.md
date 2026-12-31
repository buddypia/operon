# Screen: right-pane file context menu, detached document window, and CLI path hover/menu surfaces

- **Status**: approved

The following surfaces change across Dark, Light, and High-Contrast themes:

1. **Right-pane file and directory context menu** (`src/ui/files.rs::ui_right_pane_file_context_menu`, wired on file tree rows, search results, touched terminal files, and changes tab rows):
   - Files: 「Operon で開く」, 「新しいウィンドウで開く」, 「右に分割して開く」, 「プレビューを開く」 (when previewable), 「差分を見る」 (when a diff exists; deleted read-only files show only diff and copy actions), separator, 「Finder で表示」, 「既定のアプリで開く」, 「外部エディタで開く」 submenu, separator, 「パスをコピー」, 「相対パスをコピー」, 「ファイル名をコピー」.
   - Directories: 「折りたたむ」/「展開」, separator, 「Finder で表示」, 「外部エディタで開く」 submenu, separator, 「パスをコピー」, 「相対パスをコピー」, 「フォルダ名をコピー」.
2. **Detached document window** (`src/app.rs::DetachedDocumentWindow`, rendered in `src/app/screens.rs`): separate viewport displaying the document editor/preview with ⌘S save support, 「メインで開く」, 「閉じる」, and unsaved-buffer close protection.
3. **Soft-wrapped terminal path hover underline** (`src/terminal/render.rs`): hovering a recognized file link spanning soft-wrapped rows underlines every visible segment of that link across rows.
4. **Terminal context menu selected-path actions** (`src/app/terminal_output.rs::ui_terminal_context_menu`): when selected terminal text resolves to a file path, file actions appear above copy actions and the popup stays clamped inside the screen bounds.
