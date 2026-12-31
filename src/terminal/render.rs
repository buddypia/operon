use crate::*;
use alacritty_terminal::index::{Line, Point, Side};
use alacritty_terminal::selection::SelectionType;
use alacritty_terminal::term::cell::{Cell, Flags, Hyperlink};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};
use std::hash::{Hash, Hasher};
use std::sync::OnceLock;

const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(400);
const DOUBLE_CLICK_DISTANCE_SQ: f32 = 16.0;
/// Twice what a split shows, so a tab switch and back keeps its rows.
pub(crate) const GRID_CACHE_MAX_PANES: usize = PANE_MAX * 2;
/// Bounded cache for single-codepoint non-ASCII glyphs (CJK, Hangul, box
/// drawing, Nerd Font icons) shaped at a given style within one font atlas.
const GLYPH_GALLEY_CACHE_LIMIT: usize = 4096;
const SCROLLBAR_STRIP_WIDTH: f32 = 10.0;
/// Rows a second a drag scrolls by for each row the pointer is past the edge,
/// and the most rows past it that count.
const DRAG_SCROLL_ROWS_PER_SECOND: f32 = 30.0;
const DRAG_SCROLL_MAX_ROWS_PAST: f32 = 8.0;
/// macOS hands over the click that brings a window to the front right after it
/// says the window is there.
const WINDOW_CLICK_SECONDS: f64 = 0.25;
/// Added to a report's button: Shift was held, or the pointer moved.
const REPORT_SHIFT: u8 = 4;
const REPORT_MOTION: u8 = 32;
const REPORT_NO_BUTTON: u8 = 3;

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

/// One viewport row, laid out. Positions are in columns, so a row that only
/// moved (scrolling) is reused as it is.
struct PreparedRow {
    /// Fast hash of `cells` for O(1) rejection and lookup during row reuse.
    hash: u64,
    /// What it was built from; an equal grid row needs no work.
    cells: Vec<Cell>,
    /// `(first column, columns, colour)`.
    backgrounds: Vec<(usize, usize, Color32)>,
    /// Each galley and the column it starts on.
    texts: Vec<(usize, Arc<egui::Galley>)>,
    /// OSC 8 links.
    links: Vec<TerminalTarget>,
    /// Plain text, read only once the pointer is on the row.
    text: OnceLock<String>,
}

fn hash_ansi_color(color: Color, h: &mut FastHasher) {
    match color {
        Color::Named(named) => {
            0u8.hash(h);
            std::mem::discriminant(&named).hash(h);
        }
        Color::Indexed(index) => {
            1u8.hash(h);
            index.hash(h);
        }
        Color::Spec(rgb) => {
            2u8.hash(h);
            rgb.r.hash(h);
            rgb.g.hash(h);
            rgb.b.hash(h);
        }
    }
}

fn hash_row_cells(cells: &[Cell]) -> u64 {
    let mut h = FastHasher::new();
    cells.len().hash(&mut h);
    for cell in cells {
        (cell.c as u32).hash(&mut h);
        cell.flags.bits().hash(&mut h);
        hash_ansi_color(cell.fg, &mut h);
        hash_ansi_color(cell.bg, &mut h);
        if let Some(zw) = cell.zerowidth() {
            zw.len().hash(&mut h);
            for &ch in zw {
                (ch as u32).hash(&mut h);
            }
        }
        if let Some(link) = cell.hyperlink() {
            1u8.hash(&mut h);
            link.id().hash(&mut h);
            link.uri().hash(&mut h);
        }
    }
    h.finish()
}

#[derive(Default)]
struct GridPane {
    generation: u64,
    theme_code: u8,
    rows: Vec<Arc<PreparedRow>>,
    last_painted: u64,
}

/// The prepared rows of the panes on screen. A pane whose engine has not
/// changed is painted from here without reading a cell.
/// Fast non-cryptographic map for internal glyph and row-hash lookups.
type FastMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<FastHasher>>;

#[derive(Default)]
pub(crate) struct TerminalGridRenderCache {
    panes: HashMap<u64, GridPane>,
    /// Memoized single-codepoint non-ASCII galleys keyed by `(codepoint, style)`.
    glyph_galleys: FastMap<(u32, CellRunStyle), Arc<egui::Galley>>,
    /// egui hands back this same galley until it drops its own galleys, which
    /// it does exactly when ours would point into a dead font atlas (new fonts,
    /// text options, a full atlas) or were laid out for another pixel density.
    font_probe: Option<Arc<egui::Galley>>,
    paints: u64,
    rows_built: usize,
}

impl TerminalGridRenderCache {
    /// Rows laid out since the cache was made.
    #[cfg(test)]
    pub(crate) fn rows_built(&self) -> usize {
        self.rows_built
    }

    #[cfg(test)]
    pub(crate) fn holds(&self, engine: &TerminalEngine) -> bool {
        self.panes.contains_key(&engine.id())
    }

    fn rows(
        &mut self,
        ctx: &egui::Context,
        engine: &TerminalEngine,
        theme: AppTheme,
        palette: &Palette,
    ) -> &[Arc<PreparedRow>] {
        let id = engine.id();
        let theme_code = app_theme_code(theme);
        let generation = engine.content_generation();

        ctx.fonts_mut(|fonts| {
            let mut layout = |job: LayoutJob| fonts.layout_job(job);
            let probe = Some(layout_ascii_with(&mut layout, "M", CellRunStyle::default()));
            let same_fonts =
                matches!((&self.font_probe, &probe), (Some(a), Some(b)) if Arc::ptr_eq(a, b));
            if !same_fonts {
                self.panes.clear();
                self.glyph_galleys.clear();
                self.font_probe = probe;
            }

            if !self.panes.contains_key(&id) && self.panes.len() >= GRID_CACHE_MAX_PANES {
                let oldest = self.panes.iter().min_by_key(|(_, pane)| pane.last_painted);
                if let Some(oldest) = oldest.map(|(&id, _)| id) {
                    self.panes.remove(&oldest);
                }
            }
            self.paints += 1;
            let pane = self.panes.entry(id).or_default();
            pane.last_painted = self.paints;

            if pane.theme_code != theme_code {
                pane.rows.clear();
                pane.theme_code = theme_code;
            }
            if pane.generation == generation && !pane.rows.is_empty() {
                return;
            }
            pane.generation = generation;

            let old = std::mem::take(&mut pane.rows);
            let screen_lines = engine.screen_lines();
            pane.rows.reserve(screen_lines);
            let mut old_by_hash: Option<FastMap<u64, Vec<usize>>> = None;
            let mut run_scratch = String::with_capacity(engine.columns());
            // How far the last reused row had moved: after a scroll the next one
            // moved as far, so it is found without a search.
            let mut shift = 0isize;
            for row in 0..screen_lines {
                let cells = &engine.visible_row(row)[..];
                let row_hash = hash_row_cells(cells);
                let same = |at: usize| {
                    old.get(at).is_some_and(|prepared| {
                        prepared.hash == row_hash && prepared.cells == cells
                    })
                };
                let found = [Some(row), row.checked_add_signed(shift)]
                    .into_iter()
                    .flatten()
                    .find(|&at| same(at))
                    .or_else(|| {
                        if old.is_empty() {
                            return None;
                        }
                        let index = old_by_hash.get_or_insert_with(|| {
                            let mut map: FastMap<u64, Vec<usize>> =
                                FastMap::with_capacity_and_hasher(
                                    old.len(),
                                    std::hash::BuildHasherDefault::default(),
                                );
                            for (at, prepared) in old.iter().enumerate() {
                                map.entry(prepared.hash).or_default().push(at);
                            }
                            map
                        });
                        index
                            .get(&row_hash)
                            .and_then(|slots| slots.iter().copied().find(|&at| same(at)))
                    });
                pane.rows.push(match found {
                    Some(at) => {
                        shift = at as isize - row as isize;
                        Arc::clone(&old[at])
                    }
                    None => {
                        self.rows_built += 1;
                        Arc::new(prepare_row_with(
                            &mut layout,
                            &mut self.glyph_galleys,
                            &mut run_scratch,
                            cells,
                            row_hash,
                            palette,
                        ))
                    }
                });
            }
        });
        &self.panes[&id].rows
    }
}

#[derive(Default)]
pub(crate) struct TerminalClickTracker {
    last_press_at: Option<Instant>,
    last_press_pos: Option<egui::Pos2>,
    click_streak: u8,
    drag_selection_type: Option<SelectionType>,
    /// The left button, while it is down in this pane.
    press: Option<Press>,
    /// The cell the program last heard the pointer is on.
    reported_cell: Option<ReportCell>,
    window_focused_at: Option<f64>,
    /// The part of a row a drag past the edge has yet to scroll.
    drag_scroll_carry: f32,
}

/// A cell of the screen as a mouse report names it: column and row from 1.
type ReportCell = (u16, u16);

/// Whose a press of the left button is.
#[derive(Clone, Copy)]
enum Press {
    /// The pane's own: a selection, a link, the keyboard focus.
    Pane { shift: bool },
    /// The program's, which was told of it.
    Program,
    /// Not decided until it is a click or a drag. With Shift the click is the
    /// program's and the drag the pane's; without, the press gives the pane the
    /// keyboard, and only a drag is meant for the program too.
    Undecided { shift: bool, cell: ReportCell },
}

/// One mouse report, in the encoding tmux always reads from its client; the
/// program gets it in the one it asked for.
fn mouse_report(button: u8, (column, row): ReportCell, down: bool) -> String {
    let end = if down { 'M' } else { 'm' };
    format!("\x1b[<{button};{column};{row}{end}")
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

    /// The next press starts no double click.
    #[cfg(test)]
    pub(crate) fn forget_last_press(&mut self) {
        self.last_press_at = None;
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
    /// Every row of the grid, the ones out of sight too.
    pub(crate) grid_rect: egui::Rect,
    /// What of it is in sight.
    pub(crate) shown: egui::Rect,
    pub(crate) scrollbar_rect: Option<egui::Rect>,
    pub(crate) hovered_target: Option<TerminalTargetKind>,
    pub(crate) caret_anchor: Option<egui::Rect>,
    pub(crate) history_size: usize,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
struct CellRunStyle {
    fg: Color32,
    italic: bool,
    underline: bool,
    strikeout: bool,
}

/// A cell's text colour and attributes, and its background if it has one.
fn cell_style(cell: &Cell, palette: &Palette) -> (CellRunStyle, Option<Color32>) {
    let flags = cell.flags;
    let mut fg_color = cell.fg;
    if let (true, Color::Named(named)) = (flags.contains(Flags::BOLD), fg_color) {
        fg_color = Color::Named(named.to_bright());
    }
    let mut fg = resolve_alacritty_color(fg_color, palette, flags.contains(Flags::DIM), true);
    let mut bg = match cell.bg {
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
    let style = CellRunStyle {
        fg,
        italic: flags.contains(Flags::ITALIC),
        underline: flags.intersects(Flags::ALL_UNDERLINES),
        strikeout: flags.contains(Flags::STRIKEOUT),
    };
    (style, bg)
}

/// What to draw for one cell. Conjoining Hangul jamo (NFD, as macOS file names
/// arrive) are composed: egui does not, and would drop all but the first.
fn cell_glyph(cell: &Cell) -> String {
    let mut text = String::from(if cell.c == '\t' { ' ' } else { cell.c });
    for &next in cell.zerowidth().unwrap_or_default() {
        let composed = text.chars().next_back().and_then(|last| {
            let (last, next) = (u32::from(last), u32::from(next));
            match (last, next) {
                (0x1100..=0x1112, 0x1161..=0x1175) => {
                    char::from_u32(0xAC00 + ((last - 0x1100) * 21 + next - 0x1161) * 28)
                }
                (0xAC00..=0xD7A3, 0x11A8..=0x11C2) if (last - 0xAC00) % 28 == 0 => {
                    char::from_u32(last + next - 0x11A7)
                }
                _ => None,
            }
        });
        match composed {
            Some(syllable) => {
                text.pop();
                text.push(syllable);
            }
            None => text.push(next),
        }
    }
    text
}

fn cell_run_text_format(style: CellRunStyle) -> TextFormat {
    let stroke = |on: bool| {
        if on {
            egui::Stroke::new(1.0_f32, style.fg)
        } else {
            egui::Stroke::NONE
        }
    };
    TextFormat {
        font_id: FontId::monospace(MONOSPACE_SIZE),
        color: style.fg,
        italics: style.italic,
        underline: stroke(style.underline),
        strikethrough: stroke(style.strikeout),
        ..Default::default()
    }
}

/// Fast layout for verified printable ASCII or single drawable codepoint text
/// while the caller already holds the fonts lock.
fn layout_ascii_with(
    layout: &mut impl FnMut(LayoutJob) -> Arc<egui::Galley>,
    text: &str,
    style: CellRunStyle,
) -> Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    job.append(text, 0.0, cell_run_text_format(style));
    layout(job)
}

fn layout_terminal_text_with(
    layout: &mut impl FnMut(LayoutJob) -> Arc<egui::Galley>,
    text: &str,
    style: CellRunStyle,
) -> Option<Arc<egui::Galley>> {
    let mut job = LayoutJob::default();
    append_terminal_job_text(&mut job, text, cell_run_text_format(style));
    (!job.sections.is_empty()).then(|| layout(job))
}

fn cached_single_glyph(
    layout: &mut impl FnMut(LayoutJob) -> Arc<egui::Galley>,
    glyph_galleys: &mut FastMap<(u32, CellRunStyle), Arc<egui::Galley>>,
    ch: char,
    style: CellRunStyle,
) -> Option<Arc<egui::Galley>> {
    if !is_drawable_terminal_char(ch) {
        return None;
    }
    let key = (ch as u32, style);
    if let Some(galley) = glyph_galleys.get(&key) {
        return Some(Arc::clone(galley));
    }
    let mut buf = [0u8; 4];
    let text = ch.encode_utf8(&mut buf);
    let galley = layout_ascii_with(layout, text, style);
    if glyph_galleys.len() >= GLYPH_GALLEY_CACHE_LIMIT {
        glyph_galleys.clear();
    }
    glyph_galleys.insert(key, Arc::clone(&galley));
    Some(galley)
}

/// Lays out one row. Printable ASCII of one style stays one galley; every other
/// glyph is placed on its own column, so a fallback font whose advance is not
/// one or two cells cannot shift the rest of the row.
fn prepare_row_with(
    layout: &mut impl FnMut(LayoutJob) -> Arc<egui::Galley>,
    glyph_galleys: &mut FastMap<(u32, CellRunStyle), Arc<egui::Galley>>,
    run: &mut String,
    cells: &[Cell],
    hash: u64,
    palette: &Palette,
) -> PreparedRow {
    let mut backgrounds: Vec<(usize, usize, Color32)> = Vec::new();
    let mut texts = Vec::new();
    run.clear();
    let mut run_col = 0;
    let mut run_style = CellRunStyle::default();
    let flush = |layout: &mut dyn FnMut(LayoutJob) -> Arc<egui::Galley>,
                 texts: &mut Vec<_>,
                 run: &mut String,
                 col: usize,
                 style: CellRunStyle| {
        let drawn = if style.underline || style.strikeout {
            run.as_str()
        } else {
            run.trim_end_matches(' ')
        };
        if !drawn.is_empty() {
            let mut job = LayoutJob::default();
            job.append(drawn, 0.0, cell_run_text_format(style));
            texts.push((col, layout(job)));
        }
        run.clear();
    };

    for (col, cell) in cells.iter().enumerate() {
        let (style, bg) = cell_style(cell, palette);
        if let Some(bg) = bg {
            match backgrounds.last_mut() {
                Some((start, columns, color)) if *color == bg && *start + *columns == col => {
                    *columns += 1;
                }
                _ => backgrounds.push((col, 1, bg)),
            }
        }
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            continue;
        }
        let ch = if cell.c == '\t' { ' ' } else { cell.c };
        let no_zw = cell.zerowidth().is_none_or(<[char]>::is_empty);
        let ascii = (' '..='~').contains(&ch) && no_zw;
        if !ascii {
            flush(layout, &mut texts, run, run_col, run_style);
            if no_zw {
                if let Some(galley) = cached_single_glyph(layout, glyph_galleys, ch, style) {
                    texts.push((col, galley));
                }
            } else {
                let glyph = cell_glyph(cell);
                let mut chars = glyph.chars();
                let single = chars.next().filter(|_| chars.next().is_none());
                if let Some(only) = single {
                    if let Some(galley) = cached_single_glyph(layout, glyph_galleys, only, style) {
                        texts.push((col, galley));
                    }
                } else if let Some(galley) = layout_terminal_text_with(layout, &glyph, style) {
                    texts.push((col, galley));
                }
            }
            continue;
        }
        let decorated = style.underline || style.strikeout;
        let blank = ch == ' ' && !decorated;
        // A plain space looks the same in any undecorated run.
        let joins = !run.is_empty()
            && run_col + run.len() == col
            && (style == run_style || (blank && !run_style.underline && !run_style.strikeout));
        if !joins {
            flush(layout, &mut texts, run, run_col, run_style);
            if blank {
                continue;
            }
            run_col = col;
            run_style = style;
        }
        run.push(ch);
    }
    flush(layout, &mut texts, run, run_col, run_style);

    PreparedRow {
        hash,
        cells: cells.to_vec(),
        backgrounds,
        texts,
        links: hyperlinks_in_cells(cells),
        text: OnceLock::new(),
    }
}

/// The OSC 8 links of a row. Only `http`/`https`, as in `terminal_hyperlinks`:
/// the label is chosen by whatever printed it.
fn hyperlinks_in_cells(cells: &[Cell]) -> Vec<TerminalTarget> {
    let mut links: Vec<TerminalTarget> = Vec::new();
    let mut open: Option<Hyperlink> = None;
    for (col, cell) in cells.iter().enumerate() {
        let link = cell.hyperlink().filter(|link| {
            let uri = link.uri();
            (uri.starts_with("https://") || uri.starts_with("http://"))
                && !uri.chars().any(|ch| ch.is_whitespace() || ch.is_control())
        });
        let continues = match &link {
            Some(link) => open.as_ref() == Some(link),
            None => open.is_some() && cell.flags.contains(Flags::WIDE_CHAR_SPACER),
        };
        if continues {
            if let Some(target) = links.last_mut() {
                target.columns = col + 1 - target.column;
            }
            continue;
        }
        if let Some(link) = &link {
            links.push(TerminalTarget {
                column: col,
                columns: 1,
                kind: TerminalTargetKind::Url(link.uri().to_owned()),
            });
        }
        open = link;
    }
    links
}

/// How far the grid's top is above a pane of `height` that the find bar has
/// made lower. The grid keeps its size, which its program would have to draw
/// again for, and its end stays in sight: that is where a program asks and a
/// person types. Its top does where there is nothing further back to scroll to,
/// and as far as the match that is looked at, or the caret, is up there.
pub(crate) fn rows_behind_find_bar(
    engine: &TerminalEngine,
    search: &TerminalSearchOverlay<'_>,
    height: f32,
    cell_height: f32,
) -> f32 {
    let too_high = (engine.screen_lines() as f32 * cell_height - height).max(0.0);
    let offset = engine.display_offset();
    let top_line = engine.history_size() - offset;
    if offset > 0 && top_line == 0 {
        return 0.0;
    }
    let found = search
        .current
        .and_then(|current| search.matches.get(current))
        .and_then(|found| found.line.checked_sub(top_line));
    // A program that draws a cursor of its own leaves this one anywhere.
    let cursor = engine.renderable_content().cursor;
    let caret = (offset == 0 && cursor.shape != CursorShape::Hidden)
        .then(|| usize::try_from(cursor.point.line.0).ok())
        .flatten();
    // Typing goes to the end, wherever a match was.
    let kept = if engine.follows_caret() && offset == 0 {
        caret
    } else {
        found.or(caret)
    };
    kept.map_or(too_high, |row| too_high.min(row as f32 * cell_height))
}

/// Renders the visible `alacritty_terminal` grid, background runs, selection,
/// search highlights, cursor/preedit, and hovered-row link underlines.
/// `behind_find_bar` is `rows_behind_find_bar`, or nothing without one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_terminal_grid(
    ui: &mut egui::Ui,
    engine: &TerminalEngine,
    viewport: egui::Vec2,
    behind_find_bar: f32,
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
    let (shown, _) = ui.allocate_exact_size(viewport, egui::Sense::hover());
    let painter = ui.painter_at(shown);
    let grid_rect =
        egui::Rect::from_min_max(shown.min - egui::vec2(0.0, behind_find_bar), shown.max);

    let screen_lines = engine.screen_lines();
    let cols = engine.columns();
    let history_size = engine.history_size();
    let display_offset = engine.display_offset();
    let content = engine.renderable_content();
    let rows = cache.rows(ui.ctx(), engine, theme, palette);
    let row_top = |row: usize| grid_rect.top() + row as f32 * cell.y;
    let column_left = |col: usize| grid_rect.left() + col as f32 * cell.x;

    // 1. Background quads.
    for (row_idx, row) in rows.iter().enumerate() {
        for &(col, columns, color) in &row.backgrounds {
            let rect = egui::Rect::from_min_size(
                egui::pos2(column_left(col), row_top(row_idx)),
                egui::vec2(columns as f32 * cell.x, cell.y),
            );
            painter.rect_filled(rect, 0.0, color);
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

    // 4. Text.
    for (row_idx, row) in rows.iter().enumerate() {
        for (col, galley) in &row.texts {
            let pos = egui::pos2(column_left(*col), row_top(row_idx));
            painter.galley(pos, Arc::clone(galley), palette.terminal_fg);
        }
    }

    // 5. Cursor / IME preedit (suppressed on finished/inactive panes).
    let cursor_row_signed = content.cursor.point.line.0 + display_offset as i32;
    let caret_anchor =
        if draw_cursor && cursor_row_signed >= 0 && (cursor_row_signed as usize) < screen_lines {
            let row_idx = cursor_row_signed as usize;
            let col_idx = content.cursor.point.column.0.min(cols.saturating_sub(1));
            let under_cell = rows.get(row_idx).and_then(|row| row.cells.get(col_idx));
            let glyph = under_cell.map(cell_glyph).unwrap_or_default();
            let span_cols = match under_cell {
                Some(cell) if cell.flags.contains(Flags::WIDE_CHAR) => 2,
                _ => 1,
            };
            let caret_rect = egui::Rect::from_min_size(
                egui::pos2(
                    grid_rect.left() + col_idx as f32 * cell.x,
                    grid_rect.top() + row_idx as f32 * cell.y,
                ),
                egui::vec2(span_cols as f32 * cell.x, cell.y),
            )
            .intersect(shown);

            if caret_rect.is_positive() {
                if !preedit.is_empty() {
                    draw_terminal_preedit(ui, shown, caret_rect, preedit, palette);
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
        .filter(|pos| shown.contains(*pos))
        .and_then(|pos| {
            let row_idx = (((pos.y - grid_rect.top()) / cell.y).floor() as isize)
                .clamp(0, screen_lines.saturating_sub(1) as isize)
                as usize;
            let row = rows.get(row_idx)?;
            let row_rect = egui::Rect::from_min_size(
                egui::pos2(grid_rect.left(), row_top(row_idx)),
                egui::vec2(grid_rect.width(), cell.y),
            );
            // OSC 8 links first, as in the captured renderer.
            for link in &row.links {
                let span = egui::Rect::from_min_size(
                    egui::pos2(column_left(link.column), row_rect.top()),
                    egui::vec2(link.columns as f32 * cell.x, cell.y),
                );
                if span.contains(pos) {
                    painter.hline(
                        span.x_range(),
                        span.bottom() - 1.0,
                        egui::Stroke::new(1.0_f32, links.palette.accent_text),
                    );
                    return Some(link.kind.clone());
                }
            }
            if let Some(group) = engine
                .wrapped_row_group(row_idx)
                .filter(|group| group.slices.len() > 1)
            {
                if group.text.is_empty() {
                    return None;
                }
                let mut under_pointer = None;
                for target in terminal_targets(&group.text) {
                    let openable = match &target.kind {
                        TerminalTargetKind::Url(_) => true,
                        TerminalTargetKind::Path { path, .. } => match links.resolved.get(path) {
                            Some(resolved) => resolved.is_some(),
                            None => {
                                if links.unresolved.len() < TERMINAL_PATH_PROBE_LIMIT
                                    && !links.unresolved.iter().any(|seen| seen == path)
                                {
                                    links.unresolved.push(path.clone());
                                    ui.ctx().request_repaint();
                                }
                                false
                            }
                        },
                    };
                    if !openable {
                        continue;
                    }
                    let segments = group.visible_segments(target.column, target.columns);
                    let hit = segments.iter().any(|&(vr, col_start, col_len)| {
                        let span = egui::Rect::from_min_size(
                            egui::pos2(column_left(col_start), row_top(vr)),
                            egui::vec2(col_len as f32 * cell.x, cell.y),
                        );
                        span.contains(pos)
                    });
                    if hit && under_pointer.is_none() {
                        for &(vr, col_start, col_len) in &segments {
                            let span = egui::Rect::from_min_size(
                                egui::pos2(column_left(col_start), row_top(vr)),
                                egui::vec2(col_len as f32 * cell.x, cell.y),
                            );
                            painter.hline(
                                span.x_range(),
                                span.bottom() - 1.0,
                                egui::Stroke::new(1.0_f32, links.palette.accent_text),
                            );
                        }
                        under_pointer = Some(target.kind);
                    }
                }
                return under_pointer;
            }
            let row_text = row.text.get_or_init(|| engine.visible_row_text(row_idx));
            if row_text.is_empty() {
                return None;
            }
            terminal_row_links_at_pointer(ui, hover_pos, row_text, None, row_rect, cell, links)
        });

    // 7. Thin scroll indicator strip when scrollback exists.
    let scrollbar_rect = if history_size > 0 && shown.height() > 24.0 && shown.width() > 24.0 {
        let strip = egui::Rect::from_min_max(
            egui::pos2(shown.right() - SCROLLBAR_STRIP_WIDTH, shown.top() + 2.0),
            egui::pos2(shown.right() - 2.0, shown.bottom() - 2.0),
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
        shown,
        scrollbar_rect,
        hovered_target,
        caret_anchor,
        history_size,
    }
}

/// The cell of the screen under `pos`, or the nearest one when it is outside.
fn report_cell(
    pos: egui::Pos2,
    grid_rect: egui::Rect,
    cell: egui::Vec2,
    engine: &TerminalEngine,
) -> ReportCell {
    let index = |at: f32, size: f32, count: usize| {
        ((at / size).max(0.0) as usize).min(count.saturating_sub(1)) as u16 + 1
    };
    let at = pos - grid_rect.min;
    (
        index(at.x, cell.x, engine.columns()),
        index(at.y, cell.y, engine.screen_lines()),
    )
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
    /// What the program is to be told of the button.
    pub(crate) reports: String,
    /// The same of the pointer alone, with no button held.
    pub(crate) hover: String,
}

/// Passes the left button and the pointer on to a program that `tracks` the
/// mouse, as a native terminal does: a full-screen CLI selects, scrolls and
/// copies by itself, and what a pane of its own could select is one screen
/// (change 403). Returns whose the button is, with nobody's as the pane's.
#[allow(clippy::too_many_arguments)]
fn report_mouse(
    ui: &egui::Ui,
    response: &egui::Response,
    paint: &TerminalGridPaintResult,
    cell: egui::Vec2,
    engine: &mut TerminalEngine,
    tracker: &mut TerminalClickTracker,
    has_focus: bool,
    ignored_overlay_rect: Option<egui::Rect>,
    tracks: bool,
    outcome: &mut TerminalGridInteractionOutcome,
) -> Press {
    let primary = egui::PointerButton::Primary;
    let tracks = tracks && engine.mode().intersects(TermMode::MOUSE_MODE);
    // Scrolled back, the pane shows its own history and not the program.
    let takes_press = tracks && engine.display_offset() == 0;
    let clicked = response.clicked_by(primary);
    let pressed_here =
        clicked || response.is_pointer_button_down_on() || response.drag_stopped_by(primary);
    let on_text = |pos: egui::Pos2| {
        response.rect.contains(pos)
            && ![paint.scrollbar_rect, ignored_overlay_rect]
                .into_iter()
                .flatten()
                .any(|rect| rect.contains(pos))
    };
    let (events, now, window_focused, any_down, primary_down) = ui.input(|input| {
        let relevant = input.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::PointerMoved(_)
                    | egui::Event::PointerButton { .. }
                    | egui::Event::PointerGone
                    | egui::Event::MouseWheel { .. }
                    | egui::Event::WindowFocused(_)
            )
        });
        (
            if relevant {
                input.events.clone()
            } else {
                Vec::new()
            },
            input.time,
            input.focused,
            input.pointer.any_down(),
            input.pointer.primary_down(),
        )
    });
    let reports = &mut outcome.reports;
    let mut owner = tracker.press;
    let mut moved = None;
    for event in &events {
        match *event {
            egui::Event::WindowFocused(true) => tracker.window_focused_at = Some(now),
            egui::Event::PointerMoved(pos) => {
                moved = Some(pos);
                let at = report_cell(pos, paint.grid_rect, cell, engine);
                if matches!(tracker.press, Some(Press::Program))
                    && tracks
                    && tracker.reported_cell != Some(at)
                {
                    reports.push_str(&mouse_report(REPORT_MOTION, at, true));
                    tracker.reported_cell = Some(at);
                }
            }
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers,
            } if pressed_here && on_text(pos) => {
                let at = report_cell(pos, paint.grid_rect, cell, engine);
                let shift = modifiers.shift;
                let only_focuses = !has_focus
                    || tracker
                        .window_focused_at
                        .is_some_and(|at| now - at < WINDOW_CLICK_SECONDS);
                let on_path_link =
                    matches!(paint.hovered_target, Some(TerminalTargetKind::Path { .. }));
                let press = if !takes_press
                    || modifiers.alt
                    || modifiers.command
                    || modifiers.ctrl
                    || (shift && engine.has_selection())
                {
                    Press::Pane { shift }
                } else if shift || only_focuses || on_path_link {
                    Press::Undecided { shift, cell: at }
                } else {
                    engine.clear_selection();
                    reports.push_str(&mouse_report(0, at, true));
                    tracker.reported_cell = Some(at);
                    Press::Program
                };
                tracker.press = Some(press);
                owner = tracker.press;
            }
            egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                pressed: false,
                pos,
                ..
            } => {
                let at = report_cell(pos, paint.grid_rect, cell, engine);
                match tracker.press.take() {
                    Some(Press::Program) => {
                        if tracks && tracker.reported_cell != Some(at) {
                            reports.push_str(&mouse_report(REPORT_MOTION, at, true));
                        }
                        reports.push_str(&mouse_report(0, at, false));
                        tracker.reported_cell = Some(at);
                    }
                    Some(Press::Undecided { shift: true, cell }) if clicked && has_focus => {
                        reports.push_str(&mouse_report(REPORT_SHIFT, cell, true));
                        reports.push_str(&mouse_report(REPORT_SHIFT, cell, false));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    if response.dragged_by(primary) {
        if let Some(Press::Undecided { shift, cell: from }) = tracker.press {
            let press = if shift {
                Press::Pane { shift }
            } else {
                engine.clear_selection();
                outcome.should_focus = true;
                reports.push_str(&mouse_report(0, from, true));
                let at = response
                    .interact_pointer_pos()
                    .map_or(from, |pos| report_cell(pos, paint.grid_rect, cell, engine));
                if at != from {
                    reports.push_str(&mouse_report(REPORT_MOTION, at, true));
                }
                tracker.reported_cell = Some(at);
                Press::Program
            };
            tracker.press = Some(press);
            owner = tracker.press;
        }
    }
    // A release that never came here, as when the pane was out of sight.
    if !primary_down {
        if let (Some(Press::Program), Some(at)) = (tracker.press.take(), tracker.reported_cell) {
            reports.push_str(&mouse_report(0, at, false));
        }
    }

    // Only a program that asked for every motion hears of one with no button.
    if let Some(pos) = moved.filter(|_| {
        takes_press
            && engine.mode().contains(TermMode::MOUSE_MOTION)
            && has_focus
            && window_focused
            && !any_down
            && response.hovered()
    }) {
        let at = report_cell(pos, paint.grid_rect, cell, engine);
        if tracker.reported_cell != Some(at) {
            outcome.hover = mouse_report(REPORT_MOTION + REPORT_NO_BUTTON, at, true);
            tracker.reported_cell = Some(at);
        }
    }
    owner.unwrap_or(Press::Pane { shift: false })
}

/// Scrolls while a drag is held past the first or the last row in sight, faster
/// the further it is, and as fast at any frame rate.
fn scroll_with_drag(
    ui: &egui::Ui,
    pos: egui::Pos2,
    shown: egui::Rect,
    row_height: f32,
    engine: &mut TerminalEngine,
    carry: &mut f32,
) {
    let past = if pos.y < shown.top() {
        shown.top() - pos.y
    } else if pos.y > shown.bottom() {
        shown.bottom() - pos.y
    } else {
        *carry = 0.0;
        return;
    };
    let rows = (past / row_height)
        .abs()
        .ceil()
        .min(DRAG_SCROLL_MAX_ROWS_PAST)
        .copysign(past);
    let elapsed = ui.input(|input| input.stable_dt).min(0.1);
    *carry += rows * DRAG_SCROLL_ROWS_PER_SECOND * elapsed;
    engine.scroll_lines(carry.trunc() as i32);
    *carry = carry.fract();
    let more = if past > 0.0 {
        engine.display_offset() < engine.history_size()
    } else {
        engine.display_offset() > 0
    };
    if more {
        ui.ctx().request_repaint();
    }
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
    program_tracks_mouse: bool,
) -> TerminalGridInteractionOutcome {
    let mut outcome = TerminalGridInteractionOutcome {
        open_target: None,
        open_context_menu: None,
        open_path_menu: None,
        should_focus: false,
        reports: String::new(),
        hover: String::new(),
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

    // What began on the text goes on over the overlay, and ends there.
    let from_text = terminal_response.dragged()
        || terminal_response.drag_stopped()
        || terminal_response.clicked();
    let pointer_on_overlay = ignored_overlay_rect.is_some_and(|overlay| {
        ui.input(|input| {
            let pointer = &input.pointer;
            let on_it = |pos: Option<egui::Pos2>| pos.is_some_and(|pos| overlay.contains(pos));
            on_it(pointer.press_origin()) || (!from_text && on_it(pointer.hover_pos()))
        })
    });

    let press = report_mouse(
        ui,
        terminal_response,
        paint,
        cell,
        engine,
        click_tracker,
        has_focus,
        ignored_overlay_rect,
        program_tracks_mouse,
        &mut outcome,
    );
    let shift = match press {
        Press::Program => {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
            return outcome;
        }
        Press::Pane { shift } | Press::Undecided { shift, .. } => shift,
    };

    if !pointer_on_scrollbar && !pointer_on_overlay {
        if paint.hovered_target.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        } else if terminal_response.hovered() || terminal_response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }

        let dragged = terminal_response.dragged_by(egui::PointerButton::Primary);
        if terminal_response.drag_started_by(egui::PointerButton::Primary)
            || (dragged && click_tracker.drag_selection_type.is_none())
        {
            let start_pos = ui
                .input(|input| input.pointer.press_origin())
                .or_else(|| terminal_response.interact_pointer_pos())
                .unwrap_or(paint.shown.min);
            if paint.scrollbar_rect.is_some_and(|s| s.contains(start_pos)) {
                return outcome;
            }
            let modifiers = egui::Modifiers { shift, ..modifiers };
            let sel_type = click_tracker.selection_type_for_press(start_pos, modifiers);
            click_tracker.drag_selection_type = Some(sel_type);
            click_tracker.drag_scroll_carry = 0.0;
            let (point, side) = pointer_to_grid_point(start_pos, paint.grid_rect, cell, engine);
            // Over a program that has the mouse, Shift is how the pane selects
            // at all, so there a drag with it is always a selection of its own.
            let extended = shift
                && !program_tracks_mouse
                && engine.has_selection()
                && engine.extend_selection(point, side);
            if !extended {
                start_drag_selection(engine, point, side, sel_type, modifiers);
            }
            outcome.should_focus |= !has_focus;
        }

        if dragged {
            if let Some(pos) = terminal_response.interact_pointer_pos() {
                let carry = &mut click_tracker.drag_scroll_carry;
                scroll_with_drag(ui, pos, paint.shown, cell.y, engine, carry);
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
                .unwrap_or(paint.shown.min);
            if has_open_modifier {
                if let Some(kind) = paint.hovered_target.clone() {
                    outcome.open_target = Some(kind);
                    return outcome;
                }
            }
            let plain_click = !has_open_modifier && !shift && !modifiers.ctrl && !modifiers.alt;
            if plain_click {
                if let Some(kind @ TerminalTargetKind::Path { .. }) = paint.hovered_target.clone() {
                    let streak = click_tracker.advance_streak(pos, Instant::now());
                    let is_single = streak == 1
                        && !terminal_response.double_clicked()
                        && !terminal_response.triple_clicked();
                    if is_single {
                        engine.clear_selection();
                        outcome.open_path_menu = Some((kind, pos));
                        outcome.should_focus |= !has_focus;
                        return outcome;
                    }
                    outcome.should_focus |= !has_focus;
                    let (point, side) = pointer_to_grid_point(pos, paint.grid_rect, cell, engine);
                    let ty = if terminal_response.triple_clicked()
                        || click_tracker.click_streak == 3
                    {
                        SelectionType::Lines
                    } else if terminal_response.double_clicked() || click_tracker.click_streak == 2
                    {
                        SelectionType::Semantic
                    } else {
                        SelectionType::Simple
                    };
                    engine.start_selection(point, side, ty);
                    return outcome;
                }
            }
            outcome.should_focus |= !has_open_modifier && !has_focus;
            let (point, side) = pointer_to_grid_point(pos, paint.grid_rect, cell, engine);
            if matches!(press, Press::Undecided { .. }) {
                engine.clear_selection();
            } else if shift {
                if !engine.extend_selection(point, side) {
                    engine.start_pinned_selection(point, side, SelectionType::Simple);
                }
                engine.finish_selection();
            } else {
                match click_tracker.selection_type_for_press(pos, modifiers) {
                    ty @ (SelectionType::Semantic | SelectionType::Lines) => {
                        engine.start_selection(point, side, ty);
                    }
                    // Nothing is selected yet: a Shift+click selects from here.
                    SelectionType::Simple | SelectionType::Block => {
                        engine.start_pinned_selection(point, side, SelectionType::Simple);
                    }
                }
            }
        }

        if terminal_response.secondary_clicked() {
            let pos = ui
                .input(|input| input.pointer.interact_pos())
                .unwrap_or(paint.shown.center());
            if let Some(kind) = paint.hovered_target.clone() {
                outcome.open_path_menu = Some((kind, pos));
            } else {
                outcome.open_context_menu = Some(pos);
            }
        }
    }

    outcome
}
