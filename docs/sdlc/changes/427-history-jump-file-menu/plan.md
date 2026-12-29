# Plan: History prompt jump, file-type action menu, and E2EE remote file preview

## Goal
1. Tapping a conversation history turn in the right pane scrolls or jumps accurately to the corresponding user input across Claude, Codex, Gemini (including Antigravity transcripts), OpenCode, Grok, and iPhone-sent prompts, keeping the No-Key invariant for alternate-screen CLIs.
2. Tapping a file path in CLI terminal output opens a polished, screen-edge-clamped card menu tailored to the file's `TerminalFileKind` (HTML opens in the default web browser, video/audio open in media apps, images and Markdown preview/edit in Operon when in-project, and external files omit Operon-internal edits) while preserving double/triple-click selection, `⌘/⌥+click` immediate open, and mouse-tracking drags.
3. iPhone users (both native iOS app and Relay Web PWA) can inspect session files and tapped output paths over E2EE via `ReadRemoteFile` / `ListSessionFiles` -> `RemoteFileChunk` / `SessionFiles`, with strict workspace containment, symlink/sensitive-file blocking, secret redaction, chunking within frame limits, sandboxed previews, and audit logging.

## Files that change

| File | Role |
|---|---|
| `docs/REMOTE_PROTOCOL.md` | Document `read_remote_file`, `list_session_files`, `remote_file_chunk`, `session_files`, limits, and security guarantees |
| `docs/features/terminal-pane/spec.md` | Update prompt-turn hydration/jump and file-type terminal path menu specification |
| `docs/features/settings/spec.md` | Update remote read-only file browsing protocol and security specification |
| `docs/features/history-handoff/spec.md` | Document `prompt_transcript_file_stamp` used for transcript growth detection |
| `docs/features/app-shell/spec.md` | Document zero-`unsafe` `open_html_in_browser` and `parse_default_browser_bundle_id` |
| `ios/OperonRemote.xcodeproj/project.pbxproj` | Register `RemoteFilePreviewSheet.swift` in the iOS app target |
| `ios/OperonRemoteApp/RemoteConnectionManager.swift` | Add `listSessionFiles` and `readRemoteFile` E2EE request/response handling |
| `ios/OperonRemoteApp/Views/RemoteFilePreviewSheet.swift` | Add sandboxed HTML `WKWebView`, zoomable image, `PDFKit`, `AVKit` media, and line-numbered code preview sheet with temp cleanup |
| `ios/OperonRemoteApp/Views/SelectableTextViews.swift` | Linkify terminal paths and URLs in selectable terminal views |
| `ios/OperonRemoteApp/Views/SessionView.swift` | Add file list sheet, file-type action menus, and preview sheet launch |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteProtocol.swift` | Add `readRemoteFile`, `listSessionFiles`, `remoteFileChunk`, and `sessionFiles` wire types |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/TerminalLinks.swift` | Mirror `TerminalFileKind` classification and terminal path/URL link detection |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/TerminalLinksTests.swift` | Add Swift package tests for link detection, classification, URL round-trip, and wire serde |
| `relay/public/app.js` | Add safe terminal linkification, files modal, file-type action menu, and sandboxed preview modal |
| `relay/public/index.html` | Add Files button, file list modal, and preview modal markup |
| `relay/public/styles.css` | Style linkified terminal paths, file list modal, action sheet, and preview modal |
| `relay/public/sw.js` | Cache `terminal-files.js` in the service worker asset list |
| `relay/public/terminal-files.js` | Add pure helpers for classification, action menus, tokenization, and chunk assembly |
| `relay/src/index.ts` | Permit `blob:` in `img-src`, `media-src`, `child-src`, and `frame-src` CSP directives while keeping strict script/object/framing policy |
| `relay/tests/file_preview.test.mjs` | Test Relay CSP, classification, tokenization, chunk assembly, and safe DOM/sandbox invariants |
| `src/app.rs` | Wire prompt-turn hydration state, pending prompt scroll, and remote file preview fields |
| `src/app/screens.rs` | Update right-pane conversation timeline cards with active state and prompt jump handling |
| `src/app/terminal_output.rs` | Add `sync_prompt_turns_from_sources`, `extract_prompt_turns_from_screen`, `prompt_turn_line_for_provider`, and `PendingPromptScroll` |
| `src/app/terminal_paths.rs` | Replace fixed menu with `TerminalPathAction` / `terminal_path_actions_for` and card-style clamped menu UI |
| `src/files.rs` | Add `TerminalFileKind` classification helper |
| `src/glyphs.rs` | Register icons used in the file-type action menu |
| `src/history.rs` | Add `prompt_transcript_file_stamp` for lightweight transcript change detection |
| `src/i18n_tables.rs` | Add sorted English and Korean translations for new prompt-jump and file-menu UI strings |
| `src/remote/bridge.rs` | Implement workspace-bounded `read_session_remote_file`, `list_session_remote_files`, `is_sensitive_remote_path`, redaction, chunking, and audit logs |
| `src/remote/protocol.rs` | Add `ReadRemoteFile`, `ListSessionFiles`, `RemoteFileChunk`, `SessionFiles`, and allow `ReadOnly` permission |
| `src/remote/ui.rs` | Route new read-only file browsing actions through the bridge |
| `src/sys.rs` | Add zero-`unsafe` `parse_default_browser_bundle_id`, `default_browser_bundle_id`, and `open_html_in_browser` via `plutil` and `open -b` |
| `src/terminal/jump.rs` | Support leading indentation tolerance and legacy non-SGR mouse encoding (`PromptJump::with_sgr`) |
| `src/terminal/manager.rs` | Track history sync epochs and keep mouse probing from starving history sync |
| `src/terminal/render.rs` | Emit `open_path_menu` on single plain click while preserving double/triple-click, `⌘/⌥+click`, and drag promotion |
| `src/tests.rs` | Add unit and integration tests for R1, R2, R3, and default browser bundle ID parsing |

## Decisions
- **Prompt turn hydration + No-Key invariant**: Combine transcript readers, screen extraction (`OpenCode`/`Grok`/box-bordered continuations), and `BridgeEvent::PromptSent` with deduplication; normal-screen panes scroll via `prompt_turn_line_for_provider` and `PendingPromptScroll` (2 s TTL), while alternate-screen CLIs refuse to emit synthetic mouse sequences when `!mouse.tracking`.
- **Zero-`unsafe` default browser resolution**: Replace `dlopen`/`dlsym` CoreServices FFI with `plutil -convert json -o -` on `com.apple.launchservices.secure.plist` parsed by `serde_json` (`parse_default_browser_bundle_id`, defaulting to `com.apple.Safari` when unset) and `open -b <bundle_id> <path>` (falling back to `open <path>`), keeping `unsafe_blocks` at `8` (below `propose = 9`).
- **Fail-closed E2EE remote file browsing**: Restrict remote reads and listings to canonicalized paths strictly inside the session's working folder, block sensitive directories/files/extensions and escaping symlinks, redact secrets across text chunks (including non-UTF-8 text), chunk within `REMOTE_MAX_SNAPSHOT_BYTES`, and render HTML in sandboxed non-JS `WKWebView` (iOS) and `<iframe sandbox="">` / `srcdoc` (Relay PWA).

## Proof of completion
- `cargo fmt --check`, `cargo clippy --locked -- -D warnings`, and `cargo test --locked 427` pass.
- `swift test --package-path ios/OperonRemoteKit` passes.
- `npm --prefix relay run typecheck` and `npm --prefix relay test` pass.
- `bash scripts/check-bands.sh` exits `0` (`unsafe_blocks` stays at `8`).
- `python3 scripts/change.py verify`, `python3 scripts/change.py close --remaining none`, and `python3 scripts/change.py check` pass.
