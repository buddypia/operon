use crate::*;
use alacritty_terminal::event::{Event as TermEvent, EventListener};
use alacritty_terminal::grid::{Dimensions, Row, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Config as TermConfig, RenderableContent, Term, TermMode};
use alacritty_terminal::vte::ansi::{
    Attr, CharsetIndex, ClearMode, Color, CursorShape, CursorStyle, Handler, Hyperlink,
    KeyboardModes, KeyboardModesApplyBehavior, LineClearMode, Mode, ModifyOtherKeys,
    NamedPrivateMode, PrivateMode, Processor, Rgb, ScpCharPath, ScpUpdateMode, StandardCharset,
    TabulationClearMode,
};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug)]
struct TermGridSize {
    cols: usize,
    rows: usize,
}

impl Dimensions for TermGridSize {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.cols
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TermSideEffect {
    PtyWrite(String),
    ClipboardStore(String),
}

#[derive(Clone, Default)]
struct OperonTermListener {
    effects: Arc<Mutex<Vec<TermSideEffect>>>,
}

impl OperonTermListener {
    fn take_effects(&self) -> Vec<TermSideEffect> {
        let mut guard = self
            .effects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::take(&mut *guard)
    }
}

impl EventListener for OperonTermListener {
    fn send_event(&self, event: TermEvent) {
        match event {
            TermEvent::PtyWrite(text) => {
                if let Ok(mut guard) = self.effects.lock() {
                    guard.push(TermSideEffect::PtyWrite(text));
                }
            }
            TermEvent::ClipboardStore(_, text) => {
                if let Ok(mut guard) = self.effects.lock() {
                    guard.push(TermSideEffect::ClipboardStore(text));
                }
            }
            _ => {}
        }
    }
}

fn is_alt_screen_private_mode(mode: PrivateMode) -> bool {
    matches!(
        mode,
        PrivateMode::Named(NamedPrivateMode::SwapScreenAndSetRestoreCursor)
            | PrivateMode::Unknown(47 | 1047)
    )
}

/// Filters `vte::ansi::Handler` events from an outer `tmux attach-session` so
/// tmux's own `\x1b[?1049h` (`smcup`) never puts `alacritty_terminal` into the
/// alternate screen and discards primary scrollback.
struct TmuxAttachFilter<'a, L> {
    term: &'a mut Term<L>,
}

impl<L: EventListener> Handler for TmuxAttachFilter<'_, L> {
    fn set_title(&mut self, title: Option<String>) {
        self.term.set_title(title);
    }

    fn set_cursor_style(&mut self, style: Option<CursorStyle>) {
        self.term.set_cursor_style(style);
    }

    fn set_cursor_shape(&mut self, shape: CursorShape) {
        self.term.set_cursor_shape(shape);
    }

    fn input(&mut self, c: char) {
        self.term.input(c);
    }

    fn goto(&mut self, line: i32, col: usize) {
        self.term.goto(line, col);
    }

    fn goto_line(&mut self, line: i32) {
        self.term.goto_line(line);
    }

    fn goto_col(&mut self, col: usize) {
        self.term.goto_col(col);
    }

    fn insert_blank(&mut self, count: usize) {
        self.term.insert_blank(count);
    }

    fn move_up(&mut self, rows: usize) {
        self.term.move_up(rows);
    }

    fn move_down(&mut self, rows: usize) {
        self.term.move_down(rows);
    }

    fn identify_terminal(&mut self, intermediate: Option<char>) {
        self.term.identify_terminal(intermediate);
    }

    fn device_status(&mut self, arg: usize) {
        self.term.device_status(arg);
    }

    fn move_forward(&mut self, cols: usize) {
        self.term.move_forward(cols);
    }

    fn move_backward(&mut self, cols: usize) {
        self.term.move_backward(cols);
    }

    fn move_down_and_cr(&mut self, rows: usize) {
        self.term.move_down_and_cr(rows);
    }

    fn move_up_and_cr(&mut self, rows: usize) {
        self.term.move_up_and_cr(rows);
    }

    fn put_tab(&mut self, count: u16) {
        self.term.put_tab(count);
    }

    fn backspace(&mut self) {
        self.term.backspace();
    }

    fn carriage_return(&mut self) {
        self.term.carriage_return();
    }

    fn linefeed(&mut self) {
        self.term.linefeed();
    }

    fn bell(&mut self) {
        self.term.bell();
    }

    fn substitute(&mut self) {
        self.term.substitute();
    }

    fn newline(&mut self) {
        self.term.newline();
    }

    fn set_horizontal_tabstop(&mut self) {
        self.term.set_horizontal_tabstop();
    }

    fn scroll_up(&mut self, rows: usize) {
        self.term.scroll_up(rows);
    }

    fn scroll_down(&mut self, rows: usize) {
        self.term.scroll_down(rows);
    }

    fn insert_blank_lines(&mut self, count: usize) {
        self.term.insert_blank_lines(count);
    }

    fn delete_lines(&mut self, count: usize) {
        self.term.delete_lines(count);
    }

    fn erase_chars(&mut self, count: usize) {
        self.term.erase_chars(count);
    }

    fn delete_chars(&mut self, count: usize) {
        self.term.delete_chars(count);
    }

    fn move_backward_tabs(&mut self, count: u16) {
        self.term.move_backward_tabs(count);
    }

    fn move_forward_tabs(&mut self, count: u16) {
        self.term.move_forward_tabs(count);
    }

    fn save_cursor_position(&mut self) {
        self.term.save_cursor_position();
    }

    fn restore_cursor_position(&mut self) {
        self.term.restore_cursor_position();
    }

    fn clear_line(&mut self, mode: LineClearMode) {
        self.term.clear_line(mode);
    }

    fn clear_screen(&mut self, mode: ClearMode) {
        self.term.clear_screen(mode);
    }

    fn clear_tabs(&mut self, mode: TabulationClearMode) {
        self.term.clear_tabs(mode);
    }

    fn set_tabs(&mut self, interval: u16) {
        self.term.set_tabs(interval);
    }

    fn reset_state(&mut self) {
        self.term.reset_state();
    }

    fn reverse_index(&mut self) {
        self.term.reverse_index();
    }

    fn terminal_attribute(&mut self, attr: Attr) {
        self.term.terminal_attribute(attr);
    }

    fn set_mode(&mut self, mode: Mode) {
        self.term.set_mode(mode);
    }

    fn unset_mode(&mut self, mode: Mode) {
        self.term.unset_mode(mode);
    }

    fn report_mode(&mut self, mode: Mode) {
        self.term.report_mode(mode);
    }

    fn set_private_mode(&mut self, mode: PrivateMode) {
        if !is_alt_screen_private_mode(mode) {
            self.term.set_private_mode(mode);
        }
    }

    fn unset_private_mode(&mut self, mode: PrivateMode) {
        if !is_alt_screen_private_mode(mode) {
            self.term.unset_private_mode(mode);
        }
    }

    fn report_private_mode(&mut self, mode: PrivateMode) {
        self.term.report_private_mode(mode);
    }

    fn set_scrolling_region(&mut self, top: usize, bottom: Option<usize>) {
        self.term.set_scrolling_region(top, bottom);
    }

    fn set_keypad_application_mode(&mut self) {
        self.term.set_keypad_application_mode();
    }

    fn unset_keypad_application_mode(&mut self) {
        self.term.unset_keypad_application_mode();
    }

    fn set_active_charset(&mut self, index: CharsetIndex) {
        self.term.set_active_charset(index);
    }

    fn configure_charset(&mut self, index: CharsetIndex, charset: StandardCharset) {
        self.term.configure_charset(index, charset);
    }

    fn set_color(&mut self, index: usize, color: Rgb) {
        self.term.set_color(index, color);
    }

    fn dynamic_color_sequence(&mut self, prefix: String, index: usize, terminator: &str) {
        self.term.dynamic_color_sequence(prefix, index, terminator);
    }

    fn reset_color(&mut self, index: usize) {
        self.term.reset_color(index);
    }

    fn clipboard_store(&mut self, clipboard: u8, base64: &[u8]) {
        self.term.clipboard_store(clipboard, base64);
    }

    fn clipboard_load(&mut self, clipboard: u8, terminator: &str) {
        self.term.clipboard_load(clipboard, terminator);
    }

    fn decaln(&mut self) {
        self.term.decaln();
    }

    fn push_title(&mut self) {
        self.term.push_title();
    }

    fn pop_title(&mut self) {
        self.term.pop_title();
    }

    fn text_area_size_pixels(&mut self) {
        self.term.text_area_size_pixels();
    }

    fn text_area_size_chars(&mut self) {
        self.term.text_area_size_chars();
    }

    fn set_hyperlink(&mut self, hyperlink: Option<Hyperlink>) {
        self.term.set_hyperlink(hyperlink);
    }

    fn report_keyboard_mode(&mut self) {
        self.term.report_keyboard_mode();
    }

    fn push_keyboard_mode(&mut self, mode: KeyboardModes) {
        self.term.push_keyboard_mode(mode);
    }

    fn pop_keyboard_modes(&mut self, to_pop: u16) {
        self.term.pop_keyboard_modes(to_pop);
    }

    fn set_keyboard_mode(&mut self, mode: KeyboardModes, behavior: KeyboardModesApplyBehavior) {
        self.term.set_keyboard_mode(mode, behavior);
    }

    fn set_modify_other_keys(&mut self, mode: ModifyOtherKeys) {
        self.term.set_modify_other_keys(mode);
    }

    fn report_modify_other_keys(&mut self) {
        self.term.report_modify_other_keys();
    }

    fn set_scp(&mut self, char_path: ScpCharPath, update_mode: ScpUpdateMode) {
        self.term.set_scp(char_path, update_mode);
    }
}

/// Core VT terminal state machine wrapping `alacritty_terminal::Term` and
/// `vte::ansi::Processor`.
pub(crate) struct TerminalEngine {
    term: Term<OperonTermListener>,
    listener: OperonTermListener,
    processor: Processor,
    suppress_outer_alt_screen: bool,
    size: (u16, u16),
    pinned: Option<PinnedSelection>,
}

/// A Shift+drag selection: kept through the program's redraws, which would
/// otherwise drop a selection they touch, and copied as it read when the drag
/// ended.
struct PinnedSelection {
    selection: Selection,
    text: Option<String>,
}

impl TerminalEngine {
    pub(crate) fn new(
        cols: u16,
        rows: u16,
        scrollback: usize,
        suppress_outer_alt_screen: bool,
    ) -> Self {
        let cols = cols.max(2);
        let rows = rows.max(1);
        let listener = OperonTermListener::default();
        let config = TermConfig {
            scrolling_history: scrollback,
            ..TermConfig::default()
        };
        let dims = TermGridSize {
            cols: usize::from(cols),
            rows: usize::from(rows),
        };
        let term = Term::new(config, &dims, listener.clone());
        Self {
            term,
            listener,
            processor: Processor::new(),
            suppress_outer_alt_screen,
            size: (cols, rows),
            pinned: None,
        }
    }

    pub(crate) fn feed(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if self.suppress_outer_alt_screen {
            let mut filter = TmuxAttachFilter {
                term: &mut self.term,
            };
            self.processor.advance(&mut filter, bytes);
        } else {
            self.processor.advance(&mut self.term, bytes);
        }
        self.keep_pinned_selection();
    }

    /// Puts a pinned selection back when the output cleared it, and follows it
    /// when the output scrolled it.
    fn keep_pinned_selection(&mut self) {
        let Some(pinned) = self.pinned.as_mut() else {
            return;
        };
        match &self.term.selection {
            Some(selection) => pinned.selection = selection.clone(),
            None => self.term.selection = Some(pinned.selection.clone()),
        }
    }

    pub(crate) fn take_side_effects(&self) -> Vec<TermSideEffect> {
        self.listener.take_effects()
    }

    /// Seeds pre-attach tmux scrollback into `alacritty_terminal`'s history
    /// buffer immediately above row `0` with no blank gap.
    pub(crate) fn seed_scrollback(&mut self, history_ansi: &str) {
        let mut lines: Vec<&str> = history_ansi
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .collect();
        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        if lines.is_empty() {
            return;
        }
        for (idx, line) in lines.iter().enumerate() {
            if idx > 0 {
                self.feed(b"\r\n");
            }
            if !line.is_empty() {
                self.feed(line.as_bytes());
            }
        }
        let used_rows = (self.term.grid().cursor.point.line.0.max(0) as usize + 1)
            .min(usize::from(self.size.1));
        if used_rows > 0 {
            let cmd = format!("\x1b[{used_rows}S\x1b[H\x1b[0m");
            self.feed(cmd.as_bytes());
        }
        let _ = self.take_side_effects();
    }

    /// Feeds a static ANSI snapshot (for finished/inactive panes) and scrolls
    /// to the bottom so the tail of captured output is visible without live PTY.
    pub(crate) fn feed_static_snapshot(&mut self, output: &str) {
        let mut lines: Vec<&str> = output
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .collect();
        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        for (idx, line) in lines.iter().enumerate() {
            if idx > 0 {
                self.feed(b"\r\n");
            }
            if !line.is_empty() {
                self.feed(line.as_bytes());
            }
        }
        self.scroll_to_bottom();
        let _ = self.take_side_effects();
    }

    pub(crate) fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.max(2);
        let rows = rows.max(1);
        if self.size == (cols, rows) {
            return;
        }
        self.size = (cols, rows);
        let dims = TermGridSize {
            cols: usize::from(cols),
            rows: usize::from(rows),
        };
        self.term.resize(dims);
        // A resize that dropped the selection reflowed it: nothing to restore.
        match (&self.term.selection, self.pinned.as_mut()) {
            (Some(selection), Some(pinned)) => pinned.selection = selection.clone(),
            (None, Some(_)) => self.pinned = None,
            _ => {}
        }
    }

    pub(crate) fn grid_dimensions(&self) -> (u16, u16) {
        self.size
    }

    pub(crate) fn apply_parsed_scrollback(
        &mut self,
        cols: u16,
        rows: u16,
        history_rows_newest_first: Vec<Row<Cell>>,
    ) -> bool {
        if self.size != (cols, rows) {
            return false;
        }
        let old_history = self.history_size();
        let saved_display_offset = self.display_offset();
        let saved_cursor = self.term.grid().cursor.clone();
        let saved_saved_cursor = self.term.grid().saved_cursor.clone();
        let viewport_rows: Vec<Row<Cell>> = (0..i32::from(rows))
            .map(|r| self.term.grid()[Line(r)].clone())
            .collect();

        let applied = {
            let grid = self.term.grid_mut();
            grid.clear_history();
            let wanted = history_rows_newest_first
                .len()
                .min(TERMINAL_SCROLLBACK_LINES);
            while grid.history_size() < wanted {
                let before = grid.history_size();
                let step = (wanted - before).min(usize::from(rows));
                if step == 0 {
                    break;
                }
                grid.scroll_up::<Color>(&(Line(0)..Line(i32::from(rows))), step);
                if grid.history_size() == before {
                    break;
                }
            }
            let applied = grid.history_size().min(history_rows_newest_first.len());
            for (idx, row) in history_rows_newest_first
                .into_iter()
                .take(applied)
                .enumerate()
            {
                grid[Line(-((idx + 1) as i32))] = row;
            }
            for (idx, row) in viewport_rows.into_iter().enumerate() {
                grid[Line(idx as i32)] = row;
            }
            grid.cursor = saved_cursor;
            grid.saved_cursor = saved_saved_cursor;
            applied
        };

        if applied < old_history {
            self.clear_selection();
        }
        if saved_display_offset != 0 {
            let delta = applied.saturating_sub(old_history);
            self.scroll_to_offset((saved_display_offset + delta).min(applied));
        }
        true
    }

    pub(crate) fn mode(&self) -> TermMode {
        *self.term.mode()
    }

    pub(crate) fn display_offset(&self) -> usize {
        self.term.grid().display_offset()
    }

    pub(crate) fn history_size(&self) -> usize {
        self.term.grid().history_size()
    }

    pub(crate) fn screen_lines(&self) -> usize {
        self.term.grid().screen_lines()
    }

    pub(crate) fn columns(&self) -> usize {
        self.term.grid().columns()
    }

    pub(crate) fn renderable_content(&self) -> RenderableContent<'_> {
        self.term.renderable_content()
    }

    pub(crate) fn start_selection(&mut self, point: Point, side: Side, ty: SelectionType) {
        let point = self.clamp_point(point);
        self.term.selection = Some(Selection::new(ty, point, side));
        self.pinned = None;
    }

    /// Starts a selection that output does not clear (Shift+drag): it stays
    /// until the next click, selection, or clear.
    pub(crate) fn start_pinned_selection(&mut self, point: Point, side: Side, ty: SelectionType) {
        self.start_selection(point, side, ty);
        self.pinned = self
            .term
            .selection
            .clone()
            .map(|selection| PinnedSelection {
                selection,
                text: None,
            });
    }

    pub(crate) fn update_selection(&mut self, point: Point, side: Side) {
        let point = self.clamp_point(point);
        self.keep_pinned_selection();
        if let Some(selection) = self.term.selection.as_mut() {
            selection.update(point, side);
        }
        if let (Some(pinned), Some(selection)) = (self.pinned.as_mut(), &self.term.selection) {
            pinned.selection = selection.clone();
            pinned.text = None;
        }
    }

    /// Ends a drag: a pinned selection keeps the text it covers now, so a
    /// later redraw under it does not change what is copied.
    pub(crate) fn finish_selection(&mut self) {
        let text = self.live_selected_text();
        if let Some(pinned) = self.pinned.as_mut() {
            pinned.text = text;
        }
    }

    #[cfg(test)]
    pub(crate) fn has_pinned_selection(&self) -> bool {
        self.pinned.is_some()
    }

    pub(crate) fn clear_selection(&mut self) {
        self.term.selection = None;
        self.pinned = None;
    }

    #[cfg(test)]
    pub(crate) fn has_selection(&self) -> bool {
        self.term
            .selection
            .as_ref()
            .is_some_and(|sel| !sel.is_empty())
    }

    pub(crate) fn selected_text(&self) -> Option<String> {
        if let Some(text) = self.pinned.as_ref().and_then(|pinned| pinned.text.clone()) {
            return Some(text).filter(|text| !text.is_empty());
        }
        self.live_selected_text()
    }

    fn live_selected_text(&self) -> Option<String> {
        self.term
            .selection_to_string()
            .filter(|text| !text.is_empty())
    }

    pub(crate) fn scroll_lines(&mut self, delta: i32) {
        if delta == 0 {
            return;
        }
        self.term.scroll_display(Scroll::Delta(delta));
    }

    pub(crate) fn scroll_to_offset(&mut self, target_offset: usize) {
        let clamped = target_offset.min(self.history_size());
        let current = self.display_offset();
        if clamped == current {
            return;
        }
        let delta = clamped as isize - current as isize;
        let delta = delta.clamp(i32::MIN as isize, i32::MAX as isize) as i32;
        self.term.scroll_display(Scroll::Delta(delta));
    }

    pub(crate) fn scroll_to_bottom(&mut self) {
        if self.display_offset() != 0 {
            self.term.scroll_display(Scroll::Bottom);
        }
    }

    /// Scrolls so 0-based `line_idx` (counting from the oldest scrollback row)
    /// appears roughly one-third down the viewport.
    pub(crate) fn scroll_to_absolute_line(&mut self, line_idx: usize) {
        let history = self.history_size() as isize;
        let screen = self.screen_lines() as isize;
        let grid_line = line_idx as isize - history;
        let target_row = screen / 3;
        let offset = (target_row - grid_line).clamp(0, history) as usize;
        self.scroll_to_offset(offset);
    }

    /// Extracts plain text for a single grid `Line` (trailing spaces trimmed).
    pub(crate) fn row_plain_text(&self, grid_line: Line) -> String {
        let grid = self.term.grid();
        if grid_line < grid.topmost_line() || grid_line > grid.bottommost_line() {
            return String::new();
        }
        let row = &grid[grid_line];
        let cols = grid.columns();
        let mut out = String::new();
        for col_idx in 0..cols {
            let cell = &row[Column(col_idx)];
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER)
                || cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            out.push(cell.c);
            if let Some(zw) = cell.zerowidth() {
                for &ch in zw {
                    out.push(ch);
                }
            }
        }
        while out.ends_with(' ') {
            out.pop();
        }
        out
    }

    pub(crate) fn visible_row_text(&self, viewport_row: usize) -> String {
        if viewport_row >= self.screen_lines() {
            return String::new();
        }
        let line = Line(viewport_row as i32 - self.display_offset() as i32);
        self.row_plain_text(line)
    }

    /// Converts screen-relative `(viewport_row, col)` into a grid `Point`
    /// accounting for `display_offset`.
    pub(crate) fn viewport_to_point(&self, viewport_row: usize, col: usize) -> Point {
        let max_row = self.screen_lines().saturating_sub(1);
        let max_col = self.columns().saturating_sub(1);
        let clamped_row = viewport_row.min(max_row);
        let clamped_col = col.min(max_col);
        let line = Line(clamped_row as i32 - self.display_offset() as i32);
        self.clamp_point(Point::new(line, Column(clamped_col)))
    }

    fn clamp_point(&self, point: Point) -> Point {
        let grid = self.term.grid();
        let line = point
            .line
            .clamp(grid.topmost_line(), grid.bottommost_line());
        let col = Column(point.column.0.min(grid.columns().saturating_sub(1)));
        Point::new(line, col)
    }

    fn row_is_empty(&self, grid_line: Line) -> bool {
        let grid = self.term.grid();
        if grid_line < grid.topmost_line() || grid_line > grid.bottommost_line() {
            return true;
        }
        let row = &grid[grid_line];
        let cols = grid.columns();
        for col_idx in 0..cols {
            let cell = &row[Column(col_idx)];
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER)
                || cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            if cell.c != ' ' || cell.zerowidth().is_some_and(|zw| !zw.is_empty()) {
                return false;
            }
        }
        true
    }

    /// Returns the number of lines from oldest scrollback row through the
    /// last non-empty row, matching `plain_lines().len()` without allocation.
    pub(crate) fn content_line_count(&self) -> usize {
        let grid = self.term.grid();
        let start = grid.topmost_line().0;
        let end = grid.bottommost_line().0;
        for raw_line in (start..=end).rev() {
            if !self.row_is_empty(Line(raw_line)) {
                return (raw_line - start + 1) as usize;
            }
        }
        0
    }

    /// Returns all lines from oldest scrollback row through bottom screen row,
    /// trimming trailing completely empty screen rows.
    pub(crate) fn plain_lines(&self) -> Vec<String> {
        let grid = self.term.grid();
        let start = grid.topmost_line().0;
        let end = grid.bottommost_line().0;
        let mut lines = Vec::with_capacity((end - start + 1).max(0) as usize);
        for raw_line in start..=end {
            lines.push(self.row_plain_text(Line(raw_line)));
        }
        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        lines
    }

    pub(crate) fn plain_text(&self) -> String {
        self.plain_lines().join("\n")
    }
}

/// Parses `tmux capture-pane` ANSI scrollback into grid rows ordered newest-first
/// (`Line(-1)` first through `Line(-history_size)` last) outside the live engine lock.
pub(crate) fn parse_scrollback_rows(
    history_ansi: &str,
    cols: u16,
    rows: u16,
    scrollback: usize,
) -> Vec<Row<Cell>> {
    let mut temp = TerminalEngine::new(cols, rows, scrollback, true);
    temp.seed_scrollback(history_ansi);
    (1..=temp.history_size())
        .map(|offset| temp.term.grid()[Line(-(offset as i32))].clone())
        .collect()
}

pub(crate) fn terminal_search_matches_plain(lines: &[String], query: &str) -> Vec<TerminalMatch> {
    if query.is_empty() {
        return Vec::new();
    }
    let needle_bytes = query.as_bytes();
    let needle_len = needle_bytes.len();
    let needle_columns = terminal_display_columns(query);
    let b0 = needle_bytes[0];
    let b0_lower = b0.to_ascii_lowercase();
    let is_ascii_alpha = b0.is_ascii_alphabetic();
    let mut matches = Vec::new();

    for (index, line) in lines.iter().enumerate() {
        let line_bytes = line.as_bytes();
        if line_bytes.len() < needle_len {
            continue;
        }
        let max_start = line_bytes.len() - needle_len;
        let mut pos = 0usize;
        let mut col_cursor = 0usize;
        let mut col_at_cursor = 0usize;

        while pos <= max_start {
            let found_rel = if is_ascii_alpha {
                line_bytes[pos..=max_start]
                    .iter()
                    .position(|&b| (b | 0x20) == b0_lower)
            } else {
                line_bytes[pos..=max_start].iter().position(|&b| b == b0)
            };
            let Some(rel) = found_rel else {
                break;
            };
            let cand = pos + rel;
            if line_bytes[cand..cand + needle_len].eq_ignore_ascii_case(needle_bytes) {
                if cand > col_cursor {
                    col_at_cursor += terminal_display_columns(&line[col_cursor..cand]);
                }
                matches.push(TerminalMatch {
                    line: index,
                    column: col_at_cursor,
                    columns: needle_columns,
                });
                if matches.len() >= TERMINAL_SEARCH_MAX_MATCHES {
                    return matches;
                }
                col_at_cursor += needle_columns;
                pos = cand + needle_len;
                col_cursor = pos;
            } else {
                pos = cand + 1;
            }
        }
    }
    matches
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TerminalVtFrameInput {
    pub(crate) bytes: Vec<u8>,
    pub(crate) preedit_update: TerminalPreeditUpdate,
    pub(crate) copy_requested: bool,
}

fn xterm_modifier_param(modifiers: egui::Modifiers) -> u8 {
    let mut code: u8 = 1;
    if modifiers.shift {
        code += 1;
    }
    if modifiers.alt {
        code += 2;
    }
    if modifiers.ctrl {
        code += 4;
    }
    code
}

fn encode_arrow_or_home_end(suffix: u8, modifiers: egui::Modifiers, app_cursor: bool) -> Vec<u8> {
    let param = xterm_modifier_param(modifiers);
    if param == 1 {
        let prefix = if app_cursor { b'O' } else { b'[' };
        vec![0x1b, prefix, suffix]
    } else {
        format!("\x1b[1;{param}{}", suffix as char).into_bytes()
    }
}

fn encode_tilde_key(num: u8, modifiers: egui::Modifiers) -> Vec<u8> {
    let param = xterm_modifier_param(modifiers);
    if param == 1 {
        format!("\x1b[{num}~").into_bytes()
    } else {
        format!("\x1b[{num};{param}~").into_bytes()
    }
}

fn encode_control_byte(key: egui::Key) -> Option<u8> {
    match key {
        egui::Key::A => Some(0x01),
        egui::Key::B => Some(0x02),
        egui::Key::C => Some(0x03),
        egui::Key::D => Some(0x04),
        egui::Key::E => Some(0x05),
        egui::Key::F => Some(0x06),
        egui::Key::G => Some(0x07),
        egui::Key::H => Some(0x08),
        egui::Key::I => Some(0x09),
        egui::Key::J => Some(0x0a),
        egui::Key::K => Some(0x0b),
        egui::Key::L => Some(0x0c),
        egui::Key::M => Some(0x0d),
        egui::Key::N => Some(0x0e),
        egui::Key::O => Some(0x0f),
        egui::Key::P => Some(0x10),
        egui::Key::Q => Some(0x11),
        egui::Key::R => Some(0x12),
        egui::Key::S => Some(0x13),
        egui::Key::T => Some(0x14),
        egui::Key::U => Some(0x15),
        egui::Key::V => Some(0x16),
        egui::Key::W => Some(0x17),
        egui::Key::X => Some(0x18),
        egui::Key::Y => Some(0x19),
        egui::Key::Z => Some(0x1a),
        egui::Key::Space => Some(0x00),
        egui::Key::OpenBracket => Some(0x1b),
        egui::Key::Backslash => Some(0x1c),
        egui::Key::CloseBracket => Some(0x1d),
        egui::Key::Minus => Some(0x1f),
        _ => None,
    }
}

fn encode_alt_ascii(key: egui::Key, shift: bool) -> Option<u8> {
    let ch = match key {
        egui::Key::A => 'a',
        egui::Key::B => 'b',
        egui::Key::C => 'c',
        egui::Key::D => 'd',
        egui::Key::E => 'e',
        egui::Key::F => 'f',
        egui::Key::G => 'g',
        egui::Key::H => 'h',
        egui::Key::I => 'i',
        egui::Key::J => 'j',
        egui::Key::K => 'k',
        egui::Key::L => 'l',
        egui::Key::M => 'm',
        egui::Key::N => 'n',
        egui::Key::O => 'o',
        egui::Key::P => 'p',
        egui::Key::Q => 'q',
        egui::Key::R => 'r',
        egui::Key::S => 's',
        egui::Key::T => 't',
        egui::Key::U => 'u',
        egui::Key::V => 'v',
        egui::Key::W => 'w',
        egui::Key::X => 'x',
        egui::Key::Y => 'y',
        egui::Key::Z => 'z',
        egui::Key::Num0 => '0',
        egui::Key::Num1 => '1',
        egui::Key::Num2 => '2',
        egui::Key::Num3 => '3',
        egui::Key::Num4 => '4',
        egui::Key::Num5 => '5',
        egui::Key::Num6 => '6',
        egui::Key::Num7 => '7',
        egui::Key::Num8 => '8',
        egui::Key::Num9 => '9',
        egui::Key::Space => ' ',
        egui::Key::Comma => ',',
        egui::Key::Period => '.',
        egui::Key::Slash => '/',
        egui::Key::Minus => '-',
        egui::Key::Equals => '=',
        egui::Key::Semicolon => ';',
        egui::Key::Quote => '\'',
        egui::Key::OpenBracket => '[',
        egui::Key::CloseBracket => ']',
        egui::Key::Backslash => '\\',
        egui::Key::Backtick => '`',
        _ => return None,
    };
    let out = if shift && ch.is_ascii_lowercase() {
        ch.to_ascii_uppercase()
    } else {
        ch
    };
    Some(out as u8)
}

/// Encodes an `egui` key press + modifiers into VT/xterm raw bytes respecting
/// `TermMode::APP_CURSOR` and Change 264 (`Shift+Enter` -> `\n`).
pub(crate) fn encode_terminal_key_bytes(
    key: egui::Key,
    modifiers: egui::Modifiers,
    mode: TermMode,
) -> Option<Vec<u8>> {
    if modifiers.command {
        return None;
    }
    if key == egui::Key::Enter && modifiers.matches_exact(egui::Modifiers::SHIFT) {
        return Some(vec![b'\n']);
    }
    let app_cursor = mode.contains(TermMode::APP_CURSOR);
    match key {
        egui::Key::Enter => Some(vec![b'\r']),
        egui::Key::Backspace => Some(if modifiers.alt {
            vec![0x1b, 0x7f]
        } else {
            vec![0x7f]
        }),
        egui::Key::Tab => Some(if modifiers.shift {
            b"\x1b[Z".to_vec()
        } else {
            vec![b'\t']
        }),
        egui::Key::Escape => Some(vec![0x1b]),
        egui::Key::ArrowUp => Some(encode_arrow_or_home_end(b'A', modifiers, app_cursor)),
        egui::Key::ArrowDown => Some(encode_arrow_or_home_end(b'B', modifiers, app_cursor)),
        egui::Key::ArrowRight => Some(encode_arrow_or_home_end(b'C', modifiers, app_cursor)),
        egui::Key::ArrowLeft => Some(encode_arrow_or_home_end(b'D', modifiers, app_cursor)),
        egui::Key::Home => Some(encode_arrow_or_home_end(b'H', modifiers, app_cursor)),
        egui::Key::End => Some(encode_arrow_or_home_end(b'F', modifiers, app_cursor)),
        egui::Key::Insert => Some(encode_tilde_key(2, modifiers)),
        egui::Key::Delete => Some(encode_tilde_key(3, modifiers)),
        egui::Key::PageUp => Some(encode_tilde_key(5, modifiers)),
        egui::Key::PageDown => Some(encode_tilde_key(6, modifiers)),
        egui::Key::F1 => Some(encode_f1_to_f4(b'P', modifiers)),
        egui::Key::F2 => Some(encode_f1_to_f4(b'Q', modifiers)),
        egui::Key::F3 => Some(encode_f1_to_f4(b'R', modifiers)),
        egui::Key::F4 => Some(encode_f1_to_f4(b'S', modifiers)),
        egui::Key::F5 => Some(encode_tilde_key(15, modifiers)),
        egui::Key::F6 => Some(encode_tilde_key(17, modifiers)),
        egui::Key::F7 => Some(encode_tilde_key(18, modifiers)),
        egui::Key::F8 => Some(encode_tilde_key(19, modifiers)),
        egui::Key::F9 => Some(encode_tilde_key(20, modifiers)),
        egui::Key::F10 => Some(encode_tilde_key(21, modifiers)),
        egui::Key::F11 => Some(encode_tilde_key(23, modifiers)),
        egui::Key::F12 => Some(encode_tilde_key(24, modifiers)),
        _ => {
            if modifiers.ctrl {
                let byte = encode_control_byte(key)?;
                return Some(if modifiers.alt {
                    vec![0x1b, byte]
                } else {
                    vec![byte]
                });
            }
            if modifiers.alt {
                let byte = encode_alt_ascii(key, modifiers.shift)?;
                return Some(vec![0x1b, byte]);
            }
            None
        }
    }
}

fn encode_f1_to_f4(suffix: u8, modifiers: egui::Modifiers) -> Vec<u8> {
    let param = xterm_modifier_param(modifiers);
    if param == 1 {
        vec![0x1b, b'O', suffix]
    } else {
        format!("\x1b[1;{param}{}", suffix as char).into_bytes()
    }
}

/// Encodes pasted text for the PTY, honoring `TermMode::BRACKETED_PASTE` and
/// normalizing line endings to `\r`.
pub(crate) fn encode_terminal_paste_bytes(text: &str, mode: TermMode) -> Vec<u8> {
    if text.is_empty() {
        return Vec::new();
    }
    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
    if mode.contains(TermMode::BRACKETED_PASTE) {
        let sanitized = normalized.replace("\x1b[201~", "");
        let mut out = Vec::with_capacity(sanitized.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(sanitized.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        normalized.into_bytes()
    }
}

/// Collects VT input bytes, IME preedit updates, and copy requests from the
/// current `egui` frame while preserving Change 014's exact IME Enter tracking.
pub(crate) fn terminal_vt_events(
    ctx: &egui::Context,
    is_preediting: bool,
    mode: TermMode,
) -> TerminalVtFrameInput {
    ctx.input(|input| {
        let mut enters_the_ime_owns = input
            .events
            .iter()
            .filter(
                |e| matches!(e, egui::Event::Ime(egui::ImeEvent::Commit(text)) if !text.is_empty()),
            )
            .count();

        let mut preedit_update = TerminalPreeditUpdate::Unchanged;
        for event in &input.events {
            match event {
                egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                    if text.is_empty() {
                        preedit_update = TerminalPreeditUpdate::Clear;
                    } else {
                        preedit_update = TerminalPreeditUpdate::Set(text.clone());
                    }
                }
                egui::Event::Ime(egui::ImeEvent::Commit(_)) => {
                    preedit_update = TerminalPreeditUpdate::Clear;
                }
                _ => {}
            }
        }

        let in_preedit = match &preedit_update {
            TerminalPreeditUpdate::Set(_) => true,
            TerminalPreeditUpdate::Clear => false,
            TerminalPreeditUpdate::Unchanged => is_preediting,
        };

        let mut bytes = Vec::new();
        let mut copy_requested = false;
        for event in &input.events {
            match event {
                egui::Event::Copy => {
                    copy_requested = true;
                }
                egui::Event::Text(text) if !text.is_empty() => {
                    bytes.extend_from_slice(text.as_bytes());
                }
                egui::Event::Paste(text) if !text.is_empty() => {
                    bytes.extend_from_slice(&encode_terminal_paste_bytes(text, mode));
                }
                egui::Event::Ime(egui::ImeEvent::Commit(text)) if !text.is_empty() => {
                    bytes.extend_from_slice(text.as_bytes());
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if enters_the_ime_owns > 0 && *key == egui::Key::Enter {
                        enters_the_ime_owns -= 1;
                        continue;
                    }
                    if in_preedit {
                        match key {
                            egui::Key::Backspace
                            | egui::Key::ArrowDown
                            | egui::Key::ArrowUp
                            | egui::Key::ArrowLeft
                            | egui::Key::ArrowRight
                            | egui::Key::Escape
                            | egui::Key::Enter => continue,
                            _ => {}
                        }
                    }
                    if let Some(encoded) = encode_terminal_key_bytes(*key, *modifiers, mode) {
                        bytes.extend_from_slice(&encoded);
                    }
                }
                _ => {}
            }
        }

        TerminalVtFrameInput {
            bytes,
            preedit_update,
            copy_requested,
        }
    })
}

pub(crate) fn terminal_vt_wheel_bytes(
    mouse: TerminalMouse,
    notches: i32,
    column: u16,
    row: u16,
) -> Vec<u8> {
    let inputs = terminal_wheel_input(mouse, notches, column, row);
    let mut bytes = Vec::new();
    for item in inputs {
        match item {
            TerminalInput::Bytes(raw) => bytes.extend_from_slice(&raw),
            TerminalInput::Key(name) => match name.as_str() {
                "Up" => bytes.extend_from_slice(b"\x1b[A"),
                "Down" => bytes.extend_from_slice(b"\x1b[B"),
                _ => {}
            },
            TerminalInput::Text(text) | TerminalInput::Paste(text) => {
                bytes.extend_from_slice(text.as_bytes());
            }
        }
    }
    bytes
}

#[allow(dead_code)]
fn _keep_color_type_used(_: Color) {}
