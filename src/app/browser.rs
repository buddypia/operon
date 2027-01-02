//! Built-in browser orchestration, local HTML preview, and native overlay
//! lifecycle (occlusion hiding, focus restoration, and media playback sync).

use crate::*;

#[derive(Clone)]
pub(crate) enum WebViewTarget {
    Url(String),
    File(PathBuf),
    Html {
        source: String,
        base_url: Option<String>,
        hash: u64,
    },
}

pub(crate) struct FrameWebViewRequest {
    pub(crate) tab_id: Uuid,
    pub(crate) rect: egui::Rect,
    pub(crate) target: WebViewTarget,
    pub(crate) zoom: f64,
    pub(crate) local_preview: bool,
    pub(crate) find_open: bool,
}

fn decode_file_url_path(url: &str) -> Option<PathBuf> {
    let rest = url.trim().strip_prefix("file://").or_else(|| {
        url.trim()
            .get(..7)
            .filter(|p| p.eq_ignore_ascii_case("file://"))
            .map(|_| &url.trim()[7..])
    })?;
    let path_part = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path_part.starts_with('/') {
        return None;
    }
    let bytes = path_part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    let decoded = String::from_utf8(out).ok()?;
    Some(PathBuf::from(decoded))
}

fn webview_target_signature(target: &WebViewTarget) -> String {
    match target {
        WebViewTarget::Url(u) => format!("url:{u}"),
        WebViewTarget::File(p) => format!("file:{}", p.display()),
        WebViewTarget::Html { hash, .. } => format!("html:{hash}"),
    }
}

impl OperonApp {
    /// Whose tab row a page opens in when nothing else says: the one
    /// 「空のターミナルを開く」 uses, else the first project there is.
    fn browser_project(&self) -> Option<Uuid> {
        self.workspace_pane_place(None)
            .map(|(project, _)| project.id)
            .or_else(|| {
                registered_projects(&self.store.projects)
                    .next()
                    .map(|project| project.id)
            })
    }

    /// Shows an open page as a tab beside the sessions and files of its
    /// project. Closing it returns to the tab it was opened over.
    pub(crate) fn show_browser_tab(&mut self, id: BrowserTabId) {
        let tab = WorkspaceTab::Browser(id);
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

    /// 「ブラウザを開く」: a page with no address yet, ready for one.
    pub(crate) fn open_blank_browser_tab(&mut self) {
        let Some(project) = self.browser_project() else {
            self.notice = Some(tr("先にプロジェクトを選んでください。").into());
            return;
        };
        let id = self.browser.blank_tab(project);
        self.show_browser_tab(id);
        self.browser_url_needs_focus = true;
    }

    /// Opens `raw_url` as a tab of `project`, or of the workspace on screen.
    pub(crate) fn open_url_in_operon_browser(&mut self, project: Option<Uuid>, raw_url: &str) {
        let Some(project) = project.or_else(|| self.browser_project()) else {
            self.notice = Some(tr("先にプロジェクトを選んでください。").into());
            return;
        };
        match self.browser.open_url_tab(project, raw_url) {
            Ok(id) => self.show_browser_tab(id),
            Err(err) => self.notice_failed(err),
        }
    }

    /// Opens a local HTML file as a tab of `project`, or of the workspace on
    /// screen.
    pub(crate) fn open_local_html_in_operon_browser(&mut self, project: Option<Uuid>, path: &Path) {
        let Some(project) = project.or_else(|| self.browser_project()) else {
            self.notice = Some(tr("先にプロジェクトを選んでください。").into());
            return;
        };
        let id = self.browser.open_local_html_path(project, path);
        self.show_browser_tab(id);
    }

    /// Ends a page whose tab is closing: its native view and what was loaded.
    pub(crate) fn close_browser_tab(&mut self, id: BrowserTabId) {
        self.browser.close_tab(id);
        self.forget_webview(id);
    }

    pub(crate) fn forget_webview(&mut self, tab_id: Uuid) {
        self.webview_loaded_targets.remove(&tab_id);
        self.visible_webviews.remove(&tab_id);
        sys::webview_destroy(tab_id);
    }

    /// The browser tab in front of the workspace on screen, made the one the
    /// browser's keys act on.
    pub(crate) fn focus_front_browser_tab(&mut self) -> Option<BrowserTabId> {
        if self.page != Page::Sessions || self.session_library_open {
            return None;
        }
        match self.workspace.active() {
            Some(WorkspaceTab::Browser(id)) => {
                let id = *id;
                self.browser.focus(id).then_some(id)
            }
            _ => None,
        }
    }

    pub(crate) fn ui_browser_tab(
        &mut self,
        ui: &mut egui::Ui,
        id: BrowserTabId,
        palette: &Palette,
    ) {
        if !self.browser.focus(id) {
            return;
        }
        if let Some(snap) = sys::webview_poll_snapshot(id) {
            let prev_url = self
                .browser
                .active()
                .map(|t| t.current_url.clone())
                .unwrap_or_default();
            self.browser.sync_from_native(id, &snap);
            if let Some(tab) = self.browser.active() {
                if !snap.current_url.is_empty() && tab.current_url != prev_url {
                    let sig = if let Some(path) = &tab.local_html_path {
                        webview_target_signature(&WebViewTarget::File(path.clone()))
                    } else {
                        webview_target_signature(&WebViewTarget::Url(tab.current_url.clone()))
                    };
                    self.webview_loaded_targets.insert(id, sig);
                }
            }
        }
        // ⌘L and ⌘F are for the tab in front, not for one beside it in a split.
        let front = self.workspace.active() == Some(&WorkspaceTab::Browser(id));
        let mut url_focus = front && std::mem::take(&mut self.browser_url_needs_focus);
        let mut find_focus = front && std::mem::take(&mut self.browser_find_needs_focus);
        let native_visible = self.visible_webviews.contains(&id);
        let output = ui_browser_view(
            ui,
            &mut self.browser,
            palette,
            native_visible,
            &mut url_focus,
            &mut find_focus,
        );
        self.browser_url_needs_focus |= url_focus;
        self.browser_find_needs_focus |= find_focus;
        self.apply_browser_view_actions(ui.ctx(), output.actions);
        if let (Some(tab), Some(rect)) = (self.browser.active(), output.viewport_rect) {
            if tab.current_url != "about:blank" {
                let target = if let Some(path) = &tab.local_html_path {
                    WebViewTarget::File(path.clone())
                } else {
                    WebViewTarget::Url(tab.current_url.clone())
                };
                self.frame_webview_requests.push(FrameWebViewRequest {
                    tab_id: id,
                    rect,
                    target,
                    zoom: f64::from(tab.zoom),
                    local_preview: false,
                    find_open: tab.find_open,
                });
            }
        }
    }

    pub(crate) fn apply_browser_view_actions(
        &mut self,
        ctx: &egui::Context,
        actions: Vec<BrowserViewAction>,
    ) {
        for action in actions {
            match action {
                BrowserViewAction::Navigate(raw) => {
                    self.browser_navigate_to(ctx, &raw);
                }
                BrowserViewAction::GoBack => {
                    self.browser_go_back(ctx);
                }
                BrowserViewAction::GoForward => {
                    self.browser_go_forward(ctx);
                }
                BrowserViewAction::Reload => {
                    self.browser_reload(ctx);
                }
                BrowserViewAction::Stop => {
                    if let Some(id) = self.browser.stop() {
                        let _ =
                            sys::webview_ensure_and_sync(id, ctx, sys::WebViewCommand::StopLoading);
                    }
                }
                BrowserViewAction::FindQueryChanged(query) => {
                    self.browser.set_find_query(&query);
                    if let Some(tab) = self.browser.active() {
                        let cmd = if tab.find_query.trim().is_empty() {
                            sys::WebViewCommand::ClearFind
                        } else {
                            sys::WebViewCommand::Find {
                                query: &tab.find_query,
                                forward: true,
                            }
                        };
                        let _ = sys::webview_ensure_and_sync(tab.id, ctx, cmd);
                    }
                }
                BrowserViewAction::FindNext => {
                    self.browser.find_next();
                    if let Some(tab) = self.browser.active() {
                        if !tab.find_query.trim().is_empty() {
                            let _ = sys::webview_ensure_and_sync(
                                tab.id,
                                ctx,
                                sys::WebViewCommand::Find {
                                    query: &tab.find_query,
                                    forward: true,
                                },
                            );
                        }
                    }
                }
                BrowserViewAction::FindPrev => {
                    self.browser.find_prev();
                    if let Some(tab) = self.browser.active() {
                        if !tab.find_query.trim().is_empty() {
                            let _ = sys::webview_ensure_and_sync(
                                tab.id,
                                ctx,
                                sys::WebViewCommand::Find {
                                    query: &tab.find_query,
                                    forward: false,
                                },
                            );
                        }
                    }
                }
                BrowserViewAction::CloseFind => {
                    self.browser.close_find();
                    if let Some(tab) = self.browser.active() {
                        let _ = sys::webview_ensure_and_sync(
                            tab.id,
                            ctx,
                            sys::WebViewCommand::SetFindOpen(false),
                        );
                        let _ = sys::webview_ensure_and_sync(
                            tab.id,
                            ctx,
                            sys::WebViewCommand::ClearFind,
                        );
                    }
                }
                BrowserViewAction::ZoomIn => {
                    self.browser.zoom_in();
                    if let Some(tab) = self.browser.active() {
                        let _ = sys::webview_ensure_and_sync(
                            tab.id,
                            ctx,
                            sys::WebViewCommand::SetZoom(f64::from(tab.zoom)),
                        );
                    }
                }
                BrowserViewAction::ZoomOut => {
                    self.browser.zoom_out();
                    if let Some(tab) = self.browser.active() {
                        let _ = sys::webview_ensure_and_sync(
                            tab.id,
                            ctx,
                            sys::WebViewCommand::SetZoom(f64::from(tab.zoom)),
                        );
                    }
                }
                BrowserViewAction::ZoomReset => {
                    self.browser.zoom_reset();
                    if let Some(tab) = self.browser.active() {
                        let _ = sys::webview_ensure_and_sync(
                            tab.id,
                            ctx,
                            sys::WebViewCommand::SetZoom(1.0),
                        );
                    }
                }
                BrowserViewAction::OpenExternal(url) => {
                    if let Some(path) = decode_file_url_path(&url) {
                        let is_html =
                            path.extension()
                                .and_then(|ext| ext.to_str())
                                .is_some_and(|ext| {
                                    ext.eq_ignore_ascii_case("html")
                                        || ext.eq_ignore_ascii_case("htm")
                                        || ext.eq_ignore_ascii_case("xhtml")
                                });
                        if is_html {
                            self.request_system_action(tr("ブラウザで開く"), move || {
                                open_html_in_browser(&path)
                            });
                        } else {
                            self.request_system_action(tr("Finder で表示"), move || {
                                reveal_path(&path)
                            });
                        }
                    } else {
                        self.request_system_action(tr("ブラウザで開く"), move || {
                            open_url(&url)
                        });
                    }
                }
            }
        }
    }

    pub(crate) fn browser_navigate_to(&mut self, ctx: &egui::Context, raw: &str) {
        match self.browser.navigate_to(raw) {
            Ok(normalized) => {
                if let Some(tab) = self.browser.active() {
                    let id = tab.id;
                    if let Some(path) = &tab.local_html_path {
                        let sig = webview_target_signature(&WebViewTarget::File(path.clone()));
                        self.webview_loaded_targets.insert(id, sig);
                        let _ = sys::webview_ensure_and_sync(
                            id,
                            ctx,
                            sys::WebViewCommand::LoadFile(path),
                        );
                    } else {
                        let sig = webview_target_signature(&WebViewTarget::Url(normalized.clone()));
                        self.webview_loaded_targets.insert(id, sig);
                        let _ = sys::webview_ensure_and_sync(
                            id,
                            ctx,
                            sys::WebViewCommand::LoadUrl(&normalized),
                        );
                    }
                }
            }
            Err(err) => {
                if let Some(tab) = self.browser.active_mut() {
                    tab.error = Some(err);
                }
            }
        }
    }

    pub(crate) fn browser_go_back(&mut self, ctx: &egui::Context) {
        if let Some(tab) = self.browser.active() {
            if tab.native_can_go_back {
                let id = tab.id;
                let _ = sys::webview_ensure_and_sync(id, ctx, sys::WebViewCommand::GoBack);
                return;
            }
        }
        if let Some(prev) = self.browser.go_back() {
            if let Some(tab) = self.browser.active() {
                let id = tab.id;
                if let Some(path) = &tab.local_html_path {
                    let sig = webview_target_signature(&WebViewTarget::File(path.clone()));
                    self.webview_loaded_targets.insert(id, sig);
                    let _ =
                        sys::webview_ensure_and_sync(id, ctx, sys::WebViewCommand::LoadFile(path));
                } else {
                    let sig = webview_target_signature(&WebViewTarget::Url(prev.clone()));
                    self.webview_loaded_targets.insert(id, sig);
                    let _ =
                        sys::webview_ensure_and_sync(id, ctx, sys::WebViewCommand::LoadUrl(&prev));
                }
            }
        }
    }

    pub(crate) fn browser_go_forward(&mut self, ctx: &egui::Context) {
        if let Some(tab) = self.browser.active() {
            if tab.native_can_go_forward {
                let id = tab.id;
                let _ = sys::webview_ensure_and_sync(id, ctx, sys::WebViewCommand::GoForward);
                return;
            }
        }
        if let Some(next) = self.browser.go_forward() {
            if let Some(tab) = self.browser.active() {
                let id = tab.id;
                if let Some(path) = &tab.local_html_path {
                    let sig = webview_target_signature(&WebViewTarget::File(path.clone()));
                    self.webview_loaded_targets.insert(id, sig);
                    let _ =
                        sys::webview_ensure_and_sync(id, ctx, sys::WebViewCommand::LoadFile(path));
                } else {
                    let sig = webview_target_signature(&WebViewTarget::Url(next.clone()));
                    self.webview_loaded_targets.insert(id, sig);
                    let _ =
                        sys::webview_ensure_and_sync(id, ctx, sys::WebViewCommand::LoadUrl(&next));
                }
            }
        }
    }

    pub(crate) fn browser_reload(&mut self, ctx: &egui::Context) {
        if let Some(id) = self.browser.reload() {
            let _ = sys::webview_ensure_and_sync(id, ctx, sys::WebViewCommand::Reload);
        }
    }

    pub(crate) fn ui_html_document_preview(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        path: &Path,
        tab_id: Uuid,
        palette: &Palette,
        height: f32,
    ) {
        let top = ui.cursor().top();
        let live_edit =
            self.editor_view == EditorView::Split && self.open_documents[index].viewer.is_none();

        ui.horizontal_wrapped(|ui| {
            egui::Frame::new()
                .fill(palette.card)
                .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                .inner_margin(egui::Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("{ICON_WEB}  HTML"))
                            .size(11.5)
                            .strong()
                            .color(palette.accent_text),
                    );
                });
            if icon_button(ui, palette, ICON_REFRESH, tr("再読み込み")).clicked() {
                self.webview_loaded_targets.remove(&tab_id);
                let _ = sys::webview_ensure_and_sync(tab_id, ui.ctx(), sys::WebViewCommand::Reload);
            }
            if secondary_button(ui, tr("ブラウザで表示")).clicked() {
                let project = self.open_documents[index].project;
                self.open_local_html_in_operon_browser(Some(project), path);
            }
            if secondary_button(ui, tr("既定のブラウザで開く")).clicked() {
                let owned = path.to_path_buf();
                self.request_system_action(tr("ブラウザで開く"), move || {
                    open_html_in_browser(&owned)
                });
            }
        });

        let used = ui.cursor().top() - top;
        let remaining = (height - used - SPACE_XS).max(120.0);
        let avail = ui.available_size();
        let rect_size = egui::vec2(avail.x.max(120.0), remaining.min(avail.y.max(120.0)));
        let (rect, _) = ui.allocate_exact_size(rect_size, egui::Sense::hover());

        let source = if live_edit {
            &self.open_documents[index].buffer
        } else {
            &self.open_documents[index].disk
        };
        let target = if live_edit {
            let base_url = path
                .parent()
                .map(crate::viewer::browser::file_url_from_path);
            WebViewTarget::Html {
                source: source.clone(),
                base_url,
                hash: super::file_viewer::hash_text_content(source),
            }
        } else {
            WebViewTarget::File(path.to_path_buf())
        };
        let source_hash = match &target {
            WebViewTarget::Html { hash, .. } => *hash,
            _ => super::file_viewer::hash_text_content(source),
        };
        // A native view is a child of the main window; a file's own window
        // shows the text instead of laying the view over the main one.
        let in_main_window = ui.ctx().viewport_id() == egui::ViewportId::ROOT;
        if in_main_window {
            self.frame_webview_requests.push(FrameWebViewRequest {
                tab_id,
                rect,
                target,
                zoom: 1.0,
                local_preview: true,
                find_open: false,
            });
        }

        if !in_main_window || !self.visible_webviews.contains(&tab_id) {
            type HtmlSummary = (Option<String>, String, Vec<(String, String)>);
            thread_local! {
                static HTML_SUMMARY_CACHE: std::cell::RefCell<HashMap<Uuid, (u64, HtmlSummary)>> =
                    std::cell::RefCell::new(HashMap::new());
            }
            let (title, summary, links) = HTML_SUMMARY_CACHE.with(|cache| {
                let mut cache = cache.borrow_mut();
                if let Some((cached_hash, cached)) = cache.get(&tab_id) {
                    if *cached_hash == source_hash {
                        return cached.clone();
                    }
                }
                let computed = crate::viewer::browser::extract_html_text_summary(source);
                if cache.len() >= 16 {
                    cache.clear();
                }
                cache.insert(tab_id, (source_hash, computed.clone()));
                computed
            });
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("html-doc-fallback", tab_id))
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            child.shrink_clip_rect(rect);
            editor_frame(palette).show(&mut child, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("html-doc-fallback-scroll", tab_id))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if let Some(title) = title {
                            ui.heading(RichText::new(title).color(palette.text_strong));
                            ui.add_space(SPACE_XS);
                        }
                        if summary.is_empty() {
                            ui.label(
                                RichText::new(tr("HTML プレビューを表示しています。"))
                                    .color(palette.text_muted),
                            );
                        } else {
                            ui.label(RichText::new(summary).size(13.5).color(palette.text));
                        }
                        if !links.is_empty() {
                            ui.add_space(SPACE_SM);
                            ui.label(
                                RichText::new(tr("リンク"))
                                    .size(12.0)
                                    .strong()
                                    .color(palette.text_muted),
                            );
                            let mut open_url_target = None;
                            for (label, href) in links {
                                if ui
                                    .link(
                                        RichText::new(format!("{label} ({href})"))
                                            .color(palette.link),
                                    )
                                    .clicked()
                                {
                                    open_url_target = Some(href);
                                }
                            }
                            if let Some(href) = open_url_target {
                                let project = self.open_documents[index].project;
                                self.open_url_in_operon_browser(Some(project), &href);
                            }
                        }
                    });
            });
        }
    }

    pub(crate) fn sync_native_overlays(&mut self, ctx: &egui::Context) {
        let minimized = ctx.input(|i| i.viewport().minimized == Some(true));
        let hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let globally_occluded = self.dialog_is_open()
            || self.command_palette_open
            || self.usage_popover_open
            || self.is_any_drag_active()
            || self.terminal_path_menu.is_some()
            || self.terminal_context_menu.is_some()
            || egui::Popup::is_any_open(ctx)
            || ctx.egui_is_using_pointer()
            || hovering_files
            || minimized;

        let toast_visible = notice_is_brief(&self.notice, &self.brief_notice)
            || (self.page.has_session_column()
                && (self.notice.is_some() || self.durability_warning.is_some()));
        let screen = ctx.content_rect();
        let toast_area = egui::Rect::from_min_max(
            egui::pos2(
                (screen.right() - 460.0).max(screen.left()),
                (screen.bottom() - 180.0).max(screen.top()),
            ),
            screen.max,
        );
        let rect_occluded = |rect: egui::Rect| -> bool {
            globally_occluded
                || rect.width() < 32.0
                || rect.height() < 32.0
                || (toast_visible && rect.intersects(toast_area))
        };

        // 1. WebView overlay lifecycle: one native view per page on screen,
        // as a split can show several.
        let mut requests = std::mem::take(&mut self.frame_webview_requests);
        requests.retain(|req| !rect_occluded(req.rect));
        let hidden = self
            .visible_webviews
            .iter()
            .filter(|id| requests.iter().all(|req| req.tab_id != **id))
            .copied()
            .collect::<Vec<_>>();
        for tab_id in hidden {
            self.visible_webviews.remove(&tab_id);
            sys::webview_hide(tab_id, ctx);
        }
        for req in requests {
            sys::webview_set_local_preview(req.tab_id, req.local_preview);
            let target_sig = webview_target_signature(&req.target);
            let needs_load = self
                .webview_loaded_targets
                .get(&req.tab_id)
                .is_none_or(|prev| prev != &target_sig);
            if needs_load {
                let load = match &req.target {
                    WebViewTarget::Url(u) => sys::WebViewCommand::LoadUrl(u),
                    WebViewTarget::File(p) => sys::WebViewCommand::LoadFile(p),
                    WebViewTarget::Html {
                        source, base_url, ..
                    } => sys::WebViewCommand::LoadHtml {
                        html: source,
                        base_url: base_url.as_deref(),
                    },
                };
                let _ = sys::webview_ensure_and_sync(req.tab_id, ctx, load);
                self.webview_loaded_targets.insert(req.tab_id, target_sig);
            }
            let _ = sys::webview_ensure_and_sync(
                req.tab_id,
                ctx,
                sys::WebViewCommand::SetFindOpen(req.find_open),
            );
            let _ = sys::webview_ensure_and_sync(
                req.tab_id,
                ctx,
                sys::WebViewCommand::SetZoom(req.zoom),
            );
            let snap = sys::webview_ensure_and_sync(
                req.tab_id,
                ctx,
                sys::WebViewCommand::SyncViewport {
                    visible: true,
                    rect: req.rect,
                },
            );
            if snap.is_some() {
                self.visible_webviews.insert(req.tab_id);
                if self.browser_url_needs_focus || self.browser_find_needs_focus {
                    let _ = sys::webview_ensure_and_sync(
                        req.tab_id,
                        ctx,
                        sys::WebViewCommand::FocusHost,
                    );
                }
            } else {
                self.visible_webviews.remove(&req.tab_id);
            }
        }

        // 2. Media player overlay & active playback lifecycle
        if let Some(req) = self.frame_media_request.take() {
            let stale_tabs: Vec<(DocumentId, Uuid)> = self
                .active_media_tabs
                .iter()
                .filter(|(doc, _)| *doc != &req.doc_id)
                .map(|(d, t)| (d.clone(), *t))
                .collect();
            for (doc, tid) in stale_tabs {
                sys::media_player_stop(tid);
                self.active_media_tabs.remove(&doc);
            }
            let visible = req.intent.video_rect.is_some_and(|r| !rect_occluded(r));
            let snap = sys::media_player_sync(
                req.intent.tab_id,
                &req.intent.path,
                req.intent.play,
                req.intent.seek_seconds,
                req.intent.volume,
                req.intent.video_rect,
                visible,
            );
            if let Some(snap) = snap {
                if let Some(RichViewerUiState::Media(m)) =
                    self.rich_viewer_states.get_mut(&req.doc_id)
                {
                    m.controller.last_snapshot = Some(snap);
                }
            }
        } else if !self.active_media_tabs.is_empty() {
            let to_stop: Vec<Uuid> = self.active_media_tabs.values().copied().collect();
            for tid in to_stop {
                sys::media_player_stop(tid);
            }
            self.active_media_tabs.clear();
        }
    }
}
