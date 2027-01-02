# Screen: Settings → キー割り当て (interactive shortcut editor)

- **Status**: approved

Rendered inside the Settings page's right-hand section (`SettingsSection::Keys`) across Dark, Light, and High-Contrast themes and down to 760×540 in Japanese, English, and Korean:

1. **Page header** (`page_header`, unchanged location):
   - Title 「キー割り当て」 and summary 「ショートカットの確認と変更」.
   - Right-aligned `icon_text_button(ICON_FOLDER_OPEN, "キー割り当てファイルを開く")` kept above the list.
2. **Shortcuts card** (`wide_card`):
   - **Card header row**: left-aligned section heading 「ショートカット」 (`14.0px` strong, `palette.text_strong`) and right-aligned `secondary_button` 「すべて既定に戻す」 (enabled only when `!keymap.is_all_defaults()`).
   - **Guidance caption** (full-width wrapped `12.0px`, `palette.text_muted`): explains clicking a shortcut button records a new key and changes apply and save immediately.
   - **Contextual status banners** (shown only when active):
     - **Recording banner** (`banner_frame` with `palette.accent` stroke, `ICON_NOTICE`): names the action being recorded, notes `Esc` cancels and `Backspace` unbinds, with an inline close button (`ICON_CLOSE`) to cancel.
     - **Conflict banner** (`banner_frame` with `palette.warning` stroke, `ICON_ATTENTION`): names the conflicting chord and action, with `banner_actions` offering 「入れ替える」 (when target currently has a chord), 「元の割り当てを外して変更」 (or 「上書きして割り当てる」 when target is unbound), and 「キャンセル」.
     - **Validation error banner** (`banner` with `palette.warning` stroke, `ICON_ATTENTION`): explains why a pressed key was rejected (missing `⌘`/`⌃`/`⌥`, unsupported key, or reserved system shortcut).
   - **Action rows** (one row per `KEYMAP_ACTIONS` entry, `CONTROL_HEIGHT` = 28 px, right-to-left control allocation so labels never collide with buttons even at 760 px width):
     - **Right controls** (right to left):
       1. Per-row reset `small_icon_button(ICON_RESUME, "既定に戻す")` (24×24 px, enabled only when customized, preserving column alignment).
       2. Per-row unbind `small_icon_button(ICON_CLOSE, "割り当てを解除")` (24×24 px, enabled only when currently bound; uses `ICON_CLOSE`, never `ICON_DELETE`).
       3. Chord button (`min_size(104.0, CONTROL_HEIGHT)`):
          - Recording state: filled with `palette.row_selected`, `1.5 px` `palette.accent` stroke, text 「キーを入力…」 in `palette.text_strong` (WCAG AA on `row_selected` in all three themes).
          - Bound state: current macOS chord spelling (e.g. `⇧⌘T`) in `palette.text_strong`.
          - Unbound state: 「なし」 in `palette.text_faint`.
     - **Left label**: truncating `tr(action.label)` (`palette.text`) filling remaining row width with full text on hover.
