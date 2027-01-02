# Plan: Browser hub with session outputs, 2-pane split, tab fixes, and persistence

## Goal
1. Restore a dedicated Browser Hub page (`Page::Browser`, topbar 「ブラウザ」, ⌘4 / palette 「ブラウザを開く」) alongside session-side browser tabs (`WorkspaceTab::Browser`), with bidirectional handoff between the two.
2. Fix all browser tab closing and interaction bugs: every non-pinned hub tab (including the last tab) can be closed via ×, middle-click, context menu, or ⌘W; closing resets the last tab cleanly, destroys its native `WKWebView`, records it for ⇧⌘T reopen, and never re-requests a closed `tab_id`; normal clicks on browser controls do not spuriously hide/refocus active native views.
3. Add a collapsible Session Outputs sidebar on `Page::Browser` that aggregates each project and session's web/previewable artifacts — running localhost ports, HTML/report files, terminal URLs, Markdown, images, SVG, and PDF — with search, type/project filtering, 1-click open, and side-by-side comparison.
4. Upgrade browser ergonomics: horizontally scrollable tab strip with pinned tabs and rich right-click menu (reload, duplicate, copy URL, pin/unpin, split right, open beside session, close others, close to the right, close); ⌘T / ⌘W / ⇧⌘T / ⌃Tab / ⌃⇧Tab / ⇧⌘[ / ⇧⌘] / ⌃1–9 / ⌘L (select-all) / ⌘F / ⌘R / ⌘[ / ⌘] / ⌘+ / ⌘- / ⌘0 / Esc shortcuts; smart URL vs. search query input; localhost port quick-picker; bookmarks bar and star toggle; internal 2-pane split comparison with draggable divider; and restart persistence in `browser-state.json`.

## Files that change

| File | Role |
|---|---|
| `CHANGELOG.md` | Document Browser Hub, session outputs aggregation, tab fixes, 2-pane split, bookmarks, and persistence. |
| `docs/MANUAL.md` | Document Browser Hub, shortcuts, and session outputs in English. |
| `docs/MANUAL.ja.md` | Document Browser Hub, shortcuts, and session outputs in Japanese. |
| `docs/MANUAL.ko.md` | Document Browser Hub, shortcuts, and session outputs in Korean. |
| `docs/features/app-shell/spec.md` | Restore `Page::Browser`, topbar 「ブラウザ」 button, and browser state persistence on exit. |
| `docs/features/files-editor/spec.md` | Document Browser Hub, session outputs aggregation, bookmarks, 2-pane comparison, and `browser-state.json`. |
| `docs/features/flow.yaml` | Register `browser` as a `Page::Browser` screen with topbar and navigation ways. |
| `docs/features/keybindings/spec.md` | Document `page.browser` opening `Page::Browser` and Browser Hub tab/navigation chords. |
| `docs/features/terminal-pane/spec.md` | Document coexistence and handoff between `WorkspaceTab::Browser` and `Page::Browser`. |
| `src/app.rs` | Add `Page::Browser`, `browser_hub` fields, `BackgroundKey`/`BackgroundResult` for session output scans and hub markdown reads, startup load, and periodic/exit save. |
| `src/app/browser.rs` | Implement `ui_browser_page`, session outputs aggregation, 2-pane split WebView requests, post-action tab lifecycle, hub/workspace handoff, and refined overlay occlusion. |
| `src/app/keymap.rs` | Route `page.browser` to `Page::Browser`; dispatch `tab.*`, `⌃Tab`, `⌃1–9`, `panel.toggle`, and browser navigation/zoom chords on `Page::Browser` and front `WorkspaceTab::Browser`. |
| `src/app/meter_view.rs` | Span the hooks setup banner across full width on `Page::Browser`. |
| `src/app/panicked_job.rs` | Clean up new browser background keys on worker panic. |
| `src/app/screens.rs` | Route palette `"Open Browser"` to `Page::Browser`, and add middle-click close + right-click menu on `WorkspaceTab::Browser`. |
| `src/app/terminal_output.rs` | Skip terminal search key capture on `Page::Browser` and include Browser Hub split-divider drag in `is_any_drag_active()`. |
| `src/app/toast.rs` | Show floating bottom-right toasts on every full-width page including `Page::Browser`. |
| `src/app/topbar.rs` | Add 「ブラウザ」 navigation tab (`ICON_BROWSER`) to the topbar. |
| `src/config.rs` | Add `BROWSER_STATE_FILE_NAME`, `BROWSER_STATE_FILE_MAX_BYTES`, and session output scan bounds. |
| `src/i18n_tables.rs` | Add sorted Japanese/English/Korean translations for new Browser Hub and session outputs copy. |
| `src/ui/file_viewer.rs` | Upgrade `ui_browser_view` (select-all on ⌘L, copy URL, bookmark star, localhost port picker, hub/session handoff, start screen, Markdown preview) and add hub tab strip, bookmarks bar, and session outputs sidebar. |
| `src/viewer/browser.rs` | Add `BrowserHubState`, `BrowserBookmark`, smart address resolver, tab/pin/split/close/reopen operations, `browser-state.json` persistence, URL extraction, and bounded session output file scanner. |
| `src/viewer/mod.rs` | Re-export new Browser Hub types, persistence, and session output scanner helpers. |
| `src/tests.rs` | Add comprehensive `browser_468_*` tests and update browser contract tests for dual-mode coexistence. |

## Decisions
- Keep `WorkspaceTab::Browser` (`self.browser: BrowserState`) intact and introduce `self.browser_hub: BrowserHubState` for `Page::Browser`, over replacing one with the other: users asked for both session-adjacent tabs and a dedicated hub to gather and compare session outputs, and sharing `BrowserTab` + `FrameWebViewRequest` keeps native `WKWebView` management unified with zero `src/sys.rs` (`unsafe-and-path`) changes.
- Persist Browser Hub state in a dedicated sidecar `browser-state.json` beside `self.data_file` via `src/viewer/browser.rs`, over touching `src/store.rs` or `src/models.rs`: keeps the `paused` store surface untouched and follows the `workspace-layout.json` and `session-order.json` sidecar pattern.
- Run session output directory scanning and local Markdown file reads on background tasks (`BackgroundKey::BrowserSessionOutputs`, `BackgroundKey::BrowserHubMarkdown`), over reading on the draw path: satisfies the zero-filesystem-I/O-in-draw-path invariant.
- Keep `normalize_browser_url` unchanged and add `resolve_browser_address_input` for interactive address-bar submission: preserves existing URL normalization invariants while supporting `:port` shortcuts and web search queries.
- Use `⌃1–9` (in addition to `⌃Tab`/`⌃⇧Tab`/`⇧⌘[`/`⇧⌘]`) for Browser Hub tab index jumping instead of `⌘1–4`: avoids conflicting with Operon's global page-switching chords.

## Proof of completion
- `cargo fmt --check` and `cargo clippy --locked -- -D warnings` pass cleanly.
- All `browser_468_*`, `browser_465_*`, `m5_browser_*`, `acceptance_r3_*`, `shortcut_272_*`, `overlap_430_the_toolbar_*`, and record/i18n/UI guard tests pass.
- `docs/sdlc/changes/468-browser-hub-and-usability/screen.md` is evaluated and approved, and `python3 scripts/change.py verify` + `python3 scripts/change.py check` pass with zero findings.
