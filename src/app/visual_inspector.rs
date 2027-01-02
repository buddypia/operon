//! Phase 2 Visual UI Inspector tab orchestration, target discovery/capture,
//! interactive screenshot canvas, synchronized UI node tree, and agent prompt
//! dispatch for Flutter VM Service, iOS Simulator, and Android devices.

use crate::viewer::browser_inspector::{
    concise_visual_item_label, format_visual_context_for_agent, VisualAnnotationItem,
    VisualBoundingBox, VisualSelectionMode, VisualTargetPayload, MAX_VISUAL_QUEUE_ITEMS,
};
use crate::viewer::visual_inspector::{
    capture_visual_target_frame, discover_visual_targets, flutter_select_widget,
    hit_test_visual_node, nodes_in_region, normalize_dart_vm_ws_uri, save_cropped_rgba_png,
    visual_node_to_payload,
};
use crate::*;
use std::sync::{Mutex, OnceLock};

const MAX_RENDER_TREE_DEPTH: usize = 48;

type FlutterSelectOutcome = (Uuid, String, UiResult<Option<String>>);

static FLUTTER_SELECT_RESULTS: OnceLock<Mutex<Vec<FlutterSelectOutcome>>> = OnceLock::new();

fn flutter_select_queue() -> &'static Mutex<Vec<FlutterSelectOutcome>> {
    FLUTTER_SELECT_RESULTS.get_or_init(|| Mutex::new(Vec::new()))
}

fn spawn_flutter_select(tab_id: Uuid, ws_uri: String, node_id: String, ctx: egui::Context) {
    thread::spawn(move || {
        let result = flutter_select_widget(&ws_uri, &node_id);
        if let Ok(mut guard) = flutter_select_queue().lock() {
            guard.push((tab_id, node_id, result));
        }
        ctx.request_repaint();
    });
}

fn drain_flutter_select_results(tab_id: Uuid) -> Vec<(String, UiResult<Option<String>>)> {
    let Ok(mut guard) = flutter_select_queue().lock() else {
        return Vec::new();
    };
    let mut matched = Vec::new();
    let mut remaining = Vec::with_capacity(guard.len());
    for (tid, node_id, res) in guard.drain(..) {
        if tid == tab_id {
            matched.push((node_id, res));
        } else {
            remaining.push((tid, node_id, res));
        }
    }
    *guard = remaining;
    matched
}

fn find_visual_node<'a>(nodes: &'a [VisualNode], node_id: &str) -> Option<&'a VisualNode> {
    for node in nodes {
        if node.id == node_id {
            return Some(node);
        }
        if let Some(found) = find_visual_node(&node.children, node_id) {
            return Some(found);
        }
    }
    None
}

fn visual_inspector_toggle_button(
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

fn norm_rect_to_screen(img_rect: egui::Rect, bounds: [f32; 4]) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(
            img_rect.left() + bounds[0] * img_rect.width(),
            img_rect.top() + bounds[1] * img_rect.height(),
        ),
        egui::vec2(bounds[2] * img_rect.width(), bounds[3] * img_rect.height()),
    )
}

fn paint_node_overlay(
    ui: &egui::Ui,
    img_rect: egui::Rect,
    node: &VisualNode,
    palette: &Palette,
    selected: bool,
) {
    if node.bounds[2] <= 0.0 || node.bounds[3] <= 0.0 {
        return;
    }
    let box_rect = norm_rect_to_screen(img_rect, node.bounds).intersect(img_rect);
    if box_rect.width() < 1.0 || box_rect.height() < 1.0 {
        return;
    }
    let (fill, stroke) = if selected {
        (
            palette.selection.gamma_multiply(0.22),
            egui::Stroke::new(2.0, palette.selection_border),
        )
    } else {
        (
            palette.accent.gamma_multiply(0.14),
            egui::Stroke::new(1.5, palette.accent),
        )
    };
    let painter = ui.painter();
    painter.rect(
        box_rect,
        egui::CornerRadius::same(2),
        fill,
        stroke,
        egui::StrokeKind::Outside,
    );
    let galley = ui.fonts_mut(|fonts| {
        fonts.layout_no_wrap(
            truncate_chars(&node.label, 36),
            egui::FontId::proportional(11.5),
            palette.text_strong,
        )
    });
    let pad = egui::vec2(6.0, 2.0);
    let tag_size = galley.size() + pad * 2.0;
    let tag_y = if box_rect.top() - tag_size.y - 2.0 >= img_rect.top() {
        box_rect.top() - tag_size.y - 2.0
    } else {
        box_rect.top() + 2.0
    };
    let max_x = (img_rect.right() - tag_size.x).max(img_rect.left());
    let tag_x = box_rect.left().clamp(img_rect.left(), max_x);
    let tag_rect = egui::Rect::from_min_size(egui::pos2(tag_x, tag_y), tag_size);
    painter.rect(
        tag_rect,
        egui::CornerRadius::same(3),
        if selected {
            palette.selection
        } else {
            palette.card
        },
        egui::Stroke::new(
            1.0,
            if selected {
                palette.selection_border
            } else {
                palette.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    painter.galley(tag_rect.min + pad, galley, palette.text_strong);
}

#[derive(Debug)]
pub(crate) enum VisualBackgroundResult {
    TargetsScanned {
        targets: Vec<VisualTargetKind>,
        warning: Option<String>,
    },
    TargetCaptured {
        tab_id: Uuid,
        target_label: String,
        result: UiResult<VisualFrameCapture>,
    },
    CropSaved {
        tab_id: Uuid,
        item_id: u64,
        result: UiResult<PathBuf>,
    },
}

#[derive(Clone, Default)]
struct VisualTreeCollapsed(HashSet<String>);

enum VisualInspectorAction {
    ScanTargets,
    SelectTarget(VisualTargetKind),
    ConnectManualUri(String),
    RefreshCapture,
    SetMode(VisualSelectionMode),
    SelectNode {
        node_id: String,
        add_to_queue: bool,
    },
    HoverNode(Option<String>),
    UpdateDrag {
        start: Option<[f32; 2]>,
        current: Option<[f32; 2]>,
    },
    FinishRegionDrag([f32; 4]),
    ToggleAttachScreenshot,
    RemoveItem(usize),
    ClearQueue,
    UpdateInstruction(String),
    SelectTargetAgent(Option<Uuid>),
    CopyPrompt,
    SendPrompt,
}

impl OperonApp {
    fn visual_inspector_project(&self) -> Option<Uuid> {
        self.workspace_pane_place(None)
            .map(|(project, _)| project.id)
            .or_else(|| {
                registered_projects(&self.store.projects)
                    .next()
                    .map(|project| project.id)
            })
    }

    pub(crate) fn show_visual_inspector_tab(&mut self, id: Uuid) {
        let tab = WorkspaceTab::VisualInspector(id);
        let Some(project) = self.workspace_tab_project(&tab) else {
            return;
        };
        self.page = Page::Sessions;
        self.session_library_open = false;
        self.switch_workspace_project(project);
        self.workspace.open_over(tab.clone());
        self.activate_workspace_tab(&tab);
        self.notice = None;
    }

    pub(crate) fn open_visual_inspector_tab(&mut self, project: Option<Uuid>) {
        let Some(project) = project.or_else(|| self.visual_inspector_project()) else {
            self.notice = Some(tr("先にプロジェクトを選んでください。").into());
            return;
        };
        let id = self.visual_inspector.new_tab(project);
        self.show_visual_inspector_tab(id);
        self.scan_visual_targets();
        if self
            .visual_inspector
            .tab(id)
            .is_some_and(|t| t.selected_target.is_some())
        {
            self.capture_visual_inspector_tab(id);
        }
    }

    pub(crate) fn close_visual_inspector_tab(&mut self, id: Uuid) {
        self.visual_inspector.close_tab(id);
        self.viewer_texture_cache.remove_visual_tab(id);
    }

    pub(crate) fn remove_project_visual_inspector(&mut self, project_id: Uuid) {
        for id in self.visual_inspector.remove_project(project_id) {
            self.viewer_texture_cache.remove_visual_tab(id);
        }
    }

    pub(crate) fn scan_visual_targets(&mut self) {
        let mut scrollbacks = Vec::new();
        for session in &self.store.sessions {
            if let Some(pty) = self.pty_terminals.plain_text(session.id) {
                if !pty.is_empty() {
                    scrollbacks.push(pty);
                }
            }
            if let Some(out) = self.session_output.get(&session.id) {
                if !out.is_empty() {
                    scrollbacks.push(out.clone());
                }
            }
        }
        self.visual_inspector.scanning = true;
        self.spawn_background(BackgroundKey::VisualTargetsScan, move || {
            let (targets, warnings) = discover_visual_targets(&scrollbacks);
            let warning = (!warnings.is_empty()).then(|| warnings.join("\n"));
            BackgroundResult::VisualInspector(VisualBackgroundResult::TargetsScanned {
                targets,
                warning,
            })
        });
    }

    pub(crate) fn handle_visual_result(&mut self, result: VisualBackgroundResult) {
        match result {
            VisualBackgroundResult::TargetsScanned { targets, warning } => {
                self.handle_visual_targets_scanned(targets, warning);
            }
            VisualBackgroundResult::TargetCaptured {
                tab_id,
                target_label,
                result,
            } => {
                self.handle_visual_target_captured(tab_id, target_label, result);
            }
            VisualBackgroundResult::CropSaved {
                tab_id,
                item_id,
                result,
            } => {
                self.handle_visual_crop_saved(tab_id, item_id, result);
            }
        }
    }

    pub(crate) fn handle_visual_targets_scanned(
        &mut self,
        targets: Vec<VisualTargetKind>,
        warning: Option<String>,
    ) {
        self.background_tasks
            .remove(&BackgroundKey::VisualTargetsScan);
        self.visual_inspector.scanning = false;
        self.visual_inspector.discovered_targets = targets;
        self.visual_inspector.scan_warnings = warning.into_iter().collect();
        let first = self.visual_inspector.discovered_targets.first().cloned();
        let mut auto_capture_ids = Vec::new();
        if let Some(first_target) = first {
            for tab in &mut self.visual_inspector.tabs {
                if tab.selected_target.is_none() {
                    tab.selected_target = Some(first_target.clone());
                    tab.title = first_target.display_label();
                    if tab.capture.is_none() && !tab.capturing {
                        auto_capture_ids.push(tab.id);
                    }
                }
            }
        }
        for tab_id in auto_capture_ids {
            self.capture_visual_inspector_tab(tab_id);
        }
    }

    pub(crate) fn capture_visual_inspector_tab(&mut self, tab_id: Uuid) {
        let Some(target) = self
            .visual_inspector
            .tab(tab_id)
            .and_then(|t| t.selected_target.clone())
        else {
            return;
        };
        if let Some(tab) = self.visual_inspector.tab_mut(tab_id) {
            tab.capturing = true;
            tab.error = None;
        }
        let target_label = target.display_label();
        self.spawn_background(BackgroundKey::VisualTargetCapture(tab_id), move || {
            BackgroundResult::VisualInspector(VisualBackgroundResult::TargetCaptured {
                tab_id,
                target_label,
                result: capture_visual_target_frame(&target),
            })
        });
    }

    pub(crate) fn handle_visual_target_captured(
        &mut self,
        tab_id: Uuid,
        target_label: String,
        result: UiResult<VisualFrameCapture>,
    ) {
        self.background_tasks
            .remove(&BackgroundKey::VisualTargetCapture(tab_id));
        let Some(tab) = self.visual_inspector.tab_mut(tab_id) else {
            return;
        };
        tab.capturing = false;
        tab.drag_start_norm = None;
        tab.drag_current_norm = None;
        match result {
            Ok(capture) => {
                tab.title = target_label;
                tab.capture = Some(capture);
                tab.capture_nonce = tab.capture_nonce.wrapping_add(1);
                tab.error = None;
                tab.selected_node_id = None;
                tab.hovered_node_id = None;
                tab.layout_explorer_summary = None;
            }
            Err(err) => {
                tab.error = Some(err);
            }
        }
    }

    pub(crate) fn handle_visual_crop_saved(
        &mut self,
        tab_id: Uuid,
        item_id: u64,
        result: UiResult<PathBuf>,
    ) {
        self.background_tasks
            .remove(&BackgroundKey::VisualCropSave(tab_id, item_id));
        let Some(tab) = self.visual_inspector.tab_mut(tab_id) else {
            return;
        };
        tab.pending_crop_items.remove(&item_id);
        match result {
            Ok(path) => {
                if let Some(item) = tab.queue.iter_mut().find(|it| it.item_id == item_id) {
                    item.snapshot_path = Some(path);
                }
            }
            Err(err) => {
                self.notice_failed(err);
            }
        }
    }

    fn spawn_visual_crop_save(&mut self, tab_id: Uuid, item_id: u64, norm_rect: [f32; 4]) {
        let Some((rgba, width, height)) = self
            .visual_inspector
            .tab(tab_id)
            .and_then(|t| t.capture.as_ref())
            .map(|c| (c.rgba.clone(), c.width, c.height))
        else {
            return;
        };
        if let Some(tab) = self.visual_inspector.tab_mut(tab_id) {
            tab.pending_crop_items.insert(item_id);
        }
        self.spawn_background(BackgroundKey::VisualCropSave(tab_id, item_id), move || {
            let result = save_cropped_rgba_png(tab_id, &rgba, width, height, norm_rect);
            BackgroundResult::VisualInspector(VisualBackgroundResult::CropSaved {
                tab_id,
                item_id,
                result,
            })
        });
    }

    fn visual_inspector_prompt_text(&self, tab: &VisualInspectorTab) -> String {
        let target_title = tab
            .selected_target
            .as_ref()
            .map(VisualTargetKind::display_label)
            .unwrap_or_else(|| tr("UI インスペクタ").to_owned());
        format_visual_context_for_agent(&target_title, &tab.queue, &tab.instruction)
    }

    pub(crate) fn dispatch_visual_inspector_prompt(&mut self, tab_id: Uuid) {
        let Some(tab) = self.visual_inspector.tab(tab_id) else {
            return;
        };
        if tab.queue.is_empty() || tab.instruction.trim().is_empty() {
            return;
        }
        let project_id = tab.project;
        let selected_session = tab.target_session;
        let count = tab.queue.len();
        let msg = self.visual_inspector_prompt_text(tab);

        let target = selected_session
            .and_then(|sid| {
                self.store
                    .sessions
                    .iter()
                    .find(|s| s.id == sid && s.project_id == project_id && self.has_an_agent(s))
            })
            .or_else(|| self.diff_comment_target(project_id));

        if let Some(target) = target {
            let tid = target.id;
            if let Some(refusal) = self.agent_send_refusal(tid) {
                self.notice = Some(refusal.into());
                return;
            }
            if let Some(tab) = self.visual_inspector.tab_mut(tab_id) {
                tab.queue.clear();
                tab.instruction.clear();
                tab.pending_crop_items.clear();
            }
            self.send_to_agent(tid, AgentSend::VisualContext { count }, move || msg);
        } else {
            self.open_project_session_setup(project_id);
            self.goal_input = if self.goal_input.trim().is_empty() {
                msg
            } else {
                format!("{}\n\n{msg}", self.goal_input)
            };
            self.notice = Some(
                tr("このプロジェクトで動いているエージェントのセッションがありません。").into(),
            );
        }
    }

    pub(crate) fn ui_visual_inspector_tab(
        &mut self,
        ui: &mut egui::Ui,
        id: Uuid,
        palette: &Palette,
    ) {
        for (node_id, res) in drain_flutter_select_results(id) {
            if let Some(tab) = self.visual_inspector.tab_mut(id) {
                if tab.selected_node_id.as_deref() == Some(node_id.as_str()) {
                    tab.layout_explorer_summary = res.ok().flatten();
                }
            }
        }

        let Some(tab_snap) = self.visual_inspector.tab(id).cloned() else {
            return;
        };
        let agent_options: Vec<(Uuid, String)> = self
            .store
            .sessions
            .iter()
            .filter(|s| s.project_id == tab_snap.project && self.has_an_agent(s))
            .map(|s| (s.id, session_title(s)))
            .collect();
        let discovered_targets = self.visual_inspector.discovered_targets.clone();
        let scan_warnings = self.visual_inspector.scan_warnings.clone();
        let scanning = self.visual_inspector.scanning;
        let is_flutter = matches!(
            tab_snap.selected_target,
            Some(VisualTargetKind::FlutterVm { .. })
        );

        let mut actions: Vec<VisualInspectorAction> = Vec::new();
        let mut manual_uri_draft = tab_snap.manual_flutter_uri.clone();

        // 1. Top Control Bar (wraps cleanly in narrow panes)
        ui.horizontal_wrapped(|ui| {
            let selected_label = tab_snap
                .selected_target
                .as_ref()
                .map(VisualTargetKind::display_label)
                .unwrap_or_else(|| tr("対象が見つかりません").to_owned());
            choice_box(("visual-target-picker", id))
                .selected_text(selected_label)
                .width(210.0)
                .truncate()
                .show_ui(ui, |ui| {
                    if discovered_targets.is_empty() {
                        ui.add_enabled(
                            false,
                            egui::Button::new(tr("対象が見つかりません")).stroke(egui::Stroke::NONE),
                        );
                    }
                    for target in &discovered_targets {
                        let chosen = tab_snap.selected_target.as_ref() == Some(target);
                        if ui.selectable_label(chosen, target.display_label()).clicked() {
                            actions.push(VisualInspectorAction::SelectTarget(target.clone()));
                        }
                    }
                });

            let uri_w = (ui.available_size_before_wrap().x - 310.0).clamp(120.0, 280.0);
            let uri_res = ui.add(
                egui::TextEdit::singleline(&mut manual_uri_draft)
                    .hint_text(tr("Dart VM Service URI (ws://... または http://...)"))
                    .desired_width(uri_w),
            );
            if uri_res.changed() {
                if let Some(tab) = self.visual_inspector.tab_mut(id) {
                    tab.manual_flutter_uri = manual_uri_draft.clone();
                }
            }
            let connect_enter =
                uri_res.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if secondary_button(ui, tr("接続")).clicked() || connect_enter {
                actions.push(VisualInspectorAction::ConnectManualUri(
                    manual_uri_draft.clone(),
                ));
            }

            let refresh_btn = ui.add_enabled(
                !tab_snap.capturing,
                egui::Button::new(format!("{ICON_REFRESH}  {}", tr("再取得")))
                    .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
            );
            paint_button_focus(ui, &refresh_btn, palette);
            if refresh_btn.clicked() {
                actions.push(VisualInspectorAction::RefreshCapture);
            }
            let scan_btn = ui
                .add_enabled(
                    !scanning,
                    egui::Button::new(RichText::new(ICON_SEARCH).size(16.0))
                        .stroke(egui::Stroke::NONE)
                        .min_size(egui::vec2(CONTROL_HEIGHT, CONTROL_HEIGHT)),
                )
                .on_hover_text(tr("ターゲット一覧を再スキャン"));
            paint_button_focus(ui, &scan_btn, palette);
            if scan_btn.clicked() {
                actions.push(VisualInspectorAction::ScanTargets);
            }

            let elem_active = tab_snap.mode == VisualSelectionMode::Element;
            let elem_tip = if is_flutter {
                tr("Flutter ターゲットは右のツリーから要素を選択し、範囲選択はキャンバス上でドラッグします。")
            } else {
                tr("キャンバス上の要素をクリックして選択")
            };
            if visual_inspector_toggle_button(
                ui,
                palette,
                ICON_PREVIEW,
                tr("要素選択"),
                elem_active,
                elem_tip,
            )
            .clicked()
            {
                actions.push(VisualInspectorAction::SetMode(
                    VisualSelectionMode::Element,
                ));
            }

            let region_active = tab_snap.mode == VisualSelectionMode::Region;
            if visual_inspector_toggle_button(
                ui,
                palette,
                ICON_FIT,
                tr("範囲選択"),
                region_active,
                tr("ドラッグして領域を選択"),
            )
            .clicked()
            {
                actions.push(VisualInspectorAction::SetMode(
                    VisualSelectionMode::Region,
                ));
            }
        });

        ui.add_space(SPACE_XS);

        // 2. Composer Bar ABOVE Frame Canvas & UI Tree split
        self.ui_visual_inspector_composer(
            ui,
            &tab_snap,
            palette,
            &agent_options,
            is_flutter,
            &mut actions,
        );

        ui.add_space(SPACE_XS);

        // 3. Loading, Warning & Error States
        if let Some(err) = &tab_snap.error {
            banner(ui, palette, ICON_ATTENTION, palette.danger, err);
        }
        if let Some(warn) = tab_snap.capture.as_ref().and_then(|c| c.warning.as_ref()) {
            banner(ui, palette, ICON_ATTENTION, palette.warning, warn);
        }
        if !scan_warnings.is_empty() {
            banner(
                ui,
                palette,
                ICON_ATTENTION,
                palette.warning,
                &scan_warnings.join("\n"),
            );
        }
        if tab_snap.capturing {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{ICON_PENDING}  {}", tr("取得中…")))
                        .size(12.0)
                        .color(palette.text_muted),
                );
            });
        }

        let Some(capture) = tab_snap.capture.as_ref() else {
            if !tab_snap.capturing {
                empty_state(
                    ui,
                    palette,
                    ICON_PREVIEW,
                    tr("接続するターゲットを選ぶか、Dart VM Service URI を入力して「再取得」を押してください。"),
                );
            }
            self.apply_visual_inspector_actions(ui.ctx(), id, actions);
            return;
        };

        // 4. Responsive Canvas & Tree Split (>= DIFF_SIDE_BY_SIDE_MIN_WIDTH)
        let avail_w = ui.available_width();
        let remaining_h = ui.available_height().max(180.0);
        let side_by_side = avail_w >= DIFF_SIDE_BY_SIDE_MIN_WIDTH;

        if side_by_side {
            let tree_w = (avail_w * 0.36).clamp(220.0, 380.0);
            let canvas_w = (avail_w - tree_w - SPACE_SM).max(200.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(canvas_w, remaining_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        self.ui_visual_inspector_canvas(
                            ui,
                            &tab_snap,
                            capture,
                            palette,
                            is_flutter,
                            remaining_h,
                            &mut actions,
                        );
                    },
                );
                ui.add_space(SPACE_SM);
                ui.allocate_ui_with_layout(
                    egui::vec2(tree_w, remaining_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        self.ui_visual_inspector_tree(
                            ui,
                            &tab_snap,
                            capture,
                            palette,
                            remaining_h,
                            &mut actions,
                        );
                    },
                );
            });
        } else {
            let canvas_h = (remaining_h * 0.56).clamp(160.0, 420.0);
            ui.allocate_ui_with_layout(
                egui::vec2(avail_w, canvas_h),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    self.ui_visual_inspector_canvas(
                        ui,
                        &tab_snap,
                        capture,
                        palette,
                        is_flutter,
                        canvas_h,
                        &mut actions,
                    );
                },
            );
            ui.add_space(SPACE_SM);
            let tree_h = ui.available_height().max(120.0);
            ui.allocate_ui_with_layout(
                egui::vec2(avail_w, tree_h),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    self.ui_visual_inspector_tree(
                        ui,
                        &tab_snap,
                        capture,
                        palette,
                        tree_h,
                        &mut actions,
                    );
                },
            );
        }

        self.apply_visual_inspector_actions(ui.ctx(), id, actions);
    }

    fn ui_visual_inspector_composer(
        &mut self,
        ui: &mut egui::Ui,
        tab: &VisualInspectorTab,
        palette: &Palette,
        agent_options: &[(Uuid, String)],
        is_flutter: bool,
        actions: &mut Vec<VisualInspectorAction>,
    ) {
        egui::Frame::new()
            .fill(palette.card)
            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let focused_node = tab.capture.as_ref().and_then(|cap| {
                        tab.hovered_node_id
                            .as_deref()
                            .or(tab.selected_node_id.as_deref())
                            .and_then(|nid| find_visual_node(&cap.root_nodes, nid))
                    });
                    if let Some(node) = focused_node {
                        ui.label(
                            RichText::new(&node.label)
                                .size(12.0)
                                .strong()
                                .color(palette.accent_text),
                        );
                        if let Some(src) = &node.source {
                            if let Some(file) = src.file_path.as_deref() {
                                let loc = match src.line {
                                    Some(line) => format!("{file}:{line}"),
                                    None => file.to_owned(),
                                };
                                ui.label(
                                    RichText::new(loc)
                                        .monospace()
                                        .size(11.5)
                                        .color(palette.text_muted),
                                );
                            }
                        }
                        if let Some(layout) = &tab.layout_explorer_summary {
                            ui.label(
                                RichText::new(layout)
                                    .monospace()
                                    .size(11.5)
                                    .color(palette.info),
                            );
                        }
                    } else if tab.capturing {
                        ui.label(
                            RichText::new(tr("取得中…"))
                                .size(12.0)
                                .color(palette.text_muted),
                        );
                    } else {
                        let hint = match tab.mode {
                            VisualSelectionMode::Element if is_flutter => tr(
                                "右のツリーから要素を選択、または範囲選択でキャンバスをドラッグ",
                            ),
                            VisualSelectionMode::Element => {
                                tr("キャンバス上の要素をクリックして選択")
                            }
                            VisualSelectionMode::Region => {
                                tr("キャンバス上をドラッグして範囲を選択")
                            }
                            VisualSelectionMode::Off => "",
                        };
                        if !hint.is_empty() {
                            ui.label(RichText::new(hint).size(12.0).color(palette.text_muted));
                        } else {
                            ui.label(
                                RichText::new(tf!("選択済み: {count} 件", count = tab.queue.len()))
                                    .size(12.0)
                                    .strong()
                                    .color(palette.text_strong),
                            );
                        }
                    }
                    if !tab.pending_crop_items.is_empty() {
                        ui.label(
                            RichText::new(tr("スクショ取得中…"))
                                .size(11.5)
                                .color(palette.text_muted),
                        );
                    }
                });

                if !tab.queue.is_empty() {
                    ui.add_space(SPACE_XS);
                    egui::ScrollArea::vertical()
                        .id_salt(("visual-inspector-queue", tab.id))
                        .auto_shrink([false, true])
                        .max_height(60.0)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for (idx, item) in tab.queue.iter().enumerate() {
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
                                                    .pending_crop_items
                                                    .contains(&item.item_id)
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
                                                    actions.push(
                                                        VisualInspectorAction::RemoveItem(idx),
                                                    );
                                                }
                                            });
                                        });
                                }
                            });
                        });
                }

                ui.add_space(SPACE_XS);
                let has_items = !tab.queue.is_empty();
                let has_instruction = !tab.instruction.trim().is_empty();
                let can_send = has_items && has_instruction;
                let can_copy = has_items || has_instruction;
                let can_clear = has_items || has_instruction;

                ui.horizontal_wrapped(|ui| {
                    let instr_w = (ui.available_size_before_wrap().x - 420.0).max(120.0);
                    let mut instr_draft = tab.instruction.clone();
                    let instr_res = ui.add(
                        egui::TextEdit::singleline(&mut instr_draft)
                            .hint_text(tr("変更指示を入力（⌘↩ で送信）"))
                            .desired_width(instr_w),
                    );
                    if instr_res.changed() {
                        actions.push(VisualInspectorAction::UpdateInstruction(instr_draft));
                    }
                    if can_send
                        && (instr_res.has_focus() || instr_res.lost_focus())
                        && ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)
                        })
                    {
                        actions.push(VisualInspectorAction::SendPrompt);
                    }

                    let mut attach = tab.attach_screenshot;
                    if choice_mark(ui, palette, |ui| {
                        ui.checkbox(&mut attach, tr("スクショ添付"))
                    })
                    .changed()
                    {
                        actions.push(VisualInspectorAction::ToggleAttachScreenshot);
                    }

                    let selected_agent_name = tab.target_session.and_then(|sid| {
                        agent_options
                            .iter()
                            .find(|(aid, _)| *aid == sid)
                            .map(|(_, label)| label.as_str())
                    });
                    let target_text = match selected_agent_name {
                        Some(name) => tf!("送信先: {name}", name = name),
                        None => tr("送信先: 自動").to_owned(),
                    };
                    let mut next_target = tab.target_session;
                    choice_box(("visual-inspector-agent", tab.id))
                        .selected_text(target_text)
                        .width(150.0)
                        .truncate()
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut next_target, None, tr("送信先: 自動"));
                            for (sid, label) in agent_options {
                                ui.selectable_value(&mut next_target, Some(*sid), label.as_str());
                            }
                        });
                    if next_target != tab.target_session {
                        actions.push(VisualInspectorAction::SelectTargetAgent(next_target));
                    }

                    let copy_btn = ui.add_enabled(
                        can_copy,
                        egui::Button::new(tr("コピー")).min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
                    );
                    paint_button_focus(ui, &copy_btn, palette);
                    if copy_btn.clicked() {
                        actions.push(VisualInspectorAction::CopyPrompt);
                    }
                    let clear_btn = ui.add_enabled(
                        can_clear,
                        egui::Button::new(tr("クリア")).min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
                    );
                    paint_button_focus(ui, &clear_btn, palette);
                    if clear_btn.clicked() {
                        actions.push(VisualInspectorAction::ClearQueue);
                    }
                    let send_btn = ui.add_enabled(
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
                    paint_button_focus(ui, &send_btn, palette);
                    if send_btn.clicked() {
                        actions.push(VisualInspectorAction::SendPrompt);
                    }
                });
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn ui_visual_inspector_canvas(
        &mut self,
        ui: &mut egui::Ui,
        tab: &VisualInspectorTab,
        capture: &VisualFrameCapture,
        palette: &Palette,
        is_flutter: bool,
        height: f32,
        actions: &mut Vec<VisualInspectorAction>,
    ) {
        let key = ViewerTextureKey::VisualFrame {
            tab_id: tab.id,
            capture_nonce: tab.capture_nonce,
        };
        let texture = self
            .viewer_texture_cache
            .get_or_upload(
                ui.ctx(),
                key,
                &format!("visual-frame-{}", tab.id),
                capture.width,
                capture.height,
                &capture.rgba,
            )
            .map(|(tex, _)| tex);

        editor_frame(palette).show(ui, |ui| {
            ui.set_min_size(egui::vec2(
                ui.available_width(),
                (height - EDITOR_FRAME).max(100.0),
            ));
            let Some(tex) = texture else {
                empty_state(
                    ui,
                    palette,
                    ICON_IMAGE,
                    tr("スクリーンショットのデコードに失敗しました。"),
                );
                return;
            };
            let avail = ui.available_size();
            let img_w = (capture.width.max(1)) as f32;
            let img_h = (capture.height.max(1)) as f32;
            let scale = (avail.x / img_w).min(avail.y / img_h).max(0.01);
            let draw_size = egui::vec2((img_w * scale).max(16.0), (img_h * scale).max(16.0));
            ui.centered_and_justified(|ui| {
                let (img_rect, resp) =
                    ui.allocate_exact_size(draw_size, egui::Sense::click_and_drag());
                egui::Image::new((tex.id(), draw_size)).paint_at(ui, img_rect);

                let normalize = |p: egui::Pos2| -> [f32; 2] {
                    [
                        ((p.x - img_rect.left()) / img_rect.width().max(1.0)).clamp(0.0, 1.0),
                        ((p.y - img_rect.top()) / img_rect.height().max(1.0)).clamp(0.0, 1.0),
                    ]
                };

                match tab.mode {
                    VisualSelectionMode::Element if !is_flutter => {
                        if resp.hovered() {
                            if let Some(pos) = resp.hover_pos() {
                                let [nx, ny] = normalize(pos);
                                let hit = hit_test_visual_node(&capture.root_nodes, nx, ny)
                                    .map(|n| n.id.clone());
                                if hit != tab.hovered_node_id {
                                    actions.push(VisualInspectorAction::HoverNode(hit));
                                }
                            }
                        } else if tab.hovered_node_id.is_some() {
                            actions.push(VisualInspectorAction::HoverNode(None));
                        }
                        if resp.clicked() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                let [nx, ny] = normalize(pos);
                                if let Some(node) =
                                    hit_test_visual_node(&capture.root_nodes, nx, ny)
                                {
                                    actions.push(VisualInspectorAction::SelectNode {
                                        node_id: node.id.clone(),
                                        add_to_queue: true,
                                    });
                                }
                            }
                        }
                    }
                    VisualSelectionMode::Region => {
                        if resp.drag_started() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                let p = normalize(pos);
                                actions.push(VisualInspectorAction::UpdateDrag {
                                    start: Some(p),
                                    current: Some(p),
                                });
                            }
                        } else if resp.dragged() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                actions.push(VisualInspectorAction::UpdateDrag {
                                    start: tab.drag_start_norm,
                                    current: Some(normalize(pos)),
                                });
                            }
                        }
                        if resp.drag_stopped() {
                            if let (Some(a), Some(b)) = (tab.drag_start_norm, tab.drag_current_norm)
                            {
                                let x0 = a[0].min(b[0]);
                                let y0 = a[1].min(b[1]);
                                let w = (a[0] - b[0]).abs();
                                let h = (a[1] - b[1]).abs();
                                if w * img_rect.width() >= 4.0 && h * img_rect.height() >= 4.0 {
                                    actions.push(VisualInspectorAction::FinishRegionDrag([
                                        x0, y0, w, h,
                                    ]));
                                }
                            }
                            actions.push(VisualInspectorAction::UpdateDrag {
                                start: None,
                                current: None,
                            });
                        }
                    }
                    _ => {}
                }

                if let Some(hovered_id) = tab.hovered_node_id.as_deref() {
                    if tab.selected_node_id.as_deref() != Some(hovered_id) {
                        if let Some(node) = find_visual_node(&capture.root_nodes, hovered_id) {
                            paint_node_overlay(ui, img_rect, node, palette, false);
                        }
                    }
                }
                if let Some(selected_id) = tab.selected_node_id.as_deref() {
                    if let Some(node) = find_visual_node(&capture.root_nodes, selected_id) {
                        paint_node_overlay(ui, img_rect, node, palette, true);
                    }
                }
                if let (Some(a), Some(b)) = (tab.drag_start_norm, tab.drag_current_norm) {
                    let norm_box = [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        (a[0] - b[0]).abs(),
                        (a[1] - b[1]).abs(),
                    ];
                    let drag_rect = norm_rect_to_screen(img_rect, norm_box).intersect(img_rect);
                    ui.painter().rect(
                        drag_rect,
                        egui::CornerRadius::same(2),
                        palette.selection.gamma_multiply(0.18),
                        egui::Stroke::new(2.0, palette.selection_border),
                        egui::StrokeKind::Inside,
                    );
                }
            });
        });
    }

    fn ui_visual_inspector_tree(
        &self,
        ui: &mut egui::Ui,
        tab: &VisualInspectorTab,
        capture: &VisualFrameCapture,
        palette: &Palette,
        height: f32,
        actions: &mut Vec<VisualInspectorAction>,
    ) {
        editor_frame(palette).show(ui, |ui| {
            ui.set_min_size(egui::vec2(ui.available_width(), (height - EDITOR_FRAME).max(100.0)));
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{ICON_TREE_DATA}  {}", tr("UI ツリー")))
                        .size(12.5)
                        .strong()
                        .color(palette.text_strong),
                );
                if let Some(sel_id) = tab.selected_node_id.as_deref() {
                    if let Some(node) = find_visual_node(&capture.root_nodes, sel_id) {
                        if let Some(src) = &node.source {
                            if let Some(file) = src.file_path.as_deref() {
                                let loc = match src.line {
                                    Some(line) => format!("{file}:{line}"),
                                    None => file.to_owned(),
                                };
                                ui.label(
                                    RichText::new(loc)
                                        .monospace()
                                        .size(11.5)
                                        .color(palette.accent_text),
                                );
                            }
                        }
                    }
                }
            });
            if let Some(layout) = &tab.layout_explorer_summary {
                ui.label(
                    RichText::new(layout)
                        .monospace()
                        .size(11.5)
                        .color(palette.info),
                );
            }
            ui.add_space(SPACE_XS);

            if capture.root_nodes.is_empty() {
                empty_state(
                    ui,
                    palette,
                    ICON_TREE_DATA,
                    tr("UI ツリーを取得できませんでした。キャンバス上で範囲選択（ドラッグ）を使用できます。"),
                );
                return;
            }

            let collapse_key = egui::Id::unique(("visual-tree-collapsed", tab.id));
            let mut collapsed = ui.ctx().data_mut(|d| {
                d.get_temp::<VisualTreeCollapsed>(collapse_key)
                    .unwrap_or_default()
            });
            let tree_h = ui.available_height().max(80.0);
            egui::ScrollArea::both()
                .id_salt(("visual-inspector-tree-scroll", tab.id))
                .auto_shrink([false, false])
                .max_height(tree_h)
                .show(ui, |ui| {
                    for node in &capture.root_nodes {
                        render_visual_tree_node(
                            ui,
                            node,
                            0,
                            tab.selected_node_id.as_deref(),
                            palette,
                            &mut collapsed.0,
                            actions,
                        );
                    }
                });
            ui.ctx().data_mut(|d| d.insert_temp(collapse_key, collapsed));
        });
    }

    fn apply_visual_inspector_actions(
        &mut self,
        ctx: &egui::Context,
        id: Uuid,
        actions: Vec<VisualInspectorAction>,
    ) {
        for action in actions {
            match action {
                VisualInspectorAction::ScanTargets => self.scan_visual_targets(),
                VisualInspectorAction::SelectTarget(target) => {
                    if let Some(tab) = self.visual_inspector.tab_mut(id) {
                        tab.title = target.display_label();
                        tab.selected_target = Some(target);
                        tab.capture = None;
                        tab.error = None;
                        tab.selected_node_id = None;
                        tab.hovered_node_id = None;
                        tab.layout_explorer_summary = None;
                    }
                    self.capture_visual_inspector_tab(id);
                }
                VisualInspectorAction::ConnectManualUri(raw) => {
                    if let Some(ws_uri) = normalize_dart_vm_ws_uri(&raw) {
                        let target = VisualTargetKind::FlutterVm {
                            label: ws_uri.clone(),
                            uri: ws_uri,
                        };
                        if let Some(tab) = self.visual_inspector.tab_mut(id) {
                            tab.title = target.display_label();
                            tab.selected_target = Some(target);
                            tab.error = None;
                            tab.layout_explorer_summary = None;
                        }
                        self.capture_visual_inspector_tab(id);
                    } else if let Some(tab) = self.visual_inspector.tab_mut(id) {
                        tab.error = Some(
                            tr("Flutter VM URI はローカルループバック（127.0.0.1 / localhost / [::1]）のみ接続できます。")
                                .to_owned(),
                        );
                    }
                }
                VisualInspectorAction::RefreshCapture => {
                    let has_target = self
                        .visual_inspector
                        .tab(id)
                        .is_some_and(|t| t.selected_target.is_some());
                    if has_target {
                        self.capture_visual_inspector_tab(id);
                    } else {
                        let manual = self
                            .visual_inspector
                            .tab(id)
                            .map(|t| t.manual_flutter_uri.clone())
                            .unwrap_or_default();
                        if !manual.trim().is_empty() {
                            if let Some(ws_uri) = normalize_dart_vm_ws_uri(&manual) {
                                let target = VisualTargetKind::FlutterVm {
                                    label: ws_uri.clone(),
                                    uri: ws_uri,
                                };
                                if let Some(tab) = self.visual_inspector.tab_mut(id) {
                                    tab.title = target.display_label();
                                    tab.selected_target = Some(target);
                                    tab.error = None;
                                }
                                self.capture_visual_inspector_tab(id);
                            } else {
                                self.scan_visual_targets();
                            }
                        } else {
                            self.scan_visual_targets();
                        }
                    }
                }
                VisualInspectorAction::SetMode(mode) => {
                    if let Some(tab) = self.visual_inspector.tab_mut(id) {
                        tab.mode = mode;
                        tab.hovered_node_id = None;
                        tab.drag_start_norm = None;
                        tab.drag_current_norm = None;
                    }
                }
                VisualInspectorAction::HoverNode(node_id) => {
                    if let Some(tab) = self.visual_inspector.tab_mut(id) {
                        tab.hovered_node_id = node_id;
                    }
                }
                VisualInspectorAction::UpdateDrag { start, current } => {
                    if let Some(tab) = self.visual_inspector.tab_mut(id) {
                        tab.drag_start_norm = start;
                        tab.drag_current_norm = current;
                    }
                }
                VisualInspectorAction::SelectNode {
                    node_id,
                    add_to_queue,
                } => {
                    let mut crop_job: Option<(u64, [f32; 4])> = None;
                    let mut flutter_select: Option<(String, String)> = None;
                    let mut queue_full = false;
                    if let Some(tab) = self.visual_inspector.tab_mut(id) {
                        tab.selected_node_id = Some(node_id.clone());
                        tab.layout_explorer_summary = None;
                        if let Some(VisualTargetKind::FlutterVm { uri, .. }) = &tab.selected_target
                        {
                            flutter_select = Some((uri.clone(), node_id.clone()));
                        }
                        if add_to_queue {
                            let already_queued = tab.queue.iter().any(|item| {
                                item.payload.selector.as_deref() == Some(node_id.as_str())
                            });
                            if !already_queued {
                                if tab.queue.len() >= MAX_VISUAL_QUEUE_ITEMS {
                                    queue_full = true;
                                } else if let Some(cap) = tab.capture.as_ref() {
                                    if let Some(node) = find_visual_node(&cap.root_nodes, &node_id)
                                    {
                                        let payload =
                                            visual_node_to_payload(node, cap.width, cap.height);
                                        let label = concise_visual_item_label(&payload);
                                        let item_id = tab.next_item_id;
                                        tab.next_item_id += 1;
                                        tab.queue.push(VisualAnnotationItem {
                                            item_id,
                                            label,
                                            payload,
                                            note: None,
                                            snapshot_path: None,
                                        });
                                        if tab.attach_screenshot
                                            && node.bounds[2] > 0.0
                                            && node.bounds[3] > 0.0
                                        {
                                            crop_job = Some((item_id, node.bounds));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if queue_full {
                        self.notice_briefly(tf!(
                            "選択できる項目は最大 {max} 件までです。",
                            max = MAX_VISUAL_QUEUE_ITEMS
                        ));
                    }
                    if let Some((item_id, bounds)) = crop_job {
                        self.spawn_visual_crop_save(id, item_id, bounds);
                    }
                    if let Some((uri, nid)) = flutter_select {
                        spawn_flutter_select(id, uri, nid, ctx.clone());
                    }
                }
                VisualInspectorAction::FinishRegionDrag(norm_rect) => {
                    let mut crop_job: Option<u64> = None;
                    let mut queue_full = false;
                    if let Some(tab) = self.visual_inspector.tab_mut(id) {
                        if tab.queue.len() >= MAX_VISUAL_QUEUE_ITEMS {
                            queue_full = true;
                        } else if let Some(cap) = tab.capture.as_ref() {
                            let intersecting: Vec<String> =
                                nodes_in_region(&cap.root_nodes, norm_rect)
                                    .into_iter()
                                    .take(12)
                                    .map(|n| {
                                        if let Some(src) = &n.source {
                                            if let (Some(f), Some(line)) =
                                                (src.file_path.as_deref(), src.line)
                                            {
                                                return format!("{} ({f}:{line})", n.label);
                                            }
                                        }
                                        n.label.clone()
                                    })
                                    .collect();
                            let rect = VisualBoundingBox {
                                x: norm_rect[0] * cap.width as f32,
                                y: norm_rect[1] * cap.height as f32,
                                width: norm_rect[2] * cap.width as f32,
                                height: norm_rect[3] * cap.height as f32,
                            };
                            let payload = VisualTargetPayload {
                                kind: String::from("region"),
                                tag: Some(String::from("region")),
                                id_attr: None,
                                classes: Vec::new(),
                                test_id: None,
                                text_preview: None,
                                selector: None,
                                rect,
                                viewport_size: Some([cap.width as f32, cap.height as f32]),
                                source: None,
                                styles: None,
                                intersecting_summary: intersecting,
                                extra_attrs: Vec::new(),
                            };
                            let label = format!(
                                "Region ({}×{})",
                                rect.width.round() as i32,
                                rect.height.round() as i32
                            );
                            let item_id = tab.next_item_id;
                            tab.next_item_id += 1;
                            tab.queue.push(VisualAnnotationItem {
                                item_id,
                                label,
                                payload,
                                note: None,
                                snapshot_path: None,
                            });
                            if tab.attach_screenshot {
                                crop_job = Some(item_id);
                            }
                        }
                    }
                    if queue_full {
                        self.notice_briefly(tf!(
                            "選択できる項目は最大 {max} 件までです。",
                            max = MAX_VISUAL_QUEUE_ITEMS
                        ));
                    }
                    if let Some(item_id) = crop_job {
                        self.spawn_visual_crop_save(id, item_id, norm_rect);
                    }
                }
                VisualInspectorAction::ToggleAttachScreenshot => {
                    if let Some(tab) = self.visual_inspector.tab_mut(id) {
                        tab.attach_screenshot = !tab.attach_screenshot;
                    }
                }
                VisualInspectorAction::RemoveItem(idx) => {
                    if let Some(tab) = self.visual_inspector.tab_mut(id) {
                        if idx < tab.queue.len() {
                            let removed = tab.queue.remove(idx);
                            tab.pending_crop_items.remove(&removed.item_id);
                        }
                    }
                }
                VisualInspectorAction::ClearQueue => {
                    if let Some(tab) = self.visual_inspector.tab_mut(id) {
                        tab.queue.clear();
                        tab.instruction.clear();
                        tab.pending_crop_items.clear();
                    }
                }
                VisualInspectorAction::UpdateInstruction(text) => {
                    if let Some(tab) = self.visual_inspector.tab_mut(id) {
                        tab.instruction = text;
                    }
                }
                VisualInspectorAction::SelectTargetAgent(session_id) => {
                    if let Some(tab) = self.visual_inspector.tab_mut(id) {
                        tab.target_session = session_id;
                    }
                }
                VisualInspectorAction::CopyPrompt => {
                    if let Some(tab) = self.visual_inspector.tab(id) {
                        let prompt = self.visual_inspector_prompt_text(tab);
                        ctx.copy_text(prompt);
                        self.notice_briefly(tr("UI コンテキストをコピーしました。"));
                    }
                }
                VisualInspectorAction::SendPrompt => {
                    self.dispatch_visual_inspector_prompt(id);
                }
            }
        }
    }
}

fn render_visual_tree_node(
    ui: &mut egui::Ui,
    node: &VisualNode,
    depth: usize,
    selected_id: Option<&str>,
    palette: &Palette,
    collapsed: &mut HashSet<String>,
    actions: &mut Vec<VisualInspectorAction>,
) {
    if depth >= MAX_RENDER_TREE_DEPTH {
        return;
    }
    let has_children = !node.children.is_empty();
    let is_collapsed = collapsed.contains(&node.id);
    let selected = selected_id == Some(node.id.as_str());

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_XS;
        ui.add_space(depth as f32 * 14.0);
        if has_children {
            let icon = if is_collapsed {
                ICON_DISCLOSURE_CLOSED
            } else {
                ICON_DISCLOSURE_OPEN
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(icon).size(11.5).color(palette.text_muted))
                        .stroke(egui::Stroke::NONE),
                )
                .clicked()
                && !collapsed.remove(&node.id)
            {
                collapsed.insert(node.id.clone());
            }
        } else {
            ui.add_space(18.0);
        }

        let resp = ui.selectable_label(
            selected,
            RichText::new(&node.label).size(12.0).color(if selected {
                palette.text_strong
            } else {
                palette.text
            }),
        );
        if resp.clicked() {
            actions.push(VisualInspectorAction::SelectNode {
                node_id: node.id.clone(),
                add_to_queue: true,
            });
        }
        if resp.hovered() {
            actions.push(VisualInspectorAction::HoverNode(Some(node.id.clone())));
        }
        if let Some(sec) = node.secondary.as_deref().filter(|s| !s.is_empty()) {
            ui.label(
                RichText::new(truncate_chars(sec, 28))
                    .monospace()
                    .size(11.5)
                    .color(palette.text_muted),
            );
        }
    });

    if has_children && !is_collapsed {
        for child in &node.children {
            render_visual_tree_node(
                ui,
                child,
                depth + 1,
                selected_id,
                palette,
                collapsed,
                actions,
            );
        }
    }
}
