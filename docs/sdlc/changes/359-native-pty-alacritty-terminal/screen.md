# Screen: Native VT cell grid, selection highlights, scrollbar, and context menu

- **Status**: approved

1. **Terminal viewport (`src/terminal/render.rs`, `src/app/terminal_output.rs`)**:
   - Full-pane cell grid aligned to `terminal_cell_size(ui)`, rendering foreground/background runs, CJK wide glyphs, search match highlights, hovered link underlines (`⌘`/`⌥` + click), and semi-transparent accent selection highlights (`Simple`, `Semantic`, `Lines`, `Block`).
   - Thin right-edge scrollbar strip shown whenever scrollback exists (`history_size > 0`), with drag/click scrubbing and primary-drag edge auto-scroll outside the top/bottom viewport edge.
   - Bottom-right `最新へ` jump button scrolling the VT viewport back to `display_offset = 0`.
2. **Cursor and IME preedit**:
   - Drawn strictly for live `Active` panes (`draw_cursor = true`): focused solid block / beam / underline or unfocused hollow outline, plus inline IME preedit at the caret rectangle.
   - Suppressed (`draw_cursor = false`, `caret_anchor = None`) for finished/inactive sessions (`Exited`, `Failed`, `Cancelled`, `Lost`) so static selection/copy never shows a stray cursor.
3. **Context menu (`ui_terminal_context_menu`)**:
   - Right-click outside a path/URL target opens the floating menu with `コピー` (when selection is non-empty), `すべてコピー`, and `貼り付け` (only when `Active` and live PTY is attached).
