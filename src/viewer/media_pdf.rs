//! PDF document metadata/search/raster LRU cache and audio/video playback controller.

use crate::*;
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};

const PDF_RENDER_CACHE_MAX_PAGES: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct PdfSearchHit {
    pub(crate) page_index: usize,
    pub(crate) snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct PdfDocumentState {
    pub(crate) path: PathBuf,
    pub(crate) stamp: FileStamp,
    pub(crate) page_count: usize,
    pub(crate) encrypted: bool,
    pub(crate) error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub(crate) enum MediaKind {
    Video,
    Audio,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct MediaDocumentState {
    pub(crate) path: PathBuf,
    pub(crate) stamp: FileStamp,
    pub(crate) kind: MediaKind,
    pub(crate) metadata: crate::sys::MediaMetadata,
    pub(crate) error: Option<String>,
}

impl Eq for MediaDocumentState {}

#[allow(dead_code)]
pub(crate) fn open_pdf_document(path: &Path, stamp: FileStamp) -> PdfDocumentState {
    match crate::sys::pdf_inspect_file(path) {
        Ok(meta) => PdfDocumentState {
            path: path.to_path_buf(),
            stamp,
            page_count: meta.page_count,
            encrypted: meta.encrypted,
            error: None,
        },
        Err(err) => PdfDocumentState {
            path: path.to_path_buf(),
            stamp,
            page_count: 0,
            encrypted: false,
            error: Some(err.to_string()),
        },
    }
}

#[allow(dead_code)]
pub(crate) fn open_media_document(
    path: &Path,
    stamp: FileStamp,
    kind: MediaKind,
) -> MediaDocumentState {
    match crate::sys::media_probe_file(path) {
        Ok(metadata) => MediaDocumentState {
            path: path.to_path_buf(),
            stamp,
            kind,
            metadata,
            error: None,
        },
        Err(err) => MediaDocumentState {
            path: path.to_path_buf(),
            stamp,
            kind,
            metadata: crate::sys::MediaMetadata::default(),
            error: Some(err.to_string()),
        },
    }
}

struct PdfWorkerJob {
    run: Box<dyn FnOnce() + Send + 'static>,
}

static PDF_WORKER_SENDER: OnceLock<Option<mpsc::Sender<PdfWorkerJob>>> = OnceLock::new();

fn enqueue_pdf_job(job: impl FnOnce() + Send + 'static) {
    let sender = PDF_WORKER_SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<PdfWorkerJob>();
        std::thread::spawn(move || {
            while let Ok(task) = rx.recv() {
                (task.run)();
            }
        });
        Some(tx)
    });
    if let Some(tx) = sender {
        let _ = tx.send(PdfWorkerJob { run: Box::new(job) });
    }
}

type PdfPageKey = (usize, u32);

#[derive(Default)]
struct PdfCacheInner {
    order: VecDeque<PdfPageKey>,
    pages: HashMap<PdfPageKey, Arc<crate::sys::PdfPagePixels>>,
    errors: HashMap<PdfPageKey, String>,
    in_flight: HashSet<PdfPageKey>,
    page_texts: HashMap<usize, String>,
    page_text_in_flight: HashSet<usize>,
    last_search_query: String,
    search_hits: Vec<PdfSearchHit>,
    search_in_flight: bool,
    search_error: Option<String>,
    search_revision: u64,
}

impl PdfCacheInner {
    fn touch(&mut self, key: PdfPageKey) {
        if let Some(pos) = self.order.iter().position(|&k| k == key) {
            self.order.remove(pos);
        }
        self.order.push_back(key);
    }

    fn insert(&mut self, key: PdfPageKey, pixels: Arc<crate::sys::PdfPagePixels>) {
        self.in_flight.remove(&key);
        self.errors.remove(&key);
        self.pages.insert(key, pixels);
        self.touch(key);
        while self.order.len() > PDF_RENDER_CACHE_MAX_PAGES {
            if let Some(oldest) = self.order.pop_front() {
                self.pages.remove(&oldest);
            }
        }
    }
}

#[allow(dead_code)]
pub(crate) struct PdfRenderCache {
    path: PathBuf,
    inner: Arc<Mutex<PdfCacheInner>>,
    loaded_flag: Arc<AtomicBool>,
}

#[allow(dead_code)]
impl PdfRenderCache {
    pub(crate) fn new(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            inner: Arc::new(Mutex::new(PdfCacheInner::default())),
            loaded_flag: Arc::new(AtomicBool::new(false)),
        }
    }

    fn scale_key(scale: f32) -> u32 {
        (scale.clamp(0.25, 4.0) * 100.0).round() as u32
    }

    pub(crate) fn poll_loaded(&self) -> bool {
        self.loaded_flag.swap(false, Ordering::AcqRel)
    }

    pub(crate) fn get_cached(
        &self,
        page_index: usize,
        scale: f32,
    ) -> Option<Arc<crate::sys::PdfPagePixels>> {
        let key = (page_index, Self::scale_key(scale));
        let mut guard = self.inner.lock().ok()?;
        let found = guard.pages.get(&key).cloned();
        if found.is_some() {
            guard.touch(key);
        }
        found
    }

    pub(crate) fn get_error(&self, page_index: usize, scale: f32) -> Option<String> {
        let key = (page_index, Self::scale_key(scale));
        let guard = self.inner.lock().ok()?;
        guard.errors.get(&key).cloned()
    }

    pub(crate) fn request_page(&self, page_index: usize, scale: f32, ctx: Option<&egui::Context>) {
        let key = (page_index, Self::scale_key(scale));
        let should_fetch = if let Ok(mut guard) = self.inner.lock() {
            if guard.pages.contains_key(&key) {
                guard.touch(key);
                false
            } else if guard.errors.contains_key(&key) {
                false
            } else {
                guard.in_flight.insert(key)
            }
        } else {
            false
        };
        if !should_fetch {
            return;
        }

        let path = self.path.clone();
        let inner = Arc::clone(&self.inner);
        let loaded_flag = Arc::clone(&self.loaded_flag);
        let repaint = ctx.cloned();
        enqueue_pdf_job(move || {
            let rendered = crate::sys::pdf_render_page(&path, page_index, scale);
            if let Ok(mut guard) = inner.lock() {
                match rendered {
                    Ok(pixels) => {
                        guard.insert(key, Arc::new(pixels));
                        loaded_flag.store(true, Ordering::Release);
                    }
                    Err(err) => {
                        guard.in_flight.remove(&key);
                        guard.errors.insert(key, err.to_string());
                        loaded_flag.store(true, Ordering::Release);
                    }
                }
            }
            if let Some(c) = repaint {
                c.request_repaint();
            }
        });
    }

    pub(crate) fn extract_page_text(&self, page_index: usize) -> Result<String> {
        crate::sys::pdf_extract_page_text(&self.path, page_index)
    }

    pub(crate) fn get_page_text(&self, page_index: usize) -> Option<String> {
        self.inner.lock().ok()?.page_texts.get(&page_index).cloned()
    }

    pub(crate) fn request_page_text(&self, page_index: usize, ctx: Option<&egui::Context>) {
        let should_fetch = if let Ok(mut guard) = self.inner.lock() {
            if guard.page_texts.contains_key(&page_index) {
                false
            } else {
                guard.page_text_in_flight.insert(page_index)
            }
        } else {
            false
        };
        if !should_fetch {
            return;
        }
        let path = self.path.clone();
        let inner = Arc::clone(&self.inner);
        let loaded_flag = Arc::clone(&self.loaded_flag);
        let repaint = ctx.cloned();
        enqueue_pdf_job(move || {
            let text = crate::sys::pdf_extract_page_text(&path, page_index).unwrap_or_default();
            if let Ok(mut guard) = inner.lock() {
                guard.page_text_in_flight.remove(&page_index);
                if guard.page_texts.len() >= 32 {
                    guard.page_texts.clear();
                }
                guard.page_texts.insert(page_index, text);
                loaded_flag.store(true, Ordering::Release);
            }
            if let Some(c) = repaint {
                c.request_repaint();
            }
        });
    }

    pub(crate) fn search_revision(&self) -> u64 {
        self.inner.lock().map_or(0, |g| g.search_revision)
    }

    pub(crate) fn search_text(&self, query: &str) -> Result<Vec<PdfSearchHit>> {
        Self::search_text_sync(&self.path, query)
    }

    pub(crate) fn request_search(&self, query: &str, ctx: Option<&egui::Context>) {
        let trimmed = query.trim().to_owned();
        if trimmed.is_empty() {
            if let Ok(mut guard) = self.inner.lock() {
                guard.last_search_query.clear();
                guard.search_hits.clear();
                guard.search_error = None;
                guard.search_in_flight = false;
                guard.search_revision = guard.search_revision.wrapping_add(1);
            }
            return;
        }
        let should_run = if let Ok(mut guard) = self.inner.lock() {
            if guard.last_search_query == trimmed && !guard.search_in_flight {
                false
            } else {
                guard.last_search_query = trimmed.clone();
                guard.search_in_flight = true;
                guard.search_error = None;
                guard.search_revision = guard.search_revision.wrapping_add(1);
                true
            }
        } else {
            false
        };
        if !should_run {
            return;
        }

        let path = self.path.clone();
        let inner = Arc::clone(&self.inner);
        let loaded_flag = Arc::clone(&self.loaded_flag);
        let repaint = ctx.cloned();
        enqueue_pdf_job(move || {
            let res = Self::search_text_sync(&path, &trimmed);
            if let Ok(mut guard) = inner.lock() {
                if guard.last_search_query == trimmed {
                    guard.search_in_flight = false;
                    match res {
                        Ok(hits) => guard.search_hits = hits,
                        Err(err) => {
                            guard.search_hits.clear();
                            guard.search_error = Some(err.to_string());
                        }
                    }
                    guard.search_revision = guard.search_revision.wrapping_add(1);
                    loaded_flag.store(true, Ordering::Release);
                }
            }
            if let Some(c) = repaint {
                c.request_repaint();
            }
        });
    }

    pub(crate) fn search_snapshot(&self) -> (Vec<PdfSearchHit>, bool, Option<String>) {
        self.inner.lock().map_or_else(
            |_| (Vec::new(), false, None),
            |g| {
                (
                    g.search_hits.clone(),
                    g.search_in_flight,
                    g.search_error.clone(),
                )
            },
        )
    }

    fn search_text_sync(path: &Path, query: &str) -> Result<Vec<PdfSearchHit>> {
        let pages = crate::sys::pdf_search_text(path, query)?;
        let query_lower = query.to_ascii_lowercase();
        let mut hits = Vec::with_capacity(pages.len().min(100));
        for page_index in pages.into_iter().take(100) {
            let snippet = crate::sys::pdf_extract_page_text(path, page_index)
                .ok()
                .map(|text| extract_snippet(&text, &query_lower))
                .unwrap_or_default();
            hits.push(PdfSearchHit {
                page_index,
                snippet,
            });
        }
        Ok(hits)
    }
}

fn extract_snippet(text: &str, query_lower: &str) -> String {
    let lower = text.to_ascii_lowercase();
    if let Some(idx) = lower.find(query_lower) {
        let mut start = idx.saturating_sub(36);
        while start > 0 && !text.is_char_boundary(start) {
            start -= 1;
        }
        let mut end = (idx + query_lower.len() + 64).min(text.len());
        while end < text.len() && !text.is_char_boundary(end) {
            end += 1;
        }
        text[start..end]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        truncate_chars(&text.split_whitespace().collect::<Vec<_>>().join(" "), 100)
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) struct MediaPlaybackController {
    pub(crate) tab_id: Uuid,
    pub(crate) path: PathBuf,
    pub(crate) kind: MediaKind,
    pub(crate) metadata: crate::sys::MediaMetadata,
    pub(crate) last_snapshot: Option<crate::sys::MediaPlaybackSnapshot>,
}

#[allow(dead_code)]
impl MediaPlaybackController {
    pub(crate) fn new(state: &MediaDocumentState) -> Self {
        Self {
            tab_id: Uuid::new_v4(),
            path: state.path.clone(),
            kind: state.kind,
            metadata: state.metadata,
            last_snapshot: None,
        }
    }

    pub(crate) fn is_avfoundation_playable(&self) -> bool {
        self.metadata.is_playable && (self.metadata.has_audio || self.metadata.has_video)
    }

    pub(crate) fn sync(
        &mut self,
        play: Option<bool>,
        seek_seconds: Option<f64>,
        volume: Option<f32>,
        video_rect: Option<egui::Rect>,
        visible: bool,
    ) -> Option<crate::sys::MediaPlaybackSnapshot> {
        let snap = crate::sys::media_player_sync(
            self.tab_id,
            &self.path,
            play,
            seek_seconds,
            volume,
            video_rect,
            visible,
        );
        if snap.is_some() {
            self.last_snapshot = snap;
        }
        snap
    }

    pub(crate) fn toggle_play(
        &mut self,
        video_rect: Option<egui::Rect>,
        visible: bool,
    ) -> Option<crate::sys::MediaPlaybackSnapshot> {
        let currently_playing = self.last_snapshot.is_some_and(|s| s.is_playing);
        self.sync(Some(!currently_playing), None, None, video_rect, visible)
    }

    pub(crate) fn stop(&mut self) {
        crate::sys::media_player_stop(self.tab_id);
        if let Some(snap) = self.last_snapshot.as_mut() {
            snap.is_playing = false;
        }
    }

    pub(crate) fn stop_all() {
        crate::sys::media_player_stop_all();
    }
}
