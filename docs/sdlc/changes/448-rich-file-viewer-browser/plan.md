# Plan: パフォーマンス最優先ファイル表示基盤・Markdown拡張・内蔵ブラウザ・業界標準ファイル形式サポート

## Goal
1. Provide a performance-first, non-blocking file opening and viewing foundation using `FileExt::read_at` (`pread`) 64 KiB streaming line indexing, bounded LRU chunk/page caches, monotonic generation guards against rapid switching races, hot-document LRU eviction, bounded GPU texture caching, and `FileStamp` watch fast-paths.
2. Extend Markdown support with GFM tables/task checkboxes/nested lists/blockquotes/footnotes/autolinks, async relative inline images, side-by-side live editing and preview (`EditorView::Split`) with scroll sync and async rendering above 16 KiB, and pure-Rust offline Mermaid and LaTeX math rendering.
3. Add a multi-tab built-in browser (`Page::Browser`, `Mod+4`, command palette) supporting local HTML preview and web navigation with URL normalization, scheme allowlist (`javascript:`/`data:`/`vbscript:` blocked), Back/Forward history, Reload/Stop, Find-in-page, zoom, headless text/link fallback, and macOS `WKWebView` overlay integration with occlusion hiding.
4. Support industry-standard file formats (dynamic `syntect` fallback, JSON/JSONL/YAML/TOML/XML structured tree + validation, standalone `.diff`/`.patch`, CSV/TSV virtualized table, BMP/ICO raster images, SVG vector rendering, CoreGraphics/PDFKit PDF viewing/search, AVFoundation/AVKit audio/video playback with fallback, safe ZIP/TAR/GZ archives with path-traversal and 100x inflation-ratio guards, and virtualized 16-byte Hex/ASCII inspector) with Japanese/English/Korean localization.

## Files that change

| File | Role |
|---|---|
| `Cargo.lock` | Locks newly enabled dependencies (`flate2`, `roxmltree`, `toml`, `yaml-rust`, and `image` `bmp`/`ico` features) |
| `Cargo.toml` | Moves `toml` to runtime dependencies, adds `flate2`, `roxmltree`, `yaml-rust`, and enables `image` `bmp`/`ico` features |
| `docs/MANUAL.ja.md` | Documents the rich file viewer, Markdown extensions, and built-in browser |
| `docs/MANUAL.ko.md` | Korean manual updates matching the Japanese manual |
| `docs/MANUAL.md` | English manual updates matching the Japanese manual |
| `docs/features/app-shell/spec.md` | Records `Page::Browser`, `mod viewer`, panic cleanup keys, and macOS native overlay bridges |
| `docs/features/domains.yaml` | Assigns `src/viewer/`, `src/app/file_viewer.rs`, `src/ui/file_viewer.rs`, and `src/app/browser.rs` to the `code` domain |
| `docs/features/files-editor/spec.md` | Documents R1–R4 rich viewer, streaming, Markdown Split/Mermaid/LaTeX, browser, and `model_check_448_file_open_outcome_and_editor_view_invariants` |
| `docs/features/flow.yaml` | Adds the `browser` screen and navigation edges between `home`, `sessions`, `settings`, and `browser` |
| `docs/features/index.yaml` | Adds new viewer and browser source paths under `files-editor` |
| `docs/features/session-column/spec.md` | Notes `ViewerTextureCache` added in shared `src/ui/widgets.rs` (session-column behaviour unchanged) |
| `docs/features/terminal-pane/spec.md` | Documents `TerminalPathAction::OpenInOperonBrowser`, `PreviewInOperon`, `TerminalUrlAction`, and the find-bar guard |
| `src/app.rs` | Wires viewer/browser state fields, `FileStamp` save/watch updates, LRU eviction, and native overlay sync while preserving Change 449 `DetachedDocumentWindow` and right-pane context menu actions |
| `src/app/browser.rs` | Orchestrates `Page::Browser`, local HTML preview, navigation history, focus triggers, and `WKWebView` lifecycle |
| `src/app/file_viewer.rs` | Bounded 2-worker `FILE_OPEN_POOL`, generation guards, LRU eviction, async Markdown (>16 KiB) and relative image loading, and rich viewer dispatch |
| `src/app/keymap.rs` | Adds `page.browser` (`Mod+4`) and browser-scoped `⌘L`/`⌘F`/`Esc` handling |
| `src/app/panicked_job.rs` | Resets `MarkdownRender`, `MarkdownAsset`, `ArchivePreview`, and `HexSearch` states when background jobs panic |
| `src/app/screens.rs` | Integrates `EditorView::Split`, rich viewer dispatch, and `Page::Browser` alongside Change 449 detached windows and right-pane context menus |
| `src/app/session_order.rs` | Updates document LRU and cache eviction when switching to a document tab |
| `src/app/terminal_output.rs` | Prevents terminal `⌘F` find bar from stealing shortcuts on `Page::Browser`, `Page::Settings`, or active `WorkspaceTab::Document` tabs |
| `src/app/terminal_paths.rs` | Adds `OpenInOperonBrowser`, `PreviewInOperon`, `TerminalUrlAction`, and built-in browser URL routing while preserving Change 449 `dispatch_terminal_path_by_type` |
| `src/app/topbar.rs` | Adds the Browser tab button to the top toolbar |
| `src/config.rs` | Defines streaming, rich format, LRU, and GPU texture cache ceilings (`VIEWER_FILE_MAX_BYTES` = 64 MiB, `BINARY_INSPECT_MAX_BYTES` = 512 MiB) |
| `src/files.rs` | Adds rich file-type classification, extension helpers, and magic-byte detection (`FileMagicKind`) |
| `src/git.rs` | Adds `read_file_for_editing_if_changed_with_stamp` metadata fast-path and routes large/rich formats into `FileOpenOutcome` |
| `src/glyphs.rs` | Adds icon constants for browser, split view, media, archive, and structured viewers |
| `src/i18n_tables.rs` | Adds sorted `EN_TABLE` and `KO_TABLE` translations for all new Japanese UI messages |
| `src/main.rs` | Declares and re-exports `mod viewer` |
| `src/markdown.rs` | Extends GFM parser with aligned tables, nested structures, footnotes, autolinks, inline images, and math spans |
| `src/models.rs` | Adds `FileStamp`, `ImagePixels`, `EditorView::Split`, and rich `FileOpenOutcome` variants with `raw_text()` and `stamp()` helpers |
| `src/sys.rs` | Adds macOS `PDFKit`/`CoreGraphics`, `AVFoundation`/`AVKit`, and `WKWebView` native overlay bridges routed through the existing native dispatcher |
| `src/ui/file_viewer.rs` | Draws rich viewers (paged text/hex, structured tree, CSV/TSV table, SVG, PDF, media, archive) and `ui_browser_view` |
| `src/ui/markdown_view.rs` | Renders extended GFM blocks, Mermaid diagrams, LaTeX math, and async relative inline images |
| `src/ui/mod.rs` | Declares and re-exports `file_viewer` |
| `src/ui/syntax.rs` | Adds dynamic `syntect` fallback highlighting across common extensions |
| `src/ui/widgets.rs` | Implements bounded `ViewerTextureCache` (24 textures / 64 MiB) |
| `src/viewer/archive.rs` | Pure-Rust ZIP/TAR (with PAX)/GZIP inspector and single-entry previewer with traversal and 100x inflation guards |
| `src/viewer/browser.rs` | Built-in browser state machine, URL normalization, scheme allowlist, find-in-page, and bounded local HTML fallback |
| `src/viewer/latex.rs` | Pure-Rust offline LaTeX math parser and `egui::Painter` renderer |
| `src/viewer/media_pdf.rs` | PDF and audio/video viewer state models bridging `src/sys.rs` |
| `src/viewer/mermaid.rs` | Pure-Rust offline Mermaid parser and `egui::Painter` renderer |
| `src/viewer/mod.rs` | Re-exports viewer engines and defines `RichDocumentState` |
| `src/viewer/streaming.rs` | `FileExt::read_at` streaming `PagedLineIndex`, `PagedTextSource`, and `PagedHexSource` with bounded LRU chunk/page caches |
| `src/viewer/structured.rs` | JSON/JSONL/YAML/TOML/XML structured tree parser/validator, standalone diff parser, and RFC 4180 CSV/TSV parser |
| `src/viewer/svg.rs` | `roxmltree`-based SVG vector parser with cached fill triangulation and `egui::Painter` rendering |
| `src/tests.rs` | Adds `perf_rich_viewer_*`, `acceptance_*`, `regression_gate2_*`, `m5_*`, and `model_check_448_file_open_outcome_and_editor_view_invariants` |

## Decisions
- Use safe `FileExt::read_at` (`pread`) 64 KiB streaming reads with bounded LRU caches rather than memory-mapping (`mmap`) or full-file `String` loads, keeping UI frames non-blocking and memory bounded on 32–50+ MiB files.
- Render Mermaid diagrams, LaTeX math, SVG vectors, structured config trees, CSV/TSV tables, and ZIP/TAR/GZ archives in pure Rust offline without external CDN scripts or subprocesses.
- Keep `src/sys.rs` macOS `WKWebView`/`PDFKit`/`AVFoundation` calls routed through the existing native notification dispatcher (`unsafe_blocks = 8` measured by `scripts/harness-metrics.sh`), adding macOS `unsafe fn` / `unsafe extern "C" fn` Objective-C helpers only inside `#[cfg(target_os = "macos")]`.
- Semantically merge onto `origin/main` (`55f7a2e7`) preserving Change 449's `DetachedDocumentWindow`, unified `RightPaneFileAction` context menu, and `dispatch_terminal_path_by_type` verbatim while keeping Change 448's `Page::Browser`, `OpenInOperonBrowser`, and rich preview actions.
- Keep `src/app.rs` under the `10,000`-line `propose` band (`9,681` lines) by housing viewer and browser orchestration in `src/app/file_viewer.rs` and `src/app/browser.rs`.
