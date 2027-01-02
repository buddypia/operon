//! Pure-draw rich file viewer widgets and built-in browser UI.
//!
//! Invariants enforced across this module:
//! - ZERO `std::fs::*` or synchronous file I/O (all reads run in `src/viewer/*`
//!   or `src/git.rs` on background threads).
//! - ZERO `Command::new` or subprocess spawning.
//! - ZERO `Color32::from_*` or named `Color32::*` literals (except
//!   `Color32::TRANSPARENT`) — all colours come from `Palette` roles.

use crate::viewer::browser_inspector::{concise_visual_item_label, VisualSelectionMode};
use crate::viewer::media_pdf::{MediaPlaybackController, PdfRenderCache};
use crate::viewer::svg::paint_svg;
use crate::*;
use std::collections::VecDeque;
use std::fmt::Write as _;

const MAX_PAGED_HIGHLIGHT_ROWS: usize = 256;
const MAX_STRUCTURED_DISPLAY_ROWS: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ZoomMode {
    #[default]
    Fit,
    Scale(u32), // percentage * 100, e.g. 100 => 1.0x
}

impl ZoomMode {
    pub(crate) fn scale_for(self, fit_scale: f32) -> f32 {
        match self {
            Self::Fit => fit_scale,
            Self::Scale(pct) => (pct as f32 / 100.0).clamp(0.1, 8.0),
        }
    }

    pub(crate) fn zoom_in(&mut self, current_scale: f32) {
        let base = match *self {
            Self::Fit => current_scale,
            Self::Scale(pct) => pct as f32 / 100.0,
        };
        let next = ((base * 1.25) * 100.0).round().clamp(10.0, 800.0) as u32;
        *self = Self::Scale(next);
    }

    pub(crate) fn zoom_out(&mut self, current_scale: f32) {
        let base = match *self {
            Self::Fit => current_scale,
            Self::Scale(pct) => pct as f32 / 100.0,
        };
        let next = ((base / 1.25) * 100.0).round().clamp(10.0, 800.0) as u32;
        *self = Self::Scale(next);
    }
}

#[derive(Default)]
pub(crate) struct PagedTextViewerUiState {
    pub(crate) line_jump_input: String,
    pub(crate) pending_jump_row: Option<usize>,
    cached_theme: Option<(EditorLanguage, SyntaxColours, u32)>,
    row_order: VecDeque<usize>,
    row_galleys: HashMap<usize, Arc<egui::Galley>>,
}

impl PagedTextViewerUiState {
    fn clear_galleys(&mut self) {
        self.row_order.clear();
        self.row_galleys.clear();
    }

    fn galley_for(
        &mut self,
        ui: &egui::Ui,
        row_idx: usize,
        text: &str,
        language: EditorLanguage,
        palette: &Palette,
    ) -> Arc<egui::Galley> {
        let colours = SyntaxColours::from(palette);
        let ppp_bits = ui.ctx().pixels_per_point().to_bits();
        if self.cached_theme != Some((language, colours, ppp_bits)) {
            self.clear_galleys();
            self.cached_theme = Some((language, colours, ppp_bits));
        }
        if let Some(galley) = self.row_galleys.get(&row_idx) {
            return Arc::clone(galley);
        }
        let mut job = syntax_layout(text, language, palette);
        job.wrap.max_width = f32::INFINITY;
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        self.row_galleys.insert(row_idx, Arc::clone(&galley));
        self.row_order.push_back(row_idx);
        while self.row_order.len() > MAX_PAGED_HIGHLIGHT_ROWS {
            if let Some(oldest) = self.row_order.pop_front() {
                self.row_galleys.remove(&oldest);
            }
        }
        galley
    }
}

#[derive(Default)]
pub(crate) struct HexViewerUiState {
    pub(crate) offset_input: String,
    pub(crate) search_input: String,
    pub(crate) search_as_hex: bool,
    pub(crate) pending_jump_row: Option<u64>,
    pub(crate) selected_row: Option<u64>,
    pub(crate) last_match_offset: Option<u64>,
    pub(crate) search_error: Option<String>,
    pub(crate) search_in_flight: bool,
}

pub(crate) enum HexViewerAction {
    Search { needle: Vec<u8>, from_offset: u64 },
}

type TabularSortKey = (usize, usize, String, Option<usize>, Option<bool>);

#[derive(Default)]
pub(crate) struct TabularViewerUiState {
    pub(crate) filter_query: String,
    pub(crate) sort_col: Option<usize>,
    pub(crate) sort_ascending: Option<bool>,
    cached_key: Option<TabularSortKey>,
    pub(crate) visible_indices: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum StructuredViewerMode {
    #[default]
    Tree,
    Pretty,
}

#[derive(Debug, Clone)]
pub(crate) struct FlatStructuredRow {
    pub(crate) depth: usize,
    pub(crate) node_path: String,
    pub(crate) key: String,
    pub(crate) value_preview: String,
    pub(crate) kind: StructuredNodeKind,
    pub(crate) has_children: bool,
    pub(crate) collapsed: bool,
}

#[derive(Default)]
pub(crate) struct StructuredViewerUiState {
    pub(crate) mode: StructuredViewerMode,
    pub(crate) filter_query: String,
    pub(crate) collapsed_paths: HashSet<String>,
    pub(crate) selected_path: Option<String>,
    cached_key: Option<(usize, String, u64)>,
    pub(crate) flat_rows: Vec<FlatStructuredRow>,
}

#[derive(Default)]
pub(crate) struct ArchiveViewerUiState {
    pub(crate) filter_query: String,
    pub(crate) selected_entry: Option<String>,
    pub(crate) preview: Option<ArchiveEntryPreview>,
    pub(crate) preview_loading: bool,
    cached_filter: Option<(usize, String)>,
    filtered_indices: Vec<usize>,
}

#[derive(Default)]
pub(crate) struct ImageSvgViewerUiState {
    pub(crate) zoom: ZoomMode,
    pub(crate) checkerboard: bool,
}

pub(crate) enum SvgViewerAction {
    OpenInOperonBrowser,
}

pub(crate) struct PdfViewerUiState {
    pub(crate) current_page: usize,
    pub(crate) page_input: String,
    pub(crate) zoom: ZoomMode,
    pub(crate) search_query: String,
    pub(crate) cache: Arc<PdfRenderCache>,
    pub(crate) extracted_text: Option<(usize, String)>,
    pub(crate) show_page_text: bool,
    cached_search_rev: Option<u64>,
    cached_search: (Vec<PdfSearchHit>, bool, Option<String>),
}

impl PdfViewerUiState {
    pub(crate) fn new(path: &Path) -> Self {
        Self {
            current_page: 0,
            page_input: String::from("1"),
            zoom: ZoomMode::Fit,
            search_query: String::new(),
            cache: Arc::new(PdfRenderCache::new(path)),
            extracted_text: None,
            show_page_text: false,
            cached_search_rev: None,
            cached_search: (Vec::new(), false, None),
        }
    }
}

pub(crate) struct MediaViewerUiState {
    pub(crate) controller: MediaPlaybackController,
    pub(crate) volume: f32,
    pub(crate) muted: bool,
    pub(crate) seek_draft: Option<f64>,
    pub(crate) last_video_rect: Option<egui::Rect>,
}

impl MediaViewerUiState {
    pub(crate) fn new(state: &MediaDocumentState) -> Self {
        Self {
            controller: MediaPlaybackController::new(state),
            volume: 1.0,
            muted: false,
            seek_draft: None,
            last_video_rect: None,
        }
    }
}

pub(crate) struct MediaSyncIntent {
    pub(crate) tab_id: Uuid,
    pub(crate) path: PathBuf,
    pub(crate) play: Option<bool>,
    pub(crate) seek_seconds: Option<f64>,
    pub(crate) volume: Option<f32>,
    pub(crate) video_rect: Option<egui::Rect>,
}

pub(crate) enum MediaViewerAction {
    OpenExternal(PathBuf),
    Sync(MediaSyncIntent),
}

pub(crate) struct MarkdownSplitUiState {
    pub(crate) split_ratio: f32,
    pub(crate) scroll_sync: bool,
    pub(crate) editor_offset_y: f32,
    pub(crate) editor_max_y: f32,
    pub(crate) last_editor_offset_y: f32,
    pub(crate) last_preview_offset_y: f32,
    pub(crate) pending_editor_offset_y: Option<f32>,
    pub(crate) pending_preview_offset_y: Option<f32>,
}

impl Default for MarkdownSplitUiState {
    fn default() -> Self {
        Self {
            split_ratio: 0.5,
            scroll_sync: true,
            editor_offset_y: 0.0,
            editor_max_y: 0.0,
            last_editor_offset_y: 0.0,
            last_preview_offset_y: 0.0,
            pending_editor_offset_y: None,
            pending_preview_offset_y: None,
        }
    }
}

pub(crate) enum RichViewerUiState {
    PagedText(PagedTextViewerUiState),
    BinaryHex(HexViewerUiState),
    Tabular(TabularViewerUiState),
    Structured(StructuredViewerUiState),
    Archive(ArchiveViewerUiState),
    Svg(ImageSvgViewerUiState),
    Image(ImageSvgViewerUiState),
    Pdf(PdfViewerUiState),
    Media(MediaViewerUiState),
}

#[derive(Debug, Clone)]
pub(crate) struct BrowserPortChoice {
    pub(crate) url: String,
    pub(crate) label: String,
    pub(crate) subtitle: String,
}

#[derive(Debug, Clone)]
pub(crate) struct BrowserStartLink {
    pub(crate) title: String,
    pub(crate) subtitle: String,
    pub(crate) url: String,
    pub(crate) path: Option<PathBuf>,
    pub(crate) icon: &'static str,
    pub(crate) project_id: Option<Uuid>,
    pub(crate) session_id: Option<Uuid>,
}

pub(crate) struct BrowserTabViewContext<'a> {
    pub(crate) is_hub: bool,
    pub(crate) is_split_pane: bool,
    pub(crate) split_open: bool,
    pub(crate) pane_focused: bool,
    pub(crate) is_bookmarked: bool,
    pub(crate) can_open_beside_session: bool,
    pub(crate) can_open_in_editor: bool,
    pub(crate) ports: &'a [BrowserPortChoice],
    pub(crate) bookmarks: &'a [BrowserBookmark],
    pub(crate) recent_outputs: &'a [BrowserStartLink],
    pub(crate) agent_options: &'a [(Uuid, String)],
}

impl Default for BrowserTabViewContext<'_> {
    fn default() -> Self {
        Self {
            is_hub: false,
            is_split_pane: false,
            split_open: false,
            pane_focused: true,
            is_bookmarked: false,
            can_open_beside_session: false,
            can_open_in_editor: false,
            ports: &[],
            bookmarks: &[],
            recent_outputs: &[],
            agent_options: &[],
        }
    }
}

pub(crate) enum BrowserViewAction {
    Navigate(String),
    GoBack,
    GoForward,
    Reload,
    Stop,
    FindQueryChanged(String),
    FindNext,
    FindPrev,
    CloseFind,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    OpenExternal(String),
    CopyUrl(String),
    ToggleBookmark { url: String, title: String },
    ToggleSplit,
    CloseSplit,
    OpenInBrowserHub,
    OpenBesideSession,
    OpenLocalInEditor(PathBuf),
    OpenStartOutput(BrowserStartLink),
    SetVisualMode(VisualSelectionMode),
    ToggleMotionFreeze,
    ToggleAttachScreenshot,
    RemoveVisualItem(usize),
    ClearVisualQueue,
    UpdateVisualInstruction(String),
    SelectVisualTargetAgent(Option<Uuid>),
    CopyVisualPrompt,
    SendVisualPrompt,
}

pub(crate) struct BrowserRenderOutput {
    pub(crate) actions: Vec<BrowserViewAction>,
    pub(crate) viewport_rect: Option<egui::Rect>,
    pub(crate) interacted: bool,
}

pub(crate) enum BrowserHubTabAction {
    Select(BrowserTabId),
    Close(BrowserTabId),
    NewTab,
    Duplicate(BrowserTabId),
    TogglePin(BrowserTabId),
    Reload(BrowserTabId),
    CopyUrl(String),
    SplitWith(BrowserTabId),
    CloseSplit,
    OpenBesideSession(BrowserTabId),
    CloseOthers(BrowserTabId),
    CloseToRight(BrowserTabId),
    ToggleSidebar,
    ToggleSplit,
}

pub(crate) enum BrowserBookmarkAction {
    Open(String),
    OpenNewTab(String),
    OpenSplit(String),
    CopyUrl(String),
    Remove(String),
}

pub(crate) struct SessionOutputsSessionGroup {
    pub(crate) session_id: Option<Uuid>,
    pub(crate) label: String,
    pub(crate) agent: Option<String>,
    pub(crate) branch: Option<String>,
    pub(crate) status_tone: Option<StatusTone>,
    pub(crate) items: Vec<SessionOutputItem>,
}

pub(crate) struct SessionOutputsSidebarGroup {
    pub(crate) project_name: String,
    pub(crate) sessions: Vec<SessionOutputsSessionGroup>,
}

pub(crate) enum SessionOutputsSidebarAction {
    Refresh,
    Collapse,
    OpenItem {
        item: SessionOutputItem,
        new_tab: bool,
        in_split: bool,
    },
    OpenItemBesideSession(SessionOutputItem),
    OpenItemInEditor(SessionOutputItem),
    JumpToSession(Uuid),
    CopyText {
        value: String,
        is_url: bool,
    },
    OpenExternal(SessionOutputItem),
}

fn format_byte_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.2} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GiB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn format_duration_secs(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return String::from("0:00");
    }
    let total = secs.floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub(crate) fn paint_checkerboard(painter: &egui::Painter, rect: egui::Rect, palette: &Palette) {
    let cell = 12.0_f32;
    let clipped = painter.with_clip_rect(rect);
    clipped.rect_filled(rect, egui::CornerRadius::ZERO, palette.inset);
    let cols = (rect.width() / cell).ceil() as usize;
    let rows = (rect.height() / cell).ceil() as usize;
    if cols.saturating_mul(rows) > 16_384 {
        return;
    }
    let odd_cells = cols.saturating_mul(rows).div_ceil(2);
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(odd_cells.saturating_mul(4));
    mesh.indices.reserve(odd_cells.saturating_mul(6));
    let color = palette.card;
    for r in 0..rows {
        let y0 = rect.top() + r as f32 * cell;
        let y1 = (y0 + cell).min(rect.bottom());
        for c in ((r & 1)..cols).step_by(2) {
            let x0 = rect.left() + c as f32 * cell;
            let x1 = (x0 + cell).min(rect.right());
            let base = mesh.vertices.len() as u32;
            mesh.vertices.push(egui::epaint::Vertex {
                pos: egui::pos2(x0, y0),
                uv: egui::epaint::WHITE_UV,
                color,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: egui::pos2(x1, y0),
                uv: egui::epaint::WHITE_UV,
                color,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: egui::pos2(x1, y1),
                uv: egui::epaint::WHITE_UV,
                color,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: egui::pos2(x0, y1),
                uv: egui::epaint::WHITE_UV,
                color,
            });
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    if !mesh.indices.is_empty() {
        clipped.add(egui::Shape::mesh(mesh));
    }
}

pub(crate) fn ui_paged_text_viewer(
    ui: &mut egui::Ui,
    document: &DocumentId,
    source: &Arc<PagedTextSource>,
    state: &mut PagedTextViewerUiState,
    palette: &Palette,
    height: f32,
) {
    source.attach_repaint_ctx(ui.ctx());
    if source.poll_loaded() {
        ui.ctx().request_repaint();
    }

    let top = ui.cursor().top();
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(tf!(
                "{lines} 行 · {size}",
                lines = source.line_count(),
                size = format_byte_size(source.total_bytes())
            ))
            .size(12.0)
            .color(palette.text_muted),
        );
        ui.add_space(SPACE_SM);
        ui.label(
            RichText::new(tr("行へ移動:"))
                .size(12.0)
                .color(palette.text_muted),
        );
        let jump_field = ui.add(
            egui::TextEdit::singleline(&mut state.line_jump_input)
                .hint_text("1")
                .desired_width(84.0),
        );
        let enter_jump = jump_field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if enter_jump || secondary_button(ui, tr("移動")).clicked() {
            if let Ok(line) = state.line_jump_input.trim().parse::<usize>() {
                if line >= 1 {
                    state.pending_jump_row = Some(source.index.row_of_line(line));
                }
            }
        }
    });

    if source.index.lossy_utf8 {
        banner(
            ui,
            palette,
            ICON_ATTENTION,
            palette.warning,
            tr("UTF-8 以外のバイト列を含むため、一部を置換文字で表示しています。"),
        );
    }

    let used = ui.cursor().top() - top;
    let remaining = (height - used - SPACE_XS).max(120.0);
    let language = editor_language(&document.path);
    let cell = monospace_cell_size(ui);
    let total_rows = source.row_count().max(1);
    let digits = source.line_count().max(1).checked_ilog10().unwrap_or(0) as usize + 1;
    let min_width =
        cell.x * (digits + 2 + source.widest_chars().min(VIEWER_ROW_MAX_CHARS) * 2) as f32;
    let jump_offset = state
        .pending_jump_row
        .take()
        .map(|row| (row as f32 * cell.y - remaining / 3.0).max(0.0));

    editor_frame(palette).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut area = egui::ScrollArea::both()
            .id_salt(("paged-text-viewer", document))
            .auto_shrink([false, false])
            .max_height(remaining);
        if let Some(offset) = jump_offset {
            area = area.vertical_scroll_offset(offset);
        }
        area.show_rows(ui, cell.y, total_rows, |ui, visible| {
            ui.spacing_mut().interact_size.y = 0.0;
            ui.set_min_width(min_width);
            source.request_row_range(visible.start, visible.end.saturating_add(32));
            for row_idx in visible {
                ui.allocate_ui_with_layout(
                    egui::vec2(min_width, cell.y),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if let Some(row) = source.cached_row(row_idx) {
                            let num_label = match row.line_number {
                                Some(n) => format!("{n:>digits$} "),
                                None => format!("{:>digits$} ", ""),
                            };
                            let galley =
                                state.galley_for(ui, row_idx, &row.text, language, palette);
                            ui.label(
                                RichText::new(num_label)
                                    .monospace()
                                    .size(MONOSPACE_SIZE)
                                    .color(palette.text_faint),
                            );
                            ui.add(egui::Label::new(galley).wrap_mode(egui::TextWrapMode::Extend));
                        } else {
                            ui.label(
                                RichText::new(tr("読み込み中…"))
                                    .monospace()
                                    .size(MONOSPACE_SIZE)
                                    .color(palette.text_faint),
                            );
                        }
                    },
                );
            }
        });
    });
}

fn parse_hex_offset(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).ok()
    } else if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        trimmed.parse::<u64>().ok()
    } else {
        u64::from_str_radix(trimmed, 16).ok()
    }
}

fn parse_hex_pattern(raw: &str) -> Option<Vec<u8>> {
    let hex_only: String = raw
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && *c != ':')
        .collect();
    if hex_only.is_empty() || !hex_only.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(hex_only.len() / 2);
    let (chunks, _) = hex_only.as_bytes().as_chunks::<2>();
    for chunk in chunks {
        let s = std::str::from_utf8(chunk).ok()?;
        out.push(u8::from_str_radix(s, 16).ok()?);
    }
    Some(out)
}

pub(crate) fn ui_hex_viewer(
    ui: &mut egui::Ui,
    document: &DocumentId,
    source: &Arc<PagedHexSource>,
    state: &mut HexViewerUiState,
    palette: &Palette,
    height: f32,
) -> Option<HexViewerAction> {
    source.attach_repaint_ctx(ui.ctx());
    if source.poll_loaded() {
        ui.ctx().request_repaint();
    }
    let mut action = None;
    let top = ui.cursor().top();

    ui.horizontal_wrapped(|ui| {
        egui::Frame::new()
            .fill(palette.card)
            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("{ICON_HEX}  {}", source.magic.label()))
                        .size(11.5)
                        .strong()
                        .color(palette.accent_text),
                );
            });
        ui.label(
            RichText::new(tf!(
                "{size} ({bytes} バイト)",
                size = format_byte_size(source.total_bytes),
                bytes = source.total_bytes
            ))
            .size(12.0)
            .color(palette.text_muted),
        );
        ui.add_space(SPACE_SM);
        ui.label(
            RichText::new(tr("オフセット:"))
                .size(12.0)
                .color(palette.text_muted),
        );
        let off_field = ui.add(
            egui::TextEdit::singleline(&mut state.offset_input)
                .hint_text("0x0")
                .desired_width(96.0),
        );
        let off_enter = off_field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if off_enter || secondary_button(ui, tr("移動")).clicked() {
            if let Some(off) = parse_hex_offset(&state.offset_input) {
                let row = (off / 16).min(source.row_count().saturating_sub(1));
                state.pending_jump_row = Some(row);
                state.selected_row = Some(row);
            }
        }
    });

    ui.horizontal_wrapped(|ui| {
        let search_field = ui.add(
            egui::TextEdit::singleline(&mut state.search_input)
                .hint_text(if state.search_as_hex {
                    "4D 5A 90"
                } else {
                    tr("ASCII パターンを検索")
                })
                .desired_width(200.0),
        );
        choice_mark(ui, palette, |ui| {
            ui.checkbox(&mut state.search_as_hex, "Hex")
        });
        let search_enter =
            search_field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let run_search =
            !state.search_in_flight && (search_enter || secondary_button(ui, tr("検索")).clicked());
        if run_search {
            state.search_error = None;
            let needle = if state.search_as_hex {
                parse_hex_pattern(&state.search_input)
            } else if state.search_input.is_empty() {
                None
            } else {
                Some(state.search_input.as_bytes().to_vec())
            };
            match needle {
                Some(bytes) if !bytes.is_empty() => {
                    let from_offset = state
                        .last_match_offset
                        .map_or(0, |off| off.saturating_add(1))
                        .min(source.total_bytes);
                    state.search_in_flight = true;
                    action = Some(HexViewerAction::Search {
                        needle: bytes,
                        from_offset,
                    });
                }
                _ => {
                    state.search_error = Some(tr("検索パターンを正しく入力してください。").into());
                }
            }
        }
        if state.search_in_flight {
            ui.label(
                RichText::new(tr("検索中…"))
                    .size(12.0)
                    .color(palette.text_muted),
            );
        } else if let Some(off) = state.last_match_offset {
            ui.label(
                RichText::new(format!("0x{off:08X}"))
                    .monospace()
                    .size(12.0)
                    .color(palette.accent_text),
            );
        }
        if let Some(row_idx) = state.selected_row {
            if let Some((_, bytes)) = source.cached_row(row_idx) {
                if secondary_button(ui, tr("Hex をコピー")).clicked() {
                    let mut hex = String::new();
                    for (i, b) in bytes.iter().enumerate() {
                        if i > 0 {
                            hex.push(' ');
                        }
                        let _ = write!(hex, "{b:02X}");
                    }
                    ui.ctx().copy_text(hex);
                }
                if secondary_button(ui, tr("ASCII をコピー")).clicked() {
                    let ascii: String = bytes
                        .iter()
                        .map(|&b| {
                            if (0x20..=0x7E).contains(&b) {
                                b as char
                            } else {
                                '.'
                            }
                        })
                        .collect();
                    ui.ctx().copy_text(ascii);
                }
            }
        }
    });

    if let Some(err) = &state.search_error {
        banner(ui, palette, ICON_ATTENTION, palette.warning, err);
    }

    let used = ui.cursor().top() - top;
    let remaining = (height - used - SPACE_XS).max(120.0);
    if source.total_bytes == 0 {
        empty_state(ui, palette, ICON_HEX, tr("空のファイル (0 バイト) です。"));
        return action;
    }

    let cell = monospace_cell_size(ui);
    let total_rows = source.row_count().max(1);
    let display_rows = total_rows.min(usize::MAX as u64) as usize;
    let jump_offset = state
        .pending_jump_row
        .take()
        .map(|row| (row as f32 * cell.y - remaining / 3.0).max(0.0));

    editor_frame(palette).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut area = egui::ScrollArea::both()
            .id_salt(("hex-viewer", document))
            .auto_shrink([false, false])
            .max_height(remaining);
        if let Some(offset) = jump_offset {
            area = area.vertical_scroll_offset(offset);
        }
        area.show_rows(ui, cell.y, display_rows, |ui, visible| {
            ui.set_min_width(cell.x * 80.0);
            if !visible.is_empty() {
                let first_page = (visible.start as u64 * 16) / 4096;
                let last_page = (visible.end.saturating_sub(1) as u64 * 16) / 4096;
                for page_idx in first_page..=last_page.saturating_add(1) {
                    source.request_page(page_idx);
                }
            }
            for row_idx in visible {
                let row_u64 = row_idx as u64;
                let selected = state.selected_row == Some(row_u64);
                if let Some((offset, bytes)) = source.cached_row(row_u64) {
                    let mut line = String::with_capacity(80);
                    let _ = write!(line, "{offset:08X}  ");
                    for i in 0..16 {
                        if i == 8 {
                            line.push(' ');
                        }
                        if let Some(b) = bytes.get(i) {
                            let _ = write!(line, "{b:02X} ");
                        } else {
                            line.push_str("   ");
                        }
                    }
                    line.push_str(" |");
                    for &b in &bytes {
                        line.push(if (0x20..=0x7E).contains(&b) {
                            b as char
                        } else {
                            '.'
                        });
                    }
                    line.push('|');
                    let resp = ui.selectable_label(
                        selected,
                        RichText::new(line)
                            .monospace()
                            .size(MONOSPACE_SIZE)
                            .color(if selected {
                                palette.text_strong
                            } else {
                                palette.text
                            }),
                    );
                    if resp.clicked() {
                        state.selected_row = Some(row_u64);
                    }
                } else {
                    ui.label(
                        RichText::new(format!("{:08X}  …", row_u64 * 16))
                            .monospace()
                            .size(MONOSPACE_SIZE)
                            .color(palette.text_faint),
                    );
                }
            }
        });
    });

    action
}

pub(crate) fn ui_csv_table_viewer(
    ui: &mut egui::Ui,
    document: &DocumentId,
    table: &Arc<TabularDocument>,
    state: &mut TabularViewerUiState,
    palette: &Palette,
    height: f32,
) {
    let top = ui.cursor().top();
    let kind_label = if table.delimiter == '\t' {
        "TSV"
    } else {
        "CSV"
    };
    ui.horizontal_wrapped(|ui| {
        egui::Frame::new()
            .fill(palette.card)
            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("{ICON_TABLE}  {kind_label}"))
                        .size(11.5)
                        .strong()
                        .color(palette.accent_text),
                );
            });
        ui.label(
            RichText::new(tf!(
                "{rows} 行 × {cols} 列",
                rows = table.rows.len(),
                cols = table.headers.len()
            ))
            .size(12.0)
            .color(palette.text_muted),
        );
        ui.add_space(SPACE_SM);
        ui.add(
            egui::TextEdit::singleline(&mut state.filter_query)
                .hint_text(tr("テーブル内を絞り込み"))
                .desired_width(220.0),
        );
    });

    if table.truncated {
        banner(
            ui,
            palette,
            ICON_ATTENTION,
            palette.warning,
            &tf!(
                "上限を超えたため、先頭 {rows} 行までを表形式で表示しています（全 {total} 行検出）。",
                rows = table.rows.len(),
                total = table.total_rows_seen
            ),
        );
    }

    let key = (
        Arc::as_ptr(table) as usize,
        table.rows.len(),
        state.filter_query.clone(),
        state.sort_col,
        state.sort_ascending,
    );
    if state.cached_key.as_ref() != Some(&key) {
        let query = state.filter_query.trim().to_ascii_lowercase();
        let mut indices: Vec<usize> = table
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                query.is_empty()
                    || row
                        .iter()
                        .any(|cell| cell.to_ascii_lowercase().contains(&query))
            })
            .map(|(i, _)| i)
            .collect();
        if let (Some(col), Some(asc)) = (state.sort_col, state.sort_ascending) {
            let parse_num = |s: &str| s.trim().parse::<f64>().ok().filter(|n| n.is_finite());
            indices.sort_by(|&a, &b| {
                let va = table.rows[a].get(col).map_or("", String::as_str);
                let vb = table.rows[b].get(col).map_or("", String::as_str);
                let ord = match (parse_num(va), parse_num(vb)) {
                    (Some(na), Some(nb)) => na.total_cmp(&nb).then_with(|| va.cmp(vb)),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => va.cmp(vb),
                };
                if asc {
                    ord
                } else {
                    ord.reverse()
                }
            });
        }
        state.visible_indices = indices;
        state.cached_key = Some(key);
    }

    if table.headers.is_empty() && table.rows.is_empty() {
        empty_state(ui, palette, ICON_TABLE, tr("表データが空です。"));
        return;
    }

    let col_count = table.headers.len().max(1);
    let col_width = 148.0_f32;
    let total_width = (col_count as f32 * col_width).max(ui.available_width());
    let row_height = 24.0_f32;
    let used = ui.cursor().top() - top;
    let remaining = (height - used - SPACE_XS).max(120.0);

    editor_frame(palette).show(ui, |ui| {
        egui::ScrollArea::horizontal()
            .id_salt(("csv-h-scroll", document))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(total_width);
                // Sticky header row
                egui::Frame::new()
                    .fill(palette.raised)
                    .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            for (col_idx, header) in table.headers.iter().enumerate() {
                                let sort_mark = match (state.sort_col, state.sort_ascending) {
                                    (Some(c), Some(true)) if c == col_idx => {
                                        format!(" {ICON_SORT_ASCENDING}")
                                    }
                                    (Some(c), Some(false)) if c == col_idx => {
                                        format!(" {ICON_SORT_DESCENDING}")
                                    }
                                    _ => String::new(),
                                };
                                let title = if header.is_empty() {
                                    format!("Col {}", col_idx + 1)
                                } else {
                                    truncate_chars(header, 24)
                                };
                                let btn = ui.add_sized(
                                    egui::vec2(col_width, CONTROL_HEIGHT_SMALL),
                                    egui::Button::new(
                                        RichText::new(format!("{title}{sort_mark}"))
                                            .size(12.0)
                                            .strong()
                                            .color(palette.text_strong),
                                    )
                                    .stroke(egui::Stroke::NONE),
                                );
                                if btn.clicked() {
                                    if state.sort_col == Some(col_idx) {
                                        state.sort_ascending = match state.sort_ascending {
                                            Some(true) => Some(false),
                                            Some(false) => {
                                                state.sort_col = None;
                                                None
                                            }
                                            None => Some(true),
                                        };
                                    } else {
                                        state.sort_col = Some(col_idx);
                                        state.sort_ascending = Some(true);
                                    }
                                }
                            }
                        });
                    });

                let body_h = (remaining - row_height - 12.0).max(80.0);
                let visible_len = state.visible_indices.len();
                egui::ScrollArea::vertical()
                    .id_salt(("csv-v-scroll", document))
                    .auto_shrink([false, false])
                    .max_height(body_h)
                    .show_rows(ui, row_height, visible_len, |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.spacing_mut().interact_size.y = 0.0;
                        for vis_idx in range {
                            let row_idx = state.visible_indices[vis_idx];
                            let row = &table.rows[row_idx];
                            let bg = if vis_idx % 2 == 1 {
                                palette.card
                            } else {
                                palette.panel
                            };
                            egui::Frame::new().fill(bg).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    for col_idx in 0..col_count {
                                        let cell_text = row.get(col_idx).map_or("", String::as_str);
                                        let display = truncate_chars(cell_text, 40);
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(col_width, row_height),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.add_space(6.0);
                                                let lbl = ui.add(
                                                    egui::Label::new(
                                                        RichText::new(display)
                                                            .size(12.5)
                                                            .color(palette.text),
                                                    )
                                                    .truncate(),
                                                );
                                                if cell_text.chars().count() > 40 {
                                                    let _ = lbl.on_hover_text(cell_text);
                                                }
                                            },
                                        );
                                    }
                                });
                            });
                        }
                    });
            });
    });
}

fn format_badge(fmt: StructuredFormat) -> &'static str {
    match fmt {
        StructuredFormat::Json => "JSON",
        StructuredFormat::Jsonl => "JSONL",
        StructuredFormat::Yaml => "YAML",
        StructuredFormat::Toml => "TOML",
        StructuredFormat::Xml => "XML",
    }
}

fn flatten_structured_nodes(
    nodes: &[StructuredNode],
    depth: usize,
    parent_path: &str,
    filter_lower: &str,
    collapsed: &HashSet<String>,
    out: &mut Vec<FlatStructuredRow>,
) {
    for (idx, node) in nodes.iter().enumerate() {
        if out.len() >= MAX_STRUCTURED_DISPLAY_ROWS {
            return;
        }
        let node_path = if parent_path.is_empty() {
            if node.key.is_empty() {
                format!("#{idx}")
            } else {
                node.key.clone()
            }
        } else if node.key.starts_with('[') {
            format!("{parent_path}{}", node.key)
        } else {
            format!("{parent_path}.{}", node.key)
        };
        let has_children = !node.children.is_empty();
        let is_collapsed = collapsed.contains(&node_path);
        let matches = filter_lower.is_empty()
            || node.key.to_ascii_lowercase().contains(filter_lower)
            || node
                .value_preview
                .to_ascii_lowercase()
                .contains(filter_lower)
            || node_path.to_ascii_lowercase().contains(filter_lower);
        if matches {
            out.push(FlatStructuredRow {
                depth,
                node_path: node_path.clone(),
                key: node.key.clone(),
                value_preview: node.value_preview.clone(),
                kind: node.kind,
                has_children,
                collapsed: is_collapsed,
            });
        }
        if has_children && (!is_collapsed || !filter_lower.is_empty()) {
            flatten_structured_nodes(
                &node.children,
                depth + 1,
                &node_path,
                filter_lower,
                collapsed,
                out,
            );
        }
    }
}

pub(crate) fn ui_structured_tree_viewer(
    ui: &mut egui::Ui,
    document: &DocumentId,
    doc: &Arc<StructuredDocument>,
    state: &mut StructuredViewerUiState,
    palette: &Palette,
    height: f32,
) {
    let top = ui.cursor().top();
    ui.horizontal_wrapped(|ui| {
        egui::Frame::new()
            .fill(palette.card)
            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("{ICON_TREE_DATA}  {}", format_badge(doc.format)))
                        .size(11.5)
                        .strong()
                        .color(palette.accent_text),
                );
            });
        ui.label(
            RichText::new(tf!("{nodes} ノード", nodes = doc.node_count))
                .size(12.0)
                .color(palette.text_muted),
        );
        if ui
            .selectable_label(state.mode == StructuredViewerMode::Tree, tr("ツリー"))
            .clicked()
        {
            state.mode = StructuredViewerMode::Tree;
        }
        if ui
            .selectable_label(state.mode == StructuredViewerMode::Pretty, tr("整形"))
            .clicked()
        {
            state.mode = StructuredViewerMode::Pretty;
        }
        ui.add(
            egui::TextEdit::singleline(&mut state.filter_query)
                .hint_text(tr("キー・値で絞り込み"))
                .desired_width(180.0),
        );
        if let Some(selected) = &state.selected_path {
            if secondary_button(ui, tr("パスをコピー")).clicked() {
                ui.ctx().copy_text(selected.clone());
            }
        }
    });

    if let Some(err) = &doc.error {
        banner(
            ui,
            palette,
            ICON_ATTENTION,
            palette.danger,
            &tf!(
                "構文エラー ({line} 行 {col} 列): {msg}",
                line = err.line,
                col = err.column,
                msg = err.message
            ),
        );
    }
    if doc.truncated {
        banner(
            ui,
            palette,
            ICON_ATTENTION,
            palette.warning,
            tr("ノード数または階層の上限に達したため、一部を省略して表示しています。"),
        );
    }

    let used = ui.cursor().top() - top;
    let remaining = (height - used - SPACE_XS).max(120.0);

    match state.mode {
        StructuredViewerMode::Pretty => {
            if let Some(pretty) = &doc.pretty {
                editor_frame(palette).show(ui, |ui| {
                    egui::ScrollArea::both()
                        .id_salt(("structured-pretty", document))
                        .auto_shrink([false, false])
                        .max_height(remaining)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(pretty)
                                        .monospace()
                                        .size(MONOSPACE_SIZE)
                                        .color(palette.text),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend),
                            );
                        });
                });
            } else {
                empty_state(
                    ui,
                    palette,
                    ICON_TREE_DATA,
                    tr("整形テキストを生成できませんでした。"),
                );
            }
        }
        StructuredViewerMode::Tree => {
            if doc.roots.is_empty() {
                if doc.error.is_none() {
                    empty_state(
                        ui,
                        palette,
                        ICON_TREE_DATA,
                        tr("表示できるノードがありません。"),
                    );
                }
                return;
            }
            use std::hash::{Hash, Hasher};
            let mut ch = FastHasher::new();
            state.collapsed_paths.len().hash(&mut ch);
            for p in &state.collapsed_paths {
                p.hash(&mut ch);
            }
            let key = (
                Arc::as_ptr(doc) as usize,
                state.filter_query.clone(),
                ch.finish(),
            );
            if state.cached_key.as_ref() != Some(&key) {
                state.flat_rows.clear();
                let filter_lower = state.filter_query.trim().to_ascii_lowercase();
                flatten_structured_nodes(
                    &doc.roots,
                    0,
                    "",
                    &filter_lower,
                    &state.collapsed_paths,
                    &mut state.flat_rows,
                );
                state.cached_key = Some(key);
            }

            let row_height = 22.0_f32;
            let total = state.flat_rows.len();
            let mut toggle_path: Option<String> = None;
            let mut copy_path: Option<String> = None;
            editor_frame(palette).show(ui, |ui| {
                egui::ScrollArea::both()
                    .id_salt(("structured-tree", document))
                    .auto_shrink([false, false])
                    .max_height(remaining)
                    .show_rows(ui, row_height, total, |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.spacing_mut().interact_size.y = 0.0;
                        ui.spacing_mut().button_padding.y = 0.0;
                        for idx in range {
                            let row = &state.flat_rows[idx];
                            let selected = state.selected_path.as_deref() == Some(&row.node_path);
                            ui.allocate_ui_with_layout(
                                egui::vec2(ui.available_width().max(240.0), row_height),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add_space(row.depth as f32 * 16.0);
                                    if row.has_children {
                                        let icon = if row.collapsed {
                                            ICON_DISCLOSURE_CLOSED
                                        } else {
                                            ICON_DISCLOSURE_OPEN
                                        };
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(icon)
                                                        .size(11.5)
                                                        .color(palette.text_muted),
                                                )
                                                .stroke(egui::Stroke::NONE),
                                            )
                                            .clicked()
                                        {
                                            toggle_path = Some(row.node_path.clone());
                                        }
                                    } else {
                                        ui.add_space(18.0);
                                    }
                                    let key_resp = ui.selectable_label(
                                        selected,
                                        RichText::new(&row.key)
                                            .monospace()
                                            .size(12.5)
                                            .color(palette.accent_text),
                                    );
                                    if key_resp.clicked() {
                                        state.selected_path = Some(row.node_path.clone());
                                    }
                                    if key_resp.double_clicked() {
                                        copy_path = Some(row.node_path.clone());
                                    }
                                    let val_color = match row.kind {
                                        StructuredNodeKind::String => palette.success,
                                        StructuredNodeKind::Number | StructuredNodeKind::Bool => {
                                            palette.info
                                        }
                                        StructuredNodeKind::Null => palette.text_faint,
                                        _ => palette.text_muted,
                                    };
                                    ui.label(
                                        RichText::new(&row.value_preview)
                                            .monospace()
                                            .size(12.5)
                                            .color(val_color),
                                    );
                                },
                            );
                        }
                    });
            });
            if let Some(path) = toggle_path {
                if !state.collapsed_paths.remove(&path) {
                    state.collapsed_paths.insert(path);
                }
            }
            if let Some(path) = copy_path {
                ui.ctx().copy_text(path);
            }
        }
    }
}

fn archive_kind_label(kind: ArchiveKind) -> &'static str {
    match kind {
        ArchiveKind::Zip => "ZIP",
        ArchiveKind::Tar => "TAR",
        ArchiveKind::Gzip => "GZIP",
        ArchiveKind::TarGz => "TAR.GZ",
    }
}

pub(crate) fn ui_archive_viewer(
    ui: &mut egui::Ui,
    document: &DocumentId,
    archive: &Arc<ArchiveDocumentState>,
    state: &mut ArchiveViewerUiState,
    tex_cache: &mut ViewerTextureCache,
    palette: &Palette,
    height: f32,
) -> Option<String> {
    let mut requested_entry: Option<String> = None;
    let top = ui.cursor().top();

    ui.horizontal_wrapped(|ui| {
        egui::Frame::new()
            .fill(palette.card)
            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{ICON_ARCHIVE}  {}",
                        archive_kind_label(archive.kind)
                    ))
                    .size(11.5)
                    .strong()
                    .color(palette.accent_text),
                );
            });
        ui.label(
            RichText::new(tf!("{count} 件", count = archive.entries.len()))
                .size(12.0)
                .color(palette.text_muted),
        );
        ui.add(
            egui::TextEdit::singleline(&mut state.filter_query)
                .hint_text(tr("アーカイブ内のパスを検索"))
                .desired_width(220.0),
        );
    });

    if let Some(err) = &archive.error {
        banner(ui, palette, ICON_ATTENTION, palette.danger, err);
    }
    if archive.truncated {
        banner(
            ui,
            palette,
            ICON_ATTENTION,
            palette.warning,
            tr("エントリ数が上限を超えたため、一部のみ表示しています。"),
        );
    }

    let used = ui.cursor().top() - top;
    let remaining = (height - used - SPACE_XS).max(120.0);
    let query = state.filter_query.trim().to_ascii_lowercase();
    let cache_key = (archive.entries.len(), query);
    if state.cached_filter.as_ref() != Some(&cache_key) {
        let q = cache_key.1.as_str();
        state.filtered_indices = archive
            .entries
            .iter()
            .enumerate()
            .filter_map(|(idx, e)| {
                (q.is_empty() || e.path.to_ascii_lowercase().contains(q)).then_some(idx)
            })
            .collect();
        state.cached_filter = Some(cache_key);
    }
    let filtered: Vec<&ArchiveEntry> = state
        .filtered_indices
        .iter()
        .filter_map(|&idx| archive.entries.get(idx))
        .collect();

    if filtered.is_empty() {
        empty_state(
            ui,
            palette,
            ICON_ARCHIVE,
            tr("一致するエントリがありません。"),
        );
        return None;
    }

    let row_height = 24.0_f32;
    let avail_w = ui.available_width();
    let list_w = (avail_w * 0.48).clamp(220.0, 520.0);

    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(list_w, remaining),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                editor_frame(palette).show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt(("archive-entries", document))
                        .auto_shrink([false, false])
                        .max_height(remaining - 8.0)
                        .show_rows(ui, row_height, filtered.len(), |ui, range| {
                            for idx in range {
                                let entry = filtered[idx];
                                let selected = state.selected_entry.as_deref() == Some(&entry.path);
                                let icon = if entry.is_dir {
                                    ICON_FOLDER_CLOSED
                                } else {
                                    file_tree_icon(&entry.path)
                                };
                                let ratio =
                                    if entry.uncompressed_size > 0 && entry.compressed_size > 0 {
                                        let saved = 100.0
                                            - (entry.compressed_size as f64
                                                / entry.uncompressed_size as f64)
                                                * 100.0;
                                        format!(" ({:.0}%)", saved.clamp(-999.0, 100.0))
                                    } else {
                                        String::new()
                                    };
                                let flags = match (entry.encrypted, entry.unsupported_method) {
                                    (true, _) => format!(" {ICON_LOCK}"),
                                    (false, true) => format!(" {ICON_ATTENTION}"),
                                    _ => String::new(),
                                };
                                let label = format!(
                                    "{icon}  {}  ({}{ratio}){flags}",
                                    entry.path,
                                    format_byte_size(entry.uncompressed_size)
                                );
                                let resp = ui.selectable_label(
                                    selected,
                                    RichText::new(label).size(12.5).color(if selected {
                                        palette.text_strong
                                    } else {
                                        palette.text
                                    }),
                                );
                                if resp.clicked() && !entry.is_dir {
                                    state.selected_entry = Some(entry.path.clone());
                                    state.preview = None;
                                    state.preview_loading = true;
                                    requested_entry = Some(entry.path.clone());
                                }
                            }
                        });
                });
            },
        );

        ui.add_space(SPACE_SM);

        let preview_w = (ui.available_width()).max(160.0);
        ui.allocate_ui_with_layout(
            egui::vec2(preview_w, remaining),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                editor_frame(palette).show(ui, |ui| {
                    if state.preview_loading {
                        ui.label(
                            RichText::new(tr("エントリを展開しています…"))
                                .size(12.5)
                                .color(palette.text_muted),
                        );
                        return;
                    }
                    let Some(preview) = state.preview.as_ref() else {
                        empty_state(
                            ui,
                            palette,
                            ICON_PREVIEW,
                            tr("左の一覧からファイルを選ぶとプレビューします。"),
                        );
                        return;
                    };
                    if let Some(err) = &preview.error {
                        banner(ui, palette, ICON_ATTENTION, palette.warning, err);
                        return;
                    }
                    egui::ScrollArea::both()
                        .id_salt(("archive-preview-body", document))
                        .auto_shrink([false, false])
                        .max_height(remaining - 16.0)
                        .show(ui, |ui| {
                            if let Some(text) = &preview.text {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(text)
                                            .monospace()
                                            .size(MONOSPACE_SIZE)
                                            .color(palette.text),
                                    )
                                    .wrap_mode(egui::TextWrapMode::Extend),
                                );
                            } else if let Some((bytes, w, h)) = &preview.image_bytes {
                                let key = ViewerTextureKey::DocumentImage {
                                    document: document.clone(),
                                    bytes_len: bytes.len(),
                                    hash: hash_image_bytes(bytes),
                                };
                                let tex = if let Some((t, _)) = tex_cache.get(&key) {
                                    Some(t)
                                } else {
                                    decode_image_bytes(bytes).map(|img| {
                                        tex_cache
                                            .insert_color_image(
                                                ui.ctx(),
                                                key,
                                                &format!("archive-img-{}", preview.path),
                                                img,
                                            )
                                            .0
                                    })
                                };
                                if let Some(texture) = tex {
                                    let scale = (preview_w / (*w).max(1) as f32)
                                        .min((remaining - 32.0) / (*h).max(1) as f32)
                                        .min(1.0);
                                    ui.add(egui::Image::new((
                                        texture.id(),
                                        egui::vec2(*w as f32 * scale, *h as f32 * scale),
                                    )));
                                }
                            } else if let Some(hex_bytes) = &preview.hex_preview {
                                let mut out = String::new();
                                for (row_i, chunk) in hex_bytes.chunks(16).enumerate() {
                                    let _ = write!(out, "{:08X}  ", row_i * 16);
                                    for b in chunk {
                                        let _ = write!(out, "{b:02X} ");
                                    }
                                    out.push('\n');
                                }
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(out)
                                            .monospace()
                                            .size(MONOSPACE_SIZE)
                                            .color(palette.text),
                                    )
                                    .wrap_mode(egui::TextWrapMode::Extend),
                                );
                            }
                        });
                });
            },
        );
    });

    requested_entry
}

pub(crate) fn ui_svg_viewer(
    ui: &mut egui::Ui,
    document: &DocumentId,
    svg: &Arc<SvgDocument>,
    state: &mut ImageSvgViewerUiState,
    palette: &Palette,
    height: f32,
) -> Option<SvgViewerAction> {
    let mut action = None;
    let top = ui.cursor().top();
    let avail_w = (ui.available_width() - 24.0).max(100.0);
    let avail_h = (height - 72.0).max(100.0);
    let fit_scale = (avail_w / svg.width.max(1.0))
        .min(avail_h / svg.height.max(1.0))
        .clamp(0.1, 8.0);
    let scale = state.zoom.scale_for(fit_scale);

    ui.horizontal_wrapped(|ui| {
        egui::Frame::new()
            .fill(palette.card)
            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("{ICON_SVG}  SVG"))
                        .size(11.5)
                        .strong()
                        .color(palette.accent_text),
                );
            });
        if ui
            .selectable_label(state.zoom == ZoomMode::Fit, tr("全体"))
            .clicked()
        {
            state.zoom = ZoomMode::Fit;
        }
        if ui
            .selectable_label(state.zoom == ZoomMode::Scale(100), "100%")
            .clicked()
        {
            state.zoom = ZoomMode::Scale(100);
        }
        if icon_button(ui, palette, ICON_ZOOM_OUT, tr("縮小")).clicked() {
            state.zoom.zoom_out(scale);
        }
        ui.label(
            RichText::new(format!("{}%", (scale * 100.0).round() as i32))
                .size(12.0)
                .color(palette.text_muted),
        );
        if icon_button(ui, palette, ICON_ZOOM_IN, tr("拡大")).clicked() {
            state.zoom.zoom_in(scale);
        }
        choice_mark(ui, palette, |ui| {
            ui.checkbox(&mut state.checkerboard, tr("背景格子"))
        });
        if secondary_button(ui, tr("ブラウザで表示")).clicked() {
            action = Some(SvgViewerAction::OpenInOperonBrowser);
        }
    });

    if let Some(err) = &svg.parse_error {
        banner(ui, palette, ICON_ATTENTION, palette.danger, err);
    } else if svg.unsupported_features {
        banner(
            ui,
            palette,
            ICON_ATTENTION,
            palette.warning,
            tr("一部の高度な SVG 機能は簡易描画しています。「ブラウザで表示」で完全表示できます。"),
        );
    }

    let used = ui.cursor().top() - top;
    let remaining = (height - used - SPACE_XS).max(120.0);
    let draw_w = (svg.width.max(1.0) * scale).max(16.0);
    let draw_h = (svg.height.max(1.0) * scale).max(16.0);

    egui::ScrollArea::both()
        .id_salt(("svg-viewer-scroll", document))
        .auto_shrink([false, false])
        .max_height(remaining)
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                card_frame(palette).show(ui, |ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(draw_w, draw_h), egui::Sense::hover());
                    if state.checkerboard {
                        paint_checkerboard(ui.painter(), rect, palette);
                    } else {
                        ui.painter()
                            .rect_filled(rect, egui::CornerRadius::ZERO, palette.panel);
                    }
                    paint_svg(ui, svg, rect, palette);
                });
            });
        });

    action
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn ui_image_viewer_enhanced(
    ui: &mut egui::Ui,
    document: &DocumentId,
    image_data: &ImageDocumentData,
    decoded_rgba: Option<&Arc<ImagePixels>>,
    state: &mut ImageSvgViewerUiState,
    tex_cache: &mut ViewerTextureCache,
    palette: &Palette,
    height: f32,
) {
    let key = ViewerTextureKey::DocumentImage {
        document: document.clone(),
        bytes_len: image_data.bytes.len(),
        hash: hash_image_bytes(&image_data.bytes),
    };
    let texture = if let Some((tex, _)) = tex_cache.get(&key) {
        Some(tex)
    } else if let Some(pixels) = decoded_rgba {
        tex_cache
            .insert_rgba(
                ui.ctx(),
                key,
                &format!("doc-img-{}", document.path.display()),
                pixels.width,
                pixels.height,
                &pixels.rgba,
            )
            .map(|(tex, _)| tex)
    } else {
        decode_image_bytes(&image_data.bytes).map(|color_image| {
            tex_cache
                .insert_color_image(
                    ui.ctx(),
                    key,
                    &format!("doc-img-{}", document.path.display()),
                    color_image,
                )
                .0
        })
    };

    let Some(texture) = texture else {
        empty_state(
            ui,
            palette,
            ICON_FILE,
            tr("画像データを読み込めませんでした。"),
        );
        return;
    };

    let top = ui.cursor().top();
    let orig_w = (image_data.width.max(1)) as f32;
    let orig_h = (image_data.height.max(1)) as f32;
    let avail_w = (ui.available_width() - 32.0).max(100.0);
    let avail_h = (height - 76.0).max(100.0);
    let fit_scale = (avail_w / orig_w).min(avail_h / orig_h).min(1.0);
    let scale = state.zoom.scale_for(fit_scale);

    ui.horizontal_wrapped(|ui| {
        if ui
            .selectable_label(state.zoom == ZoomMode::Fit, tr("全体"))
            .clicked()
        {
            state.zoom = ZoomMode::Fit;
        }
        if ui
            .selectable_label(state.zoom == ZoomMode::Scale(100), "100%")
            .clicked()
        {
            state.zoom = ZoomMode::Scale(100);
        }
        if icon_button(ui, palette, ICON_ZOOM_OUT, tr("縮小")).clicked() {
            state.zoom.zoom_out(scale);
        }
        let zoom_pct = (scale * 100.0).round() as i32;
        ui.label(
            RichText::new(format!("{zoom_pct}%"))
                .size(12.0)
                .color(palette.text_muted),
        );
        if icon_button(ui, palette, ICON_ZOOM_IN, tr("拡大")).clicked() {
            state.zoom.zoom_in(scale);
        }
        choice_mark(ui, palette, |ui| {
            ui.checkbox(&mut state.checkerboard, tr("背景格子"))
        });
        let size_kb = image_data.bytes.len().div_ceil(1024);
        ui.label(
            RichText::new(format!(
                "{} × {} px ({zoom_pct}%) · {} KiB",
                image_data.width, image_data.height, size_kb
            ))
            .size(11.5)
            .color(palette.text_muted),
        );
    });

    let used = ui.cursor().top() - top;
    let remaining = (height - used - SPACE_XS).max(100.0);
    let display_w = (orig_w * scale).max(1.0);
    let display_h = (orig_h * scale).max(1.0);

    egui::ScrollArea::both()
        .id_salt(("editor-image-preview-scroll", document))
        .auto_shrink([false, false])
        .max_height(remaining)
        .show(ui, |ui| {
            ui.add_space(SPACE_SM);
            ui.vertical_centered(|ui| {
                card_frame(palette).show(ui, |ui| {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(display_w, display_h),
                        egui::Sense::hover(),
                    );
                    if state.checkerboard {
                        paint_checkerboard(ui.painter(), rect, palette);
                    }
                    egui::Image::new((texture.id(), egui::vec2(display_w, display_h)))
                        .paint_at(ui, rect);
                });
            });
        });
}

pub(crate) fn ui_pdf_viewer(
    ui: &mut egui::Ui,
    document: &DocumentId,
    pdf: &Arc<PdfDocumentState>,
    state: &mut PdfViewerUiState,
    tex_cache: &mut ViewerTextureCache,
    palette: &Palette,
    height: f32,
) -> Option<PathBuf> {
    let mut open_external: Option<PathBuf> = None;
    if state.cache.poll_loaded() {
        ui.ctx().request_repaint();
    }
    let top = ui.cursor().top();
    if pdf.page_count > 0 && state.current_page >= pdf.page_count {
        state.current_page = pdf.page_count - 1;
    }

    ui.horizontal_wrapped(|ui| {
        egui::Frame::new()
            .fill(palette.card)
            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("{ICON_PDF}  PDF"))
                        .size(11.5)
                        .strong()
                        .color(palette.accent_text),
                );
            });
        ui.add_enabled_ui(state.current_page > 0, |ui| {
            if icon_button(ui, palette, ICON_BACK, tr("前のページ")).clicked() {
                state.current_page = state.current_page.saturating_sub(1);
                state.page_input = (state.current_page + 1).to_string();
                state.extracted_text = None;
            }
        });
        let page_field =
            ui.add(egui::TextEdit::singleline(&mut state.page_input).desired_width(48.0));
        if page_field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Ok(p) = state.page_input.trim().parse::<usize>() {
                if p >= 1 && p <= pdf.page_count.max(1) {
                    state.current_page = p - 1;
                    state.extracted_text = None;
                }
            }
        }
        ui.label(
            RichText::new(format!("/ {}", pdf.page_count))
                .size(12.0)
                .color(palette.text_muted),
        );
        ui.add_enabled_ui(state.current_page + 1 < pdf.page_count, |ui| {
            if icon_button(ui, palette, ICON_FORWARD, tr("次のページ")).clicked() {
                state.current_page = (state.current_page + 1).min(pdf.page_count.saturating_sub(1));
                state.page_input = (state.current_page + 1).to_string();
                state.extracted_text = None;
            }
        });
        ui.add_space(SPACE_SM);
        if ui
            .selectable_label(state.zoom == ZoomMode::Fit, tr("全体"))
            .clicked()
        {
            state.zoom = ZoomMode::Fit;
        }
        if ui
            .selectable_label(state.zoom == ZoomMode::Scale(100), "100%")
            .clicked()
        {
            state.zoom = ZoomMode::Scale(100);
        }
        let cur_scale = state.zoom.scale_for(1.0);
        if icon_button(ui, palette, ICON_ZOOM_OUT, tr("縮小")).clicked() {
            state.zoom.zoom_out(cur_scale);
        }
        if icon_button(ui, palette, ICON_ZOOM_IN, tr("拡大")).clicked() {
            state.zoom.zoom_in(cur_scale);
        }
        if secondary_button(ui, tr("テキスト")).clicked() {
            state.show_page_text = !state.show_page_text;
        }
        if state.show_page_text
            && state
                .extracted_text
                .as_ref()
                .is_none_or(|(p, _)| *p != state.current_page)
        {
            if let Some(txt) = state.cache.get_page_text(state.current_page) {
                state.extracted_text = Some((state.current_page, txt));
            } else {
                state
                    .cache
                    .request_page_text(state.current_page, Some(ui.ctx()));
            }
        }
    });

    ui.horizontal_wrapped(|ui| {
        let sf = ui.add(
            egui::TextEdit::singleline(&mut state.search_query)
                .hint_text(tr("PDF 内を検索"))
                .desired_width(200.0),
        );
        if (sf.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            || secondary_button(ui, tr("検索")).clicked()
        {
            state
                .cache
                .request_search(&state.search_query, Some(ui.ctx()));
        }
        let rev = state.cache.search_revision();
        if state.cached_search_rev != Some(rev) {
            state.cached_search = state.cache.search_snapshot();
            state.cached_search_rev = Some(rev);
        }
        let (ref hits, in_flight, ref search_err) = state.cached_search;
        if in_flight {
            ui.label(
                RichText::new(tr("検索中…"))
                    .size(12.0)
                    .color(palette.text_muted),
            );
        } else if !hits.is_empty() {
            ui.label(
                RichText::new(tf!("{count} ページ一致", count = hits.len()))
                    .size(12.0)
                    .color(palette.accent_text),
            );
            for hit in hits.iter().take(6) {
                let label = tf!("{page}p", page = hit.page_index + 1);
                let resp = ui
                    .selectable_label(state.current_page == hit.page_index, label)
                    .on_hover_text(&hit.snippet);
                if resp.clicked() {
                    state.current_page = hit.page_index;
                    state.page_input = (hit.page_index + 1).to_string();
                    state.extracted_text = None;
                }
            }
        } else if let Some(err) = search_err {
            ui.label(RichText::new(err).size(11.5).color(palette.warning));
        }
    });

    if pdf.encrypted {
        banner_frame(ui, palette, palette.warning, |ui| {
            notice_row(
                ui,
                palette,
                ICON_LOCK,
                palette.warning,
                tr("この PDF はパスワードで保護されているため、内容を表示できません。"),
                true,
                None,
            );
            banner_actions(ui, |ui| {
                if secondary_button(ui, tr("既定のアプリで開く")).clicked() {
                    open_external = Some(pdf.path.clone());
                }
            });
        });
        return open_external;
    }

    if let Some(err) = &pdf.error {
        banner_frame(ui, palette, palette.danger, |ui| {
            notice_row(ui, palette, ICON_ATTENTION, palette.danger, err, true, None);
            banner_actions(ui, |ui| {
                if secondary_button(ui, tr("既定のアプリで開く")).clicked() {
                    open_external = Some(pdf.path.clone());
                }
            });
        });
        return open_external;
    }

    if pdf.page_count == 0 {
        empty_state(ui, palette, ICON_PDF, tr("PDF にページがありません。"));
        return open_external;
    }

    let used = ui.cursor().top() - top;
    let remaining = (height - used - SPACE_XS).max(120.0);
    let render_scale = match state.zoom {
        ZoomMode::Fit => (1.5 * ui.ctx().pixels_per_point()).clamp(1.0, 3.0),
        ZoomMode::Scale(pct) => {
            ((pct as f32 / 100.0) * ui.ctx().pixels_per_point()).clamp(0.5, 4.0)
        }
    };
    let scale_key = (render_scale.clamp(0.25, 4.0) * 100.0).round() as u32;
    let tex_key = ViewerTextureKey::PdfPage {
        path: pdf.path.clone(),
        stamp: pdf.stamp,
        page_index: state.current_page,
        scale_key,
    };

    if tex_cache.get(&tex_key).is_none() {
        if let Some(pixels) = state.cache.get_cached(state.current_page, render_scale) {
            tex_cache.insert_rgba(
                ui.ctx(),
                tex_key.clone(),
                &format!(
                    "pdf-{}-p{}",
                    document.path.display(),
                    state.current_page + 1
                ),
                pixels.width,
                pixels.height,
                &pixels.rgba,
            );
        } else {
            state
                .cache
                .request_page(state.current_page, render_scale, Some(ui.ctx()));
        }
    }

    if state.show_page_text {
        if let Some((p, ref text)) = state.extracted_text {
            if p == state.current_page {
                egui::ScrollArea::vertical()
                    .id_salt(("pdf-text", document, state.current_page))
                    .max_height((remaining * 0.35).clamp(80.0, 220.0))
                    .show(ui, |ui| {
                        ui.add(egui::Label::new(
                            RichText::new(text).size(12.5).color(palette.text),
                        ));
                    });
            }
        }
    }

    let body_h = (height - (ui.cursor().top() - top) - SPACE_XS).max(100.0);
    if let Some((texture, [px_w, px_h])) = tex_cache.get(&tex_key) {
        let avail_w = (ui.available_width() - 24.0).max(100.0);
        let ppp = ui.ctx().pixels_per_point().max(1.0);
        let logical_w = (px_w as f32 / ppp).max(1.0);
        let logical_h = (px_h as f32 / ppp).max(1.0);
        let display_scale = match state.zoom {
            ZoomMode::Fit => (avail_w / logical_w).min(body_h / logical_h).min(1.5),
            ZoomMode::Scale(_) => 1.0,
        };
        let disp = egui::vec2(logical_w * display_scale, logical_h * display_scale);
        egui::ScrollArea::both()
            .id_salt(("pdf-page-scroll", document))
            .auto_shrink([false, false])
            .max_height(body_h)
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    card_frame(palette).show(ui, |ui| {
                        ui.add(egui::Image::new((texture.id(), disp)));
                    });
                });
            });
    } else if let Some(err) = state.cache.get_error(state.current_page, render_scale) {
        banner(ui, palette, ICON_ATTENTION, palette.danger, &err);
    } else {
        empty_state(ui, palette, ICON_PDF, tr("ページを描画しています…"));
    }

    open_external
}

pub(crate) fn ui_media_viewer(
    ui: &mut egui::Ui,
    _document: &DocumentId,
    media: &Arc<MediaDocumentState>,
    state: &mut MediaViewerUiState,
    palette: &Palette,
    height: f32,
) -> Option<MediaViewerAction> {
    let mut action = None;
    let is_video = media.kind == MediaKind::Video && media.metadata.has_video;
    let badge_icon = if media.kind == MediaKind::Video {
        ICON_VIDEO
    } else {
        ICON_AUDIO
    };
    let badge_label = if media.kind == MediaKind::Video {
        tr("動画")
    } else {
        tr("音声")
    };

    ui.horizontal_wrapped(|ui| {
        egui::Frame::new()
            .fill(palette.card)
            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("{badge_icon}  {badge_label}"))
                        .size(11.5)
                        .strong()
                        .color(palette.accent_text),
                );
            });
        if let Some(dur) = media.metadata.duration_seconds {
            ui.label(
                RichText::new(format_duration_secs(dur))
                    .size(12.0)
                    .color(palette.text_muted),
            );
        }
        if let Some((w, h)) = media.metadata.natural_size {
            ui.label(
                RichText::new(format!("{w} × {h}"))
                    .size(12.0)
                    .color(palette.text_muted),
            );
        }
        if secondary_button(ui, tr("既定のアプリで開く")).clicked() {
            action = Some(MediaViewerAction::OpenExternal(media.path.clone()));
        }
    });

    if let Some(err) = &media.error {
        banner(ui, palette, ICON_ATTENTION, palette.warning, err);
        return action;
    }

    if !state.controller.is_avfoundation_playable() {
        card_frame(palette).show(ui, |ui| {
            ui.label(
                RichText::new(tr("このメディア形式はアプリ内再生に対応していません。"))
                    .color(palette.text_strong),
            );
            ui.label(
                RichText::new(tr("右上の「既定のアプリで開く」から再生できます。"))
                    .size(12.0)
                    .color(palette.text_muted),
            );
        });
        return action;
    }

    let snap = state.controller.last_snapshot.unwrap_or_default();
    let duration = snap
        .duration_seconds
        .or(media.metadata.duration_seconds)
        .unwrap_or(0.0)
        .max(0.0);
    let mut play_cmd: Option<bool> = None;
    let mut seek_cmd: Option<f64> = None;
    let mut vol_cmd: Option<f32> = None;

    ui.horizontal_wrapped(|ui| {
        let (icon, label) = if snap.is_playing {
            (ICON_PAUSE, tr("一時停止"))
        } else {
            (ICON_START, tr("再生"))
        };
        if icon_text_button(ui, icon, label).clicked() {
            play_cmd = Some(!snap.is_playing);
        }
        if icon_button(ui, palette, ICON_STOP, tr("停止")).clicked() {
            play_cmd = Some(false);
            seek_cmd = Some(0.0);
        }
        let mut pos = state.seek_draft.unwrap_or(snap.current_seconds);
        if duration > 0.0 {
            let slider = ui.add(egui::Slider::new(&mut pos, 0.0..=duration).show_value(false));
            if slider.dragged() {
                state.seek_draft = Some(pos);
            }
            if slider.drag_stopped() || slider.changed() && !slider.dragged() {
                state.seek_draft = None;
                seek_cmd = Some(pos);
            }
        }
        ui.label(
            RichText::new(format!(
                "{} / {}",
                format_duration_secs(pos),
                format_duration_secs(duration)
            ))
            .monospace()
            .size(12.0)
            .color(palette.text_muted),
        );
        if secondary_button(
            ui,
            if state.muted {
                tr("消音解除")
            } else {
                tr("消音")
            },
        )
        .clicked()
        {
            state.muted = !state.muted;
            vol_cmd = Some(if state.muted { 0.0 } else { state.volume });
        }
        let mut vol = state.volume;
        if ui
            .add(egui::Slider::new(&mut vol, 0.0..=1.0).show_value(false))
            .changed()
        {
            state.volume = vol;
            state.muted = vol <= 0.001;
            vol_cmd = Some(vol);
        }
    });

    let remaining = (height - 92.0).max(120.0);
    let mut video_rect = None;
    if is_video {
        let avail = ui.available_size();
        let target_w = avail.x.max(160.0);
        let target_h = remaining.min(avail.y.max(160.0));
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(target_w, target_h), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(RADIUS_CARD), palette.inset);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            media
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Video"),
            egui::FontId::proportional(12.5),
            palette.text_muted,
        );
        state.last_video_rect = Some(rect);
        video_rect = Some(rect);
    } else {
        card_frame(palette).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(ICON_AUDIO)
                        .size(24.0)
                        .color(palette.accent_text),
                );
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(
                            media
                                .path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("Audio"),
                        )
                        .strong()
                        .color(palette.text_strong),
                    );
                    ui.label(
                        RichText::new(if snap.is_playing {
                            tr("再生中…")
                        } else {
                            tr("停止中")
                        })
                        .size(12.0)
                        .color(palette.text_muted),
                    );
                });
            });
        });
    }

    if action.is_none() {
        action = Some(MediaViewerAction::Sync(MediaSyncIntent {
            tab_id: state.controller.tab_id,
            path: media.path.clone(),
            play: play_cmd,
            seek_seconds: seek_cmd,
            volume: vol_cmd,
            video_rect,
        }));
    }
    action
}

pub(crate) fn session_output_kind_icon(kind: SessionOutputKind) -> &'static str {
    match kind {
        SessionOutputKind::LocalServer => ICON_OPEN_EXTERNAL,
        SessionOutputKind::Html | SessionOutputKind::Url => ICON_WEB,
        SessionOutputKind::Markdown => ICON_FILE_MARKDOWN,
        SessionOutputKind::Image => ICON_IMAGE,
        SessionOutputKind::Svg => ICON_SVG,
        SessionOutputKind::Pdf => ICON_PDF,
    }
}

fn visual_toggle_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: &str,
    label: &str,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let ink = if active {
        palette.text_strong
    } else {
        palette.text
    };
    let mut btn = egui::Button::new(
        RichText::new(format!("{icon}  {label}"))
            .size(12.0)
            .color(ink),
    )
    .min_size(egui::vec2(0.0, CONTROL_HEIGHT));
    if active {
        btn = btn
            .fill(palette.selection)
            .stroke(egui::Stroke::new(1.0, palette.selection_border));
    }
    let response = ui.add(btn).on_hover_text(tooltip);
    paint_button_focus(ui, &response, palette);
    response
}

fn ui_browser_visual_composer_bar(
    ui: &mut egui::Ui,
    tab: &crate::viewer::browser::BrowserTab,
    palette: &Palette,
    agent_options: &[(Uuid, String)],
    actions: &mut Vec<BrowserViewAction>,
) {
    egui::Frame::new()
        .fill(palette.card)
        .stroke(egui::Stroke::new(1.0, palette.border_subtle))
        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if let Some(hovered) = &tab.visual.hovered {
                    let summary = concise_visual_item_label(hovered);
                    ui.label(
                        RichText::new(summary)
                            .size(12.0)
                            .strong()
                            .color(palette.accent_text),
                    );
                    if let Some(sel) = hovered.selector.as_deref().filter(|s| !s.is_empty()) {
                        ui.label(
                            RichText::new(sel)
                                .monospace()
                                .size(11.5)
                                .color(palette.text_muted),
                        );
                    }
                } else {
                    let hint = match tab.visual.mode {
                        VisualSelectionMode::Element => tr("ページ上の要素をクリックして選択"),
                        VisualSelectionMode::Region => tr("ページ上をドラッグして範囲を選択"),
                        VisualSelectionMode::Off => "",
                    };
                    if !hint.is_empty() {
                        ui.label(RichText::new(hint).size(12.0).color(palette.text_muted));
                    } else {
                        ui.label(
                            RichText::new(tf!(
                                "選択済み: {count} 件",
                                count = tab.visual.queue.len()
                            ))
                            .size(12.0)
                            .strong()
                            .color(palette.text_strong),
                        );
                    }
                }
                if !tab.visual.pending_snapshots.is_empty() {
                    ui.label(
                        RichText::new(tr("スクショ取得中…"))
                            .size(11.5)
                            .color(palette.text_muted),
                    );
                }
            });

            if !tab.visual.queue.is_empty() {
                ui.add_space(SPACE_XS);
                egui::ScrollArea::vertical()
                    .id_salt(("visual-queue-chips", tab.id))
                    .auto_shrink([false, true])
                    .max_height(60.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (idx, item) in tab.visual.queue.iter().enumerate() {
                                egui::Frame::new()
                                    .fill(palette.raised)
                                    .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                                    .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                                    .inner_margin(egui::Margin::symmetric(6, 2))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = SPACE_XS;
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}. {}",
                                                    idx + 1,
                                                    item.label
                                                ))
                                                .size(12.0)
                                                .color(palette.text_strong),
                                            );
                                            if item.snapshot_path.is_some() {
                                                ui.label(
                                                    RichText::new(ICON_IMAGE)
                                                        .size(12.0)
                                                        .color(palette.accent_text),
                                                );
                                            } else if tab
                                                .visual
                                                .pending_snapshots
                                                .contains_key(&item.item_id)
                                            {
                                                ui.label(
                                                    RichText::new(ICON_PENDING)
                                                        .size(12.0)
                                                        .color(palette.text_muted),
                                                );
                                            }
                                            let rm = ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(ICON_CLOSE)
                                                            .size(11.5)
                                                            .color(palette.text_muted),
                                                    )
                                                    .stroke(egui::Stroke::NONE),
                                                )
                                                .on_hover_text(tr("削除"));
                                            if rm.clicked() {
                                                actions
                                                    .push(BrowserViewAction::RemoveVisualItem(idx));
                                            }
                                        });
                                    });
                            }
                        });
                    });
            }

            ui.add_space(SPACE_XS);
            let has_items = !tab.visual.queue.is_empty();
            let has_instruction = !tab.visual.instruction.trim().is_empty();
            let can_send = has_items && has_instruction;
            let can_copy = has_items || has_instruction;
            let can_clear = has_items || has_instruction;

            ui.horizontal_wrapped(|ui| {
                let instr_w = (ui.available_size_before_wrap().x - 420.0).max(120.0);
                let mut instr_draft = tab.visual.instruction.clone();
                let instr_res = ui.add(
                    egui::TextEdit::singleline(&mut instr_draft)
                        .hint_text(tr("変更指示を入力（⌘↩ で送信）"))
                        .desired_width(instr_w),
                );
                if instr_res.changed() {
                    actions.push(BrowserViewAction::UpdateVisualInstruction(instr_draft));
                }
                if can_send
                    && (instr_res.has_focus() || instr_res.lost_focus())
                    && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
                {
                    actions.push(BrowserViewAction::SendVisualPrompt);
                }

                let mut attach = tab.visual.attach_screenshot;
                if choice_mark(ui, palette, |ui| {
                    ui.checkbox(&mut attach, tr("スクショ添付"))
                })
                .changed()
                {
                    actions.push(BrowserViewAction::ToggleAttachScreenshot);
                }

                let selected_agent_name = tab.visual.target_session.and_then(|sid| {
                    agent_options
                        .iter()
                        .find(|(id, _)| *id == sid)
                        .map(|(_, label)| label.as_str())
                });
                let target_text = match selected_agent_name {
                    Some(name) => tf!("送信先: {name}", name = name),
                    None => tr("送信先: 自動").to_owned(),
                };
                let mut next_target = tab.visual.target_session;
                choice_box(("visual-target-agent", tab.id))
                    .selected_text(target_text)
                    .width(150.0)
                    .truncate()
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut next_target, None, tr("送信先: 自動"));
                        for (sid, label) in agent_options {
                            ui.selectable_value(&mut next_target, Some(*sid), label.as_str());
                        }
                    });
                if next_target != tab.visual.target_session {
                    actions.push(BrowserViewAction::SelectVisualTargetAgent(next_target));
                }

                if ui
                    .add_enabled(
                        can_copy,
                        egui::Button::new(tr("コピー")).min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
                    )
                    .clicked()
                {
                    actions.push(BrowserViewAction::CopyVisualPrompt);
                }
                if ui
                    .add_enabled(
                        can_clear,
                        egui::Button::new(tr("クリア")).min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
                    )
                    .clicked()
                {
                    actions.push(BrowserViewAction::ClearVisualQueue);
                }
                let send_resp = ui.add_enabled(
                    can_send,
                    egui::Button::new(
                        RichText::new(format!("{ICON_FORWARD}  {}", tr("エージェントに送る")))
                            .strong()
                            .color(palette.on_accent),
                    )
                    .fill(palette.accent)
                    .stroke(egui::Stroke::NONE)
                    .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
                );
                paint_button_focus(ui, &send_resp, palette);
                if send_resp.clicked() {
                    actions.push(BrowserViewAction::SendVisualPrompt);
                }
            });
        });
}

/// Draw one browser tab: navigation bar, find bar, and viewport (or start page /
/// inline Markdown preview / native fallback). Used by both workspace browser
/// tabs (`WorkspaceTab::Browser`) and Browser Hub panes (`Page::Browser`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn ui_browser_tab_view(
    ui: &mut egui::Ui,
    tab: &mut BrowserTab,
    palette: &Palette,
    native_visible: bool,
    url_needs_focus: &mut bool,
    find_needs_focus: &mut bool,
    view_ctx: &BrowserTabViewContext<'_>,
    md_cache: Option<&mut MarkdownPreviewCache>,
) -> BrowserRenderOutput {
    let mut actions = Vec::new();
    let mut interacted = false;

    if view_ctx.is_hub && view_ctx.split_open {
        let bar_w = ui.available_width().max(1.0);
        let (focus_bar, _) = ui.allocate_exact_size(egui::vec2(bar_w, 2.0), egui::Sense::hover());
        ui.painter().rect_filled(
            focus_bar,
            egui::CornerRadius::ZERO,
            if view_ctx.pane_focused {
                palette.accent
            } else {
                palette.border_subtle
            },
        );
    }

    // Navigation bar; a narrow pane of a split wraps its controls.
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled_ui(tab.can_go_back(), |ui| {
            if icon_button(ui, palette, ICON_BACK, tr("戻る")).clicked() {
                actions.push(BrowserViewAction::GoBack);
                interacted = true;
            }
        });
        ui.add_enabled_ui(tab.can_go_forward(), |ui| {
            if icon_button(ui, palette, ICON_FORWARD, tr("進む")).clicked() {
                actions.push(BrowserViewAction::GoForward);
                interacted = true;
            }
        });
        if tab.is_loading {
            if icon_button(ui, palette, ICON_CLOSE, tr("中止")).clicked() {
                actions.push(BrowserViewAction::Stop);
                interacted = true;
            }
        } else if icon_button(ui, palette, ICON_REFRESH, tr("再読み込み")).clicked() {
            actions.push(BrowserViewAction::Reload);
            interacted = true;
        }

        // Reserve room for trailing controls so wide panes stay on one line
        // while narrow split panes wrap cleanly with at least 120 pt address bar.
        let mut trailing = 264.0_f32; // copy, zoom-, 100%, zoom+, find, external, handoff
        if view_ctx.is_hub {
            trailing += 64.0; // bookmark star + split toggle/close
        } else if !tab.is_blank() && !tab.is_local_markdown() {
            trailing += 276.0; // visual inspector toggles
        }
        if !view_ctx.ports.is_empty() {
            trailing += 36.0;
        }
        let url_w = (ui.available_size_before_wrap().x - trailing).max(120.0);
        let url_res = ui.add(
            egui::TextEdit::singleline(&mut tab.url_input)
                .id_salt(("browser-url-input", tab.id))
                .hint_text(tr("URL または検索語を入力"))
                .desired_width(url_w),
        );
        if *url_needs_focus {
            url_res.request_focus();
            let char_len = tab.url_input.chars().count();
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), url_res.id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(char_len),
                    )));
                state.store(ui.ctx(), url_res.id);
            }
            *url_needs_focus = false;
        }
        if url_res.gained_focus() || url_res.clicked() {
            interacted = true;
        }
        if url_res.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            actions.push(BrowserViewAction::Navigate(tab.url_input.clone()));
            interacted = true;
        }

        if !view_ctx.ports.is_empty() {
            let mut chosen_port_url = None;
            let port_btn = menu_custom_button(
                ui,
                egui::Button::new(RichText::new(ICON_WEB).size(15.0).color(palette.info))
                    .stroke(egui::Stroke::NONE)
                    .min_size(egui::vec2(CONTROL_HEIGHT, CONTROL_HEIGHT)),
                |ui| {
                    ui.label(
                        RichText::new(tr("稼働中のローカルポート"))
                            .size(12.0)
                            .color(palette.text_muted),
                    );
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt(("browser-ports-picker", tab.id))
                        .max_height(220.0)
                        .show(ui, |ui| {
                            for port in view_ctx.ports {
                                let label = if port.subtitle.is_empty() {
                                    port.label.clone()
                                } else {
                                    format!("{} · {}", port.label, port.subtitle)
                                };
                                if menu_item(ui, palette, ICON_OPEN_EXTERNAL, &label, false)
                                    .on_hover_text(&port.url)
                                    .clicked()
                                {
                                    chosen_port_url = Some(port.url.clone());
                                    ui.close();
                                }
                            }
                        });
                },
            )
            .on_hover_text(tr("稼働中のローカルポート"));
            paint_button_focus(ui, &port_btn, palette);
            if let Some(url) = chosen_port_url {
                actions.push(BrowserViewAction::Navigate(url));
                interacted = true;
            }
        }

        ui.add_enabled_ui(!tab.is_blank(), |ui| {
            if icon_button(ui, palette, ICON_COPY, tr("URL をコピー")).clicked() {
                actions.push(BrowserViewAction::CopyUrl(tab.current_url.clone()));
                interacted = true;
            }
        });

        if view_ctx.is_hub {
            ui.add_enabled_ui(!tab.is_blank(), |ui| {
                let tip = if view_ctx.is_bookmarked {
                    tr("ブックマークから削除")
                } else {
                    tr("ブックマークに追加")
                };
                let star_ink = if view_ctx.is_bookmarked {
                    palette.accent_text
                } else {
                    palette.text_muted
                };
                let star_btn =
                    egui::Button::new(RichText::new(ICON_ACCOUNT_STAR).size(16.0).color(star_ink))
                        .stroke(egui::Stroke::NONE);
                let star_res =
                    icon_square(ui, CONTROL_HEIGHT, star_btn, |ui, b| ui.add(b)).on_hover_text(tip);
                paint_button_focus(ui, &star_res, palette);
                if star_res.clicked() {
                    actions.push(BrowserViewAction::ToggleBookmark {
                        url: tab.current_url.clone(),
                        title: tab.display_title(),
                    });
                    interacted = true;
                }
            });
        }

        if icon_button(ui, palette, ICON_ZOOM_OUT, tr("縮小")).clicked() {
            actions.push(BrowserViewAction::ZoomOut);
            interacted = true;
        }
        let zoom_pct = (tab.zoom * 100.0).round() as i32;
        if secondary_button(ui, format!("{zoom_pct}%")).clicked() {
            actions.push(BrowserViewAction::ZoomReset);
            interacted = true;
        }
        if icon_button(ui, palette, ICON_ZOOM_IN, tr("拡大")).clicked() {
            actions.push(BrowserViewAction::ZoomIn);
            interacted = true;
        }
        if icon_button(ui, palette, ICON_SEARCH, tr("ページ内検索")).clicked() {
            if tab.find_open {
                actions.push(BrowserViewAction::CloseFind);
            } else {
                tab.find_open = true;
                *find_needs_focus = true;
            }
            interacted = true;
        }
        if icon_button(ui, palette, ICON_OPEN_EXTERNAL, tr("既定のブラウザで開く")).clicked()
            && !tab.is_blank()
        {
            actions.push(BrowserViewAction::OpenExternal(tab.current_url.clone()));
            interacted = true;
        }

        if view_ctx.is_hub {
            if view_ctx.is_split_pane {
                if icon_button(ui, palette, ICON_CLOSE, tr("2 分割を閉じる")).clicked() {
                    actions.push(BrowserViewAction::CloseSplit);
                    interacted = true;
                }
            } else {
                let split_tip = if view_ctx.split_open {
                    tr("2 分割を閉じる")
                } else {
                    tr("2 分割比較")
                };
                if icon_button(ui, palette, ICON_SPLIT, split_tip).clicked() {
                    actions.push(BrowserViewAction::ToggleSplit);
                    interacted = true;
                }
            }
            if view_ctx.can_open_beside_session
                && !tab.is_blank()
                && icon_button(ui, palette, ICON_SHOW, tr("セッションの横にタブで開く")).clicked()
            {
                actions.push(BrowserViewAction::OpenBesideSession);
                interacted = true;
            }
        } else {
            if icon_button(ui, palette, ICON_BROWSER, tr("ブラウザハブで開く")).clicked() {
                actions.push(BrowserViewAction::OpenInBrowserHub);
                interacted = true;
            }
            if !tab.is_blank() && !tab.is_local_markdown() {
                let elem_active = tab.visual.mode == VisualSelectionMode::Element;
                if visual_toggle_button(
                    ui,
                    palette,
                    ICON_PREVIEW,
                    tr("要素選択"),
                    elem_active,
                    tr("要素をクリックして選択（Shift+クリックで追加）"),
                )
                .clicked()
                {
                    let next = if elem_active {
                        VisualSelectionMode::Off
                    } else {
                        VisualSelectionMode::Element
                    };
                    actions.push(BrowserViewAction::SetVisualMode(next));
                    interacted = true;
                }

                let region_active = tab.visual.mode == VisualSelectionMode::Region;
                if visual_toggle_button(
                    ui,
                    palette,
                    ICON_FIT,
                    tr("範囲選択"),
                    region_active,
                    tr("ドラッグして領域を選択"),
                )
                .clicked()
                {
                    let next = if region_active {
                        VisualSelectionMode::Off
                    } else {
                        VisualSelectionMode::Region
                    };
                    actions.push(BrowserViewAction::SetVisualMode(next));
                    interacted = true;
                }

                if visual_toggle_button(
                    ui,
                    palette,
                    ICON_PAUSE,
                    tr("モーション停止"),
                    tab.visual.motion_frozen,
                    tr("アニメーションを一時停止"),
                )
                .clicked()
                {
                    actions.push(BrowserViewAction::ToggleMotionFreeze);
                    interacted = true;
                }
            }
        }
    });

    if tab.is_loading {
        let bar_w = ui.available_width().max(1.0);
        let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(bar_w, 2.0), egui::Sense::hover());
        let fill_w = (bar_w * tab.progress.clamp(0.1, 1.0)).max(8.0);
        ui.painter().rect_filled(
            bar_rect.with_max_x(bar_rect.left() + fill_w),
            egui::CornerRadius::ZERO,
            palette.accent,
        );
    }

    if let Some(err) = &tab.error {
        banner(ui, palette, ICON_ATTENTION, palette.danger, err);
    }

    if tab.find_open {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr("ページ内検索:"))
                    .size(12.0)
                    .color(palette.text_muted),
            );
            let mut query_draft = tab.find_query.clone();
            let find_res = ui.add(
                egui::TextEdit::singleline(&mut query_draft)
                    .id_salt(("browser-find-input", tab.id))
                    .hint_text(tr("検索語を入力"))
                    .desired_width(ui.available_width().min(220.0)),
            );
            if *find_needs_focus {
                find_res.request_focus();
                *find_needs_focus = false;
            }
            if find_res.changed() {
                actions.push(BrowserViewAction::FindQueryChanged(query_draft));
                interacted = true;
            }
            if find_res.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                actions.push(BrowserViewAction::FindNext);
                interacted = true;
            }
            if let Some((cur, total)) = tab.find_status {
                ui.label(
                    RichText::new(format!("{cur} / {total}"))
                        .size(12.0)
                        .color(palette.text_muted),
                );
            }
            if icon_button(ui, palette, ICON_PREVIOUS, tr("前へ")).clicked() {
                actions.push(BrowserViewAction::FindPrev);
                interacted = true;
            }
            if icon_button(ui, palette, ICON_NEXT, tr("次へ")).clicked() {
                actions.push(BrowserViewAction::FindNext);
                interacted = true;
            }
            if icon_button(ui, palette, ICON_CLOSE, tr("閉じる")).clicked() {
                actions.push(BrowserViewAction::CloseFind);
                interacted = true;
            }
        });
    }

    if !view_ctx.is_hub
        && !tab.is_local_markdown()
        && (tab.visual.mode != VisualSelectionMode::Off || !tab.visual.queue.is_empty())
    {
        ui_browser_visual_composer_bar(ui, tab, palette, view_ctx.agent_options, &mut actions);
    }

    let avail = ui.available_size();
    let rect_size = egui::vec2(avail.x.max(120.0), avail.y.max(120.0));
    let (rect, body_res) = ui.allocate_exact_size(rect_size, egui::Sense::click());
    if body_res.clicked() {
        interacted = true;
    }

    let showing_markdown = tab.is_local_markdown();
    if tab.is_blank() || showing_markdown || !native_visible {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("browser-fallback", tab.id))
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        child.shrink_clip_rect(rect);
        editor_frame(palette).show(&mut child, |ui| {
            if tab.is_blank() {
                if !view_ctx.is_hub {
                    empty_state(
                        ui,
                        palette,
                        ICON_BROWSER,
                        tr("上のバーに URL を入力すると Web ページやローカル HTML を表示します。"),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt(("browser-hub-start", tab.id))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            empty_state(
                                ui,
                                palette,
                                ICON_BROWSER,
                                tr("上のバーに URL を入力すると Web ページやローカル HTML を表示します。"),
                            );
                            if !view_ctx.ports.is_empty() {
                                ui.add_space(SPACE_MD);
                                section_title(ui, palette, tr("稼働中のローカルポート"));
                                ui.add_space(SPACE_XS);
                                ui.horizontal_wrapped(|ui| {
                                    for port in view_ctx.ports.iter().take(8) {
                                        if icon_text_button(ui, ICON_OPEN_EXTERNAL, &port.label)
                                            .on_hover_text(&port.url)
                                            .clicked()
                                        {
                                            actions.push(BrowserViewAction::Navigate(
                                                port.url.clone(),
                                            ));
                                            interacted = true;
                                        }
                                    }
                                });
                            }
                            if !view_ctx.bookmarks.is_empty() {
                                ui.add_space(SPACE_MD);
                                section_title(ui, palette, tr("ブックマーク"));
                                ui.add_space(SPACE_XS);
                                ui.horizontal_wrapped(|ui| {
                                    for bm in view_ctx.bookmarks.iter().take(12) {
                                        if icon_text_button(ui, ICON_ACCOUNT_STAR, &bm.title)
                                            .on_hover_text(&bm.url)
                                            .clicked()
                                        {
                                            actions.push(BrowserViewAction::Navigate(
                                                bm.url.clone(),
                                            ));
                                            interacted = true;
                                        }
                                    }
                                });
                            }
                            if !view_ctx.recent_outputs.is_empty() {
                                ui.add_space(SPACE_MD);
                                section_title(ui, palette, tr("最近のセッション成果物"));
                                ui.add_space(SPACE_XS);
                                for item in view_ctx.recent_outputs.iter().take(6) {
                                    let row = clickable_card(
                                        ui,
                                        palette,
                                        ("browser-start-output", &item.url),
                                        true,
                                        |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(item.icon)
                                                        .size(14.0)
                                                        .color(palette.accent_text),
                                                );
                                                ui.vertical(|ui| {
                                                    ui.label(
                                                        RichText::new(&item.title)
                                                            .size(13.5)
                                                            .color(palette.text_strong),
                                                    );
                                                    if !item.subtitle.is_empty() {
                                                        ui.label(
                                                            RichText::new(&item.subtitle)
                                                                .size(11.5)
                                                                .color(palette.text_muted),
                                                        );
                                                    }
                                                });
                                            });
                                        },
                                    );
                                    if row.response.clicked() {
                                        actions.push(BrowserViewAction::OpenStartOutput(
                                            item.clone(),
                                        ));
                                        interacted = true;
                                    }
                                    ui.add_space(SPACE_XS);
                                }
                            }
                        });
                }
            } else if showing_markdown {
                if let Some(path) = tab.local_html_path.clone() {
                    ui.horizontal_wrapped(|ui| {
                        egui::Frame::new()
                            .fill(palette.card)
                            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                            .inner_margin(egui::Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{ICON_FILE_MARKDOWN}  Markdown"))
                                        .size(11.5)
                                        .color(palette.accent_text),
                                );
                            });
                        if view_ctx.can_open_in_editor
                            && icon_text_button(ui, ICON_EDIT, tr("エディタで開く")).clicked()
                        {
                            actions.push(BrowserViewAction::OpenLocalInEditor(path));
                            interacted = true;
                        }
                    });
                    ui.add_space(SPACE_XS);
                }
                if let Some(source) = tab.local_markdown_source.as_deref() {
                    egui::ScrollArea::vertical()
                        .id_salt(("browser-hub-markdown", tab.id))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if let Some(cache) = md_cache {
                                let rendered = cache.document_for(source, palette);
                                markdown_view(ui, rendered, palette);
                            } else {
                                ui.label(RichText::new(source).size(13.5).color(palette.text));
                            }
                        });
                } else {
                    empty_state(
                        ui,
                        palette,
                        ICON_FILE_MARKDOWN,
                        tr("Markdown を読み込んでいます…"),
                    );
                }
            } else if let Some(preview) = &tab.local_html_preview {
                egui::ScrollArea::vertical()
                    .id_salt(("browser-local-html-fallback", tab.id))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if let Some(title) = &tab.local_html_title {
                            ui.heading(RichText::new(title).color(palette.text_strong));
                            ui.add_space(SPACE_XS);
                        }
                        ui.label(RichText::new(preview).size(13.5).color(palette.text));
                        if !tab.local_html_links.is_empty() {
                            ui.add_space(SPACE_SM);
                            ui.label(
                                RichText::new(tr("リンク"))
                                    .size(12.0)
                                    .strong()
                                    .color(palette.text_muted),
                            );
                            for (label, href) in &tab.local_html_links {
                                if ui
                                    .link(
                                        RichText::new(format!("{label} ({href})"))
                                            .color(palette.link),
                                    )
                                    .clicked()
                                {
                                    actions.push(BrowserViewAction::Navigate(href.clone()));
                                    interacted = true;
                                }
                            }
                        }
                    });
            } else {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(tab.display_title())
                            .strong()
                            .color(palette.text_strong),
                    );
                    ui.label(
                        RichText::new(&tab.current_url)
                            .size(12.0)
                            .color(palette.text_muted),
                    );
                    ui.add_space(SPACE_SM);
                    if secondary_button(ui, tr("既定のブラウザで開く")).clicked() {
                        actions.push(BrowserViewAction::OpenExternal(tab.current_url.clone()));
                        interacted = true;
                    }
                });
            }
        });
    }

    BrowserRenderOutput {
        actions,
        viewport_rect: Some(rect),
        interacted,
    }
}

/// Horizontally scrollable Browser Hub tab strip with pinned tabs, always-on
/// close button (`×`) on non-pinned tabs (including the last tab), middle-click
/// close, rich right-click menu, and fixed `+` / split / sidebar controls.
pub(crate) fn ui_browser_hub_tab_strip(
    ui: &mut egui::Ui,
    hub: &BrowserHubState,
    palette: &Palette,
    can_open_beside_session: bool,
) -> Vec<BrowserHubTabAction> {
    let mut actions = Vec::new();
    let active_id = hub.active_id();
    let split_id = hub.split_tab;
    let tab_count = hub.tabs.len();

    egui::Frame::new()
        .fill(palette.raised)
        .inner_margin(egui::Margin::symmetric(SPACE_SM as i8, SPACE_XS as i8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_XS;
                if small_icon_button(
                    ui,
                    palette,
                    ICON_PANEL_SHOW,
                    tr("セッションの成果物パネルを開閉"),
                )
                .clicked()
                {
                    actions.push(BrowserHubTabAction::ToggleSidebar);
                }

                // Keep fixed `+` and split buttons on the right so tabs scroll
                // independently without pushing controls off-screen.
                let fixed_right = CONTROL_HEIGHT_SMALL * 2.0 + SPACE_XS * 3.0;
                let strip_w = (ui.available_width() - fixed_right).max(80.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(strip_w, CONTROL_HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        egui::ScrollArea::horizontal()
                            .id_salt("browser-hub-tabs")
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = SPACE_XS;
                                    for (idx, tab) in hub.tabs.iter().enumerate() {
                                        let is_active = Some(tab.id) == active_id;
                                        let is_split = Some(tab.id) == split_id;
                                        let highlighted = (is_active && !hub.split_focused)
                                            || (is_split && hub.split_focused)
                                            || (is_active && split_id.is_none());
                                        let title = tab.display_title();
                                        let max_title_w = if tab.pinned { 96.0 } else { 150.0 };
                                        let has_other_non_pinned =
                                            hub.tabs.iter().any(|t| t.id != tab.id && !t.pinned);
                                        let has_right_non_pinned =
                                            hub.tabs[idx + 1..].iter().any(|t| !t.pinned);

                                        tab_frame(ui, palette, highlighted, |ui| {
                                            let icon = if tab.pinned {
                                                ICON_PIN
                                            } else if tab.is_loading {
                                                ICON_PENDING
                                            } else if tab.is_local_markdown() {
                                                ICON_FILE_MARKDOWN
                                            } else {
                                                ICON_WEB
                                            };
                                            let icon_ink = if tab.pinned || is_split {
                                                palette.accent_text
                                            } else if highlighted {
                                                palette.text_strong
                                            } else {
                                                palette.text_muted
                                            };
                                            let title_ink = if highlighted {
                                                palette.text_strong
                                            } else {
                                                palette.text
                                            };
                                            let hover = if tab.is_blank() {
                                                title.clone()
                                            } else {
                                                format!("{title}\n{}", tab.current_url)
                                            };
                                            let label_res = ui
                                                .scope_builder(
                                                    egui::UiBuilder::new()
                                                        .id_salt(("browser-hub-tab-btn", tab.id))
                                                        .sense(egui::Sense::click()),
                                                    |ui| {
                                                        ui.style_mut()
                                                            .interaction
                                                            .selectable_labels = false;
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x =
                                                                SPACE_XS;
                                                            ui.label(
                                                                RichText::new(icon)
                                                                    .size(12.0)
                                                                    .color(icon_ink),
                                                            );
                                                            capped_label(
                                                                ui,
                                                                max_title_w,
                                                                RichText::new(&title)
                                                                    .size(12.5)
                                                                    .color(title_ink),
                                                            );
                                                        });
                                                    },
                                                )
                                                .response
                                                .on_hover_text(hover)
                                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                                            if label_res.clicked() {
                                                actions.push(BrowserHubTabAction::Select(tab.id));
                                            }
                                            if !tab.pinned
                                                && label_res.clicked_by(egui::PointerButton::Middle)
                                            {
                                                actions.push(BrowserHubTabAction::Close(tab.id));
                                            }
                                            let tab_id = tab.id;
                                            let tab_url = tab.current_url.clone();
                                            let tab_pinned = tab.pinned;
                                            let tab_blank = tab.is_blank();
                                            label_res.context_menu(|ui| {
                                                if menu_item(
                                                    ui,
                                                    palette,
                                                    ICON_REFRESH,
                                                    tr("再読み込み"),
                                                    false,
                                                )
                                                .clicked()
                                                {
                                                    actions
                                                        .push(BrowserHubTabAction::Reload(tab_id));
                                                    ui.close();
                                                }
                                                if menu_item(
                                                    ui,
                                                    palette,
                                                    ICON_COPY,
                                                    tr("タブを複製"),
                                                    false,
                                                )
                                                .clicked()
                                                {
                                                    actions.push(BrowserHubTabAction::Duplicate(
                                                        tab_id,
                                                    ));
                                                    ui.close();
                                                }
                                                if !tab_blank
                                                    && menu_item(
                                                        ui,
                                                        palette,
                                                        ICON_COPY,
                                                        tr("URL をコピー"),
                                                        false,
                                                    )
                                                    .clicked()
                                                {
                                                    actions.push(BrowserHubTabAction::CopyUrl(
                                                        tab_url,
                                                    ));
                                                    ui.close();
                                                }
                                                ui.separator();
                                                let (pin_icon, pin_label) = if tab_pinned {
                                                    (ICON_UNPIN, tr("ピン留めを外す"))
                                                } else {
                                                    (ICON_PIN, tr("ピン留め"))
                                                };
                                                if menu_item(
                                                    ui, palette, pin_icon, pin_label, false,
                                                )
                                                .clicked()
                                                {
                                                    actions.push(BrowserHubTabAction::TogglePin(
                                                        tab_id,
                                                    ));
                                                    ui.close();
                                                }
                                                if is_split {
                                                    if menu_item(
                                                        ui,
                                                        palette,
                                                        ICON_SPLIT,
                                                        tr("2 分割を閉じる"),
                                                        false,
                                                    )
                                                    .clicked()
                                                    {
                                                        actions
                                                            .push(BrowserHubTabAction::CloseSplit);
                                                        ui.close();
                                                    }
                                                } else if (tab_count > 1 || !is_active)
                                                    && menu_item(
                                                        ui,
                                                        palette,
                                                        ICON_SPLIT,
                                                        tr("右に並べて比較"),
                                                        false,
                                                    )
                                                    .clicked()
                                                {
                                                    actions.push(BrowserHubTabAction::SplitWith(
                                                        tab_id,
                                                    ));
                                                    ui.close();
                                                }
                                                if can_open_beside_session
                                                    && !tab_blank
                                                    && menu_item(
                                                        ui,
                                                        palette,
                                                        ICON_SHOW,
                                                        tr("セッションの横にタブで開く"),
                                                        false,
                                                    )
                                                    .clicked()
                                                {
                                                    actions.push(
                                                        BrowserHubTabAction::OpenBesideSession(
                                                            tab_id,
                                                        ),
                                                    );
                                                    ui.close();
                                                }
                                                ui.separator();
                                                if has_other_non_pinned
                                                    && menu_item(
                                                        ui,
                                                        palette,
                                                        ICON_CLOSE,
                                                        tr("ほかのタブを閉じる"),
                                                        false,
                                                    )
                                                    .clicked()
                                                {
                                                    actions.push(BrowserHubTabAction::CloseOthers(
                                                        tab_id,
                                                    ));
                                                    ui.close();
                                                }
                                                if has_right_non_pinned
                                                    && menu_item(
                                                        ui,
                                                        palette,
                                                        ICON_CLOSE,
                                                        tr("右のタブを閉じる"),
                                                        false,
                                                    )
                                                    .clicked()
                                                {
                                                    actions.push(
                                                        BrowserHubTabAction::CloseToRight(tab_id),
                                                    );
                                                    ui.close();
                                                }
                                                if menu_item(
                                                    ui,
                                                    palette,
                                                    ICON_CLOSE,
                                                    tr("タブを閉じる"),
                                                    false,
                                                )
                                                .clicked()
                                                {
                                                    actions
                                                        .push(BrowserHubTabAction::Close(tab_id));
                                                    ui.close();
                                                }
                                            });
                                            if !tab.pinned
                                                && small_icon_button(
                                                    ui,
                                                    palette,
                                                    ICON_CLOSE,
                                                    tr("タブを閉じる"),
                                                )
                                                .clicked()
                                            {
                                                actions.push(BrowserHubTabAction::Close(tab.id));
                                            }
                                        });
                                    }
                                });
                            });
                    },
                );

                if small_icon_button(ui, palette, ICON_ADD, tr("新しいタブ")).clicked() {
                    actions.push(BrowserHubTabAction::NewTab);
                }
                let split_tip = if hub.split_tab.is_some() {
                    tr("2 分割を閉じる")
                } else {
                    tr("2 分割比較")
                };
                if small_icon_button(ui, palette, ICON_SPLIT, split_tip).clicked() {
                    actions.push(BrowserHubTabAction::ToggleSplit);
                }
            });
        });

    actions
}

/// Compact bookmarks bar shown in Browser Hub when at least one bookmark exists.
pub(crate) fn ui_browser_bookmarks_bar(
    ui: &mut egui::Ui,
    bookmarks: &[BrowserBookmark],
    palette: &Palette,
) -> Vec<BrowserBookmarkAction> {
    let mut actions = Vec::new();
    if bookmarks.is_empty() {
        return actions;
    }
    egui::Frame::new()
        .fill(palette.panel)
        .inner_margin(egui::Margin::symmetric(SPACE_SM as i8, SPACE_XS as i8))
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("browser-hub-bookmarks")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_XS;
                        for bm in bookmarks {
                            let label = format!("{ICON_ACCOUNT_STAR}  {}", bm.title);
                            let res = ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(label).size(12.0).color(palette.text),
                                    )
                                    .fill(palette.card)
                                    .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                                    .min_size(egui::vec2(0.0, CONTROL_HEIGHT_SMALL)),
                                )
                                .on_hover_text(&bm.url);
                            paint_button_focus(ui, &res, palette);
                            if res.clicked() {
                                actions.push(BrowserBookmarkAction::Open(bm.url.clone()));
                            }
                            if res.clicked_by(egui::PointerButton::Middle) {
                                actions.push(BrowserBookmarkAction::OpenNewTab(bm.url.clone()));
                            }
                            let url = bm.url.clone();
                            res.context_menu(|ui| {
                                if menu_item(ui, palette, ICON_ADD, tr("新しいタブで開く"), false)
                                    .clicked()
                                {
                                    actions.push(BrowserBookmarkAction::OpenNewTab(url.clone()));
                                    ui.close();
                                }
                                if menu_item(ui, palette, ICON_SPLIT, tr("右に並べて比較"), false)
                                    .clicked()
                                {
                                    actions.push(BrowserBookmarkAction::OpenSplit(url.clone()));
                                    ui.close();
                                }
                                if menu_item(ui, palette, ICON_COPY, tr("URL をコピー"), false)
                                    .clicked()
                                {
                                    actions.push(BrowserBookmarkAction::CopyUrl(url.clone()));
                                    ui.close();
                                }
                                ui.separator();
                                if menu_item(
                                    ui,
                                    palette,
                                    ICON_DELETE,
                                    tr("ブックマークから削除"),
                                    true,
                                )
                                .clicked()
                                {
                                    actions.push(BrowserBookmarkAction::Remove(url));
                                    ui.close();
                                }
                            });
                        }
                    });
                });
        });
    actions
}

/// Left sidebar on `Page::Browser` showing web/previewable artifacts produced
/// across every project and session, with search, kind/project filters, 1-click
/// open, and 2-pane split comparison.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ui_session_outputs_sidebar(
    ui: &mut egui::Ui,
    hub: &mut BrowserHubState,
    projects: &[(Uuid, String)],
    groups: &[SessionOutputsSidebarGroup],
    total_unfiltered: usize,
    palette: &Palette,
) -> Vec<SessionOutputsSidebarAction> {
    let mut actions = Vec::new();
    egui::Frame::new()
        .fill(palette.raised)
        .inner_margin(egui::Margin::same(SPACE_SM as i8))
        .show(ui, |ui| {
            ui.set_min_height(ui.available_height());
            ui.horizontal(|ui| {
                let heading_w =
                    (ui.available_width() - CONTROL_HEIGHT_SMALL * 2.0 - SPACE_XS * 3.0).max(60.0);
                capped_label(
                    ui,
                    heading_w,
                    RichText::new(tr("セッションの成果物"))
                        .size(13.5)
                        .strong()
                        .color(palette.text_strong),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_icon_button(ui, palette, ICON_CLOSE, tr("閉じる")).clicked() {
                        actions.push(SessionOutputsSidebarAction::Collapse);
                    }
                    if small_icon_button(ui, palette, ICON_REFRESH, tr("セッションの成果物を更新"))
                        .clicked()
                    {
                        actions.push(SessionOutputsSidebarAction::Refresh);
                    }
                });
            });
            ui.add_space(SPACE_XS);
            ui.add(
                egui::TextEdit::singleline(&mut hub.outputs_filter)
                    .id_salt("browser-outputs-filter")
                    .hint_text(tr("成果物・セッションを絞り込む"))
                    .desired_width(ui.available_width()),
            );
            ui.add_space(SPACE_XS);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(SPACE_XS, SPACE_XS);
                for (filter, label) in [
                    (SessionOutputKindFilter::All, tr("すべて")),
                    (SessionOutputKindFilter::Html, "HTML"),
                    (SessionOutputKindFilter::LocalServer, tr("サーバー")),
                    (SessionOutputKindFilter::Url, "URL"),
                    (SessionOutputKindFilter::MediaAndDocs, tr("文書・画像")),
                ] {
                    if ui
                        .selectable_label(
                            hub.outputs_kind_filter == filter,
                            RichText::new(label).size(11.5),
                        )
                        .clicked()
                    {
                        hub.outputs_kind_filter = filter;
                    }
                }
            });
            if projects.len() > 1 {
                ui.add_space(SPACE_XS);
                let selected_label = hub
                    .outputs_project_filter
                    .and_then(|pid| projects.iter().find(|(id, _)| *id == pid))
                    .map(|(_, name)| name.as_str())
                    .unwrap_or_else(|| tr("すべてのプロジェクト"));
                egui::ComboBox::from_id_salt("browser-outputs-project-filter")
                    .selected_text(RichText::new(selected_label).size(12.0))
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut hub.outputs_project_filter,
                            None,
                            tr("すべてのプロジェクト"),
                        );
                        for (pid, name) in projects {
                            ui.selectable_value(&mut hub.outputs_project_filter, Some(*pid), name);
                        }
                    });
            }
            ui.add_space(SPACE_XS);
            hairline(ui, palette);
            ui.add_space(SPACE_XS);

            let total_shown: usize = groups
                .iter()
                .flat_map(|g| g.sessions.iter())
                .map(|s| s.items.len())
                .sum();

            if total_shown == 0 {
                let message = if total_unfiltered == 0 {
                    tr("表示できるセッションの成果物はまだありません。")
                } else {
                    tr("一致する成果物はありません。")
                };
                empty_state(ui, palette, ICON_BROWSER, message);
                return;
            }

            egui::ScrollArea::vertical()
                .id_salt("browser-session-outputs-list")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for project_group in groups {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(ICON_PROJECT)
                                    .size(12.0)
                                    .color(palette.text_muted),
                            );
                            capped_label(
                                ui,
                                (ui.available_width() - 8.0).max(80.0),
                                RichText::new(&project_group.project_name)
                                    .size(12.5)
                                    .strong()
                                    .color(palette.text_strong),
                            );
                        });
                        ui.add_space(SPACE_XS);
                        for session_group in &project_group.sessions {
                            ui.horizontal(|ui| {
                                ui.add_space(SPACE_XS);
                                if let Some(tone) = session_group.status_tone {
                                    let (dot_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(8.0, 8.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().circle_filled(
                                        dot_rect.center(),
                                        3.5,
                                        palette.status(tone),
                                    );
                                }
                                let mut heading = session_group.label.clone();
                                if let Some(agent) = session_group.agent.as_deref() {
                                    heading = format!("{} · {}", agent_short_label(agent), heading);
                                }
                                if let Some(branch) = session_group.branch.as_deref() {
                                    heading = format!("{heading} ({branch})");
                                }
                                let width = (ui.available_width() - 8.0).max(80.0);
                                if let Some(sid) = session_group.session_id {
                                    let session_label = capped(
                                        ui,
                                        width,
                                        egui::Label::new(
                                            RichText::new(heading)
                                                .size(11.5)
                                                .color(palette.text_muted),
                                        )
                                        .sense(egui::Sense::click()),
                                    );
                                    if session_label
                                        .on_hover_text(tr("セッションへ移動"))
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        actions
                                            .push(SessionOutputsSidebarAction::JumpToSession(sid));
                                    }
                                } else {
                                    capped_label(
                                        ui,
                                        width,
                                        RichText::new(heading).size(11.5).color(palette.text_muted),
                                    );
                                }
                            });
                            for item in &session_group.items {
                                let row_icon = session_output_kind_icon(item.kind);
                                let row_tone = match item.kind {
                                    SessionOutputKind::LocalServer => palette.info,
                                    SessionOutputKind::Html | SessionOutputKind::Url => {
                                        palette.accent_text
                                    }
                                    _ => palette.text_muted,
                                };
                                let mut split_clicked = false;
                                let row_resp = ui
                                    .scope_builder(
                                        egui::UiBuilder::new()
                                            .id_salt(("browser-output-row", &item.id))
                                            .sense(egui::Sense::click()),
                                        |ui| {
                                            ui.style_mut().interaction.selectable_labels = false;
                                            let hovered = ui.response().hovered();
                                            egui::Frame::new()
                                                .fill(if hovered {
                                                    palette.control_hovered
                                                } else {
                                                    Color32::TRANSPARENT
                                                })
                                                .corner_radius(egui::CornerRadius::same(
                                                    RADIUS_CONTROL,
                                                ))
                                                .inner_margin(egui::Margin::symmetric(6, 4))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = SPACE_XS;
                                                        ui.label(
                                                            RichText::new(row_icon)
                                                                .size(13.5)
                                                                .color(row_tone),
                                                        );
                                                        let text_w = (ui.available_width()
                                                            - CONTROL_HEIGHT_SMALL
                                                            - SPACE_XS)
                                                            .max(60.0);
                                                        ui.allocate_ui_with_layout(
                                                            egui::vec2(
                                                                text_w,
                                                                CONTROL_HEIGHT_SMALL,
                                                            ),
                                                            egui::Layout::top_down(
                                                                egui::Align::LEFT,
                                                            ),
                                                            |ui| {
                                                                ui.spacing_mut().item_spacing.y =
                                                                    0.0;
                                                                capped_label(
                                                                    ui,
                                                                    text_w,
                                                                    RichText::new(&item.title)
                                                                        .size(12.5)
                                                                        .color(palette.text_strong),
                                                                );
                                                                if !item.subtitle.is_empty() {
                                                                    capped_label(
                                                                        ui,
                                                                        text_w,
                                                                        RichText::new(
                                                                            &item.subtitle,
                                                                        )
                                                                        .size(11.5)
                                                                        .color(palette.text_muted),
                                                                    );
                                                                }
                                                            },
                                                        );
                                                        if small_icon_button(
                                                            ui,
                                                            palette,
                                                            ICON_SPLIT,
                                                            tr("右に並べて比較"),
                                                        )
                                                        .clicked()
                                                        {
                                                            split_clicked = true;
                                                        }
                                                    });
                                                });
                                        },
                                    )
                                    .response
                                    .on_hover_text(&item.url)
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                if split_clicked {
                                    actions.push(SessionOutputsSidebarAction::OpenItem {
                                        item: item.clone(),
                                        new_tab: false,
                                        in_split: true,
                                    });
                                } else if row_resp.clicked() {
                                    actions.push(SessionOutputsSidebarAction::OpenItem {
                                        item: item.clone(),
                                        new_tab: false,
                                        in_split: false,
                                    });
                                } else if row_resp.clicked_by(egui::PointerButton::Middle) {
                                    actions.push(SessionOutputsSidebarAction::OpenItem {
                                        item: item.clone(),
                                        new_tab: true,
                                        in_split: false,
                                    });
                                }
                                let item_clone = item.clone();
                                row_resp.context_menu(|ui| {
                                    if menu_item(
                                        ui,
                                        palette,
                                        ICON_ADD,
                                        tr("新しいタブで開く"),
                                        false,
                                    )
                                    .clicked()
                                    {
                                        actions.push(SessionOutputsSidebarAction::OpenItem {
                                            item: item_clone.clone(),
                                            new_tab: true,
                                            in_split: false,
                                        });
                                        ui.close();
                                    }
                                    if menu_item(
                                        ui,
                                        palette,
                                        ICON_SPLIT,
                                        tr("右に並べて比較"),
                                        false,
                                    )
                                    .clicked()
                                    {
                                        actions.push(SessionOutputsSidebarAction::OpenItem {
                                            item: item_clone.clone(),
                                            new_tab: false,
                                            in_split: true,
                                        });
                                        ui.close();
                                    }
                                    if item_clone.project_id.is_some()
                                        && matches!(
                                            item_clone.kind,
                                            SessionOutputKind::Html
                                                | SessionOutputKind::LocalServer
                                                | SessionOutputKind::Url
                                        )
                                        && menu_item(
                                            ui,
                                            palette,
                                            ICON_SHOW,
                                            tr("セッションの横にタブで開く"),
                                            false,
                                        )
                                        .clicked()
                                    {
                                        actions.push(
                                            SessionOutputsSidebarAction::OpenItemBesideSession(
                                                item_clone.clone(),
                                            ),
                                        );
                                        ui.close();
                                    }
                                    if item_clone.path.is_some()
                                        && item_clone.project_id.is_some()
                                        && menu_item(
                                            ui,
                                            palette,
                                            ICON_EDIT,
                                            tr("エディタで開く"),
                                            false,
                                        )
                                        .clicked()
                                    {
                                        actions.push(
                                            SessionOutputsSidebarAction::OpenItemInEditor(
                                                item_clone.clone(),
                                            ),
                                        );
                                        ui.close();
                                    }
                                    if let Some(sid) = item_clone.session_id {
                                        if menu_item(
                                            ui,
                                            palette,
                                            ICON_SHOW,
                                            tr("セッションへ移動"),
                                            false,
                                        )
                                        .clicked()
                                        {
                                            actions.push(
                                                SessionOutputsSidebarAction::JumpToSession(sid),
                                            );
                                            ui.close();
                                        }
                                    }
                                    ui.separator();
                                    if let Some(path) = &item_clone.path {
                                        if menu_item(
                                            ui,
                                            palette,
                                            ICON_COPY,
                                            tr("パスをコピー"),
                                            false,
                                        )
                                        .clicked()
                                        {
                                            actions.push(SessionOutputsSidebarAction::CopyText {
                                                value: path.display().to_string(),
                                                is_url: false,
                                            });
                                            ui.close();
                                        }
                                    } else if menu_item(
                                        ui,
                                        palette,
                                        ICON_COPY,
                                        tr("URL をコピー"),
                                        false,
                                    )
                                    .clicked()
                                    {
                                        actions.push(SessionOutputsSidebarAction::CopyText {
                                            value: item_clone.url.clone(),
                                            is_url: true,
                                        });
                                        ui.close();
                                    }
                                    let ext_label = if item_clone.path.is_some()
                                        && item_clone.kind != SessionOutputKind::Html
                                    {
                                        tr("既定のアプリで開く")
                                    } else {
                                        tr("既定のブラウザで開く")
                                    };
                                    if menu_item(ui, palette, ICON_OPEN_EXTERNAL, ext_label, false)
                                        .clicked()
                                    {
                                        actions.push(SessionOutputsSidebarAction::OpenExternal(
                                            item_clone,
                                        ));
                                        ui.close();
                                    }
                                });
                            }
                            ui.add_space(SPACE_XS);
                        }
                        ui.add_space(SPACE_XS);
                    }
                });
        });
    actions
}
