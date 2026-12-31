# Screen: rich file viewer, Markdown Split/Mermaid/LaTeX, built-in browser, and terminal path actions

- **Status**: approved

The following surfaces change across Dark, Light, and High-Contrast themes using `Palette` roles and `ICON_*` constants:

1. **Built-in browser (`Page::Browser`, `src/app/browser.rs::ui_browser_page`, `src/ui/file_viewer.rs::ui_browser_view`)**:
   - Top navigation tab 「ブラウザ」 (`Mod+4` / command palette), multi-tab bar with 「＋」 and close buttons, navigation bar (back, forward, reload/stop, URL bar, zoom controls, find toggle), collapsible find-in-page bar (`⌘F`), macOS `WKWebView` native overlay (auto-hidden whenever modals, popups, palette, drags, or toasts occlude it), and headless text/link fallback view.
2. **Markdown extended GFM preview and live split view (`EditorView::Split` — 「分割」, `src/ui/markdown_view.rs`)**:
   - Side-by-side resizable editor + preview with proportional scroll sync, aligned tables, task checkboxes, nested lists/blockquotes, footnotes, async relative inline images, pure-Rust offline Mermaid diagrams, and LaTeX math rendering.
3. **Rich file viewer modes (`src/app/file_viewer.rs::ui_rich_document_preview`, `src/ui/file_viewer.rs`)**:
   - Streaming `PagedText` viewer (64 MiB ceiling) and 16-byte `BinaryHex` + ASCII inspector (512 MiB ceiling) with offset jump, magic-byte badge, and streaming search.
   - Structured tree + validation diagnostics for JSON/JSONL/YAML/TOML/XML, standalone `.diff`/`.patch` view, virtualized CSV/TSV table with sort and filter, raster image zoom/checkerboard (including BMP/ICO), SVG vector view, PDF page render/search, AVFoundation/AVKit audio/video player (with fallback notice for unsupported containers), and safe ZIP/TAR/GZ archive tree with single-entry preview.
4. **Terminal path and URL menus (`src/app/terminal_paths.rs`)**:
   - Adds 「Operon ブラウザで開く」 and 「Operon でプレビュー」 actions alongside existing external actions while preserving Change 449's `dispatch_terminal_path_by_type` and right-pane file context menu.
