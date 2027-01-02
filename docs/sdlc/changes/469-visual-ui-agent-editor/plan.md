# Plan: Built-in visual element/region selection and agent code-editing for browser, Flutter, and mobile simulators

## Goal
1. In Operon's built-in browser tab (`WorkspaceTab::Browser`), users can toggle Element Selection, Region (Area) Drag Selection, and Motion Freeze directly over any loaded web page (React 18/19, Next.js, Vue, Svelte, or plain HTML) without installing target-repo dependencies, see live border highlights and component/source metadata (`file:line`), queue multiple targets with cropped PNG snapshots, and dispatch structured context + modification instructions to a running coding agent (or New Session setup when none runs).
2. In a dedicated `WorkspaceTab::VisualInspector` tab opened from the command palette (`UI インスペクタを開く`), users can inspect live Flutter apps (via Dart VM Service WebSocket JSON-RPC `creationLocation` widget tree + screenshot + region drag), iOS Simulators (via `xcrun simctl` + macOS `AXUIElement` / optional MIT `idb`), and Android Emulators/Devices (via `adb screencap` + `uiautomator` XML), select nodes or drag regions over the frame, and dispatch structured context + cropped PNGs to running coding agents.

## Files that change

| File | Role |
|---|---|
| `src/sys.rs` | `WKScriptMessageHandler` (`operonVisual`), `WKSnapshotConfiguration` cropped PNG queue/capture, and `ApplicationServices` `AXUIElement` iOS Simulator tree bridge (`unsafe fn` helpers, 0 new `unsafe` blocks). |
| `src/viewer/browser_inspector.rs` | Unified visual target structs, instruction-first prompt formatter, JS overlay script (`BROWSER_INSPECTOR_JS`), event parser, and off-frame temp PNG writer/cleaner. |
| `src/viewer/visual_inspector.rs` | Phase 2 state, Flutter Dart VM Service JSON-RPC client + parsers, iOS `simctl`/`idb`/`AX` parsers, Android `adb`/`roxmltree` parsers, hit-testing, and RGBA crop PNG export. |
| `src/viewer/mod.rs` | Export `browser_inspector` and `visual_inspector`. |
| `src/viewer/browser.rs` | Add `BrowserVisualState` to `BrowserTab`. |
| `src/app/browser.rs` | Drain JS visual messages, re-inject inspector on navigation, trigger/poll cropped snapshots with timeout recovery, and dispatch browser visual context to agents. |
| `src/app/visual_inspector.rs` | Target scan/capture/crop background orchestration, interactive canvas + tree + composer rendering, and agent dispatch for Phase 2. |
| `src/app/agent_send.rs` | Add `AgentSend::VisualContext` variant and completion notices. |
| `src/app/screens.rs` | Integrate `WorkspaceTab::VisualInspector` in workspace tab strip/pane/cleanup and add `"Open Visual Inspector"` to `palette_actions`. |
| `src/app/session_order.rs` | Project, activation, tab hash, close, and reopen handling for `WorkspaceTab::VisualInspector`. |
| `src/app/terminal_output.rs` | Match `WorkspaceTab::VisualInspector` in `visible_sync_fingerprint`. |
| `src/app.rs` | Wire `visual_inspector` field, 3 `BackgroundKey`/`BackgroundResult` variants, and single-line delegations (staying under 9,400 lines). |
| `src/ui/file_viewer.rs` | Browser toolbar toggles (`要素選択`, `範囲選択`, `モーション停止`), Operon-native Visual Edit Composer Bar above `viewport_rect`, and headless fallback controls. |
| `src/ui/session_tree.rs` | Add `WorkspaceTab::VisualInspector(Uuid)` to workspace tab tree & persistence exclusions. |
| `src/ui/widgets.rs` | Add `ViewerTextureKey::VisualFrame` and `ViewerTextureCache::remove_visual_tab`. |
| `src/i18n_tables.rs` | Sorted `EN_TABLE` and `KO_TABLE` entries for all new `tr`/`tf!` user-facing copy. |
| `docs/features/index.yaml` | Register `src/app/visual_inspector.rs` under `terminal-pane`. |
| `docs/features/domains.yaml` | Register `src/app/visual_inspector.rs` under `sessions`. |
| `docs/features/files-editor/spec.md` | Document Phase 1 browser visual element/region selection & `Pinned by` tests. |
| `docs/features/terminal-pane/spec.md` | Document Phase 2 `WorkspaceTab::VisualInspector` & `Pinned by` tests. |
| `docs/features/session-column/spec.md` | Document `ViewerTextureKey::VisualFrame` and `remove_visual_tab` in `src/ui/widgets.rs`. |
| `docs/features/flow.yaml` | Add `visual-inspector` panel and palette navigation way. |
| `src/tests.rs` | Unit, protocol, mock WebSocket, local web fixture, canvas hit-test/crop, and agent dispatch tests (`visual_469_*`). |

## Decisions
- **Reuse existing `Cargo.toml` crates instead of adding dependencies**: `tungstenite`, `roxmltree`, `image`, `base64`, and `serde_json` already cover Dart VM Service WebSocket, Android XML parsing, image cropping, and JSON serialization without touching the paused `dependencies` surface.
- **Operon-native `egui` Composer Bar outside `WKWebView`, over an injected HTML form**: Placing the composer above `viewport_rect` avoids `WKWebView` occlusion, target CSS/focus collisions, and keeps direct access to Operon's live agent sessions, `Palette`, and `i18n`.
- **Direct Rust protocol adapters over mandatory external MCP server setup**: Connecting directly to Dart VM Service, `xcrun simctl` + `AXUIElement` (zero GPL `AXe` dependency), and `adb` lets Operon render interactive overlays and dispatch directly into managed tmux agents with zero user setup.
- **Widget Tree + Region Drag for Flutter**: Since `ext.flutter.inspector.getRootWidgetSummaryTreeWithPreviews` does not supply global screen coordinates, Flutter selection combines interactive Widget Tree (`setSelectionById` + `getLayoutExplorerNode` + `creationLocation`) with Canvas Region Drag.
- **New modules under `src/viewer/` and `src/app/`**: Avoids adding top-level `mod` entries in `src/main.rs` (`modules` band) and keeps `src/app.rs` under the 9,400-line `diagnose` threshold.

## Departures from the plan
- Gate 2 flagged that `src/ui/widgets.rs` is claimed by `session-column` in `docs/features/index.yaml`, so `session-column` was added to `state.yaml` and `docs/features/session-column/spec.md` was updated with the new `ViewerTextureKey::VisualFrame` / `remove_visual_tab` symbols.
- `BackgroundResult` variants for Phase 2 were grouped under `VisualBackgroundResult` (`src/app/visual_inspector.rs`) so `src/app.rs` stays under 9,400 lines after merging `origin/main` (#467).
- Gate 1/2 repairs added depth/node tree caps, `NaN`/crop bounds validation, prompt newline sanitization, `WEB_SNAPSHOT_ACTIVE` orphan tracking, `BackgroundKey::VisualCropSave(Uuid, u64)`, `webpack-internal:///` + `CSS.escape` fixes in `BROWSER_INSPECTOR_JS`, and `11.5` typography alignment.
