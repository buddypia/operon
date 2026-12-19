use crate::*;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::SelectionType;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(400);
const DOUBLE_CLICK_DISTANCE_SQ: f32 = 16.0;
const GRID_GALLEY_CACHE_MAX_ENTRIES: usize = 512;
const SCROLLBAR_STRIP_WIDTH: f32 = 10.0;

fn dim_color(color: Color32, bg: Color32) -> Color32 {
    let blend = |fg: u8, b: u8| -> u8 { ((u16::from(fg) * 2 + u16::from(b)) / 3) as u8 };
    Color32::from_rgba_unmultiplied(
        blend(color.r(), bg.r()),
        blend(color.g(), bg.g()),
        blend(color.b(), bg.b()),
        color.a(),
    )
}

pub(crate) fn resolve_alacritty_color(
    color: Color,
    palette: &Palette,
    dim: bool,
    is_fg: bool,
) -> Color32 {
    let base = match color {
        Color::Named(named) => match named {
            NamedColor::Black => terminal_ansi_color(0, false, palette),
            NamedColor::Red => terminal_ansi_color(1, false, palette),
            NamedColor::Green => terminal_ansi_color(2, false, palette),
            NamedColor::Yellow => terminal_ansi_color(3, false, palette),
            NamedColor::Blue => terminal_ansi_color(4, false, palette),
            NamedColor::Magenta => terminal_ansi_color(5, false, palette),
            NamedColor::Cyan => terminal_ansi_color(6, false, palette),
            NamedColor::White => terminal_ansi_color(7, false, palette),
            NamedColor::BrightBlack => terminal_ansi_color(0, true, palette),
            NamedColor::BrightRed => terminal_ansi_color(1, true, palette),
            NamedColor::BrightGreen => terminal_ansi_color(2, true, palette),
            NamedColor::BrightYellow => terminal_ansi_color(3, true, palette),
            NamedColor::BrightBlue => terminal_ansi_color(4, true, palette),
            NamedColor::BrightMagenta => terminal_ansi_color(5, true, palette),
            NamedColor::BrightCyan => terminal_ansi_color(6, true, palette),
            NamedColor::BrightWhite => terminal_ansi_color(7, true, palette),
            NamedColor::DimBlack => {
                dim_color(terminal_ansi_color(0, false, palette), palette.terminal_bg)
            }
            NamedColor::DimRed => {
                dim_color(terminal_ansi_color(1, false, palette), palette.terminal_bg)
            }
            NamedColor::DimGreen => {
                dim_color(terminal_ansi_color(2, false, palette), palette.terminal_bg)
            }
            NamedColor::DimYellow => {
                dim_color(terminal_ansi_color(3, false, palette), palette.terminal_bg)
            }
            NamedColor::DimBlue => {
                dim_color(terminal_ansi_color(4, false, palette), palette.terminal_bg)
            }
            NamedColor::DimMagenta => {
                dim_color(terminal_ansi_color(5, false, palette), palette.terminal_bg)
            }
            NamedColor::DimCyan => {
                dim_color(terminal_ansi_color(6, false, palette), palette.terminal_bg)
            }
            NamedColor::DimWhite => {
                dim_color(terminal_ansi_color(7, false, palette), palette.terminal_bg)
            }
            NamedColor::Foreground | NamedColor::BrightForeground => palette.terminal_fg,
            NamedColor::DimForeground => dim_color(palette.terminal_fg, palette.terminal_bg),
            NamedColor::Background => palette.terminal_bg,
            NamedColor::Cursor => {
                if is_fg {
                    palette.terminal_fg
                } else {
                    palette.terminal_bg
                }
            }
        },
        Color::Indexed(index) => terminal_ansi_256_color(index, palette),
        Color::Spec(rgb) => Color32::from_rgb(rgb.r, rgb.g, rgb.b),
    };
    if dim && is_fg {
        dim_color(base, palette.terminal_bg)
    } else {
        base
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GridGalleyKey {
    row_hash: u64,
    theme_code: u8,
    pixels_per_point_bits: u32,
    font_size_bits: u32,
}

#[derive(Default)]
pub(crate) struct TerminalGridRenderCache {
    galleys: HashMap<GridGalleyKey, Arc<egui::Galley>>,
}

impl TerminalGridRenderCache {
    fn get_or_build(
        &mut self,
        ctx: &egui::Context,
        key: GridGalleyKey,
        build_job: impl FnOnce() -> Option<LayoutJob>,
    ) -> Option<Arc<egui::Galley>> {
        if let Some(cached) = self.galleys.get(&key) {
            return Some(Arc::clone(cached));
        }
        let job = build_job()?;
        if job.sections.is_empty() {
            return None;
        }
        if self.galleys.len() >= GRID_GALLEY_CACHE_MAX_ENTRIES {
            self.galleys.clear();
        }
        let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
        self.galleys.insert(key, Arc::clone(&galley));
        Some(galley)
    }
}

#[derive(Default)]
pub(crate) struct TerminalClickTracker {
    last_press_at: Option<Instant>,
    last_press_pos: Option<egui::Pos2>,
    click_streak: u8,
    drag_selection_type: Option<SelectionType>,
}

impl TerminalClickTracker {
    fn advance_streak(&mut self, pos: egui::Pos2, now: Instant) -> u8 {
        let same_spot = self
            .last_press_at
            .is_some_and(|prev| now.saturating_duration_since(prev) <= DOUBLE_CLICK_WINDOW)
            && self
                .last_press_pos
                .is_some_and(|prev| prev.distance_sq(pos) <= DOUBLE_CLICK_DISTANCE_SQ);
        self.click_streak = if same_spot {
            (self.click_streak % 3) + 1
        } else {
            1
        };
        self.last_press_at = Some(now);
        self.last_press_pos = Some(pos);
        self.click_streak
    }

    pub(crate) fn selection_type_for_press(
        &mut self,
        pos: egui::Pos2,
        modifiers: egui::Modifiers,
    ) -> SelectionType {
        let streak = self.advance_streak(pos, Instant::now());
        if modifiers.alt {
            SelectionType::Block
        } else {
            match streak {
                2 => SelectionType::Semantic,
                3 => SelectionType::Lines,
                _ => SelectionType::Simple,
            }
        }
    }
}

pub(crate) struct TerminalGridPaintResult {
    pub(crate) grid_rect: egui::Rect,
    pub(crate) scrollbar_rect: Option<egui::Rect>,
    pub(crate) hovered_target: Option<TerminalTargetKind>,
    pub(crate) caret_anchor: Option<egui::Rect>,
    pub(crate) history_size: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CellRunStyle {
    fg: Color32,
    italic: bool,
    underline: bool,
    strikeout: bool,
}

/// Renders the visible `alacritty_terminal` grid, background runs, selection,
/// search highlights, cursor/preedit, and hovered-row link underlines.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_terminal_grid(
    ui: &mut egui::Ui,
    engine: &TerminalEngine,
    viewport: egui::Vec2,
    cell: egui::Vec2,
    focused: bool,
    draw_cursor: bool,
    preedit: &str,
    search: TerminalSearchOverlay<'_>,
    links: &mut TerminalLinkOverlay<'_>,
    theme: AppTheme,
    cache: &mut TerminalGridRenderCache,
    palette: &Palette,
) -> TerminalGridPaintResult {
    let (grid_rect, _) = ui.allocate_exact_size(viewport, egui::Sense::hover());
    let painter = ui.painter_at(grid_rect);
    let egui_ctx = ui.ctx().clone();
    let theme_code = app_theme_code(theme);
    let pixels_per_point_bits = egui_ctx.pixels_per_point().to_bits();
    let font_size_bits = MONOSPACE_SIZE.to_bits();

    let screen_lines = engine.screen_lines();
    let cols = engine.columns();
    let history_size = engine.history_size();
    let display_offset = engine.display_offset();
    let content = engine.renderable_content();

    struct GridTextCell {
        col: usize,
        ch: char,
        zerowidth: Option<Vec<char>>,
        style: CellRunStyle,
        wide: bool,
    }
    let mut row_bgs: Vec<Vec<(usize, Color32)>> = vec![Vec::new(); screen_lines];
    let mut row_cells: Vec<Vec<GridTextCell>> = std::iter::repeat_with(Vec::new)
        .take(screen_lines)
        .collect();

    for indexed in content.display_iter {
        let viewport_row_signed = indexed.point.line.0 + display_offset as i32;
        if viewport_row_signed < 0 || (viewport_row_signed as usize) >= screen_lines {
            continue;
        }
        let row_idx = viewport_row_signed as usize;
        let col_idx = indexed.point.column.0;
        if col_idx >= cols {
            continue;
        }

        let cell_data = indexed.cell;
        let flags = cell_data.flags;
        let dim = flags.contains(Flags::DIM);
        let bold = flags.contains(Flags::BOLD);
        let mut fg_color = cell_data.fg;
        if bold && matches!(fg_color, Color::Named(_)) {
            if let Color::Named(named) = fg_color {
                fg_color = Color::Named(named.to_bright());
            }
        }
        let mut fg = resolve_alacritty_color(fg_color, palette, dim, true);
        let mut bg = match cell_data.bg {
            Color::Named(NamedColor::Background) => None,
            other => Some(resolve_alacritty_color(other, palette, false, false)),
        };
        if flags.contains(Flags::INVERSE) {
            let old_fg = fg;
            fg = bg.unwrap_or(palette.terminal_bg);
            bg = Some(old_fg);
        }
        if flags.contains(Flags::HIDDEN) {
            fg = bg.unwrap_or(palette.terminal_bg);
        }

        if let Some(bg_col) = bg {
            row_bgs[row_idx].push((col_idx, bg_col));
        }

        if flags.contains(Flags::WIDE_CHAR_SPACER)
            || flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
        {
            continue;
        }

        let style = CellRunStyle {
            fg,
            italic: flags.contains(Flags::ITALIC),
            underline: flags.intersects(Flags::ALL_UNDERLINES),
            strikeout: flags.contains(Flags::STRIKEOUT),
        };
        let zerowidth = cell_data.zerowidth().map(|slice| slice.to_vec());
        row_cells[row_idx].push(GridTextCell {
            col: col_idx,
            ch: cell_data.c,
            zerowidth,
            style,
            wide: flags.contains(Flags::WIDE_CHAR),
        });
    }

    // 1. Background quads (merged horizontally per row).
    for (row_idx, bgs) in row_bgs.iter().enumerate() {
        let y = grid_rect.top() + row_idx as f32 * cell.y;
        let mut run_start: Option<usize> = None;
        let mut run_end: usize = 0;
        let mut run_color: Color32 = Color32::TRANSPARENT;
        for &(col_idx, bg_col) in bgs {
            if run_start.is_some() && bg_col == run_color && col_idx == run_end + 1 {
                run_end = col_idx;
            } else {
                if let Some(start) = run_start {
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(grid_rect.left() + start as f32 * cell.x, y),
                        egui::vec2((run_end - start + 1) as f32 * cell.x, cell.y),
                    );
                    painter.rect_filled(rect, 0.0, run_color);
                }
                run_start = Some(col_idx);
                run_end = col_idx;
                run_color = bg_col;
            }
        }
        if let Some(start) = run_start {
            let rect = egui::Rect::from_min_size(
                egui::pos2(grid_rect.left() + start as f32 * cell.x, y),
                egui::vec2((run_end - start + 1) as f32 * cell.x, cell.y),
            );
            painter.rect_filled(rect, 0.0, run_color);
        }
    }

    // 2. Selection highlight quads.
    if let Some(sel) = content.selection {
        for row_idx in 0..screen_lines {
            let grid_line = Line(row_idx as i32 - display_offset as i32);
            if grid_line < sel.start.line || grid_line > sel.end.line {
                continue;
            }
            let start_col = if sel.is_block || grid_line == sel.start.line {
                sel.start.column.0
            } else {
                0
            };
            let end_col = if sel.is_block || grid_line == sel.end.line {
                sel.end.column.0
            } else {
                cols.saturating_sub(1)
            };
            if end_col >= start_col {
                let y = grid_rect.top() + row_idx as f32 * cell.y;
                let rect = egui::Rect::from_min_size(
                    egui::pos2(grid_rect.left() + start_col as f32 * cell.x, y),
                    egui::vec2((end_col - start_col + 1) as f32 * cell.x, cell.y),
                );
                painter.rect_filled(rect, 1.0, palette.selection);
            }
        }
    }

    // 3. Search match highlights on visible rows.
    if !search.matches.is_empty() {
        for row_idx in 0..screen_lines {
            let grid_line = row_idx as isize - display_offset as isize;
            let abs_line_signed = grid_line + history_size as isize;
            if abs_line_signed < 0 {
                continue;
            }
            let abs_line = abs_line_signed as usize;
            let start_match = search
                .matches
                .partition_point(|found| found.line < abs_line);
            let y = grid_rect.top() + row_idx as f32 * cell.y;
            for (rel_idx, found) in search.matches[start_match..].iter().enumerate() {
                if found.line != abs_line {
                    break;
                }
                let index = start_match + rel_idx;
                let rect = egui::Rect::from_min_size(
                    egui::pos2(grid_rect.left() + found.column as f32 * cell.x, y),
                    egui::vec2(found.columns as f32 * cell.x, cell.y),
                );
                painter.rect_filled(
                    rect,
                    1.0,
                    if search.current == Some(index) {
                        search.palette.selection_border
                    } else {
                        search.palette.selection
                    },
                );
            }
        }
    }

    // 4. Text galleys (cached per row hash).
    for (row_idx, entries) in row_cells.iter().enumerate() {
        if entries.is_empty() {
            continue;
        }
        let mut last_non_blank = None;
        for (pos, entry) in entries.iter().enumerate() {
            if entry.ch != ' '
                || entry.zerowidth.as_ref().is_some_and(|v| !v.is_empty())
                || entry.style.underline
                || entry.style.strikeout
            {
                last_non_blank = Some(pos);
            }
        }
        let Some(last_idx) = last_non_blank else {
            continue;
        };

        let mut hasher = DefaultHasher::new();
        for entry in &entries[..=last_idx] {
            entry.col.hash(&mut hasher);
            entry.ch.hash(&mut hasher);
            entry.zerowidth.hash(&mut hasher);
            entry.style.fg.to_array().hash(&mut hasher);
            entry.style.italic.hash(&mut hasher);
            entry.style.underline.hash(&mut hasher);
            entry.style.strikeout.hash(&mut hasher);
            entry.wide.hash(&mut hasher);
        }
        let key = GridGalleyKey {
            row_hash: hasher.finish(),
            theme_code,
            pixels_per_point_bits,
            font_size_bits,
        };

        let galley = cache.get_or_build(&egui_ctx, key, || {
            let mut job = LayoutJob::default();
            let mut expected_col = 0usize;
            let mut run_text = String::new();
            let mut run_style: Option<CellRunStyle> = None;

            let flush_run =
                |job: &mut LayoutJob, text: &mut String, style: Option<CellRunStyle>| {
                    if text.is_empty() {
                        return;
                    }
                    if let Some(style) = style {
                        let format = TextFormat {
                            font_id: FontId::monospace(MONOSPACE_SIZE),
                            color: style.fg,
                            italics: style.italic,
                            underline: if style.underline {
                                egui::Stroke::new(1.0_f32, style.fg)
                            } else {
                                egui::Stroke::NONE
                            },
                            strikethrough: if style.strikeout {
                                egui::Stroke::new(1.0_f32, style.fg)
                            } else {
                                egui::Stroke::NONE
                            },
                            ..Default::default()
                        };
                        append_terminal_job_text(job, text, format);
                    }
                    text.clear();
                };

            for entry in &entries[..=last_idx] {
                while expected_col < entry.col {
                    if run_style.is_some_and(|s| s != entry.style) {
                        flush_run(&mut job, &mut run_text, run_style);
                    }
                    run_style.get_or_insert(entry.style);
                    run_text.push(' ');
                    expected_col += 1;
                }
                if run_style.is_some_and(|s| s != entry.style) {
                    flush_run(&mut job, &mut run_text, run_style);
                }
                run_style = Some(entry.style);
                run_text.push(entry.ch);
                if let Some(zw_chars) = &entry.zerowidth {
                    for &extra in zw_chars {
                        run_text.push(extra);
                    }
                }
                expected_col = entry.col + if entry.wide { 2 } else { 1 };
            }
            flush_run(&mut job, &mut run_text, run_style);
            Some(job)
        });

        if let Some(galley) = galley {
            let row_pos = egui::pos2(grid_rect.left(), grid_rect.top() + row_idx as f32 * cell.y);
            painter.galley(row_pos, galley, palette.terminal_fg);
        }
    }

    // 5. Cursor / IME preedit (suppressed on finished/inactive panes).
    let cursor_row_signed = content.cursor.point.line.0 + display_offset as i32;
    let caret_anchor =
        if draw_cursor && cursor_row_signed >= 0 && (cursor_row_signed as usize) < screen_lines {
            let row_idx = cursor_row_signed as usize;
            let col_idx = content.cursor.point.column.0.min(cols.saturating_sub(1));
            let under_cell = row_cells
                .get(row_idx)
                .and_then(|entries| entries.iter().find(|entry| entry.col == col_idx));
            let mut glyph = String::new();
            let mut span_cols = 1usize;
            if let Some(entry) = under_cell {
                glyph.push(entry.ch);
                if let Some(zw_chars) = &entry.zerowidth {
                    for &extra in zw_chars {
                        glyph.push(extra);
                    }
                }
                span_cols = if entry.wide { 2 } else { 1 };
            }
            let caret_rect = egui::Rect::from_min_size(
                egui::pos2(
                    grid_rect.left() + col_idx as f32 * cell.x,
                    grid_rect.top() + row_idx as f32 * cell.y,
                ),
                egui::vec2(span_cols as f32 * cell.x, cell.y),
            )
            .intersect(grid_rect);

            if caret_rect.is_positive() {
                if !preedit.is_empty() {
                    draw_terminal_preedit(ui, caret_rect, preedit, palette);
                } else {
                    match content.cursor.shape {
                        CursorShape::Hidden => {}
                        CursorShape::Beam => {
                            let color = palette.terminal_fg;
                            let beam = egui::Rect::from_min_size(
                                caret_rect.min,
                                egui::vec2(2.0_f32.min(caret_rect.width()), caret_rect.height()),
                            );
                            painter.rect_filled(beam, 0.0, color);
                        }
                        CursorShape::Underline => {
                            let color = palette.terminal_fg;
                            let bar = egui::Rect::from_min_size(
                                egui::pos2(caret_rect.left(), caret_rect.bottom() - 2.0),
                                egui::vec2(caret_rect.width(), 2.0_f32.min(caret_rect.height())),
                            );
                            painter.rect_filled(bar, 0.0, color);
                        }
                        CursorShape::HollowBlock => {
                            draw_terminal_cursor(ui, caret_rect, &glyph, false, palette);
                        }
                        CursorShape::Block => {
                            draw_terminal_cursor(ui, caret_rect, &glyph, focused, palette);
                        }
                    }
                }
                Some(caret_rect)
            } else {
                None
            }
        } else {
            None
        };

    // 6. Hovered row link underline detection (single hovered row only).
    let hover_pos = ui.input(|input| input.pointer.hover_pos());
    let hovered_target = hover_pos
        .filter(|pos| grid_rect.contains(*pos))
        .and_then(|pos| {
            let row_idx = (((pos.y - grid_rect.top()) / cell.y).floor() as isize)
                .clamp(0, screen_lines.saturating_sub(1) as isize)
                as usize;
            let row_text = engine.visible_row_text(row_idx);
            if row_text.is_empty() {
                return None;
            }
            let row_rect = egui::Rect::from_min_size(
                egui::pos2(grid_rect.left(), grid_rect.top() + row_idx as f32 * cell.y),
                egui::vec2(grid_rect.width(), cell.y),
            );
            terminal_row_links_at_pointer(ui, hover_pos, &row_text, None, row_rect, cell, links)
        });

    // 7. Thin scroll indicator strip when scrollback exists.
    let scrollbar_rect =
        if history_size > 0 && grid_rect.height() > 24.0 && grid_rect.width() > 24.0 {
            let strip = egui::Rect::from_min_max(
                egui::pos2(
                    grid_rect.right() - SCROLLBAR_STRIP_WIDTH,
                    grid_rect.top() + 2.0,
                ),
                egui::pos2(grid_rect.right() - 2.0, grid_rect.bottom() - 2.0),
            );
            let total = history_size + screen_lines;
            let thumb_h = ((screen_lines as f32 / total.max(1) as f32) * strip.height())
                .clamp(20.0, strip.height());
            let frac = 1.0 - (display_offset as f32 / history_size.max(1) as f32);
            let thumb_top = strip.top() + frac * (strip.height() - thumb_h);
            let thumb_rect = egui::Rect::from_min_size(
                egui::pos2(strip.left() + 2.0, thumb_top),
                egui::vec2((strip.width() - 3.0).max(3.0), thumb_h),
            );
            painter.rect_filled(thumb_rect, 2.0, palette.border_strong.gamma_multiply(0.75));
            Some(strip)
        } else {
            None
        };

    TerminalGridPaintResult {
        grid_rect,
        scrollbar_rect,
        hovered_target,
        caret_anchor,
        history_size,
    }
}

fn pointer_to_grid_point(
    pos: egui::Pos2,
    grid_rect: egui::Rect,
    cell: egui::Vec2,
    engine: &TerminalEngine,
) -> (Point, Side) {
    let cols = engine.columns().max(1);
    let rows = engine.screen_lines().max(1);
    let rel_x = (pos.x - grid_rect.left()).max(0.0);
    let raw_col = (rel_x / cell.x).floor() as usize;
    let (col, side) = if raw_col >= cols {
        (cols - 1, Side::Right)
    } else {
        let in_cell_x = rel_x - raw_col as f32 * cell.x;
        let side = if in_cell_x < cell.x * 0.5 {
            Side::Left
        } else {
            Side::Right
        };
        (raw_col, side)
    };
    let rel_y = (pos.y - grid_rect.top()).max(0.0);
    let row = ((rel_y / cell.y).floor() as usize).min(rows - 1);
    (engine.viewport_to_point(row, col), side)
}

pub(crate) struct TerminalGridInteractionOutcome {
    pub(crate) open_target: Option<TerminalTargetKind>,
    pub(crate) open_context_menu: Option<egui::Pos2>,
    pub(crate) open_path_menu: Option<(TerminalTargetKind, egui::Pos2)>,
    pub(crate) should_focus: bool,
}

/// A drag's selection. With Shift held — the gesture terminals keep for a
/// selection the program cannot take over — it is pinned: the program's
/// redraws do not clear it, and it is copied as it read when the drag ended.
pub(crate) fn start_drag_selection(
    engine: &mut TerminalEngine,
    point: Point,
    side: Side,
    ty: SelectionType,
    modifiers: egui::Modifiers,
) {
    if modifiers.shift {
        engine.start_pinned_selection(point, side, ty);
    } else {
        engine.start_selection(point, side, ty);
    }
}

/// Processes click/drag selection, link clicks, scrollbar scrubbing, and right-clicks
/// for a rendered `TerminalEngine` pane.
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_terminal_grid_interaction(
    ui: &mut egui::Ui,
    terminal_response: &egui::Response,
    scrollbar_id: egui::Id,
    paint: &TerminalGridPaintResult,
    cell: egui::Vec2,
    engine: &mut TerminalEngine,
    click_tracker: &mut TerminalClickTracker,
    modifiers: egui::Modifiers,
    has_open_modifier: bool,
    has_focus: bool,
    ignored_overlay_rect: Option<egui::Rect>,
) -> TerminalGridInteractionOutcome {
    let mut outcome = TerminalGridInteractionOutcome {
        open_target: None,
        open_context_menu: None,
        open_path_menu: None,
        should_focus: false,
    };

    // Scrollbar drag/click sits in the thin right strip and consumes pointer
    // interaction before selection can run there.
    let mut pointer_on_scrollbar = false;
    if let Some(strip) = paint.scrollbar_rect {
        let sb_resp = ui.interact(strip, scrollbar_id, egui::Sense::click_and_drag());
        if sb_resp.hovered() || sb_resp.dragged() {
            pointer_on_scrollbar = true;
            ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
        }
        if (sb_resp.dragged() || sb_resp.clicked()) && paint.history_size > 0 {
            if let Some(pos) = sb_resp.interact_pointer_pos() {
                let frac = ((pos.y - strip.top()) / strip.height().max(1.0)).clamp(0.0, 1.0);
                let target_offset = ((1.0 - frac) * paint.history_size as f32).round() as usize;
                engine.scroll_to_offset(target_offset);
                pointer_on_scrollbar = true;
            }
        }
    }

    let pointer_on_overlay = ignored_overlay_rect.is_some_and(|overlay| {
        ui.input(|input| {
            input
                .pointer
                .hover_pos()
                .is_some_and(|pos| overlay.contains(pos))
                || input
                    .pointer
                    .press_origin()
                    .is_some_and(|pos| overlay.contains(pos))
        }) || terminal_response
            .interact_pointer_pos()
            .is_some_and(|pos| overlay.contains(pos))
    });

    if !pointer_on_scrollbar && !pointer_on_overlay {
        if paint.hovered_target.is_some() && has_open_modifier {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        } else if terminal_response.hovered() || terminal_response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }

        if terminal_response.drag_started_by(egui::PointerButton::Primary) {
            let start_pos = ui
                .input(|input| input.pointer.press_origin())
                .or_else(|| terminal_response.interact_pointer_pos())
                .unwrap_or(paint.grid_rect.min);
            if paint.scrollbar_rect.is_some_and(|s| s.contains(start_pos)) {
                return outcome;
            }
            let sel_type = click_tracker.selection_type_for_press(start_pos, modifiers);
            click_tracker.drag_selection_type = Some(sel_type);
            let (point, side) = pointer_to_grid_point(start_pos, paint.grid_rect, cell, engine);
            start_drag_selection(engine, point, side, sel_type, modifiers);
            if !has_focus {
                outcome.should_focus = true;
            }
        }

        if terminal_response.dragged_by(egui::PointerButton::Primary) {
            if click_tracker.drag_selection_type.is_none() {
                let start_pos = ui
                    .input(|input| input.pointer.press_origin())
                    .or_else(|| terminal_response.interact_pointer_pos())
                    .unwrap_or(paint.grid_rect.min);
                let sel_type = click_tracker.selection_type_for_press(start_pos, modifiers);
                click_tracker.drag_selection_type = Some(sel_type);
                let (point, side) = pointer_to_grid_point(start_pos, paint.grid_rect, cell, engine);
                start_drag_selection(engine, point, side, sel_type, modifiers);
            }
            if let Some(pos) = terminal_response.interact_pointer_pos() {
                if pos.y < paint.grid_rect.top() {
                    let lines =
                        (((paint.grid_rect.top() - pos.y) / cell.y).ceil() as i32).clamp(1, 5);
                    engine.scroll_lines(lines);
                    ui.ctx().request_repaint();
                } else if pos.y > paint.grid_rect.bottom() {
                    let lines =
                        (((pos.y - paint.grid_rect.bottom()) / cell.y).ceil() as i32).clamp(1, 5);
                    engine.scroll_lines(-lines);
                    ui.ctx().request_repaint();
                }
                let (point, side) = pointer_to_grid_point(pos, paint.grid_rect, cell, engine);
                engine.update_selection(point, side);
            }
        }

        if terminal_response.drag_stopped_by(egui::PointerButton::Primary) {
            click_tracker.drag_selection_type = None;
            engine.finish_selection();
        }

        if terminal_response.clicked_by(egui::PointerButton::Primary) {
            click_tracker.drag_selection_type = None;
            let pos = terminal_response
                .interact_pointer_pos()
                .unwrap_or(paint.grid_rect.min);
            if has_open_modifier {
                if let Some(kind) = paint.hovered_target.clone() {
                    outcome.open_target = Some(kind);
                    return outcome;
                }
            }
            let sel_type = click_tracker.selection_type_for_press(pos, modifiers);
            if matches!(sel_type, SelectionType::Semantic | SelectionType::Lines) {
                let (point, side) = pointer_to_grid_point(pos, paint.grid_rect, cell, engine);
                engine.start_selection(point, side, sel_type);
            } else {
                engine.clear_selection();
            }
            if !has_open_modifier && !has_focus {
                outcome.should_focus = true;
            }
        }

        if terminal_response.secondary_clicked() {
            let pos = ui
                .input(|input| input.pointer.interact_pos())
                .unwrap_or(paint.grid_rect.center());
            if let Some(kind) = paint.hovered_target.clone() {
                outcome.open_path_menu = Some((kind, pos));
            } else {
                outcome.open_context_menu = Some(pos);
            }
        }
    }

    let _ = Column(0);
    outcome
}
