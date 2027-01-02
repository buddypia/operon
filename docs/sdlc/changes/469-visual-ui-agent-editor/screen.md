# Screen: Visual UI Element/Region Selection (Browser & Visual Inspector Tab)

- **Status**: approved

Designed from `SPEC.md`, `ui_browser_view`, `src/ui/file_viewer.rs`, and `src/ui/session_tree.rs` for Light, Dark, and High-Contrast themes at 1280×820 and 760×540.

## 1. Phase 1 — Built-in Browser Tab (`WorkspaceTab::Browser`)

1. **Toolbar toggles**: At the right end of the browser navigation bar (wrapping cleanly in narrow split panes alongside existing zoom/find/external buttons), three compact icon/toggle controls appear when a page is loaded (`current_url != "about:blank"`):
   - **要素選択** (`VisualSelectionMode::Element`): active state uses `palette.selection` fill + `palette.selection_border` stroke + `palette.text_strong` (or `palette.accent` fill + `palette.on_accent` foreground) so contrast holds in Dark, Light, and High-Contrast themes; hover explains 「要素をクリックして選択（Shift+クリックで追加）」.
   - **範囲選択** (`VisualSelectionMode::Region`): same active token treatment; hover explains 「ドラッグして領域を選択」.
   - **モーション停止** (`motion_frozen`): same active token treatment; hover explains 「アニメーションを一時停止」.
   - Icons reuse existing `ICON_*` constants from `src/glyphs.rs` (or any newly added constant is registered in `ICON_VOCABULARY`), and all labels/tooltips use `tr`/`tf!` with sorted `src/i18n_tables.rs` rows.
2. **Operon-Native Visual Edit Composer Bar**: Drawn inside `ui_browser_view` *below* the navigation/find bars and *above* `viewport_rect` whenever `visual.mode != Off || !visual.queue.is_empty()` so the `WKWebView` overlay shrinks below it and never collides with floating popups:
   - **Status / Hover Row**: Displays the hovered target summary (`<Component> · file:line` or `<tag#id.class>`) or mode hint (「ページ上の要素をクリックして選択」 / 「ページ上をドラッグして範囲を選択」).
   - **Queue Chips Row (bounded height)**: Wrapped horizontal chips for queued targets (`1. <label>` with `×` remove button; up to 16 items) inside a bounded vertical scroll area (`max_height = 60.0` pt, ~2 rows) so a large queue never pushes `viewport_rect` off the bottom of a 760×540 split pane or drops `WKWebView` below the 32pt visibility floor. Empty queue shows no chips.
   - **Composer Row (responsive wrap)**: Wraps cleanly at `PANE_MIN_W` (320pt) with an instruction `TextEdit` keeping at least `120.0` pt width (hint 「変更指示を入力（⌘↩ で送信）」), checkbox 「スクショ添付」, target agent label/selector (`tf!("送信先: {name}", ...)` or `tr("送信先: 自動")`), 「コピー」, 「クリア」, and primary button 「エージェントに送る」 (disabled while `queue.is_empty()` or `instruction.trim().is_empty()`).
3. **In-Page Overlay (`WKWebView` Shadow DOM)**: Uses isolated Shadow DOM (`pointer-events: none`) border highlights + component/tag badge for Element mode and dashed rubber-band rectangle for Region mode.
4. **Headless / Fallback State**: When `native_visible == false` or `about:blank`, the fallback pane keeps the composer bar usable for queued/simulated annotations and displays existing fallback preview/empty copy.

## 2. Phase 2 — Visual Inspector Tab (`WorkspaceTab::VisualInspector`)

1. **Workspace Tab**: Sits in the same tab strip as sessions, documents, and browser tabs (`ICON_PREVIEW` + target title or `tr("UI インスペクタ")` + `×`), supports drag/split, ⌘W, and ⇧⌘T reopen.
2. **Top Control Bar (wraps in narrow panes)**:
   - Target selector dropdown listing discovered Flutter VM Services, booted iOS Simulators, and active Android devices (or `tr("対象が見つかりません")` when none are detected).
   - Manual Flutter VM URI field (hint `tr("Dart VM Service URI (ws://... または http://...)")`) + `tr("接続")` button.
   - `tr("再取得")` refresh button, plus **要素選択** / **範囲選択** mode toggles (using the same Light/Dark/High-Contrast active tokens as §1.1; for Flutter targets, element selection operates via the Widget Tree + `setSelectionById` since `getRootWidgetSummaryTreeWithPreviews` omits global screen bounds, while Region mode operates on the captured canvas).
3. **Main Canvas & Tree Split (responsive at `DIFF_SIDE_BY_SIDE_MIN_WIDTH = 560.0`)**:
   - **Layout breakpoint**: Renders Frame Canvas (left/center) and UI Tree Panel (right) side-by-side when `available_width >= 560.0`, and stacked vertically (canvas above, scrollable tree below) when narrower (including `PANE_MIN_W = 320.0` or 760×540 with sidebar open).
   - **Frame Canvas**: Renders the captured device/app PNG aspect-preserved inside `editor_frame(palette)`. Hovered/selected nodes (for iOS/Android) draw crisp border rectangles + floating label badges using `Palette` roles (`palette.accent`, `palette.selection`, `palette.selection_border`). Region mode draws a rubber-band rectangle on drag.
   - **UI Tree Panel**: Scrollable collapsible hierarchy (`VisualNode` tree) synced with selection (Flutter nodes highlight via `setSelectionById` and display `creationLocation` `file:line` + layout constraints). When a screenshot succeeds with zero tree nodes (e.g. untrusted iOS Accessibility or Android `FLAG_SECURE`), shows `tr("UI ツリーを取得できませんでした。キャンバス上で範囲選択（ドラッグ）を使用できます。")`.
   - **Loading, Warning & Error States**:
     - Initial empty state (no capture yet): centered empty state `tr("接続するターゲットを選ぶか、Dart VM Service URI を入力して「再取得」を押してください。")`.
     - In-flight capture state: status/spinner indicator `tr("取得中…")` while `BackgroundKey::VisualTargetCapture` runs.
     - Fatal capture error state: `banner(ui, palette, ICON_ATTENTION, palette.danger, err)` when `simctl`/`adb`/Dart VM RPC fails.
     - Non-fatal protocol warning (e.g. iOS Accessibility permission missing, Android `FLAG_SECURE` or `unauthorized`): warning `banner` above the canvas while preserving region-drag selection on the screenshot.
4. **Composer Bar**: Placed **above** the Frame Canvas & UI Tree split (matching Phase 1's placement above `viewport_rect`, with the same bounded queue height and 320pt wrapping), dispatching `AgentSend::VisualContext` to the selected or latest active project agent (or opening New Session setup with pre-filled `goal_input` when none runs).

All colours, borders, badges, and icons use existing `Palette` roles and `ICON_*` constants across Dark, Light, and High-Contrast themes.
