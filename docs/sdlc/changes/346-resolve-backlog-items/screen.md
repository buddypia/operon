# Screen: widget catalog showcase and workspace-scan folder picker

- **Status**: approved

## Changes to drawn screens

1. **Widget catalog showcase (`OPERON_WIDGET_CATALOG_THEME=dark|light|high-contrast`)**:
   - Window size 920 × 560, using `theme.visuals()`, `configure_macos_fonts`, and `apply_interface_metrics`.
   - Top header row: `Operon · src/ui/widgets.rs · <theme.label()>` at 20 px Heading scale beside `theme_swatches`, followed by a `hairline`.
   - Five grouped rows demonstrating `primary_button`, `secondary_button`, `quiet_button`, `icon_text_button`, `verb_button` (normal and danger), `icon_button`, `small_icon_button`, `menu_item` (normal and danger), `nav_tab`, `tab_item_with_count` + `tab_bar_rule`, `status_filter_tile`, `status_count_chip`, `meta_separator`, `clickable_card`, and `banner`.
   - Captured via `scripts/capture-screens.py` (`--widgets`) into `docs/images/catalog/{dark,light,high-contrast}.jpg` and displayed in the product map's カタログ view.
2. **In-app folder picker for `FolderPickerTarget::WorkspaceScan`**:
   - Reuses the existing `ui_folder_picker` sheet geometry, sidebar places, sort headings, hidden-folder toggle, keyboard shortcuts, and Finder fallback button unchanged.
   - Sheet title reads `スキャンするワークスペースを選択` when opened for `WorkspaceScan` (and `プロジェクトフォルダを開く` for project targets).
3. **Hung CLI notifications**:
   - Uses existing toast (`emit_hung_restore_toast`) for automatic restores and existing notice banner for unrecoverable hung sessions; no new layout chrome.
