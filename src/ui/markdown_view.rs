use crate::*;

/// Read-only asset state passed into `markdown_view_with_assets`.
/// Actual file resolution and image decoding happen on background threads in
/// `src/viewer/*` and `src/git.rs` so `src/ui/markdown_view.rs` never touches
/// the filesystem.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum MarkdownImageAsset {
    Loaded {
        texture_id: egui::TextureId,
        size: [u32; 2],
    },
    Loading,
    Error(String),
}

#[allow(dead_code)]
pub(crate) type MarkdownAssetLookup = HashMap<String, MarkdownImageAsset>;

/// One bounded cache for the one rendered document on screen, shaped like
/// `EditorTextLayoutCache` next door and there for the same reason: parsing and
/// highlighting are derived state, and the rendered view is the default for
/// Markdown, so the pane a person spends the most time in was the one redoing
/// the most work every frame.
///
/// Everything a frame needs that does not depend on the frame is built here:
/// the blocks, the inline runs inside them, and every fence's layout. What is
/// left in the draw path needs `ui` — assembling a `LayoutJob` from runs takes
/// `ui.style()`, and wrapping takes `ui.available_width()`.
#[derive(Default)]
pub(crate) struct MarkdownPreviewCache {
    key: Option<MarkdownPreviewKey>,
    document: Arc<RenderedMarkdown>,
    #[cfg(test)]
    builds: usize,
}

#[derive(Clone, PartialEq, Eq)]
struct MarkdownPreviewKey {
    text: String,
    colours: SyntaxColours,
}

struct CachedMarkdownSpan {
    offset: egui::Vec2,
    /// Galley-local tight glyph rects for each wrapped row of a link span
    /// (empty for non-link spans), so wrapped links neither steal hover/click
    /// from preceding plain text nor underline across it.
    row_rects: Vec<egui::Rect>,
    galley: Arc<egui::Galley>,
}

enum CachedMarkdownLine {
    Single(u32, Arc<egui::Galley>),
    Spans {
        width_bits: u32,
        total_size: egui::Vec2,
        items: Vec<CachedMarkdownSpan>,
    },
}

#[derive(Default)]
struct MarkdownBlockLayoutSlot {
    height: f32,
    galley: Option<CachedMarkdownLine>,
    table_headers: Vec<Option<CachedMarkdownLine>>,
    table_cells: Vec<Option<CachedMarkdownLine>>,
}

type FastMarkdownAuxMap =
    HashMap<u64, Vec<(u8, String, Arc<egui::Galley>)>, std::hash::BuildHasherDefault<FastHasher>>;

#[derive(Default)]
struct MarkdownAuxGalleys {
    task_done: Option<Arc<egui::Galley>>,
    task_todo: Option<Arc<egui::Galley>>,
    bullet_dot: Option<Arc<egui::Galley>>,
    labels: FastMarkdownAuxMap,
    label_entries: usize,
}

impl MarkdownAuxGalleys {
    fn clear(&mut self) {
        self.task_done = None;
        self.task_todo = None;
        self.bullet_dot = None;
        self.labels.clear();
        self.label_entries = 0;
    }

    fn get_or_build(
        &mut self,
        ui: &egui::Ui,
        kind: u8,
        text: &str,
        size: f32,
        strong: bool,
        color: Color32,
    ) -> Arc<egui::Galley> {
        use std::hash::{Hash, Hasher};
        let build = |ui: &egui::Ui| {
            let mut job = LayoutJob::default();
            let mut rich = RichText::new(text).size(size).color(color);
            if strong {
                rich = rich.strong();
            }
            rich.append_to(
                &mut job,
                ui.style(),
                egui::FontSelection::Default,
                egui::Align::LEFT,
            );
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        if kind == 1 {
            return Arc::clone(self.task_done.get_or_insert_with(|| build(ui)));
        }
        if kind == 2 {
            return Arc::clone(self.task_todo.get_or_insert_with(|| build(ui)));
        }
        if kind == 0 && text == "•" {
            return Arc::clone(self.bullet_dot.get_or_insert_with(|| build(ui)));
        }
        let mut h = FastHasher::new();
        kind.hash(&mut h);
        text.hash(&mut h);
        let key_hash = h.finish();
        if let Some(bucket) = self.labels.get(&key_hash) {
            if let Some((_, _, galley)) = bucket.iter().find(|(k, s, _)| *k == kind && s == text) {
                return Arc::clone(galley);
            }
        }
        let galley = build(ui);
        if self.label_entries < 256 {
            self.labels.entry(key_hash).or_default().push((
                kind,
                text.to_owned(),
                Arc::clone(&galley),
            ));
            self.label_entries += 1;
        }
        galley
    }
}

#[derive(Default)]
struct MarkdownLayoutCache {
    key: Option<(u32, u32, SyntaxColours)>,
    slots: Vec<Option<MarkdownBlockLayoutSlot>>,
    code_key: Option<(u32, SyntaxColours)>,
    code_galleys: Vec<Option<Arc<egui::Galley>>>,
    aux_galleys: MarkdownAuxGalleys,
    galley_builds: usize,
    galley_hits: usize,
    span_galley_builds: usize,
    span_galley_hits: usize,
}

/// A Markdown document with everything parsed that can be parsed before there
/// is a frame to draw it into.
///
/// A rendered block rather than a `MarkdownBlock` beside a parallel vector of
/// layouts: the two had to be indexed in step, nothing in the types said so,
/// and filtering the blocks would have coloured the wrong fence. Here the
/// pairing cannot come apart. `src/markdown.rs` keeps its own types and stays a
/// parser with no drawing in it, testable without a font.
#[derive(Default)]
pub(crate) struct RenderedMarkdown {
    pub(crate) blocks: Vec<RenderedBlock>,
    pub(crate) image_urls: Vec<String>,
    layout_cache: std::sync::Mutex<MarkdownLayoutCache>,
}

impl RenderedMarkdown {
    #[cfg(test)]
    pub(crate) fn galley_builds(&self) -> usize {
        self.layout_cache
            .lock()
            .map(|c| c.galley_builds)
            .unwrap_or(0)
    }

    #[cfg(test)]
    pub(crate) fn galley_hits(&self) -> usize {
        self.layout_cache.lock().map(|c| c.galley_hits).unwrap_or(0)
    }

    #[cfg(test)]
    pub(crate) fn span_galley_builds(&self) -> usize {
        self.layout_cache
            .lock()
            .map(|c| c.span_galley_builds)
            .unwrap_or(0)
    }

    #[cfg(test)]
    pub(crate) fn span_galley_hits(&self) -> usize {
        self.layout_cache
            .lock()
            .map(|c| c.span_galley_hits)
            .unwrap_or(0)
    }
}

/// One block of a document, with its inline runs already found.
pub(crate) enum RenderedBlock {
    Heading {
        level: u8,
        spans: Vec<MarkdownSpan>,
    },
    Paragraph(Vec<MarkdownSpan>),
    Bullet {
        depth: usize,
        marker: String,
        task: Option<bool>,
        spans: Vec<MarkdownSpan>,
    },
    Quote(Vec<MarkdownSpan>),
    NestedQuote {
        depth: usize,
        spans: Vec<MarkdownSpan>,
    },
    Code {
        /// The info string as written, which is what the corner of the frame
        /// says. `fence_language` decides the colouring; this is the label.
        language: String,
        /// Coloured where the fence named a language, plain monospace where it
        /// did not — one field either way, because the frame draws one thing.
        job: LayoutJob,
    },
    Mermaid(MermaidDocument),
    MathBlock(LatexDocument),
    Rule,
    Table {
        header: Vec<String>,
        header_spans: Vec<Vec<MarkdownSpan>>,
        alignments: Vec<TableAlign>,
        rows: Vec<Vec<Vec<MarkdownSpan>>>,
    },
    FootnoteDef {
        label: String,
        spans: Vec<MarkdownSpan>,
    },
}

impl MarkdownPreviewCache {
    #[allow(dead_code)]
    pub(crate) fn matches_key(&self, text: &str, palette: &Palette) -> bool {
        let colours = SyntaxColours::from(palette);
        self.key
            .as_ref()
            .is_some_and(|key| key.text == text && key.colours == colours)
    }

    #[allow(dead_code)]
    pub(crate) fn set_rendered(
        &mut self,
        text: &str,
        palette: &Palette,
        document: RenderedMarkdown,
    ) {
        self.document = Arc::new(document);
        self.key = Some(MarkdownPreviewKey {
            text: text.to_owned(),
            colours: SyntaxColours::from(palette),
        });
        #[cfg(test)]
        {
            self.builds += 1;
        }
    }

    #[allow(dead_code)]
    pub(crate) fn cached_document(&self) -> Option<&RenderedMarkdown> {
        self.key.as_ref().map(|_| self.document.as_ref())
    }

    pub(crate) fn document_for(&mut self, text: &str, palette: &Palette) -> &RenderedMarkdown {
        let colours = SyntaxColours::from(palette);
        let cache_hit = self
            .key
            .as_ref()
            .is_some_and(|key| key.text == text && key.colours == colours);
        if !cache_hit {
            self.document = Arc::new(render_markdown(text, palette));
            self.key = Some(MarkdownPreviewKey {
                text: text.to_owned(),
                colours,
            });
            #[cfg(test)]
            {
                self.builds += 1;
            }
        }
        &self.document
    }

    pub(crate) fn document_arc_for(
        &mut self,
        text: &str,
        palette: &Palette,
    ) -> Arc<RenderedMarkdown> {
        let _ = self.document_for(text, palette);
        Arc::clone(&self.document)
    }

    #[cfg(test)]
    pub(crate) fn builds(&self) -> usize {
        self.builds
    }
}

fn fence_keyword(info: &str) -> String {
    info.split(|ch: char| ch.is_whitespace() || ch == ',')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Parse a document all the way to the point where drawing it needs a frame.
pub(crate) fn render_markdown(text: &str, palette: &Palette) -> RenderedMarkdown {
    let ast = parse_markdown_with_meta(text);
    let mut table_idx = 0usize;
    let blocks = ast
        .blocks
        .into_iter()
        .map(|block| match block {
            MarkdownBlock::Heading { level, text } => RenderedBlock::Heading {
                level,
                spans: parse_markdown_spans(&text),
            },
            MarkdownBlock::Paragraph(text) => RenderedBlock::Paragraph(parse_markdown_spans(&text)),
            MarkdownBlock::Bullet {
                depth,
                marker,
                text,
                task,
            } => RenderedBlock::Bullet {
                depth,
                marker,
                task,
                spans: parse_markdown_spans(&text),
            },
            MarkdownBlock::Quote(text) => RenderedBlock::Quote(parse_markdown_spans(&text)),
            MarkdownBlock::NestedQuote { depth, text } => RenderedBlock::NestedQuote {
                depth,
                spans: parse_markdown_spans(&text),
            },
            MarkdownBlock::Code { language, lines } => {
                let kw = fence_keyword(&language);
                if kw == "mermaid" {
                    RenderedBlock::Mermaid(parse_mermaid(&lines.join("\n")))
                } else if matches!(kw.as_str(), "math" | "latex" | "katex") {
                    RenderedBlock::MathBlock(parse_latex(&lines.join("\n"), true))
                } else {
                    // `Plain` is what `syntax_layout` reads as "leave this alone",
                    // and what it returns for it is the monospace body an
                    // unlabelled fence had before any of this existed.
                    RenderedBlock::Code {
                        job: syntax_layout(&lines.join("\n"), fence_language(&language), palette),
                        language,
                    }
                }
            }
            MarkdownBlock::MathBlock(src) => RenderedBlock::MathBlock(parse_latex(&src, true)),
            MarkdownBlock::Rule => RenderedBlock::Rule,
            MarkdownBlock::Table { header, rows } => {
                let alignments = ast
                    .table_alignments
                    .get(table_idx)
                    .cloned()
                    .unwrap_or_default();
                table_idx += 1;
                let header_spans = header
                    .iter()
                    .map(|cell| parse_markdown_spans(cell))
                    .collect();
                RenderedBlock::Table {
                    header,
                    header_spans,
                    alignments,
                    rows: rows
                        .into_iter()
                        .map(|row| row.iter().map(|cell| parse_markdown_spans(cell)).collect())
                        .collect(),
                }
            }
            MarkdownBlock::FootnoteDef { label, text } => RenderedBlock::FootnoteDef {
                label,
                spans: parse_markdown_spans(&text),
            },
        })
        .collect();
    let mut doc = RenderedMarkdown {
        blocks,
        image_urls: Vec::new(),
        layout_cache: std::sync::Mutex::default(),
    };
    doc.image_urls = extract_markdown_image_urls(&doc.blocks);
    doc
}

fn extract_markdown_image_urls(blocks: &[RenderedBlock]) -> Vec<String> {
    let mut urls = Vec::new();
    let mut push_spans = |spans: &[MarkdownSpan]| {
        for span in spans {
            if let MarkdownSpan::Image { url, .. } = span {
                if !url.is_empty() && !urls.iter().any(|existing| existing == url) {
                    urls.push(url.clone());
                }
            }
        }
    };
    for block in blocks {
        match block {
            RenderedBlock::Heading { spans, .. }
            | RenderedBlock::Paragraph(spans)
            | RenderedBlock::Bullet { spans, .. }
            | RenderedBlock::Quote(spans)
            | RenderedBlock::NestedQuote { spans, .. }
            | RenderedBlock::FootnoteDef { spans, .. } => push_spans(spans),
            RenderedBlock::Table {
                header_spans, rows, ..
            } => {
                for cell in header_spans {
                    push_spans(cell);
                }
                for row in rows {
                    for cell in row {
                        push_spans(cell);
                    }
                }
            }
            RenderedBlock::Code { .. }
            | RenderedBlock::Mermaid(_)
            | RenderedBlock::MathBlock(_)
            | RenderedBlock::Rule => {}
        }
    }
    urls
}

/// Collect unique image URLs/paths referenced in a rendered Markdown document so
/// background workers can resolve and decode relative assets without any I/O in
/// `src/ui/markdown_view.rs`.
#[allow(dead_code)]
pub(crate) fn collect_markdown_image_urls(document: &RenderedMarkdown) -> Vec<String> {
    document.image_urls.clone()
}

fn estimated_block_height(block: &RenderedBlock) -> f32 {
    match block {
        RenderedBlock::Heading { level, .. } => {
            if *level <= 2 {
                44.0
            } else {
                32.0
            }
        }
        RenderedBlock::Paragraph(_) | RenderedBlock::FootnoteDef { .. } => 26.0,
        RenderedBlock::Bullet { .. }
        | RenderedBlock::Quote(_)
        | RenderedBlock::NestedQuote { .. } => 24.0,
        RenderedBlock::Code { .. } => 64.0,
        RenderedBlock::Mermaid(_) => 180.0,
        RenderedBlock::MathBlock(_) => 56.0,
        RenderedBlock::Rule => 18.0,
        RenderedBlock::Table { rows, .. } => 28.0 + rows.len() as f32 * 24.0,
    }
}

/// Render Markdown the way a person reads it rather than the way it is stored.
///
/// This is why the app has an editor at all: agents write their plans, notes,
/// and reviews as Markdown, and a plan read as raw syntax is a plan read in the
/// wrong format. It renders what agents write — headings, lists, checklists,
/// fences, quotes, tables, links — and leaves anything else as the text it was.
pub(crate) fn markdown_view(ui: &mut egui::Ui, document: &RenderedMarkdown, palette: &Palette) {
    markdown_view_with_assets(ui, document, palette, None);
}

pub(crate) fn markdown_view_with_assets(
    ui: &mut egui::Ui,
    document: &RenderedMarkdown,
    palette: &Palette,
    assets: Option<&MarkdownAssetLookup>,
) {
    let avail_w = ui.available_width().max(1.0);
    let width_key = (avail_w.round() as u32).max(1);
    let ppp_bits = ui.ctx().pixels_per_point().to_bits();
    let colours = SyntaxColours::from(palette);
    let key = (width_key, ppp_bits, colours);
    let cull = document.blocks.len() > MARKDOWN_VIEWPORT_CULL_THRESHOLD;
    let clip = ui.clip_rect();

    let code_key = (ppp_bits, colours);
    let (mut slots, mut code_galleys, mut aux_galleys) =
        if let Ok(mut cache) = document.layout_cache.lock() {
            if cache.key.as_ref() != Some(&key) || cache.slots.len() != document.blocks.len() {
                cache.key = Some(key);
                cache.slots = (0..document.blocks.len()).map(|_| None).collect();
            }
            if cache.code_key.as_ref() != Some(&code_key)
                || cache.code_galleys.len() != document.blocks.len()
            {
                cache.code_key = Some(code_key);
                cache.code_galleys = vec![None; document.blocks.len()];
                cache.aux_galleys.clear();
            }
            (
                std::mem::take(&mut cache.slots),
                std::mem::take(&mut cache.code_galleys),
                std::mem::take(&mut cache.aux_galleys),
            )
        } else {
            (
                (0..document.blocks.len()).map(|_| None).collect(),
                vec![None; document.blocks.len()],
                MarkdownAuxGalleys::default(),
            )
        };
    let mut frame_hits = 0usize;
    let mut frame_builds = 0usize;
    let mut frame_span_hits = 0usize;
    let mut frame_span_builds = 0usize;
    let paint_aux = |ui: &mut egui::Ui, galley: Arc<egui::Galley>, color: Color32| {
        let (_, rect) = ui.allocate_space(galley.size());
        ui.painter().galley(rect.min, galley, color);
    };

    for (idx, block) in document.blocks.iter().enumerate() {
        let y = ui.cursor().top();
        if cull {
            if let Some(slot) = slots.get(idx).and_then(|s| s.as_ref()) {
                if y + slot.height < clip.top() - 300.0 || y > clip.bottom() + 300.0 {
                    ui.allocate_space(egui::vec2(avail_w, slot.height));
                    continue;
                }
            } else if y > clip.bottom() + 300.0 {
                ui.allocate_space(egui::vec2(avail_w, estimated_block_height(block)));
                continue;
            }
        }

        let y_before = ui.cursor().top();
        let mut slot = slots
            .get_mut(idx)
            .and_then(Option::take)
            .unwrap_or_default();
        match block {
            RenderedBlock::Heading { level, spans } => {
                ui.add_space(if *level <= 2 { 12.0 } else { 8.0 });
                let size = match level {
                    1 => 22.0,
                    2 => 18.0,
                    3 => 16.0,
                    _ => 14.0,
                };
                markdown_line_cached(
                    ui,
                    (idx, 0),
                    spans,
                    palette,
                    MarkdownInk {
                        size,
                        strong: true,
                        color: palette.text_strong,
                    },
                    assets,
                    &mut slot.galley,
                    &mut frame_hits,
                    &mut frame_builds,
                    &mut frame_span_hits,
                    &mut frame_span_builds,
                );
                if *level <= 2 {
                    ui.add_space(2.0);
                    ui.separator();
                }
            }
            RenderedBlock::Paragraph(spans) => {
                ui.add_space(6.0);
                markdown_line_cached(
                    ui,
                    (idx, 0),
                    spans,
                    palette,
                    MarkdownInk::body(palette),
                    assets,
                    &mut slot.galley,
                    &mut frame_hits,
                    &mut frame_builds,
                    &mut frame_span_hits,
                    &mut frame_span_builds,
                );
            }
            RenderedBlock::Bullet {
                depth,
                marker,
                task,
                spans,
            } => {
                ui.horizontal_top(|ui| {
                    ui.add_space(12.0 + *depth as f32 * 16.0);
                    if let Some(done) = task {
                        if marker != "•" {
                            let galley = aux_galleys.get_or_build(
                                ui,
                                0,
                                marker,
                                14.0,
                                false,
                                palette.accent_soft,
                            );
                            paint_aux(ui, galley, palette.accent_soft);
                        }
                        let (kind, icon, color) = if *done {
                            (1u8, ICON_TASK_DONE, palette.success)
                        } else {
                            (2u8, ICON_TASK_TODO, palette.text_faint)
                        };
                        let galley = aux_galleys.get_or_build(ui, kind, icon, 14.0, false, color);
                        paint_aux(ui, galley, color);
                    } else {
                        let galley = aux_galleys.get_or_build(
                            ui,
                            0,
                            marker,
                            14.0,
                            false,
                            palette.accent_soft,
                        );
                        paint_aux(ui, galley, palette.accent_soft);
                    }
                    markdown_line_cached(
                        ui,
                        (idx, 0),
                        spans,
                        palette,
                        MarkdownInk::body(palette),
                        assets,
                        &mut slot.galley,
                        &mut frame_hits,
                        &mut frame_builds,
                        &mut frame_span_hits,
                        &mut frame_span_builds,
                    );
                });
            }
            RenderedBlock::Quote(spans) => {
                paint_quote_block(
                    ui,
                    idx,
                    1,
                    spans,
                    palette,
                    assets,
                    &mut slot.galley,
                    &mut frame_hits,
                    &mut frame_builds,
                    &mut frame_span_hits,
                    &mut frame_span_builds,
                );
            }
            RenderedBlock::NestedQuote { depth, spans } => {
                paint_quote_block(
                    ui,
                    idx,
                    *depth,
                    spans,
                    palette,
                    assets,
                    &mut slot.galley,
                    &mut frame_hits,
                    &mut frame_builds,
                    &mut frame_span_hits,
                    &mut frame_span_builds,
                );
            }
            RenderedBlock::Code { language, job } => {
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(palette.inset)
                    .stroke(egui::Stroke::new(1.0_f32, palette.border_subtle))
                    .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        if !language.is_empty() {
                            let galley = aux_galleys.get_or_build(
                                ui,
                                3,
                                language,
                                11.5,
                                false,
                                palette.text_faint,
                            );
                            paint_aux(ui, galley, palette.text_faint);
                        }
                        if let Some(galley) = code_galleys.get(idx).and_then(|g| g.as_ref()) {
                            frame_hits += 1;
                            let (_, rect) = ui.allocate_space(galley.size());
                            ui.painter()
                                .galley(rect.min, Arc::clone(galley), palette.text);
                        } else {
                            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job.clone()));
                            frame_builds += 1;
                            if let Some(code_slot) = code_galleys.get_mut(idx) {
                                *code_slot = Some(Arc::clone(&galley));
                            }
                            let (_, rect) = ui.allocate_space(galley.size());
                            ui.painter()
                                .galley(rect.min, Arc::clone(&galley), palette.text);
                        }
                    });
            }
            RenderedBlock::Mermaid(diagram) => {
                ui.add_space(6.0);
                paint_mermaid(ui, diagram, palette);
            }
            RenderedBlock::MathBlock(math) => {
                ui.add_space(6.0);
                paint_latex(ui, math, palette);
            }
            RenderedBlock::Rule => {
                ui.add_space(SPACE_SM);
                ui.separator();
            }
            RenderedBlock::Table {
                header,
                header_spans,
                alignments,
                rows,
            } => {
                ui.add_space(SPACE_SM);
                if slot.table_headers.len() != header.len() {
                    slot.table_headers.resize_with(header.len(), || None);
                }
                let total_cells: usize = rows.iter().map(Vec::len).sum();
                if slot.table_cells.len() != total_cells {
                    slot.table_cells.resize_with(total_cells, || None);
                }
                let mut cell_idx = 0usize;
                egui::Grid::new(ui.scope_id().with(("md-table", idx)))
                    .striped(true)
                    .spacing(egui::vec2(14.0, 5.0))
                    .show(ui, |ui| {
                        let header_ink = MarkdownInk {
                            size: 13.5,
                            strong: true,
                            color: palette.text_strong,
                        };
                        for (col_idx, h_spans) in header_spans.iter().enumerate() {
                            let align =
                                alignments.get(col_idx).copied().unwrap_or(TableAlign::None);
                            paint_aligned_table_cell(ui, align, |ui| {
                                if let Some(h_slot) = slot.table_headers.get_mut(col_idx) {
                                    markdown_line_cached(
                                        ui,
                                        (idx, 10_000 + col_idx),
                                        h_spans,
                                        palette,
                                        header_ink,
                                        assets,
                                        h_slot,
                                        &mut frame_hits,
                                        &mut frame_builds,
                                        &mut frame_span_hits,
                                        &mut frame_span_builds,
                                    );
                                } else {
                                    markdown_line_with_assets(
                                        ui, h_spans, palette, header_ink, assets,
                                    );
                                }
                            });
                        }
                        ui.end_row();
                        for row in rows {
                            for (col_idx, cell) in row.iter().enumerate() {
                                let align =
                                    alignments.get(col_idx).copied().unwrap_or(TableAlign::None);
                                paint_aligned_table_cell(ui, align, |ui| {
                                    if let Some(cell_slot) = slot.table_cells.get_mut(cell_idx) {
                                        markdown_line_cached(
                                            ui,
                                            (idx, cell_idx + 1),
                                            cell,
                                            palette,
                                            MarkdownInk::body(palette),
                                            assets,
                                            cell_slot,
                                            &mut frame_hits,
                                            &mut frame_builds,
                                            &mut frame_span_hits,
                                            &mut frame_span_builds,
                                        );
                                    } else {
                                        markdown_line_with_assets(
                                            ui,
                                            cell,
                                            palette,
                                            MarkdownInk::body(palette),
                                            assets,
                                        );
                                    }
                                });
                                cell_idx += 1;
                            }
                            ui.end_row();
                        }
                    });
            }
            RenderedBlock::FootnoteDef { label, spans } => {
                ui.add_space(SPACE_XS);
                ui.horizontal_top(|ui| {
                    let badge = format!("[^{label}]");
                    let galley =
                        aux_galleys.get_or_build(ui, 5, &badge, 12.0, true, palette.accent_soft);
                    paint_aux(ui, galley, palette.accent_soft);
                    markdown_line_cached(
                        ui,
                        (idx, 0),
                        spans,
                        palette,
                        MarkdownInk {
                            size: 13.0,
                            strong: false,
                            color: palette.text_muted,
                        },
                        assets,
                        &mut slot.galley,
                        &mut frame_hits,
                        &mut frame_builds,
                        &mut frame_span_hits,
                        &mut frame_span_builds,
                    );
                });
            }
        }
        slot.height = (ui.cursor().top() - y_before - ui.spacing().item_spacing.y).max(0.0);
        if let Some(target) = slots.get_mut(idx) {
            *target = Some(slot);
        }
    }

    if let Ok(mut cache) = document.layout_cache.lock() {
        cache.galley_hits += frame_hits;
        cache.galley_builds += frame_builds;
        cache.span_galley_hits += frame_span_hits;
        cache.span_galley_builds += frame_span_builds;
        if cache.key.as_ref() == Some(&key) {
            cache.slots = slots;
        }
        if cache.code_key.as_ref() == Some(&code_key) {
            cache.code_galleys = code_galleys;
            cache.aux_galleys = aux_galleys;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_quote_block(
    ui: &mut egui::Ui,
    idx: usize,
    depth: usize,
    spans: &[MarkdownSpan],
    palette: &Palette,
    assets: Option<&MarkdownAssetLookup>,
    slot: &mut Option<CachedMarkdownLine>,
    hits: &mut usize,
    builds: &mut usize,
    span_hits: &mut usize,
    span_builds: &mut usize,
) {
    ui.add_space(SPACE_XS);
    ui.horizontal_top(|ui| {
        if depth > 1 {
            ui.add_space(((depth - 1) as f32) * 14.0);
        }
        let resp = egui::Frame::new()
            .fill(palette.card)
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin {
                left: 12,
                right: 10,
                top: 6,
                bottom: 6,
            })
            .show(ui, |ui| {
                markdown_line_cached(
                    ui,
                    (idx, 0),
                    spans,
                    palette,
                    MarkdownInk {
                        size: 14.0,
                        strong: false,
                        color: palette.text_muted,
                    },
                    assets,
                    slot,
                    hits,
                    builds,
                    span_hits,
                    span_builds,
                );
            })
            .response;
        let bar_x = resp.rect.left() + 3.0;
        ui.painter().vline(
            bar_x,
            (resp.rect.top() + 4.0)..=(resp.rect.bottom() - 4.0),
            egui::Stroke::new(2.5, palette.accent_soft),
        );
    });
}

fn paint_aligned_table_cell(
    ui: &mut egui::Ui,
    align: TableAlign,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    match align {
        TableAlign::Center => {
            ui.with_layout(egui::Layout::top_down(egui::Align::Center), add_contents);
        }
        TableAlign::Right => {
            ui.with_layout(egui::Layout::top_down(egui::Align::Max), add_contents);
        }
        TableAlign::Left | TableAlign::None => {
            add_contents(ui);
        }
    }
}

fn has_widget_spans(spans: &[MarkdownSpan]) -> bool {
    spans.iter().any(|span| {
        matches!(
            span,
            MarkdownSpan::Link { .. } | MarkdownSpan::Image { .. } | MarkdownSpan::MathInline(_)
        )
    })
}

fn has_only_link_widgets(spans: &[MarkdownSpan]) -> bool {
    spans
        .iter()
        .any(|span| matches!(span, MarkdownSpan::Link { .. }))
        && !spans.iter().any(|span| {
            matches!(
                span,
                MarkdownSpan::Image { .. } | MarkdownSpan::MathInline(_)
            )
        })
}

#[allow(clippy::too_many_arguments)]
fn markdown_line_cached(
    ui: &mut egui::Ui,
    line_salt: (usize, usize),
    spans: &[MarkdownSpan],
    palette: &Palette,
    ink: MarkdownInk,
    assets: Option<&MarkdownAssetLookup>,
    slot: &mut Option<CachedMarkdownLine>,
    hits: &mut usize,
    builds: &mut usize,
    span_hits: &mut usize,
    span_builds: &mut usize,
) {
    let avail_w = ui.available_width();
    let width_bits = avail_w.to_bits();

    if spans.iter().any(|span| {
        matches!(
            span,
            MarkdownSpan::Image { .. } | MarkdownSpan::MathInline(_)
        )
    }) {
        markdown_line_with_assets(ui, spans, palette, ink, assets);
        return;
    }

    if has_only_link_widgets(spans) {
        let line_id = ui.scope_id().with(("md-line", line_salt));
        let paint_cached_spans = |ui: &mut egui::Ui,
                                  origin: egui::Pos2,
                                  items: &[CachedMarkdownSpan]| {
            for (span_idx, (span, item)) in spans.iter().zip(items.iter()).enumerate() {
                let pos = origin + item.offset;
                ui.painter()
                    .galley(pos, Arc::clone(&item.galley), ink.color);
                if let MarkdownSpan::Link { text, url } = span {
                    let mut hovered = false;
                    let mut clicked = false;
                    let mut middle_clicked = false;
                    let mut hovered_resp: Option<egui::Response> = None;
                    for (row_idx, local_row) in item.row_rects.iter().enumerate() {
                        let hit_rect = local_row.translate(pos.to_vec2());
                        let resp = ui.interact(
                            hit_rect,
                            line_id.with(("md-link", span_idx, row_idx)),
                            egui::Sense::click(),
                        );
                        if row_idx == 0 {
                            resp.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::Link, ui.is_enabled(), text)
                            });
                        }
                        if resp.hovered() {
                            hovered = true;
                            hovered_resp = Some(resp.clone());
                        }
                        if resp.clicked() {
                            clicked = true;
                        }
                        if resp.middle_clicked() {
                            middle_clicked = true;
                        }
                    }
                    if hovered {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        let stroke = egui::Stroke::new(1.0, palette.link);
                        for local_row in &item.row_rects {
                            let r = local_row.translate(pos.to_vec2());
                            ui.painter().hline(r.left()..=r.right(), r.bottom(), stroke);
                        }
                        if let Some(resp) = hovered_resp {
                            let _ = resp.on_hover_text(url);
                        }
                    }
                    if (clicked || middle_clicked) && crate::markdown::is_safe_markdown_url(url) {
                        let new_tab = middle_clicked || ui.input(|i| i.modifiers.any());
                        ui.ctx().open_url(egui::OpenUrl {
                            url: url.clone(),
                            new_tab,
                        });
                    }
                }
            }
        };

        if let Some(CachedMarkdownLine::Spans {
            width_bits: cached_width,
            total_size,
            items,
        }) = slot.as_ref()
        {
            if *cached_width == width_bits && items.len() == spans.len() {
                *span_hits += 1;
                let (_, line_rect) = ui.allocate_space(*total_size);
                paint_cached_spans(ui, line_rect.min, items);
                return;
            }
        }

        let mut raw_items = Vec::with_capacity(spans.len());
        let inner = ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for span in spans {
                let is_link = matches!(span, MarkdownSpan::Link { .. });
                let rich = match span {
                    MarkdownSpan::Link { text, .. } => {
                        RichText::new(text).size(ink.size).color(palette.link)
                    }
                    other => markdown_span_text(other, palette, ink),
                };
                let (pos, galley, _) = egui::Label::new(rich)
                    .selectable(false)
                    .sense(egui::Sense::empty())
                    .layout_in_ui(ui);
                raw_items.push((pos, galley, is_link));
            }
        });
        let origin = inner.response.rect.min;
        let total_size = inner.response.rect.size();
        let items: Vec<CachedMarkdownSpan> = raw_items
            .into_iter()
            .map(|(pos, galley, is_link)| {
                let row_rects = if is_link {
                    galley
                        .rows
                        .iter()
                        .filter_map(|row| {
                            let rr = row.rect();
                            let min_x = row.glyphs.first().map_or(rr.left(), |g| g.pos.x);
                            let max_x = row
                                .glyphs
                                .last()
                                .map_or(rr.right(), |g| g.pos.x + g.advance_width);
                            (max_x > min_x && rr.height() > 0.0).then(|| {
                                egui::Rect::from_min_max(
                                    egui::pos2(min_x, rr.top()),
                                    egui::pos2(max_x, rr.bottom()),
                                )
                            })
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                CachedMarkdownSpan {
                    offset: pos - origin,
                    row_rects,
                    galley,
                }
            })
            .collect();
        *span_builds += 1;
        paint_cached_spans(ui, origin, &items);
        *slot = Some(CachedMarkdownLine::Spans {
            width_bits,
            total_size,
            items,
        });
        return;
    }
    if let Some(CachedMarkdownLine::Single(cached_width, galley)) = slot.as_ref() {
        if *cached_width == width_bits {
            *hits += 1;
            ui.add(egui::Label::new(Arc::clone(galley)));
            return;
        }
    }
    let mut job = LayoutJob::default();
    for span in spans {
        let rich = markdown_span_text(span, palette, ink);
        rich.append_to(
            &mut job,
            ui.style(),
            egui::FontSelection::Default,
            egui::Align::LEFT,
        );
    }
    job.wrap.max_width = avail_w;
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    *builds += 1;
    *slot = Some(CachedMarkdownLine::Single(width_bits, Arc::clone(&galley)));
    ui.add(egui::Label::new(galley));
}

/// How a run of Markdown text is drawn before its own markers have their say.
#[derive(Clone, Copy)]
pub(crate) struct MarkdownInk {
    pub(crate) size: f32,
    pub(crate) strong: bool,
    pub(crate) color: Color32,
}

fn paint_inline_image(
    ui: &mut egui::Ui,
    alt: &str,
    url: &str,
    palette: &Palette,
    assets: Option<&MarkdownAssetLookup>,
) {
    match assets.and_then(|map| map.get(url)) {
        Some(MarkdownImageAsset::Loaded { texture_id, size }) => {
            let max_w = ui.available_width().clamp(64.0, 640.0);
            let max_h = 420.0;
            let raw_w = (size[0].max(1)) as f32;
            let raw_h = (size[1].max(1)) as f32;
            let scale = (max_w / raw_w).min(max_h / raw_h).min(1.0);
            let disp = egui::vec2(raw_w * scale, raw_h * scale);
            let resp = ui.add(
                egui::Image::new(egui::load::SizedTexture::new(*texture_id, disp))
                    .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL)),
            );
            let hover = if alt.is_empty() { url } else { alt };
            let _ = resp.on_hover_text(hover);
        }
        Some(MarkdownImageAsset::Loading) => {
            paint_image_placeholder(ui, alt, url, "...", palette, palette.text_muted);
        }
        Some(MarkdownImageAsset::Error(err)) => {
            paint_image_placeholder(ui, alt, err, ICON_ATTENTION, palette, palette.warning);
        }
        None => {
            paint_image_placeholder(ui, alt, url, ICON_IMAGE, palette, palette.text_muted);
        }
    }
}

fn paint_image_placeholder(
    ui: &mut egui::Ui,
    alt: &str,
    detail: &str,
    icon: &str,
    palette: &Palette,
    tint: Color32,
) {
    let label = if alt.is_empty() { detail } else { alt };
    let resp = egui::Frame::new()
        .fill(palette.card)
        .stroke(egui::Stroke::new(1.0, palette.border_subtle))
        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon).size(12.5).color(tint));
                ui.label(RichText::new(label).size(12.5).color(palette.text));
            });
        })
        .response;
    if !detail.is_empty() && detail != label {
        let _ = resp.on_hover_text(detail);
    }
}

/// One line of Markdown with its inline markers applied.
///
/// egui lays a paragraph out as one widget, so a line that mixes bold, code,
/// and a link has to be one job rather than a row of labels — a row would let
/// the line break between the pieces instead of inside them. A link, inline
/// image, or inline LaTeX run is its own widget inside `horizontal_wrapped`.
#[allow(dead_code)]
pub(crate) fn markdown_line(
    ui: &mut egui::Ui,
    spans: &[MarkdownSpan],
    palette: &Palette,
    ink: MarkdownInk,
) {
    markdown_line_with_assets(ui, spans, palette, ink, None);
}

pub(crate) fn markdown_line_with_assets(
    ui: &mut egui::Ui,
    spans: &[MarkdownSpan],
    palette: &Palette,
    ink: MarkdownInk,
    assets: Option<&MarkdownAssetLookup>,
) {
    if has_widget_spans(spans) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for span in spans {
                match span {
                    MarkdownSpan::Link { text, url } => {
                        if crate::markdown::is_safe_markdown_url(url) {
                            ui.hyperlink_to(
                                RichText::new(text).size(ink.size).color(palette.link),
                                url,
                            );
                        } else {
                            ui.label(RichText::new(text).size(ink.size).color(palette.text));
                        }
                    }
                    MarkdownSpan::Image { alt, url } => {
                        paint_inline_image(ui, alt, url, palette, assets);
                    }
                    MarkdownSpan::MathInline(expr) => {
                        thread_local! {
                            static INLINE_MATH_CACHE: std::cell::RefCell<HashMap<String, Arc<LatexDocument>>> =
                                std::cell::RefCell::new(HashMap::new());
                        }
                        let doc = INLINE_MATH_CACHE.with(|cache| {
                            let mut cache = cache.borrow_mut();
                            if let Some(existing) = cache.get(expr) {
                                return Arc::clone(existing);
                            }
                            let parsed = Arc::new(parse_latex(expr, false));
                            if cache.len() >= 512 {
                                cache.clear();
                            }
                            cache.insert(expr.clone(), Arc::clone(&parsed));
                            parsed
                        });
                        crate::viewer::latex::paint_latex_inline(ui, &doc, palette, ink.size);
                    }
                    other => {
                        ui.label(markdown_span_text(other, palette, ink));
                    }
                }
            }
        });
        return;
    }
    let mut job = LayoutJob::default();
    for span in spans {
        let rich = markdown_span_text(span, palette, ink);
        rich.append_to(
            &mut job,
            ui.style(),
            egui::FontSelection::Default,
            egui::Align::LEFT,
        );
    }
    job.wrap.max_width = ui.available_width();
    ui.add(egui::Label::new(job).wrap());
}

pub(crate) fn markdown_span_text(
    span: &MarkdownSpan,
    palette: &Palette,
    ink: MarkdownInk,
) -> RichText {
    match span {
        MarkdownSpan::Text(text) => {
            let rich = RichText::new(text).size(ink.size).color(ink.color);
            if ink.strong {
                rich.strong()
            } else {
                rich
            }
        }
        MarkdownSpan::Strong(text) => RichText::new(text)
            .size(ink.size)
            .color(palette.text_strong)
            .strong(),
        MarkdownSpan::Emphasis(text) => RichText::new(text)
            .size(ink.size)
            .color(ink.color)
            .italics(),
        // Struck-out text is text the author withdrew, so it is drawn at the
        // weight of a withdrawal: the line says it, and the fainter ink keeps a
        // page of revisions from being a page of noise.
        MarkdownSpan::Strike(text) => RichText::new(text)
            .size(ink.size)
            .color(palette.text_faint)
            .strikethrough(),
        MarkdownSpan::Code(text) => RichText::new(text)
            .monospace()
            .size(ink.size)
            .color(palette.accent_soft)
            .background_color(palette.code_bg),
        MarkdownSpan::FootnoteRef(label) => RichText::new(format!("[^{label}]"))
            .size((ink.size * 0.85).max(10.0))
            .color(palette.accent_soft)
            .background_color(palette.code_bg),
        // Handled by the caller, which needs a widget rather than a run.
        MarkdownSpan::Link { text, .. } => RichText::new(text).size(ink.size).color(palette.link),
        MarkdownSpan::Image { alt, url } => {
            let label = if alt.is_empty() { url } else { alt };
            RichText::new(format!("[{label}]"))
                .size(ink.size)
                .color(palette.text_muted)
        }
        MarkdownSpan::MathInline(expr) => RichText::new(expr)
            .monospace()
            .size(ink.size)
            .color(palette.text_strong)
            .background_color(palette.code_bg),
    }
}

impl MarkdownInk {
    fn body(palette: &Palette) -> Self {
        Self {
            size: 14.0,
            strong: false,
            color: palette.text,
        }
    }
}
