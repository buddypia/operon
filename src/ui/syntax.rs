use crate::*;
use std::{
    cell::RefCell,
    fmt::Write as _,
    hash::{Hash, Hasher},
    str::FromStr,
    sync::OnceLock,
};
use syntect::{
    highlighting::{
        Color as SyntectColor, FontStyle, Highlighter, ScopeSelectors, StyleModifier, Theme,
        ThemeItem, ThemeSettings,
    },
    parsing::{ParseState, Scope, ScopeStack, ScopeStackOp, SyntaxReference, SyntaxSet},
    util::LinesWithEndings,
};

/// The one active editor gets one bounded cache. It is deliberately not a
/// cache per tab: every open document may be 128 KiB, while only the front tab
/// is laid out each frame. Switching tabs costs one grammar pass; an unchanged
/// frame costs none.
#[derive(Default)]
pub(crate) struct EditorTextLayoutCache {
    key: Option<EditorTextLayoutKey>,
    layout: CachedEditorTextLayout,
    /// The read-only viewer's chunks. Kept here so the workspace's per-group
    /// loan of this cache loans the viewer's with it.
    pub(crate) viewer: ViewerLayoutCache,
    builds: usize,
    galley_builds: usize,
    galley_hits: usize,
}

#[derive(Default)]
pub(crate) struct CachedEditorTextLayout {
    pub(crate) syntax: LayoutJob,
    pub(crate) line_count: usize,
    pub(crate) widest_line: usize,
    pub(crate) line_numbers: String,
    syntax_galley: Option<(u32, u32, Arc<egui::Galley>)>,
    gutter_galley: Option<(u32, Color32, Arc<egui::Galley>)>,
}

#[derive(Clone, PartialEq, Eq)]
struct EditorTextLayoutKey {
    text: String,
    language: EditorLanguage,
    colours: SyntaxColours,
}

/// The roles the syntax theme reads, as a cache key. Shared with the rendered
/// Markdown cache next door rather than written out twice: both caches have to
/// rebuild when the theme changes, and two lists of roles would be two lists to
/// keep in step.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SyntaxColours {
    text: Color32,
    text_strong: Color32,
    text_muted: Color32,
    text_faint: Color32,
    accent_text: Color32,
    accent_soft: Color32,
    code_bg: Color32,
    link: Color32,
    info: Color32,
    success: Color32,
    warning: Color32,
    sand: Color32,
}

impl From<&Palette> for SyntaxColours {
    fn from(palette: &Palette) -> Self {
        Self {
            text: palette.text,
            text_strong: palette.text_strong,
            text_muted: palette.text_muted,
            text_faint: palette.text_faint,
            accent_text: palette.accent_text,
            accent_soft: palette.accent_soft,
            code_bg: palette.code_bg,
            link: palette.link,
            info: palette.info,
            success: palette.success,
            warning: palette.warning,
            sand: palette.sand,
        }
    }
}

impl EditorTextLayoutCache {
    /// Return a cached shaped `Arc<egui::Galley>` for `(text, language, palette)`
    /// at `(pixels_per_point, wrap_width)`, shaping once on miss.
    pub(crate) fn galley_for(
        &mut self,
        ui: &egui::Ui,
        text: &str,
        language: EditorLanguage,
        palette: &Palette,
        wrap_width: f32,
    ) -> Arc<egui::Galley> {
        let ppp_bits = ui.ctx().pixels_per_point().to_bits();
        let width_bits = wrap_width.to_bits();
        let _ = self.layout_for(text, language, palette);
        if let Some((cached_ppp, cached_width, galley)) = &self.layout.syntax_galley {
            if *cached_ppp == ppp_bits && *cached_width == width_bits {
                self.galley_hits += 1;
                return Arc::clone(galley);
            }
        }
        let mut job = self.layout.syntax.clone();
        job.wrap.max_width = wrap_width;
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        self.layout.syntax_galley = Some((ppp_bits, width_bits, Arc::clone(&galley)));
        self.galley_builds += 1;
        galley
    }

    pub(crate) fn gutter_galley_for(
        &mut self,
        ui: &egui::Ui,
        palette: &Palette,
    ) -> Arc<egui::Galley> {
        let ppp_bits = ui.ctx().pixels_per_point().to_bits();
        let colour = palette.text_muted;
        if let Some((cached_ppp, cached_colour, galley)) = &self.layout.gutter_galley {
            if *cached_ppp == ppp_bits && *cached_colour == colour {
                return Arc::clone(galley);
            }
        }
        let mut job = LayoutJob::default();
        job.append(
            &self.layout.line_numbers,
            0.0,
            egui::TextFormat::simple(egui::FontId::monospace(MONOSPACE_SIZE), colour),
        );
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        self.layout.gutter_galley = Some((ppp_bits, colour, Arc::clone(&galley)));
        galley
    }

    #[cfg(test)]
    pub(crate) fn galley_builds(&self) -> usize {
        self.galley_builds
    }

    #[cfg(test)]
    pub(crate) fn galley_hits(&self) -> usize {
        self.galley_hits
    }

    pub(crate) fn layout_for(
        &mut self,
        text: &str,
        language: EditorLanguage,
        palette: &Palette,
    ) -> &CachedEditorTextLayout {
        let colours = SyntaxColours::from(palette);
        let cache_hit = self.key.as_ref().is_some_and(|key| {
            key.text == text && key.language == language && key.colours == colours
        });
        if !cache_hit {
            let mut raw_lines = 0usize;
            let mut widest_line = 0usize;
            for line in text.lines() {
                raw_lines += 1;
                let width = if line.is_ascii() {
                    line.len()
                } else {
                    line.chars().count()
                };
                if width > widest_line {
                    widest_line = width;
                }
            }
            let line_count = raw_lines.max(1);
            let digits = line_count.checked_ilog10().map_or(1, |d| d as usize + 1);
            let mut line_numbers = String::with_capacity(line_count * (digits + 1));
            let mut num_buf = [b' '; 24];
            for number in 1..=line_count {
                if number > 1 {
                    line_numbers.push('\n');
                }
                let mut n = number;
                let mut pos = num_buf.len();
                loop {
                    pos -= 1;
                    num_buf[pos] = b'0' + (n % 10) as u8;
                    n /= 10;
                    if n == 0 {
                        break;
                    }
                }
                let len = num_buf.len() - pos;
                let pad = digits.saturating_sub(len);
                for _ in 0..pad {
                    line_numbers.push(' ');
                }
                if let Ok(s) = std::str::from_utf8(&num_buf[pos..]) {
                    line_numbers.push_str(s);
                }
            }
            self.layout = CachedEditorTextLayout {
                syntax: syntax_layout(text, language, palette),
                line_count,
                widest_line,
                line_numbers,
                syntax_galley: None,
                gutter_galley: None,
            };
            self.key = Some(EditorTextLayoutKey {
                text: text.to_owned(),
                language,
                colours,
            });
            self.builds += 1;
        }
        &self.layout
    }

    #[cfg(test)]
    pub(crate) fn builds(&self) -> usize {
        self.builds
    }
}

/// The rows of a document too large to edit, split once per read.
///
/// A row is only its start offset: four bytes, because a file of newlines has
/// as many rows as bytes. Its end is the next row's start with the line ending
/// trimmed, and whether it begins a line is whether the byte before it is a
/// newline — both are read off the text, not stored beside it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ViewerRows {
    /// Byte offset of each row. A line longer than `VIEWER_ROW_MAX_CHARS`
    /// continues on the rows after its first.
    pub(crate) starts: Vec<u32>,
    /// The 1-based line number of the first row of each chunk of
    /// `VIEWER_CHUNK_ROWS`, so a chunk can number its rows on its own.
    pub(crate) chunk_lines: Vec<u32>,
    pub(crate) lines: usize,
    /// The most characters in any row, which is how far the viewer scrolls
    /// sideways.
    pub(crate) widest: usize,
}

/// Split `text` into viewer rows. The caller holds at most
/// `VIEWER_FILE_MAX_BYTES`, far below `u32::MAX`; past `u32::MAX` the split
/// stops rather than wrapping an offset, and the rows end there.
pub(crate) fn viewer_rows(text: &str) -> ViewerRows {
    let mut rows = ViewerRows::default();
    let push = |rows: &mut ViewerRows, start: usize, line: u32| {
        let Ok(start) = u32::try_from(start) else {
            return false;
        };
        if rows.starts.len().is_multiple_of(VIEWER_CHUNK_ROWS) {
            rows.chunk_lines.push(line);
        }
        rows.starts.push(start);
        true
    };
    let mut offset = 0;
    let mut line = 0u32;
    'lines: for raw in text.split_inclusive('\n') {
        line += 1;
        if !push(&mut rows, offset, line) {
            break;
        }
        let content = raw.strip_suffix('\n').unwrap_or(raw);
        let content = content.strip_suffix('\r').unwrap_or(content);
        let mut chars = 0;
        for (index, _) in content.char_indices() {
            if chars == VIEWER_ROW_MAX_CHARS {
                rows.widest = rows.widest.max(chars);
                chars = 0;
                if !push(&mut rows, offset + index, line) {
                    break 'lines;
                }
            }
            chars += 1;
        }
        rows.widest = rows.widest.max(chars);
        offset += raw.len();
    }
    if rows.starts.is_empty() {
        // An empty document still has one, empty, first line.
        push(&mut rows, 0, 1);
        line = 1;
    }
    rows.lines = line as usize;
    rows
}

impl ViewerRows {
    pub(crate) fn len(&self) -> usize {
        self.starts.len()
    }

    fn begins_line(&self, text: &str, row: usize) -> bool {
        let start = self.starts[row] as usize;
        start == 0 || text.as_bytes().get(start - 1) == Some(&b'\n')
    }

    /// The bytes row `row` shows: up to the next row, without a line ending.
    pub(crate) fn row_range(&self, text: &str, row: usize) -> std::ops::Range<usize> {
        let start = self.starts[row] as usize;
        let end = self
            .starts
            .get(row + 1)
            .map_or(text.len(), |next| *next as usize);
        let shown = text.get(start..end).unwrap_or("");
        let shown = shown.strip_suffix('\n').unwrap_or(shown);
        let shown = shown.strip_suffix('\r').unwrap_or(shown);
        start..start + shown.len()
    }

    /// The row that begins 1-based line `line`, or the last row for a line past
    /// the end.
    pub(crate) fn row_of_line(&self, text: &str, line: usize) -> usize {
        let chunk = self
            .chunk_lines
            .partition_point(|first| (*first as usize) < line)
            .saturating_sub(1);
        let mut current = self
            .chunk_lines
            .get(chunk)
            .map_or(1, |first| *first as usize);
        let from = chunk * VIEWER_CHUNK_ROWS;
        for row in from..self.len() {
            if row != from && self.begins_line(text, row) {
                current += 1;
            }
            if current >= line && self.begins_line(text, row) {
                return row;
            }
        }
        self.len().saturating_sub(1)
    }
}

/// One row as the viewer draws it.
///
/// The line number and the text are one layout, drawn as one label: a row of
/// two widgets is as tall as a control, not as a line of text, and
/// `show_rows` places every row at the height of a line.
pub(crate) struct ViewerRowLayout {
    pub(crate) job: LayoutJob,
    galley: Option<(u32, u32, Arc<egui::Galley>)>,
    /// Where the row's own text starts in `job.text`, after the line number
    /// (padded to the widest one, blank on a continuation row) and the gap.
    /// Only the tests take the row apart again; the frame draws `job` whole.
    #[cfg(test)]
    text_start: usize,
}

impl ViewerRowLayout {
    pub(crate) fn galley_for(
        &mut self,
        ui: &egui::Ui,
        _palette: &Palette,
        wrap_width: f32,
    ) -> Arc<egui::Galley> {
        let ppp_bits = ui.ctx().pixels_per_point().to_bits();
        let width_bits = wrap_width.to_bits();
        if let Some((cached_ppp, cached_width, galley)) = &self.galley {
            if *cached_ppp == ppp_bits && *cached_width == width_bits {
                return Arc::clone(galley);
            }
        }
        let mut job = self.job.clone();
        job.wrap.max_width = wrap_width;
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        self.galley = Some((ppp_bits, width_bits, Arc::clone(&galley)));
        galley
    }

    #[cfg(test)]
    pub(crate) fn plain_for_test(text: &str) -> Self {
        let mut job = LayoutJob::default();
        job.append(
            text,
            0.0,
            TextFormat::simple(FontId::monospace(MONOSPACE_SIZE), Color32::WHITE),
        );
        Self {
            job,
            galley: None,
            text_start: 0,
        }
    }
}

/// Between the line number and the text.
const VIEWER_GUTTER_GAP: &str = "  ";

#[cfg(test)]
impl ViewerRowLayout {
    pub(crate) fn gutter(&self) -> &str {
        &self.job.text[..self.text_start - VIEWER_GUTTER_GAP.len()]
    }

    pub(crate) fn text(&self) -> &str {
        &self.job.text[self.text_start..]
    }
}

/// Highlighted rows of the read-only viewer, one chunk at a time and only for
/// chunks that are drawn.
///
/// Keyed by the `Arc<ViewerRows>` of the read it was built for. The cache holds
/// a clone of it, so the allocation cannot be freed and handed to the next read
/// while the key is alive: pointer equality is identity here, and the frame
/// never compares megabytes of text to find out the document is unchanged.
#[derive(Default)]
pub(crate) struct ViewerLayoutCache {
    key: Option<(Arc<ViewerRows>, EditorLanguage, SyntaxColours)>,
    chunks: HashMap<usize, Vec<ViewerRowLayout>>,
    #[cfg(test)]
    builds: usize,
}

/// More chunks than any screen shows; past it the cache starts over rather
/// than growing with every chunk a long scroll passes through.
const VIEWER_CACHED_CHUNKS: usize = 64;

impl ViewerLayoutCache {
    pub(crate) fn row_mut(
        &mut self,
        rows: &Arc<ViewerRows>,
        text: &str,
        language: EditorLanguage,
        palette: &Palette,
        row: usize,
    ) -> Option<&mut ViewerRowLayout> {
        if row >= rows.len() {
            return None;
        }
        let colours = SyntaxColours::from(palette);
        let current = self
            .key
            .as_ref()
            .is_some_and(|(key, key_language, key_colours)| {
                Arc::ptr_eq(key, rows) && *key_language == language && *key_colours == colours
            });
        if !current {
            self.chunks.clear();
            self.key = Some((Arc::clone(rows), language, colours));
        }
        let chunk = row / VIEWER_CHUNK_ROWS;
        if !self.chunks.contains_key(&chunk) {
            if self.chunks.len() >= VIEWER_CACHED_CHUNKS {
                self.chunks.clear();
            }
            self.chunks.insert(
                chunk,
                viewer_chunk_layout(rows, text, chunk, language, palette),
            );
            #[cfg(test)]
            {
                self.builds += 1;
            }
        }
        self.chunks
            .get_mut(&chunk)
            .and_then(|layouts| layouts.get_mut(row % VIEWER_CHUNK_ROWS))
    }

    #[cfg(test)]
    pub(crate) fn row(
        &mut self,
        rows: &Arc<ViewerRows>,
        text: &str,
        language: EditorLanguage,
        palette: &Palette,
        row: usize,
    ) -> Option<&ViewerRowLayout> {
        self.row_mut(rows, text, language, palette, row)
            .map(|r| &*r)
    }

    #[cfg(test)]
    pub(crate) fn builds(&self) -> usize {
        self.builds
    }
}

/// Highlight one chunk as one piece of text and cut it at its rows.
///
/// The chunk starts from a fresh parser state, so a construct opened in an
/// earlier chunk — a `<script>` body, a block comment — may be coloured as its
/// surroundings until the grammar finds its footing again. That is the price of
/// not parsing megabytes up front, and it costs colour, never text.
pub(crate) fn viewer_chunk_layout(
    rows: &ViewerRows,
    text: &str,
    chunk: usize,
    language: EditorLanguage,
    palette: &Palette,
) -> Vec<ViewerRowLayout> {
    let first = chunk * VIEWER_CHUNK_ROWS;
    let last = (first + VIEWER_CHUNK_ROWS).min(rows.len());
    if first >= last {
        return Vec::new();
    }
    let ranges = (first..last)
        .map(|row| rows.row_range(text, row))
        .collect::<Vec<_>>();
    let base = ranges[0].start;
    let end = ranges[ranges.len() - 1].end;
    let job = syntax_layout(text.get(base..end).unwrap_or(""), language, palette);
    let digits = rows
        .lines
        .max(1)
        .checked_ilog10()
        .map_or(1, |d| d as usize + 1);
    let mut line = rows
        .chunk_lines
        .get(chunk)
        .map_or(1, |first| *first as usize);
    let mut gutter = String::with_capacity(digits + VIEWER_GUTTER_GAP.len());
    let mut section_cursor = 0usize;
    ranges
        .iter()
        .enumerate()
        .map(|(offset, range)| {
            let begins = rows.begins_line(text, first + offset);
            if offset > 0 && begins {
                line += 1;
            }
            gutter.clear();
            if begins {
                let _ = write!(gutter, "{line:>digits$}{VIEWER_GUTTER_GAP}");
            } else {
                for _ in 0..digits {
                    gutter.push(' ');
                }
                gutter.push_str(VIEWER_GUTTER_GAP);
            }
            let mut row = LayoutJob::default();
            row.append(
                &gutter,
                0.0,
                TextFormat {
                    font_id: FontId::monospace(MONOSPACE_SIZE),
                    color: palette.text_muted,
                    ..Default::default()
                },
            );
            append_slice_from(
                &mut row,
                &job,
                range.start - base..range.end - base,
                &mut section_cursor,
            );
            ViewerRowLayout {
                job: row,
                galley: None,
                #[cfg(test)]
                text_start: gutter.len(),
            }
        })
        .collect()
}

/// Append the part of `job` that covers `range` to `into`, advancing
/// `section_cursor` monotonically so slicing a chunk of rows is O(rows + sections)
/// rather than O(rows * sections).
fn append_slice_from(
    into: &mut LayoutJob,
    job: &LayoutJob,
    range: std::ops::Range<usize>,
    section_cursor: &mut usize,
) {
    let offset = into.text.len();
    into.text
        .push_str(job.text.get(range.clone()).unwrap_or(""));
    let sections = &job.sections;
    while *section_cursor < sections.len()
        && sections[*section_cursor].byte_range.end.0 <= range.start
    {
        *section_cursor += 1;
    }
    let mut i = *section_cursor;
    while i < sections.len() {
        let section = &sections[i];
        if section.byte_range.start.0 >= range.end {
            break;
        }
        let start = section.byte_range.start.0.max(range.start);
        let end = section.byte_range.end.0.min(range.end);
        if start < end {
            into.sections.push(egui::text::LayoutSection {
                leading_space: 0.0,
                byte_range: egui::text::ByteIndex(offset + start - range.start)
                    ..egui::text::ByteIndex(offset + end - range.start),
                format: section.format.clone(),
            });
        }
        if section.byte_range.end.0 <= range.end {
            *section_cursor = i + 1;
        }
        i += 1;
    }
    into.wrap.max_width = f32::INFINITY;
}

type ParsedLine = (std::ops::Range<usize>, Vec<(usize, ScopeStackOp)>);
type ParsedChunk = (Vec<ParsedLine>, ParseState);

struct ParsedSyntaxLines {
    hash: u64,
    language: EditorLanguage,
    text: String,
    /// Per-line `(byte_range, scope_ops)` produced by `syntect::parsing::ParseState`.
    lines: Vec<ParsedLine>,
}

fn parse_syntax_chunk(
    text: &str,
    base_offset: usize,
    syntax_set: &SyntaxSet,
    mut state: ParseState,
) -> Result<ParsedChunk, syntect::parsing::ParsingError> {
    let mut out = Vec::with_capacity(text.len() / 32 + 1);
    let mut rel = 0usize;
    for line in LinesWithEndings::from(text) {
        let ops = state.parse_line(line, syntax_set)?;
        let start = base_offset + rel;
        let end = start + line.len();
        out.push((start..end, ops));
        rel += line.len();
    }
    Ok((out, state))
}

fn parse_syntax_lines(
    text: &str,
    syntax: &SyntaxReference,
    syntax_set: &SyntaxSet,
) -> Option<Vec<ParsedLine>> {
    // Parallel speculative parsing for large inputs: split at `\n` boundaries
    // across CPU cores, then verify `ParseState` continuity across boundaries.
    // Whenever a chunk starts in the default state (the common case outside
    // multi-line comments/strings), its parallel parse is exact with zero rework.
    let threads = if text.len() >= 16_384 {
        std::thread::available_parallelism()
            .map(|p| p.get())
            .unwrap_or(1)
            .min(8)
    } else {
        1
    };
    if threads <= 1 {
        return parse_syntax_chunk(text, 0, syntax_set, ParseState::new(syntax))
            .ok()
            .map(|(lines, _)| lines);
    }

    let bytes = text.as_bytes();
    let mut splits = Vec::with_capacity(threads + 1);
    splits.push(0usize);
    for t in 1..threads {
        let target = text.len() * t / threads;
        let Some(&prev) = splits.last() else { break };
        if target <= prev {
            continue;
        }
        if let Some(rel) = bytes[target..].iter().position(|&b| b == b'\n') {
            let cut = target + rel + 1;
            if cut < text.len() && cut > prev {
                splits.push(cut);
            }
        }
    }
    splits.push(text.len());
    if splits.len() <= 2 {
        return parse_syntax_chunk(text, 0, syntax_set, ParseState::new(syntax))
            .ok()
            .map(|(lines, _)| lines);
    }

    // `ParseState::new(syntax)` has `first_line = true`, which transitions to
    // `first_line = false` after line 0. Chunks 1..N begin after at least one
    // line, so their expected ground-level entry state is `steady_state`.
    let mut steady_state = ParseState::new(syntax);
    if steady_state.parse_line("\n", syntax_set).is_err() {
        return parse_syntax_chunk(text, 0, syntax_set, ParseState::new(syntax))
            .ok()
            .map(|(lines, _)| lines);
    }

    let chunk_count = splits.len() - 1;
    let steady_ref = &steady_state;
    let mut chunk_results: Vec<Option<ParsedChunk>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..chunk_count)
            .map(|idx| {
                let start = splits[idx];
                let end = splits[idx + 1];
                let slice = &text[start..end];
                let init_state = if idx == 0 {
                    ParseState::new(syntax)
                } else {
                    steady_ref.clone()
                };
                scope.spawn(move || parse_syntax_chunk(slice, start, syntax_set, init_state).ok())
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().ok().flatten())
            .collect()
    });

    let mut combined_len = 0usize;
    let mut carry_state = steady_state.clone();
    for idx in 0..chunk_count {
        let slot = chunk_results[idx].as_mut()?;
        if idx > 0 && carry_state != steady_state {
            let start = splits[idx];
            let end = splits[idx + 1];
            let (fixed_lines, fixed_end) =
                parse_syntax_chunk(&text[start..end], start, syntax_set, carry_state).ok()?;
            *slot = (fixed_lines, fixed_end);
        }
        combined_len += slot.0.len();
        carry_state = slot.1.clone();
    }

    let mut all = Vec::with_capacity(combined_len);
    for slot in chunk_results {
        let (lines, _) = slot?;
        all.extend(lines);
    }
    Some(all)
}

fn with_parsed_syntax_lines<R>(
    text: &str,
    language: EditorLanguage,
    syntax: &SyntaxReference,
    syntax_set: &SyntaxSet,
    f: impl FnOnce(&[ParsedLine]) -> R,
) -> Option<R> {
    const MAX_PARSED_CACHE: usize = 8;
    const MAX_CACHED_TEXT_BYTES: usize = 512 * 1024;

    if text.len() > MAX_CACHED_TEXT_BYTES {
        let lines = parse_syntax_lines(text, syntax, syntax_set)?;
        return Some(f(&lines));
    }

    let mut h = FastHasher::new();
    language.hash(&mut h);
    text.hash(&mut h);
    let hash = h.finish();

    thread_local! {
        static PARSED_CACHE: RefCell<Vec<Arc<ParsedSyntaxLines>>> = const { RefCell::new(Vec::new()) };
    }

    let cached = PARSED_CACHE.with(|cache| {
        let cache = cache.borrow();
        cache
            .iter()
            .find(|entry| entry.hash == hash && entry.language == language && entry.text == text)
            .cloned()
    });
    if let Some(entry) = cached {
        return Some(f(&entry.lines));
    }

    let lines = parse_syntax_lines(text, syntax, syntax_set)?;
    let entry = Arc::new(ParsedSyntaxLines {
        hash,
        language,
        text: text.to_owned(),
        lines,
    });
    let result = f(&entry.lines);
    PARSED_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() >= MAX_PARSED_CACHE {
            cache.remove(0);
        }
        cache.push(entry);
    });
    Some(result)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CachedTokenStyle {
    colour: Color32,
    italics: bool,
    underline: bool,
}

type ScopeStyleMap =
    HashMap<u64, Vec<(Vec<Scope>, CachedTokenStyle)>, std::hash::BuildHasherDefault<FastHasher>>;

struct CachedThemeEntry {
    key: SyntaxColours,
    theme: Theme,
    styles: ScopeStyleMap,
    style_entries: usize,
}

impl CachedThemeEntry {
    fn style_for(&mut self, scopes: &[Scope]) -> CachedTokenStyle {
        let mut h = FastHasher::new();
        scopes.len().hash(&mut h);
        for scope in scopes {
            scope.hash(&mut h);
        }
        let hash = h.finish();
        if let Some(bucket) = self.styles.get(&hash) {
            if let Some((_, style)) = bucket.iter().find(|(k, _)| k.as_slice() == scopes) {
                return *style;
            }
        }
        let highlighter = Highlighter::new(&self.theme);
        let style = highlighter.style_for_stack(scopes);
        let resolved = CachedTokenStyle {
            colour: Color32::from_rgba_unmultiplied(
                style.foreground.r,
                style.foreground.g,
                style.foreground.b,
                style.foreground.a,
            ),
            italics: style.font_style.contains(FontStyle::ITALIC),
            underline: style.font_style.contains(FontStyle::UNDERLINE),
        };
        if self.style_entries >= 4096 {
            self.styles.clear();
            self.style_entries = 0;
        }
        self.styles
            .entry(hash)
            .or_default()
            .push((scopes.to_vec(), resolved));
        self.style_entries += 1;
        resolved
    }
}

/// Build a semantic-colour layout from Syntect's bundled syntax definitions.
/// Parsing is constrained by the editor's 128 KiB input limit, and by the
/// read-only viewer's chunk of `VIEWER_CHUNK_ROWS` rows. The caller owns
/// the cache because it knows which document is visible; this pure function is
/// also used by tests to prove malformed text still has a safe fallback.
pub(crate) fn syntax_layout(text: &str, language: EditorLanguage, palette: &Palette) -> LayoutJob {
    if language == EditorLanguage::Plain {
        return plain_layout(text, palette);
    }
    let syntax_set = syntax_set();
    let syntax =
        syntax_for(syntax_set, language).unwrap_or_else(|| syntax_set.find_syntax_plain_text());
    with_parsed_syntax_lines(text, language, syntax, syntax_set, |parsed_lines| {
        with_semantic_theme_entry(palette, |entry| {
            let mut stack = ScopeStack::new();
            let mut current_style = entry.style_for(stack.as_slice());
            let mut layout = LayoutJob {
                text: text.to_owned(),
                sections: Vec::with_capacity(parsed_lines.len().saturating_mul(4)),
                ..Default::default()
            };
            let base_font = FontId::monospace(MONOSPACE_SIZE);
            let push_span =
                |layout: &mut LayoutJob, start: usize, end: usize, token: CachedTokenStyle| {
                    let start = egui::text::ByteIndex(start);
                    let end = egui::text::ByteIndex(end);
                    let underline = if token.underline {
                        egui::Stroke::new(1.0_f32, token.colour)
                    } else {
                        egui::Stroke::NONE
                    };
                    if let Some(last) = layout.sections.last_mut() {
                        if last.byte_range.end == start
                            && last.format.color == token.colour
                            && last.format.italics == token.italics
                            && last.format.underline == underline
                        {
                            last.byte_range.end = end;
                            return;
                        }
                    }
                    layout.sections.push(egui::text::LayoutSection {
                        leading_space: 0.0,
                        byte_range: start..end,
                        format: TextFormat {
                            font_id: base_font.clone(),
                            color: token.colour,
                            italics: token.italics,
                            underline,
                            ..Default::default()
                        },
                    });
                };

            for (line_range, ops) in parsed_lines {
                let base = line_range.start;
                let line_len = line_range.end - base;
                let mut prev = 0usize;
                let mut i = 0usize;
                while i < ops.len() {
                    let pos = ops[i].0.min(line_len);
                    if pos > prev {
                        push_span(&mut layout, base + prev, base + pos, current_style);
                        prev = pos;
                    }
                    while i < ops.len() && ops[i].0.min(line_len) == pos {
                        let _ = stack.apply(&ops[i].1);
                        i += 1;
                    }
                    current_style = entry.style_for(stack.as_slice());
                }
                if prev < line_len {
                    push_span(&mut layout, base + prev, base + line_len, current_style);
                }
            }
            layout.wrap.max_width = f32::INFINITY;
            layout
        })
    })
    .unwrap_or_else(|| plain_layout(text, palette))
}

fn plain_layout(text: &str, palette: &Palette) -> LayoutJob {
    LayoutJob::simple(
        text.to_owned(),
        FontId::monospace(MONOSPACE_SIZE),
        palette.text,
        f32::INFINITY,
    )
}

fn syntax_set() -> &'static SyntaxSet {
    static SYNTAX_SET: OnceLock<SyntaxSet> = OnceLock::new();
    SYNTAX_SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

fn syntax_for(syntax_set: &SyntaxSet, language: EditorLanguage) -> Option<&SyntaxReference> {
    let tokens: &[&str] = match language {
        EditorLanguage::Plain => return None,
        EditorLanguage::Markdown => &["md", "Markdown"],
        EditorLanguage::Rust => &["rs", "Rust"],
        EditorLanguage::JavaScript => &["js", "JavaScript"],
        EditorLanguage::TypeScript => &["ts", "TypeScript", "js", "JavaScript"],
        EditorLanguage::Python => &["py", "Python"],
        EditorLanguage::Go => &["go", "Go"],
        EditorLanguage::Ruby => &["rb", "Ruby"],
        EditorLanguage::Shell => &["sh", "Shell Script"],
        EditorLanguage::C => &["c", "C"],
        EditorLanguage::Cpp => &["cpp", "C++"],
        EditorLanguage::Swift => &["swift", "Swift", "c", "C"],
        EditorLanguage::Kotlin => &["kt", "Kotlin", "java", "Java"],
        EditorLanguage::Java => &["java", "Java"],
        EditorLanguage::CSharp => &["cs", "C#", "cpp", "C++"],
        EditorLanguage::ObjectiveC => &["m", "Objective-C", "c", "C"],
        EditorLanguage::Php => &["php", "PHP", "html", "HTML"],
        // The bundled set does not promise a Vue grammar. HTML remains an
        // honest structural fallback and carries comments across lines.
        EditorLanguage::Vue | EditorLanguage::Html => &["html", "HTML"],
        EditorLanguage::Xml => &["xml", "XML"],
        EditorLanguage::Css => &["css", "CSS"],
        EditorLanguage::Sql => &["sql", "SQL"],
        EditorLanguage::Json => &["json", "JSON"],
        // The bundled set has no TOML definition. YAML's indentation and
        // comment grammar is the closest structural fallback, while still
        // leaving malformed TOML editable.
        EditorLanguage::Toml => &["toml", "TOML", "yaml", "YAML"],
        EditorLanguage::Yaml => &["yaml", "YAML"],
        EditorLanguage::Ini => &["ini", "INI", "yaml", "YAML"],
        EditorLanguage::Dockerfile => &["Dockerfile", "docker", "sh", "Shell Script"],
        EditorLanguage::Makefile => &["Makefile", "make", "sh", "Shell Script"],
        EditorLanguage::Lua => &["lua", "Lua"],
        EditorLanguage::Diff => &["diff", "patch", "Diff"],
        EditorLanguage::Extension(ext) => {
            if let Some(found) = syntax_set
                .find_syntax_by_extension(ext)
                .or_else(|| syntax_set.find_syntax_by_token(ext))
            {
                return Some(found);
            }
            fallback_tokens_for_extension(ext)
        }
    };
    tokens.iter().find_map(|token| {
        syntax_set
            .find_syntax_by_extension(token)
            .or_else(|| syntax_set.find_syntax_by_token(token))
    })
}

fn fallback_tokens_for_extension(ext: &str) -> &'static [&'static str] {
    match ext.to_ascii_lowercase().as_str() {
        "jsonl" | "ndjson" => &["json", "JSON"],
        "jsonc" | "json5" => &["js", "JavaScript", "json", "JSON"],
        "ts" | "tsx" | "mts" | "cts" | "jsx" | "mjs" | "cjs" => {
            &["ts", "TypeScript", "js", "JavaScript"]
        }
        "patch" => &["diff", "Diff"],
        "plist" | "entitlements" | "svg" | "xsd" | "xsl" | "xslt" => &["xml", "XML"],
        "scss" | "sass" | "less" => &["css", "CSS"],
        "mdx" => &["md", "Markdown"],
        "zsh" | "fish" | "bash" | "env" | "ps1" | "dockerfile" | "containerfile" => {
            &["sh", "Shell Script"]
        }
        "hcl" | "tf" | "tfvars" | "toml" | "nix" | "ini" | "conf" | "cfg" | "xcconfig" => {
            &["yaml", "YAML"]
        }
        "svelte" | "astro" | "vue" | "xhtml" => &["html", "HTML"],
        "zig" | "wgsl" | "sol" | "proto" | "dart" => &["c", "cpp", "C", "C++"],
        "ex" | "exs" => &["rb", "Ruby"],
        "cmake" => &["Makefile", "make", "sh", "Shell Script"],
        "graphql" | "gql" => &["js", "JavaScript"],
        "jl" => &["py", "Python"],
        "tex" | "sty" | "cls" => &["tex", "LaTeX"],
        _ => &[],
    }
}

#[allow(dead_code)]
pub(crate) fn syntax_for_language(language: EditorLanguage) -> &'static SyntaxReference {
    let set = syntax_set();
    syntax_for(set, language).unwrap_or_else(|| set.find_syntax_plain_text())
}

fn with_semantic_theme_entry<R>(
    palette: &Palette,
    f: impl FnOnce(&mut CachedThemeEntry) -> R,
) -> R {
    const MAX_CACHED_THEMES: usize = 8;
    thread_local! {
        static THEME_CACHE: RefCell<Vec<CachedThemeEntry>> = const { RefCell::new(Vec::new()) };
    }
    let key = SyntaxColours::from(palette);
    THEME_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let pos = if let Some(pos) = cache.iter().position(|entry| entry.key == key) {
            pos
        } else {
            let entry = CachedThemeEntry {
                key,
                theme: semantic_theme(palette),
                styles: ScopeStyleMap::default(),
                style_entries: 0,
            };
            if cache.len() >= MAX_CACHED_THEMES {
                cache.remove(0);
            }
            cache.push(entry);
            cache.len() - 1
        };
        f(&mut cache[pos])
    })
}

fn semantic_theme(palette: &Palette) -> Theme {
    static PARSED: OnceLock<[(ScopeSelectors, Option<FontStyle>); 17]> = OnceLock::new();
    let scopes_spec = PARSED.get_or_init(|| {
        [
            ("comment", Some(FontStyle::ITALIC)),
            ("string", None),
            ("string.quoted.double.json", None),
            ("constant.numeric", None),
            ("constant.language", None),
            ("keyword", None),
            ("storage", None),
            ("meta.preprocessor", None),
            ("entity.name", None),
            ("support.type", None),
            ("entity.name.tag", None),
            ("markup.heading", Some(FontStyle::BOLD)),
            ("markup.bold", Some(FontStyle::BOLD)),
            ("markup.italic", Some(FontStyle::ITALIC)),
            ("markup.raw", None),
            ("markup.underline.link", Some(FontStyle::UNDERLINE)),
            ("punctuation", None),
        ]
        .map(|(sel, style)| {
            (
                ScopeSelectors::from_str(sel).expect("static scope selector is valid"),
                style,
            )
        })
    });
    let colours = [
        palette.text_muted,
        palette.success,
        palette.info,
        palette.sand,
        palette.warning,
        palette.accent_text,
        palette.accent_text,
        palette.accent_text,
        palette.info,
        palette.info,
        palette.info,
        palette.accent_text,
        palette.accent_text,
        palette.success,
        palette.success,
        palette.info,
        palette.text_faint,
    ];
    Theme {
        name: Some("Operon semantic palette".into()),
        author: None,
        settings: ThemeSettings {
            foreground: Some(syntect_colour(palette.text)),
            background: Some(syntect_colour(palette.inset)),
            ..Default::default()
        },
        scopes: scopes_spec
            .iter()
            .zip(colours)
            .map(|((scope, font_style), colour)| ThemeItem {
                scope: scope.clone(),
                style: StyleModifier {
                    foreground: Some(syntect_colour(colour)),
                    background: None,
                    font_style: *font_style,
                },
            })
            .collect(),
    }
}

fn syntect_colour(colour: Color32) -> SyntectColor {
    SyntectColor {
        r: colour.r(),
        g: colour.g(),
        b: colour.b(),
        a: colour.a(),
    }
}

#[cfg(test)]
pub(crate) fn syntax_layout_reference(
    text: &str,
    language: EditorLanguage,
    palette: &Palette,
) -> LayoutJob {
    if text.is_empty() || language == EditorLanguage::Plain {
        return plain_layout(text, palette);
    }
    let syntax_set = syntax_set();
    let syntax =
        syntax_for(syntax_set, language).unwrap_or_else(|| syntax_set.find_syntax_plain_text());
    let theme = semantic_theme(palette);
    let mut highlighter = syntect::easy::HighlightLines::new(syntax, &theme);
    let mut layout = LayoutJob {
        text: text.to_owned(),
        ..Default::default()
    };
    let whole_start = text.as_ptr() as usize;
    for line in LinesWithEndings::from(text) {
        let Ok(ranges) = highlighter.highlight_line(line, syntax_set) else {
            return plain_layout(text, palette);
        };
        for (style, range) in ranges {
            let colour = Color32::from_rgba_unmultiplied(
                style.foreground.r,
                style.foreground.g,
                style.foreground.b,
                style.foreground.a,
            );
            let start = range.as_ptr() as usize - whole_start;
            let end = start + range.len();
            layout.sections.push(egui::text::LayoutSection {
                leading_space: 0.0,
                byte_range: egui::text::ByteIndex(start)..egui::text::ByteIndex(end),
                format: TextFormat {
                    font_id: FontId::monospace(MONOSPACE_SIZE),
                    color: colour,
                    italics: style.font_style.contains(FontStyle::ITALIC),
                    underline: if style.font_style.contains(FontStyle::UNDERLINE) {
                        egui::Stroke::new(1.0_f32, colour)
                    } else {
                        egui::Stroke::NONE
                    },
                    ..Default::default()
                },
            });
        }
    }
    layout.wrap.max_width = f32::INFINITY;
    layout
}
