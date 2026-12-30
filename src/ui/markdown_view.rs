use crate::*;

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
    document: RenderedMarkdown,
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
    Code {
        /// The info string as written, which is what the corner of the frame
        /// says. `fence_language` decides the colouring; this is the label.
        language: String,
        /// Coloured where the fence named a language, plain monospace where it
        /// did not — one field either way, because the frame draws one thing.
        job: LayoutJob,
    },
    Rule,
    Table {
        header: Vec<String>,
        rows: Vec<Vec<Vec<MarkdownSpan>>>,
    },
}

impl MarkdownPreviewCache {
    pub(crate) fn document_for(&mut self, text: &str, palette: &Palette) -> &RenderedMarkdown {
        let colours = SyntaxColours::from(palette);
        let cache_hit = self
            .key
            .as_ref()
            .is_some_and(|key| key.text == text && key.colours == colours);
        if !cache_hit {
            self.document = render_markdown(text, palette);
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

    #[cfg(test)]
    pub(crate) fn builds(&self) -> usize {
        self.builds
    }
}

/// Parse a document all the way to the point where drawing it needs a frame.
pub(crate) fn render_markdown(text: &str, palette: &Palette) -> RenderedMarkdown {
    let blocks = parse_markdown(text)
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
            MarkdownBlock::Code { language, lines } => RenderedBlock::Code {
                // `Plain` is what `syntax_layout` reads as "leave this alone",
                // and what it returns for it is the monospace body an
                // unlabelled fence had before any of this existed.
                job: syntax_layout(&lines.join("\n"), fence_language(&language), palette),
                language,
            },
            MarkdownBlock::Rule => RenderedBlock::Rule,
            MarkdownBlock::Table { header, rows } => RenderedBlock::Table {
                header,
                rows: rows
                    .into_iter()
                    .map(|row| row.iter().map(|cell| parse_markdown_spans(cell)).collect())
                    .collect(),
            },
        })
        .collect();
    RenderedMarkdown {
        blocks,
        layout_cache: std::sync::Mutex::default(),
    }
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
        RenderedBlock::Paragraph(_) => 26.0,
        RenderedBlock::Bullet { .. } | RenderedBlock::Quote(_) => 24.0,
        RenderedBlock::Code { .. } => 64.0,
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
                        &mut slot.galley,
                        &mut frame_hits,
                        &mut frame_builds,
                        &mut frame_span_hits,
                        &mut frame_span_builds,
                    );
                });
            }
            RenderedBlock::Quote(spans) => {
                ui.add_space(SPACE_XS);
                egui::Frame::new()
                    .fill(palette.card)
                    .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(egui::Margin::symmetric(10, 6))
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
                            &mut slot.galley,
                            &mut frame_hits,
                            &mut frame_builds,
                            &mut frame_span_hits,
                            &mut frame_span_builds,
                        );
                    });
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
            RenderedBlock::Rule => {
                ui.add_space(SPACE_SM);
                ui.separator();
            }
            RenderedBlock::Table { header, rows } => {
                ui.add_space(SPACE_SM);
                let total_cells: usize = rows.iter().map(Vec::len).sum();
                if slot.table_cells.len() != total_cells {
                    slot.table_cells.resize_with(total_cells, || None);
                }
                let mut cell_idx = 0usize;
                egui::Grid::new(ui.scope_id().with(("md-table", idx)))
                    .striped(true)
                    .spacing(egui::vec2(14.0, 5.0))
                    .show(ui, |ui| {
                        for cell in header {
                            let galley =
                                aux_galleys.get_or_build(ui, 4, cell, 13.5, true, palette.text);
                            ui.add(egui::Label::new(galley));
                        }
                        ui.end_row();
                        for row in rows {
                            for cell in row {
                                if let Some(cell_slot) = slot.table_cells.get_mut(cell_idx) {
                                    markdown_line_cached(
                                        ui,
                                        (idx, cell_idx + 1),
                                        cell,
                                        palette,
                                        MarkdownInk::body(palette),
                                        cell_slot,
                                        &mut frame_hits,
                                        &mut frame_builds,
                                        &mut frame_span_hits,
                                        &mut frame_span_builds,
                                    );
                                } else {
                                    markdown_line(ui, cell, palette, MarkdownInk::body(palette));
                                }
                                cell_idx += 1;
                            }
                            ui.end_row();
                        }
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
fn markdown_line_cached(
    ui: &mut egui::Ui,
    line_salt: (usize, usize),
    spans: &[MarkdownSpan],
    palette: &Palette,
    ink: MarkdownInk,
    slot: &mut Option<CachedMarkdownLine>,
    hits: &mut usize,
    builds: &mut usize,
    span_hits: &mut usize,
    span_builds: &mut usize,
) {
    let avail_w = ui.available_width();
    let width_bits = avail_w.to_bits();
    if spans
        .iter()
        .any(|span| matches!(span, MarkdownSpan::Link { .. }))
    {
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
                    if clicked || middle_clicked {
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

/// One line of Markdown with its inline markers applied.
///
/// egui lays a paragraph out as one widget, so a line that mixes bold, code,
/// and a link has to be one job rather than a row of labels — a row would let
/// the line break between the pieces instead of inside them. A link is the one
/// exception: it has to be its own widget to be clickable.
///
/// Takes runs rather than text: finding them is a parse, the parse does not
/// depend on the frame, and this is called once per block per frame.
pub(crate) fn markdown_line(
    ui: &mut egui::Ui,
    spans: &[MarkdownSpan],
    palette: &Palette,
    ink: MarkdownInk,
) {
    if spans
        .iter()
        .any(|span| matches!(span, MarkdownSpan::Link { .. }))
    {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for span in spans {
                match span {
                    MarkdownSpan::Link { text, url } => {
                        ui.hyperlink_to(
                            RichText::new(text).size(ink.size).color(palette.link),
                            url,
                        );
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
        // Handled by the caller, which needs a widget rather than a run.
        MarkdownSpan::Link { text, .. } => RichText::new(text).size(ink.size).color(palette.link),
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
