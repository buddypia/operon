# Screen: production performance and resource optimization

- **Status**: approved

## Changes to drawn screens

No visible layout, typography, theme colour, or copy changes are introduced. All touched UI modules (`src/ui/diff.rs`, `src/ui/files.rs`, `src/ui/markdown_view.rs`, `src/ui/syntax.rs`, `src/ui/terminal.rs`, `src/app/screens.rs`, `src/app/session_order.rs`, `src/app/knowledge.rs`, and `src/main.rs` font chains) preserve identical rendered output:

1. **Markdown view (`src/ui/markdown_view.rs`)**: `Bullet`, `Quote`, and `Table` cells render through cached galleys keyed on per-cell `available_width`, keeping link click handling, wrapping, and visual appearance unchanged.
2. **Terminal pane (`src/ui/terminal.rs`)**: Incremental `Arc<CachedTerminalLine>`, stack SGR parsing (including mixed `;`/`:` ordering), and `0x1b` byte scanning produce identical `LayoutJob` styling and glyphs.
3. **Diff, file tree, syntax, and command palette**: Fingerprinting and `THEME_CACHE` changes are internal caching optimizations with identical rendered rows and highlights.
4. **Fonts (`src/main.rs`)**: `Monospace` and `Proportional` fallback chains remain identical across all `TerminalFont` variants while omitting unused Sarasa faces from `font_data`.
