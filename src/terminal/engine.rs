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
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// Tells engines apart for a renderer that retains what it drew.
static NEXT_ENGINE_ID: AtomicU64 = AtomicU64::new(0);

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

/// How many rows may scroll off a live screen between two readings of tmux's
/// history before the difference has to be read as a whole.
const UNSYNCED_HISTORY_LINES: usize = 1_000;
/// Enough rows in a row to know a place in the history by.
const LANDMARK_LINES: usize = 24;

/// Core VT terminal state machine wrapping `alacritty_terminal::Term` and
/// `vte::ansi::Processor`.
pub(crate) struct TerminalEngine {
    term: Term<OperonTermListener>,
    listener: OperonTermListener,
    processor: Processor,
    suppress_outer_alt_screen: bool,
    size: (u16, u16),
    pinned: Option<PinnedSelection>,
    id: u64,
    generation: u64,
    history_limit: usize,
    /// Where the history last agreed with tmux's own, until something that
    /// moves rows some other way makes it unknown.
    synced_history: Option<SyncedHistory>,
    follows_caret: bool,
}

/// How many rows of history there were when both sides held the same ones.
#[derive(Clone, Copy)]
struct SyncedHistory {
    theirs: usize,
    ours: usize,
}

/// A selection made with Shift: kept through the program's redraws, which would
/// otherwise drop a selection they touch, and copied as it read when the drag
/// or the click ended. A plain click pins an empty one, for a Shift+click to
/// select from.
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
            id: NEXT_ENGINE_ID.fetch_add(1, Ordering::Relaxed),
            generation: 0,
            history_limit: scrollback,
            synced_history: None,
            follows_caret: false,
        }
    }

    /// The engine of a pane tmux streams to. It has room for more history than
    /// it keeps: a grid at its limit drops a row for every one it gains, and
    /// from then on its size no longer tells how many it gained.
    pub(crate) fn new_live(cols: u16, rows: u16) -> Self {
        Self::new(
            cols,
            rows,
            TERMINAL_SCROLLBACK_LINES + UNSYNCED_HISTORY_LINES,
            true,
        )
    }

    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    /// Changes whenever the visible cells may have. Selection is not content:
    /// it is drawn over the rows.
    pub(crate) fn content_generation(&self) -> u64 {
        self.generation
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
        self.generation += 1;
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

    /// Goes to the next line of what `capture-pane -e` printed. A colour stays
    /// on from one line to the next there until another is named, but a row
    /// that scrolls into view is filled with the background that is on, and the
    /// captured row had none of it past its last character.
    fn end_captured_line(&mut self) {
        let template = &mut self.term.grid_mut().cursor.template;
        let background = std::mem::replace(
            &mut template.bg,
            Color::Named(alacritty_terminal::vte::ansi::NamedColor::Background),
        );
        self.feed(b"\r\n");
        self.term.grid_mut().cursor.template.bg = background;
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
                self.end_captured_line();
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
        // A new width wraps history anew and a new height trades rows with the
        // screen, here and in tmux, each in its own way.
        self.synced_history = None;
        let dims = TermGridSize {
            cols: usize::from(cols),
            rows: usize::from(rows),
        };
        self.term.resize(dims);
        self.generation += 1;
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

    /// Has the next sync replace the whole history.
    pub(crate) fn forget_history_sync(&mut self) {
        self.synced_history = None;
    }

    /// How many rows tmux's history held when this one last agreed with it, and
    /// how many have scrolled off this screen since. `None` when that cannot be
    /// told, and the history has to be replaced as a whole.
    pub(crate) fn history_since_sync(&self) -> Option<(usize, usize)> {
        let synced = self.synced_history?;
        let size = self.history_size();
        if size >= self.history_limit {
            return None;
        }
        Some((synced.theirs, size.checked_sub(synced.ours)?))
    }

    /// Brings the history to what tmux holds when it holds `theirs` rows.
    ///
    /// `newest_first` is the end of tmux's history: every row it gained since
    /// the last sync and some it already had, which must be the ones held here.
    /// They replace whatever scrolled off this screen in the meantime, which is
    /// a drawing of the same rows and not always all of them: tmux skips what
    /// nobody could have read. `false` when the ends do not meet.
    pub(crate) fn extend_history(&mut self, theirs: usize, newest_first: Vec<Row<Cell>>) -> bool {
        let Some((before, collected)) = self.history_since_sync() else {
            return false;
        };
        let columns = self.columns();
        let Some(gained) = theirs
            .checked_sub(before)
            .filter(|gained| *gained <= newest_first.len().min(self.history_kept()))
        else {
            return false;
        };
        let held = self.history_size() - collected;
        let known = &newest_first[gained..];
        let meets = known.len() <= held
            && (!known.is_empty() || before == 0)
            && newest_first.iter().all(|row| row.len() == columns)
            && known.iter().enumerate().all(|(index, row)| {
                same_cells(row, &self.term.grid()[history_line(collected + index)])
            });
        if !meets {
            return false;
        }
        self.move_history(collected, gained);
        self.write_history(newest_first.into_iter().take(gained));
        self.finish_history(theirs);
        true
    }

    /// Replaces the whole history with `newest_first`, read when tmux held
    /// `theirs` rows and this grid was `size`. The screen and the cursor stay,
    /// and so does what is scrolled to and what is selected: how many rows went
    /// by does not tell where that is now, since tmux draws not all of them and
    /// drops the oldest many at a time, so its text is looked for.
    pub(crate) fn replace_history(
        &mut self,
        size: (u16, u16),
        theirs: usize,
        newest_first: Vec<Row<Cell>>,
    ) -> bool {
        if self.size != size {
            return false;
        }
        // With no more rows than tmux has, the ones too many are the oldest: a
        // flood ran past what is kept, and what is being read is still there.
        if self.history_size() <= theirs {
            self.trim_history();
        }
        let wanted = newest_first.len().min(self.history_kept());
        let held = self.history_size();
        let read = self.display_offset().checked_sub(1);
        let read = read.and_then(|line| self.moved_by(line, &newest_first[..wanted]));
        let offset = read.map(|by| self.display_offset().saturating_add_signed(by));
        let selected = self.selection_moved_by(&newest_first[..wanted]);
        let selection = self.term.selection.take();
        let pinned = self.pinned.take();

        self.move_history(held.saturating_sub(wanted), wanted.saturating_sub(held));
        self.write_history(newest_first.into_iter().take(wanted));
        if let Some(offset) = offset {
            self.scroll_to_offset(offset);
        }
        if let Some(by) = selected {
            self.term.selection = selection;
            self.pinned = pinned;
            self.rotate_selections(&(Line(i32::MIN / 2)..Line(0)), by as i32);
        }
        self.finish_history(theirs);
        true
    }

    /// How much further back the text at `index` of the history is in
    /// `newest_first`. `None` when it is not there.
    fn moved_by(&self, index: usize, newest_first: &[Row<Cell>]) -> Option<isize> {
        let held = self.history_size();
        let from = index.min(held.saturating_sub(LANDMARK_LINES));
        let landmark = from..held.min(from + LANDMARK_LINES);
        let is_at = |at: usize| {
            landmark.clone().zip(at..).all(|(ours, theirs)| {
                newest_first
                    .get(theirs)
                    .is_some_and(|row| same_text(row, &self.term.grid()[history_line(ours)]))
            })
        };
        // Whatever is there more than once is most likely where the counts put
        // it.
        let expected = (from + newest_first.len()).saturating_sub(held);
        (0..newest_first.len())
            .flat_map(|away| [expected.checked_sub(away), Some(expected + away)])
            .flatten()
            .find(|at| is_at(*at))
            .map(|at| at as isize - from as isize)
    }

    /// `moved_by` for both ends of the selection. `None` when it would no
    /// longer cover the same text.
    fn selection_moved_by(&self, newest_first: &[Row<Cell>]) -> Option<isize> {
        let pinned = self.pinned.as_ref().map(|pinned| &pinned.selection);
        let selection = self.term.selection.as_ref().or(pinned);
        let range = selection.and_then(|selection| {
            selection.to_range(&self.term).or_else(|| {
                // Nothing is selected yet, but where it starts moves too.
                let mut line = selection.clone();
                line.ty = SelectionType::Lines;
                line.to_range(&self.term)
            })
        });
        let Some(range) = range else {
            return Some(0);
        };
        let mut moves = [range.start.line, range.end.line]
            .into_iter()
            .filter(|line| *line < Line(0))
            .map(|line| self.moved_by((-line.0 - 1) as usize, newest_first));
        let by = moves.next().unwrap_or(Some(0));
        by.filter(|_| moves.all(|other| other == by))
    }

    fn history_kept(&self) -> usize {
        self.history_limit.min(TERMINAL_SCROLLBACK_LINES)
    }

    /// Takes the newest `removed` rows out of history and opens `added` in
    /// their place. The older rows move by the difference, and with them a
    /// selection and the view; the screen does not.
    fn move_history(&mut self, removed: usize, added: usize) {
        let grown = added as i32 - removed as i32;
        if grown == 0 {
            return;
        }
        let limit = self.history_limit;
        let offset = self.display_offset();
        let grid = self.term.grid_mut();
        if grown > 0 {
            // Scrolling a region of no rows at the top moves history and
            // nothing else.
            grid.scroll_up::<Color>(&(Line(0)..Line(0)), grown as usize);
        } else {
            let gone = removed - added;
            let left = grid.history_size() - gone;
            let mut spare = Row::new(grid.columns());
            for index in added..left {
                std::mem::swap(&mut spare, &mut grid[history_line(index + gone)]);
                std::mem::swap(&mut spare, &mut grid[history_line(index)]);
            }
            grid.update_history(left);
            grid.update_history(limit);
            if offset != 0 {
                self.scroll_to_offset(offset.saturating_sub(gone).max(1));
            }
        }
        self.rotate_selections(&(Line(i32::MIN / 2)..Line(-(removed as i32))), grown);
    }

    /// Moves what is selected in `lines` back by `rows`.
    fn rotate_selections(&mut self, lines: &std::ops::Range<Line>, rows: i32) {
        let moved = |selection: Selection, term: &Term<OperonTermListener>| {
            selection.rotate(term.grid(), lines, rows)
        };
        self.term.selection = self
            .term
            .selection
            .take()
            .and_then(|selection| moved(selection, &self.term));
        self.pinned = self.pinned.take().and_then(|pinned| {
            Some(PinnedSelection {
                selection: moved(pinned.selection, &self.term)?,
                text: pinned.text,
            })
        });
    }

    fn write_history(&mut self, newest_first: impl Iterator<Item = Row<Cell>>) {
        let grid = self.term.grid_mut();
        for (index, row) in newest_first.enumerate() {
            grid[history_line(index)] = row;
        }
    }

    /// Lets go of the oldest rows past the ones that are kept.
    fn trim_history(&mut self) {
        let kept = self.history_kept();
        if self.history_size() > kept {
            let limit = self.history_limit;
            let grid = self.term.grid_mut();
            grid.update_history(kept);
            grid.update_history(limit);
        }
    }

    fn finish_history(&mut self, theirs: usize) {
        // The rows were written straight into the grid, past `feed`.
        self.generation += 1;
        self.trim_history();
        self.synced_history = Some(SyncedHistory {
            theirs,
            ours: self.history_size(),
        });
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

    /// Takes the selection to `point`, as Shift+click does in a native
    /// terminal: past either end that end moves and the other stays, and within
    /// it the end that was dragged moves. It is pinned from here on. `false`
    /// when there is nothing to extend, not even the place of a click.
    pub(crate) fn extend_selection(&mut self, point: Point, side: Side) -> bool {
        let point = self.clamp_point(point);
        self.keep_pinned_selection();
        let Some(mut selection) = self.term.selection.take() else {
            return false;
        };
        let range = selection.to_range(&self.term);
        if let Some(range) = range.filter(|range| !range.is_block) {
            if point < range.start {
                selection = Selection::new(selection.ty, range.end, Side::Right);
            } else if point > range.end {
                selection = Selection::new(selection.ty, range.start, Side::Left);
            }
        }
        selection.update(point, side);
        self.term.selection = Some(selection.clone());
        self.pinned = Some(PinnedSelection {
            selection,
            text: None,
        });
        true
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
        self.scroll_display(Scroll::Delta(delta));
    }

    fn scroll_display(&mut self, scroll: Scroll) {
        let before = self.display_offset();
        self.term.scroll_display(scroll);
        if self.display_offset() != before {
            self.generation += 1;
        }
    }

    pub(crate) fn scroll_to_offset(&mut self, target_offset: usize) {
        let clamped = target_offset.min(self.history_size());
        let current = self.display_offset();
        if clamped == current {
            return;
        }
        let delta = clamped as isize - current as isize;
        let delta = delta.clamp(i32::MIN as isize, i32::MAX as isize) as i32;
        self.scroll_display(Scroll::Delta(delta));
    }

    pub(crate) fn scroll_to_bottom(&mut self) {
        self.follows_caret = true;
        if self.display_offset() != 0 {
            self.scroll_display(Scroll::Bottom);
        }
    }

    /// Whether the person went to the last line, as typing does, since they last
    /// went to a line of their own choice.
    pub(crate) fn follows_caret(&self) -> bool {
        self.follows_caret
    }

    /// Scrolls so 0-based `line_idx` (counting from the oldest scrollback row)
    /// appears roughly one-third down the viewport.
    pub(crate) fn scroll_to_absolute_line(&mut self, line_idx: usize) {
        self.follows_caret = false;
        let history = self.history_size() as isize;
        let screen = self.screen_lines() as isize;
        let grid_line = line_idx as isize - history;
        let target_row = screen / 3;
        let offset = (target_row - grid_line).clamp(0, history) as usize;
        self.scroll_to_offset(offset);
    }

    /// Extracts plain text for a single grid `Line` (trailing spaces trimmed)
    /// into a reusable `out` buffer so callers scanning scrollback do not
    /// allocate one `String` per row.
    fn row_plain_text_into(&self, grid_line: Line, out: &mut String) {
        out.clear();
        let grid = self.term.grid();
        if grid_line < grid.topmost_line() || grid_line > grid.bottommost_line() {
            return;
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
            out.push(cell.c);
            if let Some(zw) = cell.zerowidth() {
                for &ch in zw {
                    out.push(ch);
                }
            }
        }
        let trimmed_len = out.trim_end_matches(' ').len();
        out.truncate(trimmed_len);
    }

    /// Extracts plain text for a single grid `Line` (trailing spaces trimmed).
    pub(crate) fn row_plain_text(&self, grid_line: Line) -> String {
        let mut out = String::new();
        self.row_plain_text_into(grid_line, &mut out);
        out
    }

    /// Searches all scrollback and screen rows using a single scratch buffer
    /// (zero per-row `String` allocations), producing the exact same matches as
    /// `terminal_search_matches_plain(&self.plain_lines(), query)`.
    pub(crate) fn search_matches(&self, query: &str) -> Vec<TerminalMatch> {
        let Some(needle) = PreparedTerminalNeedle::new(query) else {
            return Vec::new();
        };
        let grid = self.term.grid();
        let start = grid.topmost_line().0;
        let end = grid.bottommost_line().0;
        let mut scratch = String::with_capacity(grid.columns());
        let mut matches = Vec::new();
        for (line_idx, raw_line) in (start..=end).enumerate() {
            self.row_plain_text_into(Line(raw_line), &mut scratch);
            if scratch.is_empty() {
                continue;
            }
            if needle.search_line(line_idx, &scratch, &mut matches) {
                break;
            }
        }
        matches
    }

    /// What the program shows now, however far the reader has scrolled.
    pub(crate) fn jump_screen(&self) -> JumpScreen {
        let rows = (0..self.screen_lines()).map(|row| {
            let mut shown = JumpRow::default();
            let cells = &self.term.grid()[Line(row as i32)];
            for column in 0..self.columns() {
                let cell = &cells[Column(column)];
                let spacers = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
                if cell.flags.intersects(spacers) {
                    continue;
                }
                for char in std::iter::once(&cell.c).chain(cell.zerowidth().into_iter().flatten()) {
                    shown.text.push(*char);
                    shown.columns.push(column as u16);
                }
            }
            shown.text.truncate(shown.text.trim_end().len());
            shown
        });
        JumpScreen {
            rows: rows.collect(),
            width: self.size.0,
        }
    }

    /// The cells of one row of the viewport, `viewport_row < screen_lines()`.
    pub(crate) fn visible_row(&self, viewport_row: usize) -> &Row<Cell> {
        &self.term.grid()[Line(viewport_row as i32 - self.display_offset() as i32)]
    }

    pub(crate) fn visible_row_text(&self, viewport_row: usize) -> String {
        if viewport_row >= self.screen_lines() {
            return String::new();
        }
        let line = Line(viewport_row as i32 - self.display_offset() as i32);
        self.row_plain_text(line)
    }

    /// Reconstructs the logical line containing `viewport_row` across soft-wrapped
    /// (`Flags::WRAPLINE`) rows (bounded to ±8 rows), preserving wrapped row widths
    /// and mapping logical column spans back to per-row visible segments.
    pub(crate) fn wrapped_row_group(&self, viewport_row: usize) -> Option<WrappedRowGroup> {
        let screen_lines = self.screen_lines();
        let cols = self.columns();
        if viewport_row >= screen_lines || cols == 0 {
            return None;
        }
        let grid = self.term.grid();
        let display_offset = self.display_offset() as i32;
        let center_line = Line(viewport_row as i32 - display_offset);
        if center_line < grid.topmost_line() || center_line > grid.bottommost_line() {
            return None;
        }

        const MAX_WRAP_EXTENSION: usize = 8;
        let mut start_line = center_line;
        let mut back = 0usize;
        while back < MAX_WRAP_EXTENSION && start_line > grid.topmost_line() {
            let prev = Line(start_line.0 - 1);
            if !grid[prev][Column(cols - 1)].flags.contains(Flags::WRAPLINE) {
                break;
            }
            start_line = prev;
            back += 1;
        }

        let mut end_line = center_line;
        let mut forward = 0usize;
        while forward < MAX_WRAP_EXTENSION
            && end_line < grid.bottommost_line()
            && grid[end_line][Column(cols - 1)]
                .flags
                .contains(Flags::WRAPLINE)
        {
            end_line = Line(end_line.0 + 1);
            forward += 1;
        }

        let mut text = String::new();
        let mut slices = Vec::with_capacity((end_line.0 - start_line.0 + 1) as usize);
        let mut logical_col = 0usize;
        let mut row_buf = String::with_capacity(cols);

        for raw_line in start_line.0..=end_line.0 {
            let grid_line = Line(raw_line);
            let row = &grid[grid_line];
            let wrapped =
                raw_line < end_line.0 && row[Column(cols - 1)].flags.contains(Flags::WRAPLINE);
            row_buf.clear();
            for col_idx in 0..cols {
                let cell = &row[Column(col_idx)];
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER)
                    || cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                row_buf.push(cell.c);
                if let Some(zw) = cell.zerowidth() {
                    for &ch in zw {
                        row_buf.push(ch);
                    }
                }
            }
            let row_cols = if wrapped {
                if row[Column(cols - 1)]
                    .flags
                    .contains(Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    cols.saturating_sub(1)
                } else {
                    cols
                }
            } else {
                let trimmed_len = row_buf.trim_end_matches(' ').len();
                row_buf.truncate(trimmed_len);
                terminal_display_columns(&row_buf)
            };
            text.push_str(&row_buf);
            let vr_signed = raw_line + display_offset;
            let vr = (vr_signed >= 0 && (vr_signed as usize) < screen_lines)
                .then_some(vr_signed as usize);
            slices.push(WrappedRowSlice {
                viewport_row: vr,
                logical_col_start: logical_col,
                logical_col_end: logical_col + row_cols,
            });
            logical_col += row_cols;
        }

        Some(WrappedRowGroup { text, slices })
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
    pub(crate) fn for_each_plain_line(&self, mut visit: impl FnMut(&str)) {
        let grid = self.term.grid();
        let start = grid.topmost_line().0;
        let end = grid.bottommost_line().0;
        let mut buf = String::new();
        for raw_line in start..=end {
            buf.clear();
            let row = &grid[Line(raw_line)];
            let max_col = row.len();
            let mut last_non_ws = 0usize;
            for col in 0..max_col {
                let cell = &row[Column(col)];
                let ch = cell.c;
                if ch == '\0' {
                    buf.push(' ');
                } else {
                    buf.push(ch);
                }
                if let Some(zero_width) = cell.zerowidth() {
                    for zw in zero_width {
                        buf.push(*zw);
                    }
                }
                if !cell.flags.contains(Flags::WIDE_CHAR_SPACER) && ch != ' ' && ch != '\0' {
                    last_non_ws = buf.len();
                }
            }
            buf.truncate(last_non_ws);
            visit(&buf);
        }
    }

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

/// The row `index` rows above the newest one in history.
fn history_line(index: usize) -> Line {
    Line(-(index as i32) - 1)
}

/// One row's contribution to a soft-wrapped logical line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrappedRowSlice {
    pub(crate) viewport_row: Option<usize>,
    pub(crate) logical_col_start: usize,
    pub(crate) logical_col_end: usize,
}

/// A logical line reconstructed across soft-wrapped (`Flags::WRAPLINE`) terminal rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrappedRowGroup {
    pub(crate) text: String,
    pub(crate) slices: Vec<WrappedRowSlice>,
}

impl WrappedRowGroup {
    /// Maps a logical `(logical_col, logical_cols)` target span in `self.text` back
    /// to visible `(viewport_row, row_col_start, row_col_len)` segments.
    pub(crate) fn visible_segments(
        &self,
        logical_col: usize,
        logical_cols: usize,
    ) -> Vec<(usize, usize, usize)> {
        let target_start = logical_col;
        let target_end = logical_col.saturating_add(logical_cols);
        if target_end <= target_start {
            return Vec::new();
        }
        let mut out = Vec::new();
        for slice in &self.slices {
            let Some(vr) = slice.viewport_row else {
                continue;
            };
            let seg_start = target_start.max(slice.logical_col_start);
            let seg_end = target_end.min(slice.logical_col_end);
            if seg_end > seg_start {
                out.push((vr, seg_start - slice.logical_col_start, seg_end - seg_start));
            }
        }
        out
    }
}

/// Whether two rows read the same, whichever of the two ways to print them tmux
/// took: in a capture a tab is one, on a screen it is spaces.
fn same_text(one: &Row<Cell>, other: &Row<Cell>) -> bool {
    let shown = |cell: &Cell| if cell.c == '\t' { ' ' } else { cell.c };
    one.len() == other.len()
        && one
            .into_iter()
            .zip(other)
            .all(|(one, other)| shown(one) == shown(other))
}

/// Whether two rows show the same thing. A hyperlink is left out: each reading
/// numbers the ones without a name anew.
fn same_cells(one: &Row<Cell>, other: &Row<Cell>) -> bool {
    one.len() == other.len()
        && one.into_iter().zip(other).all(|(one, other)| {
            one.c == other.c
                && one.fg == other.fg
                && one.bg == other.bg
                && one.flags == other.flags
                && one.zerowidth() == other.zerowidth()
        })
}

/// Reads what `tmux capture-pane -e` printed of its history into one grid row
/// per line, newest first, away from the live engine's lock.
pub(crate) fn parse_history_rows(history_ansi: &str, cols: u16) -> Vec<Row<Cell>> {
    let Some(history) = history_ansi.strip_suffix('\n') else {
        return Vec::new();
    };
    // On a screen of one row, ending a line is what puts it into history.
    let lines = history.split('\n').count();
    let mut engine = TerminalEngine::new(cols, 1, lines, true);
    for line in history.split('\n') {
        engine.feed(line.as_bytes());
        engine.end_captured_line();
    }
    let columns = engine.columns();
    let read = engine.history_size();
    let grid = engine.term.grid_mut();
    (0..read)
        .map(|index| std::mem::replace(&mut grid[history_line(index)], Row::new(columns)))
        .collect()
}

#[cfg(test)]
pub(crate) fn terminal_search_matches_plain(lines: &[String], query: &str) -> Vec<TerminalMatch> {
    search_terminal_lines(lines.iter().map(String::as_str), query)
}

/// What a person puts into a live pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Typed {
    Keys(Vec<u8>),
    /// Encoded when it is written: right after a pane opened, how its program
    /// wants a paste is not known yet.
    Paste(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TerminalVtFrameInput {
    pub(crate) typed: Vec<Typed>,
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
        egui::Key::Minus | egui::Key::Slash => Some(0x1f),
        // The digits stand in for the control codes with no letter, as on a
        // VT220.
        egui::Key::Num2 => Some(0x00),
        egui::Key::Num3 => Some(0x1b),
        egui::Key::Num4 => Some(0x1c),
        egui::Key::Num5 => Some(0x1d),
        egui::Key::Num6 => Some(0x1e),
        egui::Key::Num7 => Some(0x1f),
        egui::Key::Num8 => Some(0x7f),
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
///
/// The reader is always a tmux client, which turns each key into what the
/// program in the pane asked for. A key that is a prefix of others is written
/// in the form that is not: after a bare ESC tmux waits for the rest of a
/// sequence, for half a second when the terminal did not answer all it asked,
/// and reads whatever follows as Meta (change 381).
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
        // ⌥Enter is a newline chord in agent CLIs, not a submit.
        egui::Key::Enter if modifiers.alt => Some(vec![0x1b, b'\r']),
        egui::Key::Enter if modifiers.ctrl => Some(encode_csi_u(13, modifiers)),
        egui::Key::Enter => Some(vec![b'\r']),
        egui::Key::Backspace => Some(if modifiers.alt {
            vec![0x1b, 0x7f]
        } else {
            vec![0x7f]
        }),
        egui::Key::Tab => Some(if modifiers.shift {
            b"\x1b[Z".to_vec()
        } else if modifiers.alt {
            vec![0x1b, b'\t']
        } else {
            vec![b'\t']
        }),
        // tmux drops Ctrl+Esc and doubles Alt+Esc for a program that did not
        // ask for extended keys, so a held modifier is left out, as before.
        egui::Key::Escape => Some(encode_csi_u(27, egui::Modifiers::NONE)),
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
                return Some(match encode_control_byte(key)? {
                    byte if modifiers.alt => vec![0x1b, byte],
                    // Ctrl+[ and Ctrl+3 are Esc by another name.
                    0x1b => encode_csi_u(27, egui::Modifiers::NONE),
                    byte => vec![byte],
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

/// The form that names a key by its code point and leaves nothing to guess.
fn encode_csi_u(code: u8, modifiers: egui::Modifiers) -> Vec<u8> {
    format!("\x1b[{code};{}u", xterm_modifier_param(modifiers)).into_bytes()
}

fn encode_f1_to_f4(suffix: u8, modifiers: egui::Modifiers) -> Vec<u8> {
    let param = xterm_modifier_param(modifiers);
    if param == 1 {
        vec![0x1b, b'O', suffix]
    } else {
        format!("\x1b[1;{param}{}", suffix as char).into_bytes()
    }
}

const PASTE_END: &str = "\x1b[201~";

/// Pasted text with no end-of-paste sequence in it, in either form of CSI. One
/// pass that looks back at what it has kept, so removing one sequence cannot
/// join the pieces of another.
pub(crate) fn strip_paste_end(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        out.push(character);
        if character == '~' {
            for end in [PASTE_END, "\u{9b}201~"] {
                if out.ends_with(end) {
                    out.truncate(out.len() - end.len());
                }
            }
        }
    }
    out
}

/// Encodes pasted text for the PTY, honoring `TermMode::BRACKETED_PASTE` and
/// normalizing line endings to `\r`.
pub(crate) fn encode_terminal_paste_bytes(text: &str, mode: TermMode) -> Vec<u8> {
    if text.is_empty() {
        return Vec::new();
    }
    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
    if mode.contains(TermMode::BRACKETED_PASTE) {
        let sanitized = strip_paste_end(&normalized);
        let mut out = Vec::with_capacity(sanitized.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(sanitized.as_bytes());
        out.extend_from_slice(PASTE_END.as_bytes());
        out
    } else {
        normalized.into_bytes()
    }
}

/// What a tmux prefix key sends, by the name tmux gives it. `None` for one no
/// program reads as typed, such as a function key.
pub(crate) fn tmux_prefix_bytes(name: &str) -> Option<Vec<u8>> {
    if let Some(key) = name.strip_prefix("M-") {
        let mut bytes = vec![0x1b];
        bytes.extend(tmux_prefix_bytes(key)?);
        return Some(bytes);
    }
    if let Some(key) = name.strip_prefix("C-") {
        return match key.as_bytes() {
            b"Space" => Some(vec![0]),
            [b'/'] => Some(vec![0x1f]),
            [letter @ (b'@'..=b'_' | b'a'..=b'z')] => Some(vec![letter & 0x1f]),
            _ => None,
        };
    }
    if name == "Space" {
        return Some(b" ".to_vec());
    }
    let mut characters = name.chars();
    let only = characters.next().filter(|_| characters.next().is_none())?;
    Some(only.to_string().into_bytes())
}

/// Collects VT input bytes, IME preedit updates, and copy requests from the
/// current `egui` frame (see `terminal_strokes`).
///
/// `prefixes` are the keys the tmux client between here and the program keeps
/// for itself, each with what has it pass the key on.
pub(crate) fn terminal_vt_events(
    ctx: &egui::Context,
    is_preediting: bool,
    mode: TermMode,
    prefixes: &[(Vec<u8>, Vec<u8>)],
) -> TerminalVtFrameInput {
    let type_key = |bytes: &mut Vec<u8>, typed: &[u8]| {
        let prefix = prefixes.iter().find(|(prefix, _)| prefix == typed);
        bytes.extend_from_slice(prefix.map_or(typed, |(_, passed_on)| passed_on));
    };
    ctx.input(|input| {
        let (strokes, preedit_update) = terminal_strokes(&input.events, is_preediting);
        let mut typed = Vec::new();
        let mut bytes = Vec::new();
        let mut copy_requested = false;
        for stroke in strokes {
            match stroke {
                TerminalStroke::Copy => copy_requested = true,
                TerminalStroke::Text(text) => {
                    let mut buffer = [0; 4];
                    for character in text.chars() {
                        type_key(&mut bytes, character.encode_utf8(&mut buffer).as_bytes());
                    }
                }
                TerminalStroke::Paste(text) => {
                    typed.push(Typed::Keys(std::mem::take(&mut bytes)));
                    typed.push(Typed::Paste(text.to_owned()));
                }
                TerminalStroke::Key(key, modifiers) => {
                    if let Some(encoded) = encode_terminal_key_bytes(key, modifiers, mode) {
                        type_key(&mut bytes, &encoded);
                    }
                }
            }
        }
        typed.push(Typed::Keys(bytes));
        typed.retain(|typed| *typed != Typed::Keys(Vec::new()));
        TerminalVtFrameInput {
            typed,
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
