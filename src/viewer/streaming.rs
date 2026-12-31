//! Safe `FileExt::read_at` streaming paged text & hex readers for multi-MB files.

use crate::*;
use std::collections::VecDeque;
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct PagedLineIndex {
    pub(crate) total_bytes: u64,
    pub(crate) line_count: usize,
    pub(crate) row_offsets: Vec<u64>,
    pub(crate) row_is_line_start: Vec<u8>,
    pub(crate) chunk_first_line: Vec<usize>,
    pub(crate) widest_chars: usize,
    pub(crate) lossy_utf8: bool,
}

#[allow(dead_code)]
impl PagedLineIndex {
    /// Build a row/line byte-offset index over `path` using a 64 KiB streaming
    /// `FileExt::read_at` (`pread`) loop. Never allocates a full-file `String`.
    pub(crate) fn build(path: &Path) -> Result<Self> {
        let file = fs::File::open(path)?;
        let total_bytes = file.metadata()?.len();

        let mut row_offsets: Vec<u64> = Vec::new();
        let mut row_is_line_start: Vec<u8> = Vec::new();
        let mut chunk_first_line: Vec<usize> = Vec::new();
        let mut widest_chars = 0usize;
        let mut lossy_utf8 = false;

        let push_row = |offset: u64,
                        is_line_start: bool,
                        current_line: usize,
                        row_offsets: &mut Vec<u64>,
                        row_is_line_start: &mut Vec<u8>,
                        chunk_first_line: &mut Vec<usize>| {
            let row_idx = row_offsets.len();
            if row_idx.is_multiple_of(VIEWER_CHUNK_ROWS) {
                chunk_first_line.push(current_line);
            }
            row_offsets.push(offset);
            let byte_idx = row_idx / 8;
            let bit = 1u8 << (row_idx % 8);
            if row_is_line_start.len() <= byte_idx {
                row_is_line_start.resize(byte_idx + 1, 0);
            }
            if is_line_start {
                row_is_line_start[byte_idx] |= bit;
            }
        };

        let mut buf = vec![0u8; STREAMING_CHUNK_BYTES + 8];
        let mut carry_len = 0usize;
        let mut read_pos = 0u64;
        let mut processed_pos = 0u64;

        let mut line_count = 0usize;
        let mut at_line_start = true;
        let mut chars_in_row = 0usize;
        let mut pending_cr = false;

        loop {
            let n = file.read_at(
                &mut buf[carry_len..carry_len + STREAMING_CHUNK_BYTES],
                read_pos,
            )?;
            if n == 0 && carry_len == 0 {
                break;
            }
            let valid_window = carry_len + n;
            read_pos += n as u64;
            let eof = n == 0;

            let mut cursor = 0usize;
            while cursor < valid_window {
                let slice = &buf[cursor..valid_window];
                match std::str::from_utf8(slice) {
                    Ok(s) => {
                        Self::scan_valid_str(
                            s,
                            processed_pos,
                            eof && cursor + slice.len() == valid_window,
                            &mut line_count,
                            &mut at_line_start,
                            &mut chars_in_row,
                            &mut widest_chars,
                            &mut pending_cr,
                            &mut row_offsets,
                            &mut row_is_line_start,
                            &mut chunk_first_line,
                            &push_row,
                        );
                        processed_pos += slice.len() as u64;
                        cursor = valid_window;
                    }
                    Err(err) => {
                        let valid_up_to = err.valid_up_to();
                        if valid_up_to > 0 {
                            if let Ok(s) = std::str::from_utf8(&slice[..valid_up_to]) {
                                Self::scan_valid_str(
                                    s,
                                    processed_pos,
                                    false,
                                    &mut line_count,
                                    &mut at_line_start,
                                    &mut chars_in_row,
                                    &mut widest_chars,
                                    &mut pending_cr,
                                    &mut row_offsets,
                                    &mut row_is_line_start,
                                    &mut chunk_first_line,
                                    &push_row,
                                );
                            }
                            processed_pos += valid_up_to as u64;
                            cursor += valid_up_to;
                        }
                        if let Some(bad_len) = err.error_len() {
                            lossy_utf8 = true;
                            if pending_cr {
                                pending_cr = false;
                                Self::advance_char(
                                    '\r',
                                    processed_pos.saturating_sub(1),
                                    &mut line_count,
                                    &mut at_line_start,
                                    &mut chars_in_row,
                                    &mut widest_chars,
                                    &mut row_offsets,
                                    &mut row_is_line_start,
                                    &mut chunk_first_line,
                                    &push_row,
                                );
                            }
                            Self::advance_char(
                                char::REPLACEMENT_CHARACTER,
                                processed_pos,
                                &mut line_count,
                                &mut at_line_start,
                                &mut chars_in_row,
                                &mut widest_chars,
                                &mut row_offsets,
                                &mut row_is_line_start,
                                &mut chunk_first_line,
                                &push_row,
                            );
                            processed_pos += bad_len as u64;
                            cursor += bad_len;
                        } else if eof {
                            // Incomplete trailing bytes at EOF: count as replacement char.
                            lossy_utf8 = true;
                            if pending_cr {
                                pending_cr = false;
                                Self::advance_char(
                                    '\r',
                                    processed_pos.saturating_sub(1),
                                    &mut line_count,
                                    &mut at_line_start,
                                    &mut chars_in_row,
                                    &mut widest_chars,
                                    &mut row_offsets,
                                    &mut row_is_line_start,
                                    &mut chunk_first_line,
                                    &push_row,
                                );
                            }
                            Self::advance_char(
                                char::REPLACEMENT_CHARACTER,
                                processed_pos,
                                &mut line_count,
                                &mut at_line_start,
                                &mut chars_in_row,
                                &mut widest_chars,
                                &mut row_offsets,
                                &mut row_is_line_start,
                                &mut chunk_first_line,
                                &push_row,
                            );
                            let rem = valid_window - cursor;
                            processed_pos += rem as u64;
                            cursor = valid_window;
                        } else {
                            // Incomplete UTF-8 sequence straddling chunk boundary.
                            break;
                        }
                    }
                }
            }

            let remaining = valid_window - cursor;
            if remaining > 0 {
                buf.copy_within(cursor..valid_window, 0);
            }
            carry_len = remaining;

            if eof && carry_len == 0 {
                break;
            }
        }

        if pending_cr {
            Self::advance_char(
                '\r',
                processed_pos.saturating_sub(1),
                &mut line_count,
                &mut at_line_start,
                &mut chars_in_row,
                &mut widest_chars,
                &mut row_offsets,
                &mut row_is_line_start,
                &mut chunk_first_line,
                &push_row,
            );
        }
        widest_chars = widest_chars.max(chars_in_row);

        if row_offsets.is_empty() {
            line_count = 1;
            push_row(
                0,
                true,
                1,
                &mut row_offsets,
                &mut row_is_line_start,
                &mut chunk_first_line,
            );
        }

        Ok(Self {
            total_bytes,
            line_count,
            row_offsets,
            row_is_line_start,
            chunk_first_line,
            widest_chars,
            lossy_utf8,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn scan_valid_str<F>(
        s: &str,
        base_offset: u64,
        flush_eof: bool,
        line_count: &mut usize,
        at_line_start: &mut bool,
        chars_in_row: &mut usize,
        widest_chars: &mut usize,
        pending_cr: &mut bool,
        row_offsets: &mut Vec<u64>,
        row_is_line_start: &mut Vec<u8>,
        chunk_first_line: &mut Vec<usize>,
        push_row: &F,
    ) where
        F: Fn(u64, bool, usize, &mut Vec<u64>, &mut Vec<u8>, &mut Vec<usize>),
    {
        for (rel_idx, ch) in s.char_indices() {
            let abs_offset = base_offset + rel_idx as u64;
            if *pending_cr {
                *pending_cr = false;
                if ch == '\n' {
                    if *at_line_start {
                        *line_count += 1;
                        push_row(
                            abs_offset.saturating_sub(1),
                            true,
                            *line_count,
                            row_offsets,
                            row_is_line_start,
                            chunk_first_line,
                        );
                    }
                    *widest_chars = (*widest_chars).max(*chars_in_row);
                    *chars_in_row = 0;
                    *at_line_start = true;
                    continue;
                }
                Self::advance_char(
                    '\r',
                    abs_offset.saturating_sub(1),
                    line_count,
                    at_line_start,
                    chars_in_row,
                    widest_chars,
                    row_offsets,
                    row_is_line_start,
                    chunk_first_line,
                    push_row,
                );
            }
            if ch == '\r' {
                *pending_cr = true;
                continue;
            }
            if ch == '\n' {
                if *at_line_start {
                    *line_count += 1;
                    push_row(
                        abs_offset,
                        true,
                        *line_count,
                        row_offsets,
                        row_is_line_start,
                        chunk_first_line,
                    );
                }
                *widest_chars = (*widest_chars).max(*chars_in_row);
                *chars_in_row = 0;
                *at_line_start = true;
                continue;
            }
            Self::advance_char(
                ch,
                abs_offset,
                line_count,
                at_line_start,
                chars_in_row,
                widest_chars,
                row_offsets,
                row_is_line_start,
                chunk_first_line,
                push_row,
            );
        }
        if flush_eof && *pending_cr {
            *pending_cr = false;
            Self::advance_char(
                '\r',
                base_offset + s.len().saturating_sub(1) as u64,
                line_count,
                at_line_start,
                chars_in_row,
                widest_chars,
                row_offsets,
                row_is_line_start,
                chunk_first_line,
                push_row,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn advance_char<F>(
        _ch: char,
        abs_offset: u64,
        line_count: &mut usize,
        at_line_start: &mut bool,
        chars_in_row: &mut usize,
        widest_chars: &mut usize,
        row_offsets: &mut Vec<u64>,
        row_is_line_start: &mut Vec<u8>,
        chunk_first_line: &mut Vec<usize>,
        push_row: &F,
    ) where
        F: Fn(u64, bool, usize, &mut Vec<u64>, &mut Vec<u8>, &mut Vec<usize>),
    {
        if *at_line_start {
            *line_count += 1;
            *at_line_start = false;
            *chars_in_row = 0;
            push_row(
                abs_offset,
                true,
                *line_count,
                row_offsets,
                row_is_line_start,
                chunk_first_line,
            );
        } else if *chars_in_row == VIEWER_ROW_MAX_CHARS {
            *widest_chars = (*widest_chars).max(*chars_in_row);
            *chars_in_row = 0;
            push_row(
                abs_offset,
                false,
                *line_count,
                row_offsets,
                row_is_line_start,
                chunk_first_line,
            );
        }
        *chars_in_row += 1;
    }

    pub(crate) fn is_line_start(&self, row_idx: usize) -> bool {
        let byte_idx = row_idx / 8;
        let bit = 1u8 << (row_idx % 8);
        self.row_is_line_start
            .get(byte_idx)
            .is_some_and(|b| (b & bit) != 0)
    }

    pub(crate) fn line_number_of_row(&self, row_idx: usize) -> Option<usize> {
        if row_idx >= self.row_offsets.len() || !self.is_line_start(row_idx) {
            return None;
        }
        let chunk_idx = row_idx / VIEWER_CHUNK_ROWS;
        let chunk_start = chunk_idx * VIEWER_CHUNK_ROWS;
        let mut line = self.chunk_first_line.get(chunk_idx).copied().unwrap_or(1);
        for r in (chunk_start + 1)..=row_idx {
            if self.is_line_start(r) {
                line += 1;
            }
        }
        Some(line)
    }

    /// Find the row index that starts 1-based `line` (clamped to valid range).
    pub(crate) fn row_of_line(&self, line: usize) -> usize {
        if self.row_offsets.is_empty() {
            return 0;
        }
        let target = line.max(1);
        let chunk = self
            .chunk_first_line
            .partition_point(|&first| first < target)
            .saturating_sub(1);
        let from = chunk * VIEWER_CHUNK_ROWS;
        let mut current = self.chunk_first_line.get(chunk).copied().unwrap_or(1);
        for row in from..self.row_offsets.len() {
            if row != from && self.is_line_start(row) {
                current += 1;
            }
            if current >= target {
                return row;
            }
        }
        self.row_offsets.len().saturating_sub(1)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct PagedRowLine {
    pub(crate) line_number: Option<usize>,
    pub(crate) text: String,
}

#[derive(Default)]
struct ChunkCacheState {
    order: VecDeque<usize>,
    chunks: HashMap<usize, Vec<PagedRowLine>>,
    in_flight: std::collections::HashSet<usize>,
}

impl ChunkCacheState {
    fn touch(&mut self, chunk_idx: usize) {
        if let Some(pos) = self.order.iter().position(|&c| c == chunk_idx) {
            self.order.remove(pos);
        }
        self.order.push_back(chunk_idx);
    }

    fn insert(&mut self, chunk_idx: usize, rows: Vec<PagedRowLine>) {
        self.in_flight.remove(&chunk_idx);
        self.chunks.insert(chunk_idx, rows);
        self.touch(chunk_idx);
        while self.order.len() > STREAMING_MAX_CACHED_CHUNKS {
            if let Some(oldest) = self.order.pop_front() {
                self.chunks.remove(&oldest);
            }
        }
    }
}

struct StreamingIoJob {
    run: Box<dyn FnOnce() + Send + 'static>,
}

static STREAMING_IO_SENDER: OnceLock<Option<mpsc::Sender<StreamingIoJob>>> = OnceLock::new();

fn enqueue_streaming_job(job: impl FnOnce() + Send + 'static) {
    let sender = STREAMING_IO_SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<StreamingIoJob>();
        std::thread::spawn(move || {
            while let Ok(task) = rx.recv() {
                (task.run)();
            }
        });
        Some(tx)
    });
    if let Some(tx) = sender {
        let _ = tx.send(StreamingIoJob { run: Box::new(job) });
    }
}

#[allow(dead_code)]
pub(crate) struct PagedTextSource {
    pub(crate) path: PathBuf,
    pub(crate) stamp: FileStamp,
    pub(crate) index: Arc<PagedLineIndex>,
    chunk_cache: Arc<Mutex<ChunkCacheState>>,
    loaded_flag: Arc<AtomicBool>,
    repaint_ctx: Arc<Mutex<Option<egui::Context>>>,
}

impl std::fmt::Debug for PagedTextSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PagedTextSource")
            .field("path", &self.path)
            .field("stamp", &self.stamp)
            .field("rows", &self.index.row_offsets.len())
            .finish()
    }
}

impl PartialEq for PagedTextSource {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path && self.stamp == other.stamp && self.index == other.index
    }
}

impl Eq for PagedTextSource {}

#[allow(dead_code)]
impl PagedTextSource {
    pub(crate) fn open(path: &Path, stamp: FileStamp) -> Result<Self> {
        let index = Arc::new(PagedLineIndex::build(path)?);
        let source = Self {
            path: path.to_path_buf(),
            stamp,
            index,
            chunk_cache: Arc::new(Mutex::new(ChunkCacheState::default())),
            loaded_flag: Arc::new(AtomicBool::new(false)),
            repaint_ctx: Arc::new(Mutex::new(None)),
        };
        // Pre-warm chunk 0 so the first screenful is immediately ready without UI-thread I/O.
        if source.row_count() > 0 {
            let first_end = source.row_count().min(VIEWER_CHUNK_ROWS);
            if let Ok(rows) = source.read_row_range_sync(0, first_end) {
                if let Ok(mut guard) = source.chunk_cache.lock() {
                    guard.insert(0, rows);
                }
            }
        }
        Ok(source)
    }

    pub(crate) fn row_count(&self) -> usize {
        self.index.row_offsets.len()
    }

    pub(crate) fn line_count(&self) -> usize {
        self.index.line_count
    }

    pub(crate) fn widest_chars(&self) -> usize {
        self.index.widest_chars
    }

    pub(crate) fn total_bytes(&self) -> u64 {
        self.index.total_bytes
    }

    pub(crate) fn attach_repaint_ctx(&self, ctx: &egui::Context) {
        if let Ok(mut guard) = self.repaint_ctx.lock() {
            *guard = Some(ctx.clone());
        }
    }

    pub(crate) fn poll_loaded(&self) -> bool {
        self.loaded_flag.swap(false, Ordering::AcqRel)
    }

    /// Queue any missing chunks covering `start_row..end_row` onto the background
    /// `FileExt::read_at` worker thread without blocking the UI thread.
    pub(crate) fn request_row_range(&self, start_row: usize, end_row: usize) {
        let total_rows = self.row_count();
        if total_rows == 0 || start_row >= end_row || start_row >= total_rows {
            return;
        }
        let clamped_end = end_row.min(total_rows);
        let first_chunk = start_row / VIEWER_CHUNK_ROWS;
        let last_chunk = (clamped_end - 1) / VIEWER_CHUNK_ROWS;

        let mut to_fetch = Vec::new();
        if let Ok(mut guard) = self.chunk_cache.lock() {
            for chunk_idx in first_chunk..=last_chunk {
                if guard.chunks.contains_key(&chunk_idx) {
                    guard.touch(chunk_idx);
                } else if guard.in_flight.insert(chunk_idx) {
                    to_fetch.push(chunk_idx);
                }
            }
        }
        if to_fetch.is_empty() {
            return;
        }

        for chunk_idx in to_fetch {
            let path = self.path.clone();
            let index = Arc::clone(&self.index);
            let cache = Arc::clone(&self.chunk_cache);
            let loaded_flag = Arc::clone(&self.loaded_flag);
            let repaint_ctx = Arc::clone(&self.repaint_ctx);
            enqueue_streaming_job(move || {
                let c_start = chunk_idx * VIEWER_CHUNK_ROWS;
                let c_end = (c_start + VIEWER_CHUNK_ROWS).min(index.row_offsets.len());
                let loaded = Self::read_rows_with_index(&path, &index, c_start, c_end);
                if let Ok(mut guard) = cache.lock() {
                    match loaded {
                        Ok(rows) => {
                            guard.insert(chunk_idx, rows);
                            loaded_flag.store(true, Ordering::Release);
                        }
                        Err(_) => {
                            guard.in_flight.remove(&chunk_idx);
                        }
                    }
                }
                if let Ok(ctx_guard) = repaint_ctx.lock() {
                    if let Some(ctx) = ctx_guard.as_ref() {
                        ctx.request_repaint();
                    }
                }
            });
        }
    }

    pub(crate) fn cached_row(&self, row_idx: usize) -> Option<PagedRowLine> {
        let chunk_idx = row_idx / VIEWER_CHUNK_ROWS;
        let offset_in_chunk = row_idx % VIEWER_CHUNK_ROWS;
        let mut guard = self.chunk_cache.lock().ok()?;
        let row = guard.chunks.get(&chunk_idx)?.get(offset_in_chunk).cloned();
        if row.is_some() {
            guard.touch(chunk_idx);
        }
        row
    }

    /// Synchronous range read via `FileExt::read_at` for tests and background
    /// workers; UI drawing must use `request_row_range` + `cached_row`.
    pub(crate) fn read_row_range_sync(
        &self,
        start_row: usize,
        end_row: usize,
    ) -> Result<Vec<PagedRowLine>> {
        Self::read_rows_with_index(&self.path, &self.index, start_row, end_row)
    }

    fn read_rows_with_index(
        path: &Path,
        index: &PagedLineIndex,
        start_row: usize,
        end_row: usize,
    ) -> Result<Vec<PagedRowLine>> {
        let total_rows = index.row_offsets.len();
        if total_rows == 0 || start_row >= end_row || start_row >= total_rows {
            return Ok(Vec::new());
        }
        let clamped_end = end_row.min(total_rows);
        let start_byte = index.row_offsets[start_row];
        let end_byte = index
            .row_offsets
            .get(clamped_end)
            .copied()
            .unwrap_or(index.total_bytes);

        let span = end_byte.saturating_sub(start_byte);
        // Guard against unexpected single-call allocation if called on an
        // unusually wide range; read at most 16 MiB per call.
        let capped_span = span.min(16 * 1024 * 1024) as usize;
        let mut bytes = vec![0u8; capped_span];
        let file = fs::File::open(path)?;
        let mut filled = 0usize;
        while filled < capped_span {
            let n = file.read_at(&mut bytes[filled..], start_byte + filled as u64)?;
            if n == 0 {
                // Concurrent truncation: shorten buffer safely instead of crashing.
                bytes.truncate(filled);
                break;
            }
            filled += n;
        }

        let mut rows = Vec::with_capacity(clamped_end - start_row);
        let chunk_idx = start_row / VIEWER_CHUNK_ROWS;
        let chunk_start = chunk_idx * VIEWER_CHUNK_ROWS;
        let mut current_line = index.chunk_first_line.get(chunk_idx).copied().unwrap_or(1);
        for r in (chunk_start + 1)..=start_row {
            if index.is_line_start(r) {
                current_line += 1;
            }
        }

        for r in start_row..clamped_end {
            let is_start = index.is_line_start(r);
            if r > start_row && is_start {
                current_line += 1;
            }
            let line_number = is_start.then_some(current_line);

            let row_abs_start = index.row_offsets[r];
            let row_abs_end = index
                .row_offsets
                .get(r + 1)
                .copied()
                .unwrap_or(index.total_bytes);
            let rel_start = row_abs_start.saturating_sub(start_byte) as usize;
            let rel_end = row_abs_end.saturating_sub(start_byte) as usize;
            let slice = if rel_start < bytes.len() {
                let bounded_end = rel_end.min(bytes.len());
                &bytes[rel_start..bounded_end]
            } else {
                &[]
            };
            let trimmed = strip_trailing_eol(slice);
            let text = String::from_utf8_lossy(trimmed).into_owned();
            rows.push(PagedRowLine { line_number, text });
        }
        Ok(rows)
    }
}

fn strip_trailing_eol(mut slice: &[u8]) -> &[u8] {
    if slice.ends_with(b"\n") {
        slice = &slice[..slice.len() - 1];
    }
    if slice.ends_with(b"\r") {
        slice = &slice[..slice.len() - 1];
    }
    slice
}

const HEX_PAGE_BYTES: usize = 4096;
const HEX_MAX_CACHED_PAGES: usize = 64;

#[derive(Default)]
struct HexPageCacheState {
    order: VecDeque<u64>,
    pages: HashMap<u64, Vec<u8>>,
    in_flight: std::collections::HashSet<u64>,
}

impl HexPageCacheState {
    fn touch(&mut self, page_idx: u64) {
        if let Some(pos) = self.order.iter().position(|&p| p == page_idx) {
            self.order.remove(pos);
        }
        self.order.push_back(page_idx);
    }

    fn insert(&mut self, page_idx: u64, data: Vec<u8>) {
        self.in_flight.remove(&page_idx);
        self.pages.insert(page_idx, data);
        self.touch(page_idx);
        while self.order.len() > HEX_MAX_CACHED_PAGES {
            if let Some(oldest) = self.order.pop_front() {
                self.pages.remove(&oldest);
            }
        }
    }
}

#[allow(dead_code)]
pub(crate) struct PagedHexSource {
    pub(crate) path: PathBuf,
    pub(crate) stamp: FileStamp,
    pub(crate) total_bytes: u64,
    pub(crate) magic: FileMagicKind,
    page_cache: Arc<Mutex<HexPageCacheState>>,
    loaded_flag: Arc<AtomicBool>,
    repaint_ctx: Arc<Mutex<Option<egui::Context>>>,
}

impl std::fmt::Debug for PagedHexSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PagedHexSource")
            .field("path", &self.path)
            .field("stamp", &self.stamp)
            .field("total_bytes", &self.total_bytes)
            .field("magic", &self.magic)
            .finish()
    }
}

impl PartialEq for PagedHexSource {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
            && self.stamp == other.stamp
            && self.total_bytes == other.total_bytes
            && self.magic == other.magic
    }
}

impl Eq for PagedHexSource {}

#[allow(dead_code)]
impl PagedHexSource {
    pub(crate) fn open(path: &Path, stamp: FileStamp, magic: FileMagicKind) -> Result<Self> {
        let total_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(stamp.len);
        let source = Self {
            path: path.to_path_buf(),
            stamp,
            total_bytes,
            magic,
            page_cache: Arc::new(Mutex::new(HexPageCacheState::default())),
            loaded_flag: Arc::new(AtomicBool::new(false)),
            repaint_ctx: Arc::new(Mutex::new(None)),
        };
        if total_bytes > 0 {
            if let Ok(page0) = source.read_page_sync(0) {
                if let Ok(mut guard) = source.page_cache.lock() {
                    guard.insert(0, page0);
                }
            }
        }
        Ok(source)
    }

    pub(crate) fn row_count(&self) -> u64 {
        self.total_bytes.div_ceil(16)
    }

    pub(crate) fn attach_repaint_ctx(&self, ctx: &egui::Context) {
        if let Ok(mut guard) = self.repaint_ctx.lock() {
            *guard = Some(ctx.clone());
        }
    }

    pub(crate) fn poll_loaded(&self) -> bool {
        self.loaded_flag.swap(false, Ordering::AcqRel)
    }

    pub(crate) fn request_page(&self, page_index: u64) {
        let max_pages = self.total_bytes.div_ceil(HEX_PAGE_BYTES as u64);
        if page_index >= max_pages {
            return;
        }
        let should_fetch = if let Ok(mut guard) = self.page_cache.lock() {
            if guard.pages.contains_key(&page_index) {
                guard.touch(page_index);
                false
            } else {
                guard.in_flight.insert(page_index)
            }
        } else {
            false
        };
        if !should_fetch {
            return;
        }

        let path = self.path.clone();
        let total_bytes = self.total_bytes;
        let cache = Arc::clone(&self.page_cache);
        let loaded_flag = Arc::clone(&self.loaded_flag);
        let repaint_ctx = Arc::clone(&self.repaint_ctx);
        enqueue_streaming_job(move || {
            let loaded = Self::read_page_from_disk(&path, total_bytes, page_index);
            if let Ok(mut guard) = cache.lock() {
                match loaded {
                    Ok(bytes) => {
                        guard.insert(page_index, bytes);
                        loaded_flag.store(true, Ordering::Release);
                    }
                    Err(_) => {
                        guard.in_flight.remove(&page_index);
                    }
                }
            }
            if let Ok(ctx_guard) = repaint_ctx.lock() {
                if let Some(ctx) = ctx_guard.as_ref() {
                    ctx.request_repaint();
                }
            }
        });
    }

    pub(crate) fn cached_row(&self, row_idx: u64) -> Option<(u64, Vec<u8>)> {
        let offset = row_idx.saturating_mul(16);
        if offset >= self.total_bytes {
            return None;
        }
        let page_index = offset / (HEX_PAGE_BYTES as u64);
        let in_page = (offset % (HEX_PAGE_BYTES as u64)) as usize;
        let mut guard = self.page_cache.lock().ok()?;
        let row = {
            let page = guard.pages.get(&page_index)?;
            if in_page >= page.len() {
                return None;
            }
            let end = (in_page + 16).min(page.len());
            Some((offset, page[in_page..end].to_vec()))
        };
        if row.is_some() {
            guard.touch(page_index);
        }
        row
    }

    pub(crate) fn read_page_sync(&self, page_index: u64) -> Result<Vec<u8>> {
        Self::read_page_from_disk(&self.path, self.total_bytes, page_index)
    }

    fn read_page_from_disk(path: &Path, total_bytes: u64, page_index: u64) -> Result<Vec<u8>> {
        let offset = page_index.saturating_mul(HEX_PAGE_BYTES as u64);
        if offset >= total_bytes {
            return Ok(Vec::new());
        }
        let want = (total_bytes - offset).min(HEX_PAGE_BYTES as u64) as usize;
        let mut buf = vec![0u8; want];
        let file = fs::File::open(path)?;
        let mut filled = 0usize;
        while filled < want {
            let n = file.read_at(&mut buf[filled..], offset + filled as u64)?;
            if n == 0 {
                buf.truncate(filled);
                break;
            }
            filled += n;
        }
        Ok(buf)
    }

    /// Streaming bounded search over the file using 64 KiB `FileExt::read_at`
    /// windows without loading the entire file into RAM.
    pub(crate) fn search_pattern_sync(
        &self,
        needle: &[u8],
        from_offset: u64,
    ) -> Result<Option<u64>> {
        if needle.is_empty()
            || from_offset >= self.total_bytes
            || needle.len() > STREAMING_CHUNK_BYTES
        {
            return Ok(None);
        }
        let file = fs::File::open(&self.path)?;
        let actual_len = file.metadata()?.len().min(self.total_bytes);
        if from_offset >= actual_len {
            return Ok(None);
        }

        let overlap = needle.len().saturating_sub(1);
        let mut buf = vec![0u8; STREAMING_CHUNK_BYTES + overlap];
        let mut carry = 0usize;
        let mut pos = from_offset;

        while pos < actual_len {
            let to_read = (actual_len - pos).min(STREAMING_CHUNK_BYTES as u64) as usize;
            let n = file.read_at(&mut buf[carry..carry + to_read], pos)?;
            if n == 0 {
                break;
            }
            let total = carry + n;
            let window = &buf[..total];
            if let Some(found) = window.windows(needle.len()).position(|w| w == needle) {
                let match_offset = pos - carry as u64 + found as u64;
                return Ok(Some(match_offset));
            }
            pos += n as u64;
            if overlap > 0 {
                let keep = total.min(overlap);
                buf.copy_within(total - keep..total, 0);
                carry = keep;
            } else {
                carry = 0;
            }
        }
        Ok(None)
    }
}
