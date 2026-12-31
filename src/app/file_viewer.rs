//! Rich file viewer orchestration: bounded concurrent file opening,
//! generation-guarded updates, LRU cache eviction, async Markdown (>16 KiB)
//! with relative asset loading, and rich viewer dispatch.

use crate::*;
use std::sync::{mpsc, Mutex, OnceLock};

#[derive(Clone)]
pub(crate) struct DebugRenderedMarkdown(pub(crate) Arc<RenderedMarkdown>);

impl std::fmt::Debug for DebugRenderedMarkdown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DebugRenderedMarkdown")
            .field("blocks", &self.0.blocks.len())
            .finish()
    }
}

pub(crate) fn hash_syntax_colours(colours: &SyntaxColours) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = FastHasher::new();
    colours.hash(&mut h);
    h.finish()
}

const MAX_CONCURRENT_FILE_OPEN_WORKERS: usize = 2;
const ASYNC_MARKDOWN_THRESHOLD_BYTES: usize = 16 * 1024;
const ASYNC_MARKDOWN_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(80);
const MAX_MARKDOWN_ASSETS: usize = 48;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct MarkdownAssetKey {
    pub(crate) root: PathBuf,
    pub(crate) doc_dir: PathBuf,
    pub(crate) url: String,
}

#[derive(Clone)]
pub(crate) enum MarkdownAssetEntry {
    Loading,
    Ready {
        texture_key: ViewerTextureKey,
        pixels: Arc<ImagePixels>,
    },
    Error(String),
}

#[derive(Default)]
pub(crate) struct AsyncMarkdownRenderState {
    pub(crate) rendered_hash: u64,
    pub(crate) rendered_colours_hash: Option<u64>,
    pub(crate) document: Option<Arc<RenderedMarkdown>>,
    pub(crate) pending_hash: u64,
    pub(crate) edited_at: Option<Instant>,
    pub(crate) in_flight: bool,
}

pub(crate) struct FrameMediaRequest {
    pub(crate) doc_id: DocumentId,
    pub(crate) intent: MediaSyncIntent,
}

struct FileOpenJob {
    document: DocumentId,
    generation: u64,
    sender: Sender<BackgroundResult>,
    repaint: Option<egui::Context>,
    visible_sessions: Arc<std::sync::RwLock<HashSet<Uuid>>>,
}

struct FileOpenPool {
    tx: mpsc::Sender<FileOpenJob>,
    latest_generations: Arc<Mutex<HashMap<DocumentId, u64>>>,
}

static FILE_OPEN_POOL: OnceLock<Option<FileOpenPool>> = OnceLock::new();

fn file_open_pool() -> Option<&'static FileOpenPool> {
    FILE_OPEN_POOL
        .get_or_init(|| {
            let (tx, rx) = mpsc::channel::<FileOpenJob>();
            let rx = Arc::new(Mutex::new(rx));
            let latest_generations = Arc::new(Mutex::new(HashMap::<DocumentId, u64>::new()));

            for _ in 0..MAX_CONCURRENT_FILE_OPEN_WORKERS {
                let rx_clone = Arc::clone(&rx);
                let gens_clone = Arc::clone(&latest_generations);
                thread::spawn(move || loop {
                    let job = {
                        let Ok(guard) = rx_clone.lock() else {
                            break;
                        };
                        guard.recv()
                    };
                    let Ok(job) = job else {
                        break;
                    };
                    let is_latest = gens_clone
                        .lock()
                        .ok()
                        .and_then(|g| g.get(&job.document).copied())
                        .is_none_or(|cur| cur == job.generation);
                    if !is_latest {
                        let _ = job.sender.send(BackgroundResult::FileOpened {
                            document: job.document,
                            generation: job.generation,
                            decoded_image: None,
                            result: Err(String::from("superseded")),
                        });
                        continue;
                    }

                    let outcome = read_file_for_editing(&job.document.root, &job.document.path)
                        .map_err(|error| format!("{error:#}"));
                    let decoded_image = match &outcome {
                        Ok(FileOpenOutcome::Image { bytes, .. }) => {
                            image::load_from_memory(bytes).ok().map(|img| {
                                let rgba = img.into_rgba8();
                                Arc::new(ImagePixels {
                                    width: rgba.width(),
                                    height: rgba.height(),
                                    rgba: rgba.into_raw(),
                                })
                            })
                        }
                        _ => None,
                    };
                    let _ = job.sender.send(BackgroundResult::FileOpened {
                        document: job.document,
                        generation: job.generation,
                        decoded_image,
                        result: outcome,
                    });
                    if job.visible_sessions.read().map(|_| true).unwrap_or(true) {
                        if let Some(repaint) = job.repaint {
                            repaint.request_repaint();
                        }
                    }
                });
            }
            Some(FileOpenPool {
                tx,
                latest_generations,
            })
        })
        .as_ref()
}

pub(crate) fn default_editor_view_for_path(path: &Path) -> EditorView {
    if is_markdown(path)
        || is_image(path)
        || is_svg(path)
        || is_html(path)
        || is_pdf(path)
        || is_video(path)
        || is_audio(path)
        || is_archive(path)
        || is_tabular(path)
        || is_structured_text(path)
        || is_diff_file(path)
    {
        EditorView::Preview
    } else {
        EditorView::Edit
    }
}

pub(crate) fn hash_text_content(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = FastHasher::new();
    text.hash(&mut h);
    h.finish()
}

impl OperonApp {
    pub(crate) fn enqueue_file_open_job(&mut self, document: &DocumentId) {
        let doc = document.clone();
        let next_gen = self
            .file_open_generations
            .entry(doc.clone())
            .and_modify(|g| *g = g.saturating_add(1))
            .or_insert(1);
        let generation = *next_gen;

        self.background_tasks
            .insert(BackgroundKey::FileOpen(doc.clone()));

        if let Some(pool) = file_open_pool() {
            if let Ok(mut guard) = pool.latest_generations.lock() {
                guard.insert(doc.clone(), generation);
            }
            let job = FileOpenJob {
                document: doc.clone(),
                generation,
                sender: self.background_sender.clone(),
                repaint: self.repaint.clone(),
                visible_sessions: self.visible_sessions.clone(),
            };
            if pool.tx.send(job).is_ok() {
                return;
            }
        }

        // Fallback if worker pool failed to spawn.
        self.background_tasks
            .remove(&BackgroundKey::FileOpen(doc.clone()));
        self.spawn_background(BackgroundKey::FileOpen(doc.clone()), move || {
            let result =
                read_file_for_editing(&doc.root, &doc.path).map_err(|error| format!("{error:#}"));
            BackgroundResult::FileOpened {
                document: doc,
                generation,
                decoded_image: None,
                result,
            }
        });
    }

    pub(crate) fn apply_opened_file_with_generation(
        &mut self,
        document: &DocumentId,
        generation: u64,
        decoded_image: Option<Arc<ImagePixels>>,
        result: UiResult<FileOpenOutcome>,
    ) {
        if self
            .file_open_generations
            .get(document)
            .is_some_and(|&expected| expected != generation)
        {
            return;
        }
        if let Some(pixels) = decoded_image {
            self.document_decoded_images
                .insert(document.clone(), pixels);
        } else {
            self.document_decoded_images.remove(document);
        }
        self.apply_opened_file(document, result);
    }

    pub(crate) fn apply_opened_file(
        &mut self,
        document: &DocumentId,
        result: UiResult<FileOpenOutcome>,
    ) {
        let doc_id = document.clone();
        let Some(index) = self.document_index(document) else {
            return;
        };
        let is_active = self.active_document.as_ref() == Some(&doc_id);
        let prev_html_tab_id = match &self.open_documents[index].rich {
            Some(RichDocumentState::Html { tab_id, .. }) => Some(*tab_id),
            _ => None,
        };
        if let Some(tab_id) = prev_html_tab_id {
            self.webview_loaded_targets.remove(&tab_id);
            sys::webview_destroy(tab_id);
        }
        if let Some(RichViewerUiState::Media(m)) = self.rich_viewer_states.remove(&doc_id) {
            sys::media_player_stop(m.controller.tab_id);
        }
        if let Some(tab_id) = self.active_media_tabs.remove(&doc_id) {
            sys::media_player_stop(tab_id);
        }
        let document = &mut self.open_documents[index];
        document.save_error = None;
        document.external_change = false;
        document.viewer = None;
        document.rich = None;
        document.stamp = None;
        let mut override_view: Option<EditorView> = None;
        match result {
            Ok(FileOpenOutcome::Text(text)) if text.len() > EDITOR_FILE_MAX_BYTES => {
                document.viewer = Some(Arc::new(viewer_rows(&text)));
                document.disk = text;
                document.buffer = String::new();
                document.read_only = None;
                document.image_data = None;
            }
            Ok(FileOpenOutcome::Text(text)) => {
                document.disk = text.clone();
                document.buffer = text;
                document.read_only = None;
                document.image_data = None;
            }
            Ok(FileOpenOutcome::Html {
                source,
                path,
                stamp,
            }) => {
                let too_large = source.len() > EDITOR_FILE_MAX_BYTES;
                if too_large {
                    document.viewer = Some(Arc::new(viewer_rows(&source)));
                    document.disk = source;
                    document.buffer = String::new();
                    override_view = Some(EditorView::Edit);
                } else {
                    document.disk = source.clone();
                    document.buffer = source;
                }
                document.rich = Some(RichDocumentState::Html {
                    path,
                    tab_id: Uuid::new_v4(),
                });
                document.stamp = Some(stamp);
                document.read_only = None;
                document.image_data = None;
            }
            Ok(FileOpenOutcome::Svg {
                source,
                parsed,
                stamp,
            }) => {
                if source.len() > EDITOR_FILE_MAX_BYTES {
                    document.viewer = Some(Arc::new(viewer_rows(&source)));
                    document.disk = source;
                    document.buffer = String::new();
                } else {
                    document.disk = source.clone();
                    document.buffer = source;
                }
                document.rich = Some(RichDocumentState::Svg { parsed });
                document.stamp = Some(stamp);
                document.read_only = None;
                document.image_data = None;
            }
            Ok(FileOpenOutcome::Structured {
                text,
                parsed,
                stamp,
            }) => {
                if text.len() > EDITOR_FILE_MAX_BYTES {
                    document.viewer = Some(Arc::new(viewer_rows(&text)));
                    document.disk = text;
                    document.buffer = String::new();
                } else {
                    document.disk = text.clone();
                    document.buffer = text;
                }
                document.rich = Some(RichDocumentState::Structured(parsed));
                document.stamp = Some(stamp);
                document.read_only = None;
                document.image_data = None;
            }
            Ok(FileOpenOutcome::Tabular { text, table, stamp }) => {
                if text.len() > EDITOR_FILE_MAX_BYTES {
                    document.viewer = Some(Arc::new(viewer_rows(&text)));
                    document.disk = text;
                    document.buffer = String::new();
                } else {
                    document.disk = text.clone();
                    document.buffer = text;
                }
                document.rich = Some(RichDocumentState::Tabular(table));
                document.stamp = Some(stamp);
                document.read_only = None;
                document.image_data = None;
            }
            Ok(FileOpenOutcome::DiffDoc { text, files, stamp }) => {
                if text.len() > EDITOR_FILE_MAX_BYTES {
                    document.viewer = Some(Arc::new(viewer_rows(&text)));
                    document.disk = text;
                    document.buffer = String::new();
                } else {
                    document.disk = text.clone();
                    document.buffer = text;
                }
                document.rich = Some(RichDocumentState::DiffDoc(files));
                document.stamp = Some(stamp);
                document.read_only = None;
                document.image_data = None;
            }
            Ok(FileOpenOutcome::PagedText(source)) => {
                document.stamp = Some(source.stamp);
                document.rich = Some(RichDocumentState::PagedText(source));
                document.disk = String::new();
                document.buffer = String::new();
                document.read_only = None;
                document.image_data = None;
                override_view = Some(EditorView::Preview);
            }
            Ok(FileOpenOutcome::BinaryHex(source)) => {
                document.stamp = Some(source.stamp);
                document.rich = Some(RichDocumentState::BinaryHex(source));
                document.disk = String::new();
                document.buffer = String::new();
                document.read_only = None;
                document.image_data = None;
                override_view = Some(EditorView::Preview);
            }
            Ok(FileOpenOutcome::Pdf(pdf)) => {
                document.stamp = Some(pdf.stamp);
                document.rich = Some(RichDocumentState::Pdf(pdf));
                document.disk = String::new();
                document.buffer = String::new();
                document.read_only = None;
                document.image_data = None;
                override_view = Some(EditorView::Preview);
            }
            Ok(FileOpenOutcome::Media(media)) => {
                document.stamp = Some(media.stamp);
                document.rich = Some(RichDocumentState::Media(media));
                document.disk = String::new();
                document.buffer = String::new();
                document.read_only = None;
                document.image_data = None;
                override_view = Some(EditorView::Preview);
            }
            Ok(FileOpenOutcome::Archive(archive)) => {
                document.stamp = Some(archive.stamp);
                document.rich = Some(RichDocumentState::Archive(archive));
                document.disk = String::new();
                document.buffer = String::new();
                document.read_only = None;
                document.image_data = None;
                override_view = Some(EditorView::Preview);
            }
            Ok(FileOpenOutcome::Image {
                bytes,
                width,
                height,
            }) => {
                document.disk = String::new();
                document.buffer = String::new();
                document.image_data = Some(ImageDocumentData {
                    bytes,
                    width,
                    height,
                });
                document.read_only = None;
                override_view = Some(EditorView::Preview);
            }
            Ok(FileOpenOutcome::Unopenable(reason)) => {
                document.disk = String::new();
                document.buffer = String::new();
                document.read_only = Some(reason);
                document.image_data = None;
            }
            Err(error) => {
                document.disk = String::new();
                document.buffer = String::new();
                document.read_only =
                    Some(tf!("ファイルを開けませんでした: {error}", error = error));
                document.image_data = None;
            }
        }
        if let Some(view) = override_view {
            self.workspace_editor_views.insert(doc_id.clone(), view);
            if is_active {
                self.editor_view = view;
            }
        }
        self.markdown_async_renders.remove(&doc_id);
        self.touch_document_lru(&doc_id);
        self.evict_inactive_document_caches();
    }

    pub(crate) fn touch_document_lru(&mut self, document: &DocumentId) {
        if let Some(pos) = self.document_lru.iter().position(|d| d == document) {
            self.document_lru.remove(pos);
        }
        self.document_lru.push_back(document.clone());
    }

    /// Keep at most `MAX_HOT_DOCUMENT_CACHES` inactive documents' heavy UI/PDF/
    /// media/streaming caches hot in memory and stop any evicted media player.
    pub(crate) fn evict_inactive_document_caches(&mut self) {
        // First drop entries for closed documents.
        let open_ids: HashSet<DocumentId> =
            self.open_documents.iter().map(OpenDocument::id).collect();
        self.document_lru.retain(|id| open_ids.contains(id));

        let closed_media: Vec<DocumentId> = self
            .active_media_tabs
            .keys()
            .filter(|id| !open_ids.contains(*id))
            .cloned()
            .collect();
        for id in closed_media {
            if let Some(tab_id) = self.active_media_tabs.remove(&id) {
                sys::media_player_stop(tab_id);
            }
        }
        self.rich_viewer_states
            .retain(|id, _| open_ids.contains(id));
        self.markdown_split_states
            .retain(|id, _| open_ids.contains(id));
        self.markdown_async_renders
            .retain(|id, _| open_ids.contains(id));
        self.document_decoded_images
            .retain(|id, _| open_ids.contains(id));

        while self.document_lru.len() > MAX_HOT_DOCUMENT_CACHES {
            let Some(oldest) = self.document_lru.pop_front() else {
                break;
            };
            if self.active_document.as_ref() == Some(&oldest) {
                self.document_lru.push_back(oldest);
                if self.document_lru.len() <= MAX_HOT_DOCUMENT_CACHES {
                    break;
                }
                continue;
            }
            if let Some(RichViewerUiState::Media(m)) = self.rich_viewer_states.remove(&oldest) {
                sys::media_player_stop(m.controller.tab_id);
            }
            if let Some(tab_id) = self.active_media_tabs.remove(&oldest) {
                sys::media_player_stop(tab_id);
            }
            self.markdown_split_states.remove(&oldest);
            self.markdown_async_renders.remove(&oldest);
            self.document_decoded_images.remove(&oldest);
            self.viewer_texture_cache.remove_document(&oldest);
        }
    }

    pub(crate) fn on_document_closed_cleanup(&mut self, document: &DocumentId) {
        if let Some(idx) = self.document_index(document) {
            if let Some(RichDocumentState::Html { tab_id, .. }) = &self.open_documents[idx].rich {
                self.webview_loaded_targets.remove(tab_id);
                sys::webview_destroy(*tab_id);
            }
        }
        if let Some(RichViewerUiState::Media(m)) = self.rich_viewer_states.remove(document) {
            sys::media_player_stop(m.controller.tab_id);
        }
        if let Some(tab_id) = self.active_media_tabs.remove(document) {
            sys::media_player_stop(tab_id);
        }
        self.markdown_split_states.remove(document);
        self.markdown_async_renders.remove(document);
        self.document_decoded_images.remove(document);
        self.viewer_texture_cache.remove_document(document);
        self.document_lru.retain(|id| id != document);
        self.file_open_generations.remove(document);
    }

    pub(crate) fn document_supports_split(&self, index: usize) -> bool {
        let Some(doc) = self.open_documents.get(index) else {
            return false;
        };
        if doc.viewer.is_some() {
            return false;
        }
        if is_markdown(&doc.path) {
            return true;
        }
        matches!(
            doc.rich.as_ref(),
            Some(
                RichDocumentState::Html { .. }
                    | RichDocumentState::Svg { .. }
                    | RichDocumentState::Structured(_)
            )
        )
    }

    pub(crate) fn document_supports_preview(&self, index: usize) -> bool {
        let Some(doc) = self.open_documents.get(index) else {
            return false;
        };
        if doc.image_data.is_some() || is_image(&doc.path) {
            return true;
        }
        if is_markdown(&doc.path) {
            return doc.viewer.is_none();
        }
        matches!(
            doc.rich.as_ref(),
            Some(
                RichDocumentState::Html { .. }
                    | RichDocumentState::Svg { .. }
                    | RichDocumentState::Structured(_)
                    | RichDocumentState::Tabular(_)
                    | RichDocumentState::DiffDoc(_)
                    | RichDocumentState::Pdf(_)
                    | RichDocumentState::Media(_)
                    | RichDocumentState::Archive(_)
            )
        )
    }

    pub(crate) fn document_is_rich_only(&self, index: usize) -> bool {
        self.open_documents.get(index).is_some_and(|doc| {
            matches!(
                doc.rich.as_ref(),
                Some(
                    RichDocumentState::PagedText(_)
                        | RichDocumentState::BinaryHex(_)
                        | RichDocumentState::Pdf(_)
                        | RichDocumentState::Media(_)
                        | RichDocumentState::Archive(_)
                )
            )
        })
    }

    pub(crate) fn collect_markdown_asset_lookup(
        &mut self,
        ctx: &egui::Context,
        doc_id: &DocumentId,
        rendered: &RenderedMarkdown,
    ) -> MarkdownAssetLookup {
        let urls = collect_markdown_image_urls(rendered);
        let mut lookup = HashMap::new();
        if urls.is_empty() {
            return lookup;
        }
        let doc_dir = doc_id
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();

        for url in urls {
            let trimmed = url.trim();
            if trimmed.starts_with("http://")
                || trimmed.starts_with("https://")
                || trimmed.starts_with("data:")
            {
                lookup.insert(
                    url.clone(),
                    MarkdownImageAsset::Error(tr("外部 URL 画像の読み込みは無効です。").into()),
                );
                continue;
            }
            let key = MarkdownAssetKey {
                root: doc_id.root.clone(),
                doc_dir: doc_dir.clone(),
                url: url.clone(),
            };
            match self.markdown_assets.get(&key).cloned() {
                Some(MarkdownAssetEntry::Ready {
                    texture_key,
                    pixels,
                }) => {
                    let tex = if let Some(pair) = self.viewer_texture_cache.get(&texture_key) {
                        Some(pair)
                    } else {
                        self.viewer_texture_cache.insert_rgba(
                            ctx,
                            texture_key,
                            &format!("md-img-{}", url),
                            pixels.width,
                            pixels.height,
                            &pixels.rgba,
                        )
                    };
                    if let Some((handle, size)) = tex {
                        lookup.insert(
                            url,
                            MarkdownImageAsset::Loaded {
                                texture_id: handle.id(),
                                size,
                            },
                        );
                    }
                }
                Some(MarkdownAssetEntry::Loading) => {
                    lookup.insert(url, MarkdownImageAsset::Loading);
                }
                Some(MarkdownAssetEntry::Error(err)) => {
                    lookup.insert(url, MarkdownImageAsset::Error(err));
                }
                None => {
                    if self.markdown_assets.len() >= MAX_MARKDOWN_ASSETS {
                        self.markdown_assets.clear();
                    }
                    self.markdown_assets
                        .insert(key.clone(), MarkdownAssetEntry::Loading);
                    lookup.insert(url.clone(), MarkdownImageAsset::Loading);
                    let bg_key = BackgroundKey::MarkdownAsset(key.clone());
                    let root = key.root.clone();
                    let dir = key.doc_dir.clone();
                    let rel_url = key.url.clone();
                    self.spawn_background(bg_key, move || {
                        let outcome = load_markdown_asset_on_worker(&root, &dir, &rel_url);
                        BackgroundResult::MarkdownAssetLoaded { key, outcome }
                    });
                }
            }
        }
        lookup
    }

    pub(crate) fn render_markdown_for_document(
        &mut self,
        ctx: &egui::Context,
        doc_id: &DocumentId,
        index: usize,
        palette: &Palette,
        debounced: bool,
    ) -> Arc<RenderedMarkdown> {
        let text = &self.open_documents[index].buffer;
        if text.len() <= ASYNC_MARKDOWN_THRESHOLD_BYTES {
            let rendered = self.markdown_preview_cache.document_for(text, palette);
            let _ = rendered;
            // For small docs (`<= 16 KiB`), convert/clone into Arc or use direct path.
            // Callers needing `markdown_preview_cache` directly can draw right from it when small;
            // here we only allocate an Arc when async (>16 KiB) OR keep a helper below.
            return Arc::new(render_markdown(text, palette));
        }

        let hash = hash_text_content(text);
        let colours = SyntaxColours::from(palette);
        let colours_hash = hash_syntax_colours(&colours);
        let owned_text;
        let should_spawn = {
            let entry = self
                .markdown_async_renders
                .entry(doc_id.clone())
                .or_default();
            if entry.pending_hash != hash {
                entry.pending_hash = hash;
                entry.edited_at = Some(Instant::now());
            }
            let needs_build = entry.rendered_hash != hash
                || entry.rendered_colours_hash != Some(colours_hash)
                || entry.document.is_none();
            if needs_build && !entry.in_flight {
                let ready = if debounced {
                    entry
                        .edited_at
                        .is_none_or(|t| t.elapsed() >= ASYNC_MARKDOWN_DEBOUNCE)
                } else {
                    true
                };
                if ready {
                    entry.in_flight = true;
                    true
                } else {
                    ctx.request_repaint_after(ASYNC_MARKDOWN_DEBOUNCE);
                    false
                }
            } else {
                false
            }
        };
        if should_spawn {
            owned_text = text.clone();
            let doc_clone = doc_id.clone();
            let pal = *palette;
            self.spawn_background(BackgroundKey::MarkdownRender(doc_id.clone()), move || {
                let rendered = DebugRenderedMarkdown(Arc::new(render_markdown(&owned_text, &pal)));
                BackgroundResult::MarkdownRendered {
                    document: doc_clone,
                    text_hash: hash,
                    colours_hash,
                    rendered,
                }
            });
        }
        self.markdown_async_renders
            .get(doc_id)
            .and_then(|e| e.document.clone())
            .unwrap_or_else(|| Arc::new(RenderedMarkdown::default()))
    }

    pub(crate) fn ui_rich_document_preview(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        document: &DocumentId,
        index: usize,
        palette: &'static Palette,
        height: f32,
    ) {
        self.touch_document_lru(document);
        let Some(rich) = self.open_documents[index].rich.clone() else {
            // Fallback: Markdown or Image without RichDocumentState
            if let Some(image_data) = self.open_documents[index].image_data.clone() {
                self.ui_editor_image_preview(ui, document, &image_data, palette, height);
            } else {
                self.ui_markdown_preview_pane(ui, document, index, palette, height);
            }
            return;
        };

        match rich {
            RichDocumentState::PagedText(source) => {
                let state = self
                    .rich_viewer_states
                    .entry(document.clone())
                    .or_insert_with(|| {
                        RichViewerUiState::PagedText(PagedTextViewerUiState::default())
                    });
                if let RichViewerUiState::PagedText(paged_state) = state {
                    ui_paged_text_viewer(ui, document, &source, paged_state, palette, height);
                }
            }
            RichDocumentState::BinaryHex(source) => {
                let state = self
                    .rich_viewer_states
                    .entry(document.clone())
                    .or_insert_with(|| RichViewerUiState::BinaryHex(HexViewerUiState::default()));
                let action = if let RichViewerUiState::BinaryHex(hex_state) = state {
                    ui_hex_viewer(ui, document, &source, hex_state, palette, height)
                } else {
                    None
                };
                if let Some(HexViewerAction::Search {
                    needle,
                    from_offset,
                }) = action
                {
                    let doc_id = document.clone();
                    let src = Arc::clone(&source);
                    self.spawn_background(BackgroundKey::HexSearch(document.clone()), move || {
                        let res = src
                            .search_pattern_sync(&needle, from_offset)
                            .map_err(|e| format!("{e:#}"));
                        BackgroundResult::HexSearchFinished {
                            document: doc_id,
                            result: res,
                        }
                    });
                }
            }
            RichDocumentState::Tabular(table) => {
                let state = self
                    .rich_viewer_states
                    .entry(document.clone())
                    .or_insert_with(|| RichViewerUiState::Tabular(TabularViewerUiState::default()));
                if let RichViewerUiState::Tabular(tab_state) = state {
                    ui_csv_table_viewer(ui, document, &table, tab_state, palette, height);
                }
            }
            RichDocumentState::Structured(doc) => {
                let state = self
                    .rich_viewer_states
                    .entry(document.clone())
                    .or_insert_with(|| {
                        RichViewerUiState::Structured(StructuredViewerUiState::default())
                    });
                if let RichViewerUiState::Structured(struct_state) = state {
                    ui_structured_tree_viewer(ui, document, &doc, struct_state, palette, height);
                }
            }
            RichDocumentState::Archive(archive) => {
                let state = self
                    .rich_viewer_states
                    .entry(document.clone())
                    .or_insert_with(|| RichViewerUiState::Archive(ArchiveViewerUiState::default()));
                let clicked = if let RichViewerUiState::Archive(arc_state) = state {
                    ui_archive_viewer(
                        ui,
                        document,
                        &archive,
                        arc_state,
                        &mut self.viewer_texture_cache,
                        palette,
                        height,
                    )
                } else {
                    None
                };
                if let Some(entry_path) = clicked {
                    let doc_id = document.clone();
                    let arc_path = archive.path.clone();
                    let kind = archive.kind;
                    let key_entry = entry_path.clone();
                    self.spawn_background(
                        BackgroundKey::ArchivePreview(document.clone(), key_entry),
                        move || {
                            let preview =
                                crate::viewer::preview_archive_entry(&arc_path, kind, &entry_path);
                            BackgroundResult::ArchiveEntryLoaded {
                                document: doc_id,
                                preview,
                            }
                        },
                    );
                }
            }
            RichDocumentState::Svg { parsed } => {
                let state = self
                    .rich_viewer_states
                    .entry(document.clone())
                    .or_insert_with(|| RichViewerUiState::Svg(ImageSvgViewerUiState::default()));
                let action = if let RichViewerUiState::Svg(svg_state) = state {
                    ui_svg_viewer(ui, document, &parsed, svg_state, palette, height)
                } else {
                    None
                };
                if let Some(SvgViewerAction::OpenInOperonBrowser) = action {
                    let full = self.open_documents[index].absolute();
                    self.open_local_html_in_operon_browser(&full);
                }
            }
            RichDocumentState::Html { path, tab_id } => {
                self.ui_html_document_preview(ui, index, &path, tab_id, palette, height);
            }
            RichDocumentState::DiffDoc(files) => {
                let mut hunk_action = None;
                let view = DiffPaneView {
                    layout: self.store.diff_layout,
                    labels: (tr("変更前"), tr("変更後")),
                    editable: false,
                    scroll_to_change: None,
                };
                let footer = self.diff_comment_footer_height(ui, project.id);
                let pane_height = (height - 6.0 - footer).max(160.0);
                if diff_pane_with_view(
                    ui,
                    &files,
                    &mut self.collapsed_diff_files,
                    palette,
                    pane_height,
                    project.id,
                    &mut self.diff_annotations,
                    &mut hunk_action,
                    &view,
                )
                .notes_changed
                {
                    self.diff_comments_dirty = true;
                }
                self.ui_diff_comment_footer(ui, palette, project.id);
            }
            RichDocumentState::Pdf(pdf) => {
                let pdf_path = pdf.path.clone();
                let state = self
                    .rich_viewer_states
                    .entry(document.clone())
                    .or_insert_with(|| RichViewerUiState::Pdf(PdfViewerUiState::new(&pdf_path)));
                let open_ext = if let RichViewerUiState::Pdf(pdf_state) = state {
                    ui_pdf_viewer(
                        ui,
                        document,
                        &pdf,
                        pdf_state,
                        &mut self.viewer_texture_cache,
                        palette,
                        height,
                    )
                } else {
                    None
                };
                if let Some(ext_path) = open_ext {
                    self.request_system_action(tr("ファイルを開く"), move || {
                        open_path(&ext_path)
                    });
                }
            }
            RichDocumentState::Media(media) => {
                let state = self
                    .rich_viewer_states
                    .entry(document.clone())
                    .or_insert_with(|| RichViewerUiState::Media(MediaViewerUiState::new(&media)));
                let action = if let RichViewerUiState::Media(media_state) = state {
                    self.active_media_tabs
                        .insert(document.clone(), media_state.controller.tab_id);
                    ui_media_viewer(ui, document, &media, media_state, palette, height)
                } else {
                    None
                };
                match action {
                    Some(MediaViewerAction::OpenExternal(ext_path)) => {
                        self.request_system_action(tr("ファイルを開く"), move || {
                            open_path(&ext_path)
                        });
                    }
                    Some(MediaViewerAction::Sync(intent)) => {
                        self.frame_media_request = Some(FrameMediaRequest {
                            doc_id: document.clone(),
                            intent,
                        });
                    }
                    None => {}
                }
            }
        }
    }

    pub(crate) fn ui_markdown_preview_pane(
        &mut self,
        ui: &mut egui::Ui,
        document: &DocumentId,
        index: usize,
        palette: &'static Palette,
        height: f32,
    ) {
        let is_small = self.open_documents[index].buffer.len() <= ASYNC_MARKDOWN_THRESHOLD_BYTES;
        if is_small {
            let urls = {
                let doc = self
                    .markdown_preview_cache
                    .document_for(&self.open_documents[index].buffer, palette);
                collect_markdown_image_urls(doc)
            };
            let lookup = self.resolve_markdown_urls_to_lookup(ui.ctx(), document, &urls);
            egui::ScrollArea::vertical()
                .id_salt(("document-preview", document))
                .auto_shrink([false, false])
                .max_height(height)
                .show(ui, |ui| {
                    let doc = self
                        .markdown_preview_cache
                        .document_for(&self.open_documents[index].buffer, palette);
                    if lookup.is_empty() {
                        markdown_view(ui, doc, palette);
                    } else {
                        markdown_view_with_assets(ui, doc, palette, Some(&lookup));
                    }
                });
        } else {
            let ctx = ui.ctx().clone();
            let doc = self.render_markdown_for_document(&ctx, document, index, palette, false);
            let lookup = self.collect_markdown_asset_lookup(&ctx, document, &doc);
            let in_flight = self
                .markdown_async_renders
                .get(document)
                .is_some_and(|s| s.in_flight);
            if in_flight {
                ui.label(
                    RichText::new(tr("プレビューを更新しています…"))
                        .size(11.5)
                        .color(palette.text_muted),
                );
            }
            egui::ScrollArea::vertical()
                .id_salt(("document-preview", document))
                .auto_shrink([false, false])
                .max_height((height - if in_flight { 20.0 } else { 0.0 }).max(100.0))
                .show(ui, |ui| {
                    markdown_view_with_assets(
                        ui,
                        &doc,
                        palette,
                        (!lookup.is_empty()).then_some(&lookup),
                    );
                });
        }
    }

    pub(crate) fn ui_split_editor(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        document: &DocumentId,
        index: usize,
        palette: &'static Palette,
        height: f32,
    ) {
        let (
            mut ratio,
            mut scroll_sync,
            pending_preview_offset,
            last_editor_offset,
            last_preview_offset,
        ) = {
            let split_state = self
                .markdown_split_states
                .entry(document.clone())
                .or_default();
            (
                split_state.split_ratio,
                split_state.scroll_sync,
                split_state.pending_preview_offset_y.take(),
                split_state.last_editor_offset_y,
                split_state.last_preview_offset_y,
            )
        };

        ui.horizontal(|ui| {
            choice_mark(ui, palette, |ui| {
                ui.checkbox(&mut scroll_sync, tr("スクロール同期"))
            });
            if is_markdown(&document.path)
                && self.open_documents[index].buffer.len() > ASYNC_MARKDOWN_THRESHOLD_BYTES
                && self
                    .markdown_async_renders
                    .get(document)
                    .is_some_and(|s| s.in_flight)
            {
                ui.label(
                    RichText::new(tr("プレビューを更新しています…"))
                        .size(11.5)
                        .color(palette.text_muted),
                );
            }
        });

        let body_h = (height - 28.0).max(120.0);
        let avail_w = ui.available_width().max(320.0);
        let gap = DOCK_GAP;
        let left_w = ((avail_w - gap) * ratio).clamp(160.0, (avail_w - gap - 160.0).max(160.0));
        let right_w = (avail_w - gap - left_w).max(160.0);
        let mut preview_scroll: Option<(f32, f32)> = None;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, body_h),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    if self.open_documents[index].viewer.is_some() {
                        if let Some(rows) = self.open_documents[index].viewer.clone() {
                            self.ui_editor_viewer(ui, index, &rows, palette, body_h);
                        }
                    } else {
                        self.ui_editor_text(ui, index, palette, body_h);
                    }
                },
            );

            let (rule_rect, rule_resp) =
                ui.allocate_exact_size(egui::vec2(gap, body_h), egui::Sense::drag());
            let active = rule_resp.hovered() || rule_resp.dragged();
            if active {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if rule_resp.dragged() {
                let delta = rule_resp.drag_delta().x;
                if delta.is_finite() && avail_w > gap {
                    ratio = ((left_w + delta) / (avail_w - gap)).clamp(0.25, 0.75);
                }
            }
            paint_splitter_v(ui, rule_rect, palette, active);

            ui.allocate_ui_with_layout(
                egui::vec2(right_w, body_h),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    if is_markdown(&document.path) {
                        let ctx = ui.ctx().clone();
                        let mut area = egui::ScrollArea::vertical()
                            .id_salt(("split-md-preview", document))
                            .auto_shrink([false, false])
                            .max_height(body_h);
                        if scroll_sync {
                            if let Some(offset_y) = pending_preview_offset {
                                area = area.vertical_scroll_offset(offset_y);
                            }
                        }
                        if self.open_documents[index].buffer.len() <= ASYNC_MARKDOWN_THRESHOLD_BYTES
                        {
                            let urls = {
                                let doc = self
                                    .markdown_preview_cache
                                    .document_for(&self.open_documents[index].buffer, palette);
                                collect_markdown_image_urls(doc)
                            };
                            let lookup =
                                self.resolve_markdown_urls_to_lookup(&ctx, document, &urls);
                            let out = area.show(ui, |ui| {
                                let doc = self
                                    .markdown_preview_cache
                                    .document_for(&self.open_documents[index].buffer, palette);
                                markdown_view_with_assets(
                                    ui,
                                    doc,
                                    palette,
                                    (!lookup.is_empty()).then_some(&lookup),
                                );
                            });
                            let max_y = (out.content_size.y - out.inner_rect.height()).max(0.0);
                            preview_scroll = Some((out.state.clamped_offset().y, max_y));
                        } else {
                            let doc = self
                                .render_markdown_for_document(&ctx, document, index, palette, true);
                            let lookup = self.collect_markdown_asset_lookup(&ctx, document, &doc);
                            let out = area.show(ui, |ui| {
                                markdown_view_with_assets(
                                    ui,
                                    &doc,
                                    palette,
                                    (!lookup.is_empty()).then_some(&lookup),
                                );
                            });
                            let max_y = (out.content_size.y - out.inner_rect.height()).max(0.0);
                            preview_scroll = Some((out.state.clamped_offset().y, max_y));
                        }
                    } else {
                        self.ui_rich_document_preview(
                            ui, project, document, index, palette, body_h,
                        );
                    }
                },
            );
        });

        let mut request_repaint = false;
        if let Some(split_state) = self.markdown_split_states.get_mut(document) {
            split_state.split_ratio = ratio;
            split_state.scroll_sync = scroll_sync;
            if let Some((pr_y, pr_max)) = preview_scroll {
                let ed_y = split_state.editor_offset_y;
                let ed_max = split_state.editor_max_y;
                let ed_changed = (ed_y - last_editor_offset).abs() > 0.5;
                let pr_changed = (pr_y - last_preview_offset).abs() > 0.5;
                if scroll_sync {
                    if ed_changed && !pr_changed && ed_max > 0.0 && pr_max > 0.0 {
                        let target = (ed_y / ed_max).clamp(0.0, 1.0) * pr_max;
                        split_state.pending_preview_offset_y = Some(target);
                        split_state.last_preview_offset_y = target;
                        request_repaint = true;
                    } else if pr_changed && !ed_changed && pr_max > 0.0 && ed_max > 0.0 {
                        let target = (pr_y / pr_max).clamp(0.0, 1.0) * ed_max;
                        split_state.pending_editor_offset_y = Some(target);
                        split_state.last_editor_offset_y = target;
                        request_repaint = true;
                    } else if ed_changed && pr_changed && ed_max > 0.0 && pr_max > 0.0 {
                        let target = (ed_y / ed_max).clamp(0.0, 1.0) * pr_max;
                        if (target - pr_y).abs() > 1.0 {
                            split_state.pending_preview_offset_y = Some(target);
                            split_state.last_preview_offset_y = target;
                            request_repaint = true;
                        } else {
                            split_state.last_preview_offset_y = pr_y;
                        }
                    } else {
                        split_state.last_preview_offset_y = pr_y;
                    }
                } else {
                    split_state.last_preview_offset_y = pr_y;
                }
                if split_state.pending_editor_offset_y.is_none() {
                    split_state.last_editor_offset_y = ed_y;
                }
            }
        }
        if request_repaint {
            ui.ctx().request_repaint();
        }
    }

    fn resolve_markdown_urls_to_lookup(
        &mut self,
        ctx: &egui::Context,
        doc_id: &DocumentId,
        urls: &[String],
    ) -> MarkdownAssetLookup {
        let mut lookup = HashMap::new();
        if urls.is_empty() {
            return lookup;
        }
        let doc_dir = doc_id
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        for url in urls {
            let trimmed = url.trim();
            if trimmed.starts_with("http://")
                || trimmed.starts_with("https://")
                || trimmed.starts_with("data:")
            {
                lookup.insert(
                    url.clone(),
                    MarkdownImageAsset::Error(tr("外部 URL 画像の読み込みは無効です。").into()),
                );
                continue;
            }
            let key = MarkdownAssetKey {
                root: doc_id.root.clone(),
                doc_dir: doc_dir.clone(),
                url: url.clone(),
            };
            match self.markdown_assets.get(&key).cloned() {
                Some(MarkdownAssetEntry::Ready {
                    texture_key,
                    pixels,
                }) => {
                    let tex = if let Some(pair) = self.viewer_texture_cache.get(&texture_key) {
                        Some(pair)
                    } else {
                        self.viewer_texture_cache.insert_rgba(
                            ctx,
                            texture_key,
                            &format!("md-img-{url}"),
                            pixels.width,
                            pixels.height,
                            &pixels.rgba,
                        )
                    };
                    if let Some((handle, size)) = tex {
                        lookup.insert(
                            url.clone(),
                            MarkdownImageAsset::Loaded {
                                texture_id: handle.id(),
                                size,
                            },
                        );
                    }
                }
                Some(MarkdownAssetEntry::Loading) => {
                    lookup.insert(url.clone(), MarkdownImageAsset::Loading);
                }
                Some(MarkdownAssetEntry::Error(err)) => {
                    lookup.insert(url.clone(), MarkdownImageAsset::Error(err));
                }
                None => {
                    if self.markdown_assets.len() >= MAX_MARKDOWN_ASSETS {
                        self.markdown_assets.clear();
                    }
                    self.markdown_assets
                        .insert(key.clone(), MarkdownAssetEntry::Loading);
                    lookup.insert(url.clone(), MarkdownImageAsset::Loading);
                    let bg_key = BackgroundKey::MarkdownAsset(key.clone());
                    let root = key.root.clone();
                    let dir = key.doc_dir.clone();
                    let rel_url = key.url.clone();
                    self.spawn_background(bg_key, move || {
                        let outcome = load_markdown_asset_on_worker(&root, &dir, &rel_url);
                        BackgroundResult::MarkdownAssetLoaded { key, outcome }
                    });
                }
            }
        }
        lookup
    }

    /// Whether the open document at this index is one the Diff view can draw
    /// correctly.
    ///
    /// The Diff pane reads the *project's* working tree and keys its cache by
    /// `(project, relative path)`, so a document rooted at a worktree would be
    /// shown the project's diff for the same relative path — a different file,
    /// under a key that cannot tell the two apart. Refused rather than widened:
    /// widening the key would also re-key change 020's notes sidecar.
    ///
    /// Named, and called by all three places that act on it — the view switcher,
    /// the 差分を見る button, and the refresh that discards the cache. The third
    /// one used to ask nothing, so a worktree document made the project's cache
    /// be thrown away and `git diff` run one frame before the view refused to
    /// draw. Three copies of a question is how the third one goes quietly wrong.
    ///
    /// Takes the index rather than the id: the drawing site already has one, and
    /// a `DocumentId` there would rebuild two `PathBuf`s and walk the open list
    /// again, every frame — which is the cost `document_index` below exists to
    /// have removed.
    pub(crate) fn document_may_have_a_diff(&self, index: usize) -> bool {
        self.open_documents
            .get(index)
            .is_some_and(|document| document.project_rooted)
    }

    /// The document the project's file tree should mark, if any.
    ///
    /// Only the project's own file: the tree shows the project, and a document
    /// opened against a worktree has the same relative path as the project's
    /// copy, so marking that row would point at a file which is not the one on
    /// screen. Named rather than written into the tree's argument list, so the
    /// test and the drawing ask the same function.
    pub(crate) fn tree_highlighted_document(&self) -> Option<&DocumentId> {
        self.active_document.as_ref().filter(|document| {
            self.document_index(document)
                .is_some_and(|index| self.open_documents[index].project_rooted)
        })
    }

    pub(crate) fn document_index(&self, id: &DocumentId) -> Option<usize> {
        // Field by field rather than `document.id() == *id`, which allocated
        // two `PathBuf`s per candidate. This runs several times a frame.
        self.open_documents.iter().position(|document| {
            document.project == id.project && document.root == id.root && document.path == id.path
        })
    }
    /// Open a file in the editor, or bring it to the front where it is already
    /// open. Re-opening deliberately keeps the buffer as typed: clicking a file
    /// in the tree is navigation, and navigation that discarded edits would be
    /// a trap.
    pub(crate) fn open_document(&mut self, project: &Project, file: PathBuf) {
        if !project.has_folder() {
            return;
        }
        self.open_document_at(project, project.path.clone(), file);
    }

    pub(crate) fn ensure_open_document(
        &mut self,
        project: &Project,
        root: PathBuf,
        file: PathBuf,
    ) -> Option<(DocumentId, bool)> {
        if !project.has_folder() && root.as_os_str().is_empty() {
            return None;
        }
        // One spelling of a root, or the same file is two documents: two tabs,
        // two background keys, and a buffer that can reach the wrong copy. On
        // macOS `/var/x` and `/private/var/x` are the same directory and not
        // the same `PathBuf`.
        //
        // Both callers already hand a canonical root — the tree passes
        // `Project::path`, which `add_project_path` canonicalises and
        // `a_projects_stored_path_is_canonical` holds, and a click passes what
        // `document_root_for` resolved. So this is idempotent rather than
        // load-bearing, and the `unwrap_or` fires only for a root that has been
        // deleted, where the read and the save that follow fail anyway.
        let root = root.canonicalize().unwrap_or(root);
        // Both sides, or the comparison is between a canonical root and
        // whatever spelling the project happens to be stored under — and every
        // one of the project's own documents would be labelled as if it came
        // from somewhere else. `add_project_path` canonicalises today, so this
        // only bites a store written before it did or a path added by hand;
        // that is exactly the case nobody would think to try.
        let project_root = project
            .path
            .canonicalize()
            .unwrap_or_else(|_| project.path.clone());
        let id = DocumentId {
            project: project.id,
            root: root.clone(),
            path: file.clone(),
        };
        if self.document_index(&id).is_some() {
            return Some((id, false));
        }
        let project_rooted = root == project_root;
        let branch = (!project_rooted)
            .then(|| self.worktree_label(&root))
            .flatten();
        self.open_documents.push(OpenDocument {
            project: project.id,
            root,
            path: file,
            branch,
            project_rooted,
            disk: String::new(),
            buffer: String::new(),
            // Until the read lands, the file cannot be edited — an empty buffer
            // saved over a file that simply had not loaded yet would empty it.
            read_only: Some(tr("読み込んでいます…").into()),
            save_error: None,
            external_change: false,
            image_data: None,
            viewer: None,
            rich: None,
            stamp: None,
        });
        self.touch_document_lru(&id);
        self.evict_inactive_document_caches();
        self.request_file_open(&id);
        Some((id, true))
    }

    /// The same, for a file that is not under the project folder — one followed
    /// from a link in a session running in a worktree. The root travels with
    /// the document because a worktree sits beside the project, not inside it.
    pub(crate) fn open_document_at(&mut self, project: &Project, root: PathBuf, file: PathBuf) {
        let Some((id, newly_opened)) = self.ensure_open_document(project, root, file) else {
            return;
        };
        self.project_tab = ProjectTab::Files;
        if self.page == Page::Sessions {
            self.switch_workspace_project(project.id);
            self.workspace.open_over(WorkspaceTab::Document(id.clone()));
        }
        self.active_document = Some(id.clone());
        self.touch_document_lru(&id);
        self.evict_inactive_document_caches();
        if newly_opened {
            self.editor_view = default_editor_view_for_path(&id.path);
        }
    }

    pub(crate) fn open_document_in_new_window(
        &mut self,
        project: &Project,
        root: PathBuf,
        path: PathBuf,
        line: Option<usize>,
    ) {
        let Some((id, _)) = self.ensure_open_document(project, root, path) else {
            return;
        };
        self.touch_document_lru(&id);
        self.evict_inactive_document_caches();
        if let Some(existing) = self
            .detached_documents
            .iter_mut()
            .find(|window| window.id == id)
        {
            existing.focus_requested = true;
            if line.is_some() {
                existing.jump_line = line;
                existing.focus_line = line;
                existing.view = EditorView::Edit;
            }
            return;
        }
        let viewport_id = egui::ViewportId::from_hash_of(("detached-document", &id));
        let default_view = if line.is_some() {
            EditorView::Edit
        } else {
            default_editor_view_for_path(&id.path)
        };
        self.detached_documents.push(DetachedDocumentWindow {
            id,
            viewport_id,
            view: default_view,
            jump_line: line,
            focus_line: line,
            cursor_line_cache: None,
            focus_requested: true,
        });
    }

    pub(crate) fn open_document_in_split(
        &mut self,
        project: &Project,
        root: PathBuf,
        path: PathBuf,
    ) {
        let Some((id, newly_opened)) = self.ensure_open_document(project, root, path) else {
            return;
        };
        self.page = Page::Sessions;
        self.selected_project = Some(project.id);
        self.project_tab = ProjectTab::Files;
        self.switch_workspace_project(project.id);
        self.workspace
            .open_in_right_split(WorkspaceTab::Document(id.clone()), self.dock_area);
        self.active_document = Some(id.clone());
        self.terminal_focus_request = None;
        self.touch_document_lru(&id);
        self.evict_inactive_document_caches();
        if newly_opened {
            let view = default_editor_view_for_path(&id.path);
            self.editor_view = view;
            self.workspace_editor_views.insert(id, view);
        } else if let Some(&view) = self.workspace_editor_views.get(&id) {
            self.editor_view = view;
        }
    }

    pub(crate) fn apply_right_pane_file_action(
        &mut self,
        project: &Project,
        root: PathBuf,
        rel_path: PathBuf,
        is_dir: bool,
        action: RightPaneFileAction,
        ctx: &egui::Context,
    ) {
        let abs_path = root.join(&rel_path);
        match action {
            RightPaneFileAction::Open => {
                self.navigate_to_file(project, root, rel_path, None);
            }
            RightPaneFileAction::OpenInNewWindow => {
                self.open_document_in_new_window(project, root, rel_path, None);
            }
            RightPaneFileAction::OpenInSplit => {
                self.open_document_in_split(project, root, rel_path);
            }
            RightPaneFileAction::Preview => {
                self.navigate_to_file(project, root, rel_path, None);
                self.editor_view = EditorView::Preview;
                if let Some(id) = &self.active_document {
                    self.workspace_editor_views
                        .insert(id.clone(), EditorView::Preview);
                }
            }
            RightPaneFileAction::OpenDiff => {
                self.navigate_to_file(project, root, rel_path.clone(), None);
                self.editor_view = EditorView::Diff;
                if let Some(id) = &self.active_document {
                    self.workspace_editor_views
                        .insert(id.clone(), EditorView::Diff);
                }
                self.invalidate_open_editor_diff(project.id);
                self.forget_compare_data(project.id, &rel_path.to_string_lossy());
            }
            RightPaneFileAction::ToggleExpand => {
                let key = (project.id, rel_path);
                if !self.expanded_directories.remove(&key) {
                    self.expanded_directories.insert(key);
                }
            }
            RightPaneFileAction::RevealInFinder => {
                self.request_system_action_for_path(
                    tr("Finder で表示"),
                    Some(abs_path.clone()),
                    move || reveal_path(&abs_path),
                );
            }
            RightPaneFileAction::OpenWithDefaultApp => {
                self.request_system_action_for_path(
                    tr("既定のアプリで開く"),
                    Some(abs_path.clone()),
                    move || super::terminal_paths::open_path_or_reveal(&abs_path),
                );
            }
            RightPaneFileAction::OpenInExternalIde(ide) => {
                self.open_in_external_ide_action(&abs_path, ide, None);
            }
            RightPaneFileAction::CopyAbsolutePath => {
                ctx.copy_text(abs_path.display().to_string());
                self.notice_briefly(tr("パスをコピーしました。"));
            }
            RightPaneFileAction::CopyRelativePath => {
                ctx.copy_text(rel_path.display().to_string());
                self.notice_briefly(tr("相対パスをコピーしました。"));
            }
            RightPaneFileAction::CopyFileName => {
                let name = abs_path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| rel_path.display().to_string());
                ctx.copy_text(name);
                self.notice_briefly(if is_dir {
                    tr("フォルダ名をコピーしました。")
                } else {
                    tr("ファイル名をコピーしました。")
                });
            }
        }
    }

    pub(crate) fn request_file_open(&mut self, document: &DocumentId) {
        self.enqueue_file_open_job(document);
    }

    /// Write the front tab back to disk. A document with nothing to write, or
    /// one already being written, is left alone rather than queued.
    pub(crate) fn save_active_document(&mut self) {
        let Some(document) = self.active_document.clone() else {
            return;
        };
        self.save_document_by_id(&document);
    }

    pub(crate) fn apply_saved_file(
        &mut self,
        document: &DocumentId,
        stamp: Option<FileStamp>,
        result: UiResult<String>,
    ) {
        let Some(index) = self.document_index(document) else {
            return;
        };
        match result {
            Ok(written) => {
                // Which copy, when there is more than one. The format string is
                // the message id, so saying more here costs no translation row.
                let named = self.open_documents[index].named();
                let open = &mut self.open_documents[index];
                open.disk = written;
                if let Some(s) = stamp {
                    open.stamp = Some(s);
                }
                open.save_error = None;
                // The save only got here by proving the file still held what
                // this editor read, so nothing outside it is unaccounted for.
                open.external_change = false;
                self.notice_briefly(tf!("{p0} を保存しました。", p0 = named));
                // What was just written is a change git can show, so the two
                // views of it stop agreeing the moment the save lands.
                self.invalidate_project_file_views(document.project);
            }
            Err(error) => {
                self.open_documents[index].save_error = Some(error);
            }
        }
    }

    /// Close a tab, and hand the front to its neighbour the way every editor
    /// does — the tab to the right, or the one to the left where it was last.
    pub(crate) fn close_document(&mut self, document: &DocumentId) {
        self.on_document_closed_cleanup(document);
        let Some(index) = self.document_index(document) else {
            return;
        };
        let detached = self
            .detached_documents
            .iter()
            .any(|window| &window.id == document);
        if !detached {
            self.open_documents.remove(index);
        }
        if self.active_document.as_ref() != Some(document) {
            return;
        }
        let neighbour = if !detached {
            self.open_documents.get(index).or_else(|| {
                index
                    .checked_sub(1)
                    .and_then(|left| self.open_documents.get(left))
            })
        } else {
            self.open_documents
                .iter()
                .skip(index + 1)
                .chain(self.open_documents[..index].iter().rev())
                .find(|candidate| candidate.id() != *document)
        };
        self.active_document = neighbour.map(OpenDocument::id);
    }

    /// The branch a worktree is on, for the badge that says which copy of a
    /// file a tab holds. Falls back to the folder's own name, which this
    /// application derives from the branch when it makes one.
    ///
    /// Called once, when the document is opened, and the answer is kept on it.
    /// The first cut called this from the tab row, which draws every frame, and
    /// compared canonically — so every session that was not the match reached
    /// `canonicalize`, and fifteen sessions with two worktree tabs open was
    /// about ten thousand `stat` calls a second from `fn update`. A path stored
    /// by this application is already canonical (`add_project_path` and the
    /// orphan scan both canonicalise on the way in, and a worktree path is
    /// derived from a project's), so `==` is the whole comparison.
    pub(crate) fn worktree_label(&self, root: &Path) -> Option<String> {
        self.store
            .sessions
            .iter()
            .find(|session| session.worktree_path.as_deref() == Some(root))
            .and_then(|session| session.branch.clone())
            .or_else(|| {
                root.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
    }

    /// Read the file back off disk, discarding what is in the buffer. This is
    /// the way out of a save the working tree refused: an agent wrote the file
    /// while it was open, and the person has decided the agent's copy wins.
    pub(crate) fn reload_document(&mut self, document: &DocumentId) {
        if let Some(index) = self.document_index(document) {
            self.open_documents[index].save_error = None;
        }
        self.invalidate_project_file_views(document.project);
        self.request_file_open(document);
    }
}
