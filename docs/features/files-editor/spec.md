# Spec: ファイルとエディタ

## Behaviour
1. The 「ファイル」 tab shows a project tree (268 px wide; in a narrow pane 40% of the width, at least 200 px) on the left and the editor on the right. The tree is built from one background scan (`FILE_TREE_LIMIT` = 12,000 paths); directories come first, then files, each by name. Symlinks are skipped, and any path with a `.git`, `node_modules`, `target` or `.next` component is skipped. A name longer than the tree is cut short (the whole name is on hover), so it never widens the tree or moves the editor. Pinned by `files_430_a_long_name_does_not_move_the_editor`.
2. The tree has a filter box (hint 「ファイルを絞り込む」) and a refresh button that rereads the file list and Git state. Files with a Git status carry a badge: A (new or added), D, R, U, otherwise M.
3. Opening a file creates an open document keyed by (project, root, path). The root is the project for tree-opened files, or the session worktree for files followed from a terminal link. Two roots with the same relative path are two tabs; a non-project tab shows the branch name after the file name. A tab also shows a mark while the document has unsaved edits (hover 「未保存の変更があります」) or is being saved, the full path on hover, and a close button (「タブを閉じる」). On the session screen a document opens as a tab of the workspace instead (`file / branch` for a non-project one), with the same editor under it and without this tab strip. Pinned by `a_document_opens_and_saves_under_the_root_it_was_opened_from`.
4. A path that resolves outside the project and the session worktree is refused. Pinned by `the_editor_cannot_reach_outside_the_project`.
5. View switch: 「編集」, 「プレビュー」 (Markdown and images only), 「差分」, 「注釈」. Images show only Preview. A newly opened Markdown or image document starts in Preview and anything else in Edit; opening at a line number, or through a terminal path's 「Operon で編集」 (「Operon で開く」 for a file that is neither Markdown nor HTML), shows Edit, and 「Operon でプレビュー」 shows Preview. Documents not rooted at the project show neither 「差分」 nor 「注釈」, and a remembered Diff/Annotate view falls back to Edit. Pinned by `a_document_rooted_outside_the_project_is_not_offered_a_diff`.
6. Text files up to `EDITOR_FILE_MAX_BYTES` (128 KiB) are edited with a line-number gutter, no wrapping (a long line stays one row and scrolls sideways), and grammar-based highlighting by file extension. Unknown extensions are plain text. ⌘S saves (it does nothing while a dialog is open), and the 「保存」 button is enabled only while the buffer differs from disk. Pinned by `the_editor_classifies_common_project_text_formats`, `dialog_430_the_shortcuts_behind_a_dialog_wait`, `editor_430_a_long_line_is_one_row_that_scrolls`.
7. Text files above 128 KiB and up to `VIEWER_FILE_MAX_BYTES` (8 MiB) open in a read-only viewer. The first view tab reads 「表示」 with a note giving the size and the 128 KiB limit, no 「保存」 button is drawn, and a Markdown file is shown as highlighted source. Lines longer than `VIEWER_ROW_MAX_CHARS` (400) continue on following rows that have no line number. Pinned by `a_text_file_past_the_editable_ceiling_opens_read_only`, `a_large_markdown_file_is_shown_as_source_not_preview`, `viewer_rows_wrap_long_lines_and_number_only_their_first_row`.
8. Files over 8 MiB are not read. The pane says 「N MiB のファイルです。表示できるのは 8 MiB までです。右上の「既定のアプリで開く」から開けます。」. Pinned by `a_text_file_past_the_viewer_ceiling_says_how_to_open_it`.
9. Images up to `EDITOR_IMAGE_MAX_BYTES` (10 MiB) that decode are previewed, shrunk to fit the pane (never enlarged), with a line under the picture giving width × height in px, the zoom in percent and the size in KiB. A larger image reports 「{n} MiB の画像ファイルです。プレビューできるのは {limit} MiB までです。」 (the limit is 10), and an undecodable one 「画像ファイルをデコードできませんでした。」. Pinned by `test_read_file_for_editing_image_outcome`.
10. Binary files (a NUL byte) report 「バイナリファイルはエディタで開けません。」, and non-UTF-8 files 「UTF-8 ではないため、エディタで開けません。」. A file being read shows 「読み込んでいます…」, and one whose read fails 「ファイルを開けませんでした: {error}」. Pinned by `a_file_the_editor_cannot_edit_says_so_instead_of_failing`.
11. Markdown renders headings, lists, tables, task items (☐ / ☑, any case of `x`), `~~strike~~`, and fenced code coloured with the same grammar as the source view when the language is known. The parse and layout are built once per distinct (text, theme) pair. Pinned by `a_checklist_renders_as_checkboxes`.
12. Save writes atomically (temporary file, `sync_all`, rename) and carries the original file mode onto the replacement. Pinned by `saving_keeps_the_file_mode_and_cleans_up_after_itself`.
13. Save refuses when the bytes on disk differ from the bytes last read: 「このファイルは開いたあとに変更されています。上書きすると、その変更が失われます。読み直してください。」. Pinned by `a_save_refuses_to_overwrite_work_that_landed_after_the_file_was_opened`.
14. The front document of the active project is compared to disk every 2 seconds on a background task. With no unsaved edits it is replaced silently and the notice 「…はエディタの外で変更されたため、読み直しました。」 appears. With unsaved edits nothing changes and a warning strip under the view switch reads 「このファイルはエディタの外で変更されました。保存すると、その変更を上書きします。」, with 「読み直す」 and 「差分を見る」 (the latter only for project-rooted documents) on the line below the text. The strip clears on reload or a successful save. A failed save is a strip of its own; when both apply the save error comes first, and the text area shrinks so that its last lines stay inside the pane (`editor_430_the_text_stays_inside_the_pane_under_its_notices`). Pinned by `a_changed_file_is_reported_and_an_unchanged_one_is_not`, `an_agents_write_reaches_an_unmodified_buffer_by_itself`, `an_agents_write_never_overwrites_what_a_person_typed`, `a_watch_answer_about_an_older_document_is_dropped`.
15. The row of the view switch holds the actions of the document at its right end. From the right: the icon button 「既定のアプリで開く」, a menu 「外部エディタで開く」 (VS Code, Cursor, Zed, Windsurf, Antigravity, Void, Finder, jumping to the current line), 「エージェントに送る」 (not for images, loading or unopenable documents), the refresh button 「ディスクから読み直す（編集内容は破棄されます）」, and 「保存」 (only for an editable text document; 「保存しています…」 while the write runs). In a pane narrower than `EDITOR_BAR_ONE_ROW` (860) the actions move to a row below the views. Pinned by `editor_430_the_actions_never_cover_the_views`.
16. 「エージェントに送る」 sends the current line with up to 15 lines on each side to the latest running agent of the project; while that agent is working it refuses with 「エージェントの応答が終わるまで待ってください。」. When none runs, it opens new-session setup with the excerpt added to the request and says 「このプロジェクトで動いているエージェントのセッションがありません。」.
17. The palette lists up to 16 project files and 8 symbols of the open files (`fn struct enum trait interface class type`, at most 64 per file); the `@` mention menu in the new-session request lists up to 8 candidates. Pinned by `ide_261_palette_ranks_project_files_and_document_symbols`.
18. Right-clicking a file or directory on any right-pane file surface (file tree rows, search results, touched terminal files, and changes tab) opens a unified context menu (`ui_right_pane_file_context_menu` / `right_pane_file_actions`). For files, it offers 「Operon で開く」, 「新しいウィンドウで開く」 (opening a detached `DetachedDocumentWindow` viewport with isolated caches, ⌘S saving via `save_document_by_id`, 「メインで開く」, 「閉じる」, and an unsaved-buffer close guard), 「右に分割して開く」 (`open_document_in_split`), 「プレビューを開く」 (when previewable), 「差分を見る」 (when a diff exists, including deleted read-only files where non-diff open actions are omitted), 「Finder で表示」, 「既定のアプリで開く」, 「外部エディタで開く」, 「パスをコピー」, 「相対パスをコピー」, and 「ファイル名をコピー」. For directories, it offers 「折りたたむ」/「展開」, 「Finder で表示」, 「外部エディタで開く」, 「パスをコピー」, 「相対パスをコピー」, and 「フォルダ名をコピー」. Pinned by `r1_right_pane_file_actions_matrix`, `r1_right_pane_context_menu_localization_and_surfaces`, and `r1_apply_right_pane_file_action_behavior`.
19. Large text files above `IN_MEMORY_VIEWER_MAX_BYTES` (2 MiB) up to `VIEWER_FILE_MAX_BYTES` (64 MiB) open via `PagedLineIndex` / `PagedTextSource` using 64 KiB `FileExt::read_at` streaming reads with a bounded LRU chunk cache (`STREAMING_MAX_CACHED_CHUNKS` = 24), while binary or oversized files up to `BINARY_INSPECT_MAX_BYTES` (512 MiB) open in `PagedHexSource` (16-byte hex + ASCII inspector with offset jump and streaming search). Rapid file switching discards stale in-flight loads via `file_open_generations`, caps hot document caches at `MAX_HOT_DOCUMENT_CACHES` (6), bounds GPU textures via `ViewerTextureCache` (`MAX_GPU_TEXTURES` = 24, `MAX_GPU_TEXTURE_CACHE_BYTES` = 64 MiB), and skips unchanged watch re-reads using `FileStamp` in `read_file_for_editing_if_changed_with_stamp`. Pinned by `perf_rich_viewer_32mb_250k_lines_streaming_scroll_and_lru_cap`, `perf_rich_viewer_50mb_single_line_wrapping_and_scroll_slice`, and `perf_rich_viewer_30_file_rapid_switch_generation_and_caches_bounded`.
20. Markdown supports extended GFM (headings, aligned tables, nested lists and task checkboxes, nested blockquotes, footnotes, autolinks, asynchronous relative inline images), live side-by-side editing and preview (`EditorView::Split` — 「分割」, immediate updates up to 16 KiB and debounced async rendering above 16 KiB with scroll sync), and offline pure-Rust Mermaid (`flowchart`/`graph`, `sequenceDiagram`, `stateDiagram-v2`, `classDiagram`, `pie`) and LaTeX math rendering. Rich viewers also handle JSON/JSONL/YAML/TOML/XML (`StructuredDocument`), standalone `.diff`/`.patch`, CSV/TSV virtual tables (`TabularDocument`), raster images (PNG/JPEG/WebP/GIF/BMP/ICO), SVG vector rendering (`SvgDocument`), PDF via CoreGraphics/PDFKit (`PdfDocumentState`), audio/video via AVFoundation/AVKit (`MediaDocumentState`), ZIP/TAR/GZ archives with path-traversal and inflation-ratio guards (`ArchiveDocumentState`), and local HTML/Web browsing in a tab of the session workspace (`WorkspaceTab::Browser`, `BrowserState`, `BrowserTab`, macOS `WKWebView` overlay with headless fallback; change 465, terminal-pane behaviour 22). An HTML file in a window of its own (behaviour 18) shows its text, because the native view belongs to the main window. Pinned by `acceptance_r1_adversarial_and_corrupt_inputs_never_panic_or_freeze`, `acceptance_r2_markdown_gfm_live_split_images_mermaid_and_latex`, `acceptance_r3_browser_local_html_navigation_history_find_and_native_smoke`, and `acceptance_r4_all_industry_formats_real_fixtures_and_ui_interactions`.

## States
- Loading: 「読み込んでいます…」, and the document is not watched.
- Empty: a card with the file mark that says 「左のツリーからファイルを開いてください。」 and, on the next line, 「Markdown はプレビュー、変更されたファイルは差分で開けます。」; a document of another project says 「開いているファイルは別のプロジェクトのものです。」.
- Tree empty: 「読み取り可能なファイルはありません。」 or, with a filter, 「一致するファイルはありません。」. A truncated or partly unreadable scan adds a warning naming the omission and the count of unreadable directories.
- Unopenable (binary, non-UTF-8, too large, undecodable image): the document is read-only, offers no save, and is not watched; the refresh button rereads it.
- A watch read that fails shows nothing; a save to a vanished file fails with an error and keeps the buffer.
- A watch answer about an older state of the document (a save or reload landed first) is dropped.
- A file that shrinks under 128 KiB while open becomes editable again; one that becomes binary or exceeds 8 MiB is shown as unopenable.

## Invariants
- A save never overwrites bytes that differ from what the editor last read, and the editor never replaces a buffer that holds unsaved edits.
- No filesystem call happens in a draw path; reading, saving and watching run through background tasks.
- Reads never exceed `VIEWER_FILE_MAX_BYTES` + 1 bytes, even if the file grows during the read.
- The watch and the open share one reader, so the ceilings and the binary/UTF-8 checks are decided once.
- The viewer highlights only the chunks (`VIEWER_CHUNK_ROWS` = 64 rows) it draws, and rows never split a UTF-8 character.
- A document is opened, saved and watched under its own root, never a path joined by hand to the project's.
- Closing a document tab with unsaved edits is refused (「未保存の変更があります。保存するか、ディスクから読み直してから閉じてください。」).
- Colours and icons come from the palette and `ICON_*` constants only.

## Code and tests
- Symbols:
  - `src/files.rs::visit_with_limits`: bounded directory scan used for the tree and for other file lookups.
  - `src/files.rs::editor_language`: extension to language classification; `fence_language` maps fence tags.
  - `src/files.rs::extract_file_symbols`: symbols for the palette.
  - `src/git.rs::read_file_for_editing`: size, image, binary and UTF-8 decisions.
  - `src/git.rs::read_file_for_editing_if_changed`: the watch's reader; `save_project_file` is the guarded save.
  - `src/git.rs::write_project_file_atomically`: atomic write that keeps permissions.
  - `src/app.rs::watch_active_document`: the 2-second watch; `apply_watched_file` applies or drops its answer.
  - `src/app/file_viewer.rs::open_document_at`: opens a document under its root.
  - `src/app/screens.rs::ui_files`, `ui_file_tree`, `ui_editor`, `ui_editor_actions`, `ui_editor_tabs`, `ui_editor_viewer`, `ui_editor_text`, `ui_editor_image_preview`: drawing.
  - `src/app/screens.rs::send_editor_context_to_agent`: builds the excerpt that 「エージェントに送る」 sends.
  - `src/ui/widgets.rs::EDITOR_BAR_ONE_ROW`: the pane width below which the actions take their own row.
  - `src/ui/syntax.rs::viewer_rows`, `EditorTextLayoutCache`, `ViewerRowLayout`: splits text into viewer rows, caches `OnceLock` parsed syntect selectors, and retains shaped `Arc<egui::Galley>` instances per buffer/row.
  - `src/ui/markdown_view.rs::MarkdownPreviewCache`, `markdown_view`: builds the rendered Markdown once per text and theme, caches block galleys by quantized width/DPI, and culls off-screen blocks of long documents (the threshold is in the constants below).
  - `src/markdown.rs::parse_markdown`: Markdown blocks and spans.
  - `src/ui/files.rs::file_tree_rows`, `file_tree_rows_cached`, `FileTreeRowCache`, `git_status_badge`: tree rows, cached flattened rows, and badges.
  - `src/ui/files.rs::RightPaneFileAction`, `RightPaneFileContext`, `right_pane_file_actions`, `ui_right_pane_file_context_menu`: unified right-pane file and directory context menu.
  - `src/app.rs::DetachedDocumentWindow`, `save_document_by_id` and `src/app/file_viewer.rs::open_document_in_new_window`, `open_document_in_split`, `apply_right_pane_file_action`: detached document viewport, right-split open, and context menu dispatch.
  - `src/viewer/streaming.rs::PagedLineIndex`, `PagedTextSource`, `PagedHexSource`: streaming `FileExt::read_at` line indexing and bounded LRU chunk/page readers.
  - `src/viewer/structured.rs::StructuredDocument`, `TabularDocument`, `src/viewer/svg.rs::SvgDocument`, `src/viewer/archive.rs::ArchiveDocumentState`, `src/viewer/media_pdf.rs::PdfDocumentState`, `MediaDocumentState`, `src/viewer/mermaid.rs::MermaidDocument`, `src/viewer/latex.rs::LatexDocument`, `src/viewer/browser.rs::BrowserState`, `BrowserHubState`, `BrowserTab`: rich file viewer engines and built-in browser state.
  - `src/app/file_viewer.rs::ui_rich_document_preview`, `src/app/browser.rs::ui_browser_tab`, `ui_browser_page`, `show_browser_tab`, `open_browser_hub`, `open_blank_browser_tab`, `close_browser_tab`, `close_browser_hub_tab`, `src/ui/file_viewer.rs::ui_browser_tab_view`, `ui_browser_hub_tab_strip`, `ui_browser_bookmarks_bar`, `ui_session_outputs_sidebar`, `src/ui/widgets.rs::ViewerTextureCache`: viewer orchestration, browser hub/tab views, and bounded GPU texture cache.
  - `src/config.rs::EDITOR_FILE_MAX_BYTES`, `IN_MEMORY_VIEWER_MAX_BYTES`, `VIEWER_FILE_MAX_BYTES`, `BINARY_INSPECT_MAX_BYTES`, `EDITOR_IMAGE_MAX_BYTES`, `STREAMING_CHUNK_BYTES`, `STREAMING_MAX_CACHED_CHUNKS`, `MAX_HOT_DOCUMENT_CACHES`, `MAX_GPU_TEXTURES`, `MAX_GPU_TEXTURE_CACHE_BYTES`, `FILE_TREE_LIMIT`, `MARKDOWN_VIEWPORT_CULL_THRESHOLD`: the ceilings and culling threshold.
- Tests:
  - `the_editor_draws_every_view_without_a_window`: each view draws.
  - `a_save_refuses_to_overwrite_work_that_landed_after_the_file_was_opened`: guarded save.
  - `saving_keeps_the_file_mode_and_cleans_up_after_itself`: mode kept, temp removed.
  - `the_editor_cannot_reach_outside_the_project`: path containment.
  - `a_changed_file_is_reported_and_an_unchanged_one_is_not`: byte comparison in the watch.
  - `an_agents_write_reaches_an_unmodified_buffer_by_itself`: silent reload.
  - `an_agents_write_never_overwrites_what_a_person_typed`: the bar, no replacement.
  - `a_watch_answer_about_an_older_document_is_dropped`: stale answers.
  - `a_file_the_editor_cannot_edit_says_so_instead_of_failing`: unopenable messages.
  - `a_text_file_past_the_editable_ceiling_opens_read_only`: viewer range.
  - `a_text_file_past_the_viewer_ceiling_says_how_to_open_it`: 8 MiB limit.
  - `viewer_rows_wrap_long_lines_and_number_only_their_first_row`: row splitting.
  - `a_large_markdown_file_is_shown_as_source_not_preview`: Markdown in the viewer.
  - `the_editor_classifies_common_project_text_formats`: language classes.
  - `a_checklist_renders_as_checkboxes`: task items.
  - `editor_430_the_actions_never_cover_the_views`: views and actions on one or two rows.
  - `editor_430_the_text_stays_inside_the_pane_under_its_notices`: pane height under the strips.
  - `dialog_430_the_shortcuts_behind_a_dialog_wait`: ⌘S waits for a dialog.
  - `a_document_opens_and_saves_under_the_root_it_was_opened_from`: document root.
  - `a_document_rooted_outside_the_project_is_not_offered_a_diff`: no diff for worktree documents.
  - `test_read_file_for_editing_image_outcome`: image outcomes.
  - `ide_261_palette_ranks_project_files_and_document_symbols`: file and symbol candidates.
  - `r1_right_pane_file_actions_matrix`: action availability for normal, previewable, modified, deleted, and directory entries.
  - `r1_right_pane_context_menu_localization_and_surfaces`: Japanese, English, and Korean labels for the right-pane context menu.
  - `r1_apply_right_pane_file_action_behavior`: detached new window, split open, diff, preview, and copy action behavior.
  - `model_check_448_file_open_outcome_and_editor_view_invariants`: exhaustive state model over all 13 `FileOpenOutcome` variants, `raw_text()`/`stamp()` contracts, watch stale-stamp rejection and dirty-edit preservation, and `EditorView` normalization.

## Decisions inherited
- Change 005: highlighting uses bundled grammars with a plain-text fallback, and layouts are cached per (text, language, palette) so a frame does not retokenize.
- Change 010: a changed file is detected by comparing bytes, not modification times, so a rewrite with identical content raises nothing; unsaved edits are never replaced.
- Change 034: a document carries its root, and non-project documents get no diff because the diff cache is keyed by project and relative path.
- Change 076: terminal links and images open inside Operon, and images are preview-only.
- Change 232: opening a session file stays in the session workspace.
- Change 235: the editable ceiling stays 128 KiB; larger text up to 8 MiB is read-only, so the file is still visible without loading unbounded data.
- Change 261: the editor and palette feed the agent loop (send to agent, symbol jump).
- Change 293: terminal paths, including bare file names, resolve against the worktree and project and open in the editor.
- Change 307: 「差分」 and 「注釈」 read the file's history afresh each time they are selected.
- Change 322: syntect `ScopeSelectors` compile once via `OnceLock`, `EditorTextLayoutCache` / `ViewerRowLayout` / `RenderedMarkdown` retain shaped `Arc<egui::Galley>`s keyed by quantised width, DPI, and theme, Markdown views above `MARKDOWN_VIEWPORT_CULL_THRESHOLD` cull off-screen blocks, `file_tree_rows` drops per-node `PathBuf` clones in favour of `FileTreeRowCache`, and `friendly_path` / `png_texture` memoize home prefixes and decoded RGBA pixel buffers (pinned by `perf_322_r4_editor_syntax_galley_and_viewer_cache`, `perf_322_r5_markdown_galley_cache_and_viewport_culling`, and `perf_322_r6_png_tree_and_palette_caches`).
- Change 449: unified the right-pane file/directory context menu across all four right-pane surfaces, adding detached new-window editing (`DetachedDocumentWindow`) and right-split opening.
- Change 448: introduced streaming `FileExt::read_at` paged text/hex viewing (`VIEWER_FILE_MAX_BYTES` = 64 MiB, `BINARY_INSPECT_MAX_BYTES` = 512 MiB), generation-guarded non-blocking file opening, `FileStamp` watch fast-path, bounded LRU/GPU texture caches, extended GFM + `EditorView::Split` live preview with pure-Rust Mermaid/LaTeX rendering, a built-in browser (local HTML & Web viewing), and industry-standard viewers for structured config, standalone diffs, CSV/TSV, BMP/ICO/SVG, PDF, audio/video, and ZIP/TAR/GZ archives.
- Change 465: an HTML file or a URL opens as a tab beside the sessions and files of its project, and the browser's own page and tab strip are gone: two rows of tabs for the same kind of thing left a page one could not put beside the session that wrote it.
