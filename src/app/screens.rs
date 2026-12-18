//! One contiguous run lifted out of `src/app.rs`, from the toolbar through the
//! terminal workspace: the pages, the session lists, the editor, settings, the
//! terminal, and the handful of helpers only that run calls — the palette's
//! ranking and key handling among them, which decide rather than draw but have
//! no caller outside this file.
//!
//! It is a line range, not a rule. Three drawing methods stayed in
//! `src/app.rs` — `ui_restore_modal`, `ui_setup_prompt`, and
//! `ui_diff_comment_footer` — because they sit in impl blocks with the state
//! they read, and moving them would have made this something other than a pure
//! relocation. Say "this run moved" rather than "drawing lives here": the
//! second is a rule a reader would follow to the wrong file.
//!
//! Why at all: `largest_module_lines` had been recorded as breached in three
//! commits in a row, at 8862, 9078, and 9269 against a warn of 8800, and three
//! records in a row is where a record stops being information.
//!
//! A child of `src/app.rs` rather than a module of its own, because a new
//! top-level module is a line in `src/main.rs`, which `docs/sdlc/risk.yaml`
//! holds at `paused`.
//!
//! Nothing here was rewritten when it moved. Every line is byte-identical to
//! the line it replaced.

use crate::*;

impl OperonApp {
    /// The toolbar, which on macOS is also the window's title bar.
    ///
    /// Left to right: the mark, the segmented navigation, and — pushed to the
    /// far right — search, the one filled button on the screen, and settings.
    /// Nothing else. A toolbar is the one strip a person's eye returns to
    /// between tasks, so anything in it that is not a way somewhere else is
    /// noise; the sentence about where metadata lives moved to Settings, where
    /// somebody asking that question would go looking for it.
    pub(crate) fn ui_topbar(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let palette = self.store.theme.palette();
        egui::Panel::top("topbar")
            .resizable(false)
            .exact_size(TOOLBAR_HEIGHT)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(palette.raised)
                    .inner_margin(egui::Margin::symmetric(SPACE_MD as i8, 0)),
            )
            .show(root, |ui| {
                let panel_bounds = ui.clip_rect();
                let draggable_rect = egui::Rect::from_min_max(
                    egui::pos2(panel_bounds.min.x + TRAFFIC_LIGHT_INSET, panel_bounds.min.y),
                    panel_bounds.max,
                );
                let title_bar_response = ui.interact(
                    draggable_rect,
                    ui.scope_id().with("topbar_drag"),
                    egui::Sense::click_and_drag(),
                );

                // Zero-allocation stack buffer for topbar control exclusion bounds.
                // 16 entries comfortably cover the traffic-lights inset, all navigation tabs,
                // brand mark, action buttons, and rate limit indicators without heap allocations.
                let mut control_rects = [egui::Rect::NOTHING; 16];
                let mut control_count = 0;
                let mut register_control = |rect: egui::Rect| {
                    if control_count < control_rects.len() {
                        control_rects[control_count] = rect;
                        control_count += 1;
                    }
                };

                // Exclude macOS window buttons (traffic lights inset).
                register_control(egui::Rect::from_min_max(
                    panel_bounds.min,
                    egui::pos2(panel_bounds.min.x + TRAFFIC_LIGHT_INSET, panel_bounds.max.y),
                ));

                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_XS;
                    // The three window buttons live at the top left of this
                    // strip now, so the toolbar's own content starts after them.
                    ui.add_space(TRAFFIC_LIGHT_INSET - SPACE_MD);
                    let wordmark = RichText::new("Operon")
                        .size(14.0)
                        .strong()
                        .color(palette.text_strong);
                    // Mark and word are one control, so there is one hover
                    // target and one click target rather than two widgets that
                    // happen to sit together. A build whose bundled mark will
                    // not decode still gets a button, with the word alone.
                    let brand = match brand_mark_image(ui.ctx(), 18.0) {
                        Some(mark) => egui::Button::image_and_text(mark, wordmark),
                        None => egui::Button::new(wordmark),
                    };
                    let brand_res = ui.add(
                        brand
                            .stroke(egui::Stroke::NONE)
                            .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
                    );
                    paint_button_focus(ui, &brand_res, palette);
                    register_control(brand_res.rect);
                    if brand_res.on_hover_text(tr("ホーム")).clicked() {
                        self.page = Page::Home;
                    }
                    ui.add_space(SPACE_MD);
                    // No プロジェクト tab: a project's detail opens beside the
                    // session column, so セッション is current on both
                    // (change 329).
                    for (page, icon, label) in [
                        (Page::Home, ICON_TREE_MAIN, tr("ホーム")),
                        (Page::Sessions, ICON_SHOW, tr("セッション")),
                    ] {
                        let current = self.page == page
                            || (page == Page::Sessions && self.page.has_session_column());
                        let tab_res = nav_tab(ui, palette, icon, label, current);
                        register_control(tab_res.rect);
                        if tab_res.clicked() {
                            self.page = page;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let settings_res = icon_button(ui, palette, ICON_SETTINGS, tr("設定"));
                        register_control(settings_res.rect);
                        if settings_res.on_hover_text(tr("設定")).clicked() {
                            self.page = Page::Settings;
                        }
                        // One "+" in the window, and it starts a session: the
                        // project picker it used to be is the column's +,
                        // ⌘O, and a drop. The chord is read from the
                        // keymap, so a rebound key is the key it shows.
                        let new_session_label = match self.keymap.chord_for("session.new") {
                            Some(chord) => {
                                tf!("新しいセッション  {chord}", chord = chord_label(chord))
                            }
                            None => tr("新しいセッション").to_owned(),
                        };
                        let new_session_res =
                            primary_button(ui, palette, ICON_ADD, &new_session_label);
                        register_control(new_session_res.rect);
                        if new_session_res.clicked() {
                            self.open_new_session();
                        }
                        let search_label = match self.keymap.chord_for("palette.open") {
                            Some(chord) => tf!("検索・操作  {chord}", chord = chord_label(chord)),
                            None => tr("検索・操作").to_owned(),
                        };
                        let search_res = icon_text_button(ui, ICON_SEARCH, &search_label);
                        register_control(search_res.rect);
                        if search_res.clicked() {
                            self.open_command_palette();
                        }
                        // While a session waits for a person, the way to it
                        // stays in reach from every page. Gone while none
                        // does: a zero is not something to act on.
                        if !self.attention_order.is_empty() {
                            let waiting = self.attention_order.len();
                            let attention_label = match self.keymap.chord_for("attention.next") {
                                Some(chord) => tf!(
                                    "要対応 {p0}  {chord}",
                                    p0 = waiting,
                                    chord = chord_label(chord)
                                ),
                                None => tf!("要対応 {p0}", p0 = waiting),
                            };
                            let attention_res = secondary_button(ui, attention_label)
                                .on_hover_text(tr("次の要対応セッションへ移動します"));
                            register_control(attention_res.rect);
                            if attention_res.clicked() {
                                self.open_next_waiting_session();
                            }
                        }
                        // Left of the controls in this right-to-left row:
                        // a fact rather than a way somewhere, so it sits before
                        // the things that are.
                        ui.add_space(SPACE_SM);
                        if let Some(remote_rect) = self.ui_remote_status_pill(ui, palette) {
                            register_control(remote_rect);
                        }
                        if let Some(rate_limits_rect) = self.ui_rate_limits(ui, palette) {
                            register_control(rate_limits_rect);
                        }
                    });
                });

                // Synchronize OS-reported viewport maximize state in a single query.
                if let Some(maximized) = ctx.input(|i| i.viewport().maximized) {
                    self.window_maximized = maximized;
                }

                // Defensive hit testing: coordinates must lie strictly inside the draggable
                // toolbar region, must not collide with any child control, and must fail closed.
                let is_over_control = |pos: egui::Pos2| -> bool {
                    !draggable_rect.contains(pos)
                        || control_rects[..control_count]
                            .iter()
                            .any(|rect| rect.contains(pos))
                };

                if title_bar_response.double_clicked() {
                    let pos =
                        ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()));
                    if let Some(pos) = pos {
                        if !is_over_control(pos) {
                            let new_state = !self.window_maximized;
                            self.window_maximized = new_state;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(new_state));
                        }
                    }
                } else if title_bar_response.drag_started_by(egui::PointerButton::Primary) {
                    let origin = ctx.input(|i| {
                        i.pointer
                            .press_origin()
                            .or_else(|| i.pointer.interact_pos())
                    });
                    if let Some(origin) = origin {
                        if !is_over_control(origin) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                    }
                }
            });
        // The toolbar and the page below it are two surfaces of nearly the same
        // value, so the hairline is what says where one ends. There are no
        // shadows in the content area.
        egui::Panel::top("topbar-rule")
            .resizable(false)
            .exact_size(1.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(palette.border_subtle))
            .show(root, |_| {});
    }

    /// The fixed actions: the key the dispatch matches, the label a person reads
    /// and searches, and the keymap id whose chord is drawn beside it.
    ///
    /// The rows that have a chord take their label from the keymap
    /// registry rather than writing it a second time, and none of them has a
    /// shortcut typed into the label any more. That was a place the application
    /// told a person which key to press and was under no obligation to be
    /// right; the chord is now read from the map the frame loop listens with.
    pub(crate) fn palette_actions() -> [(&'static str, &'static str, &'static str); 11] {
        [
            (
                "New session",
                tr(action_label("session.new")),
                "session.new",
            ),
            ("Open history", tr("履歴を開く"), ""),
            (
                "Open Projects",
                tr(action_label("page.projects")),
                "page.projects",
            ),
            (
                "Open Sessions",
                tr(action_label("page.sessions")),
                "page.sessions",
            ),
            (
                "Open Settings",
                tr(action_label("page.settings")),
                "page.settings",
            ),
            (
                "Add a project",
                tr(action_label("project.add")),
                "project.add",
            ),
            ("Scan a workspace", tr("ワークスペースをスキャン…"), ""),
            ("Open the keymap file", tr("キー割り当てファイルを開く"), ""),
            // Change 272. Closing and stepping act on the tab behind the
            // palette, so only the two that start something are rows.
            ("New terminal tab", tr(action_label("tab.new")), "tab.new"),
            (
                "Reopen closed tab",
                tr(action_label("tab.reopen")),
                "tab.reopen",
            ),
            // Change 282.
            (
                "Send to idle agents",
                tr("アイドル中のエージェントへ送信…"),
                "",
            ),
        ]
    }

    /// Every row the palette should draw for the query it currently holds.
    ///
    /// With nothing typed this is the actions and nothing else: a palette
    /// that opens onto every session in the store is a list, and the point of
    /// the field is that it is not one.
    pub(crate) fn palette_entries(&self) -> Vec<PaletteEntry> {
        let query = self.command_search.trim().to_lowercase();
        // The third field is whether the row is a session waiting for a
        // person: among equal matches, that is the one being looked for.
        let mut entries: Vec<(PaletteEntry, u64, bool)> = Vec::new();
        for (action, label, keymap_id) in Self::palette_actions() {
            let score = if query.is_empty() {
                Some(PaletteScore::Name)
            } else {
                palette_rank(label, label, &query)
            };
            if let Some(score) = score {
                entries.push((
                    PaletteEntry {
                        kind: PaletteKind::Action(action),
                        label: label.to_owned(),
                        detail: String::new(),
                        chord: self.keymap.label_for(keymap_id),
                        score,
                    },
                    u64::MAX,
                    false,
                ));
            }
        }
        if !query.is_empty() {
            for session in &self.store.sessions {
                let project = self
                    .store
                    .projects
                    .iter()
                    .find(|project| project.id == session.project_id);
                let project_name = project.map(|project| project.name.as_str()).unwrap_or("");
                let title = session_title(session);
                let agent = agent_short_label(&session.agent);
                let branch = session.branch.as_deref().unwrap_or_default();
                // What the agent last said is searchable too: "the one that asked
                // about the migration" is how a waiting session is remembered.
                // Fresh only, as the pinned row shows it: a stale status is a
                // previous turn's words, matching text found nowhere on screen.
                let last_words = self
                    .fresh_hook_status(session.id)
                    .and_then(|status| status.last_message.as_deref())
                    .unwrap_or_default();
                let haystack = format!(
                    "{title} {} {agent} {branch} {project_name} {last_words}",
                    session.goal
                );
                let Some(score) = palette_rank(&title, &haystack, &query) else {
                    continue;
                };
                // Only a row that will be drawn pays for how it is drawn. The
                // state view allocates, and computing it for every session in
                // the store on every frame the palette is open is the shape of
                // per-frame work the draw-path/Rust invariant tests in `src/tests.rs` is about.
                let status = self.status_view(session);
                entries.push((
                    PaletteEntry {
                        kind: PaletteKind::Session(session.id),
                        label: title,
                        detail: format!("{} · {agent} · {project_name}", status.label),
                        chord: String::new(),
                        score,
                    },
                    session.launched_at.unwrap_or(session.created_at),
                    self.attention_since.contains_key(&session.id),
                ));
            }
            for project in registered_projects(&self.store.projects) {
                let path = project.path.display().to_string();
                let haystack = format!("{} {path}", project.name);
                let Some(score) = palette_rank(&project.name, &haystack, &query) else {
                    continue;
                };
                entries.push((
                    PaletteEntry {
                        kind: PaletteKind::Project(project.id),
                        label: project.name.clone(),
                        detail: friendly_path(&project.path),
                        chord: String::new(),
                        score,
                    },
                    project.added_at,
                    false,
                ));
            }
            if let Some(project) = self
                .selected_project()
                .filter(|project| !project.is_unsorted())
                .or_else(|| registered_projects(&self.store.projects).next())
            {
                if let Some(scan) = self.file_cache.get(&project.id) {
                    let mut cands: Vec<PaletteEntry> = scan
                        .paths
                        .iter()
                        .filter_map(|path| {
                            let rel = path.display().to_string();
                            let name = path.file_name()?.to_str().unwrap_or(rel.as_str());
                            let score = palette_rank(name, &rel, &query)?;
                            Some(PaletteEntry {
                                kind: PaletteKind::File {
                                    project: project.id,
                                    path: path.clone(),
                                    line: None,
                                },
                                label: name.to_owned(),
                                detail: format!("{} · {rel}", project.name),
                                chord: String::new(),
                                score,
                            })
                        })
                        .collect();
                    cands.sort_by(|a, b| {
                        a.score
                            .cmp(&b.score)
                            .then_with(|| a.detail.len().cmp(&b.detail.len()))
                    });
                    entries.extend(
                        cands
                            .into_iter()
                            .take(MAX_PALETTE_FILE_CANDIDATES)
                            .map(|e| (e, project.added_at, false)),
                    );
                }
            }
            let mut sym_cands = Vec::new();
            for doc in &self.open_documents {
                let text = if doc.buffer.is_empty() && doc.viewer.is_some() {
                    &doc.disk
                } else {
                    &doc.buffer
                };
                let doc_rel = doc.path.display().to_string();
                for sym in extract_file_symbols(&doc.path, text) {
                    if let Some(score) = palette_rank(&sym.name, &doc_rel, &query) {
                        sym_cands.push(PaletteEntry {
                            kind: PaletteKind::File {
                                project: doc.project,
                                path: doc.path.clone(),
                                line: Some(sym.line),
                            },
                            label: format!("{} {}", sym.kind, sym.name),
                            detail: format!("{doc_rel}:{}", sym.line),
                            chord: String::new(),
                            score,
                        });
                    }
                }
            }
            sym_cands.sort_by(|a, b| {
                a.score
                    .cmp(&b.score)
                    .then_with(|| a.label.len().cmp(&b.label.len()))
            });
            entries.extend(
                sym_cands
                    .into_iter()
                    .take(MAX_PALETTE_SYMBOL_CANDIDATES)
                    .map(|e| (e, 0, false)),
            );
        }
        entries.sort_by(
            |(left, left_time, left_waiting), (right, right_time, right_waiting)| {
                left.score
                    .cmp(&right.score)
                    .then(left.kind.rank().cmp(&right.kind.rank()))
                    .then(right_waiting.cmp(left_waiting))
                    .then(right_time.cmp(left_time))
            },
        );
        entries.into_iter().map(|(entry, _, _)| entry).collect()
    }

    /// The rows that fit, and how many were left over. One pass over the store
    /// serves both, because the palette is drawn every frame it is open.
    pub(crate) fn palette_visible_entries(&self) -> (Vec<PaletteEntry>, usize) {
        let mut entries = self.palette_entries();
        let overflow = entries.len().saturating_sub(PALETTE_RESULT_LIMIT);
        entries.truncate(PALETTE_RESULT_LIMIT);
        (entries, overflow)
    }

    fn compute_palette_fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = FastHasher::new();
        std::mem::discriminant(&crate::i18n::active_language()).hash(&mut h);
        std::mem::discriminant(&self.store.language).hash(&mut h);
        let empty_query = self.command_search.trim().is_empty();
        empty_query.hash(&mut h);
        std::mem::discriminant(&self.page).hash(&mut h);
        for action in KEYMAP_ACTIONS {
            match self.keymap.chord_for(action.id) {
                Some(chord) => {
                    1u8.hash(&mut h);
                    chord.modifiers.alt.hash(&mut h);
                    chord.modifiers.ctrl.hash(&mut h);
                    chord.modifiers.shift.hash(&mut h);
                    chord.modifiers.mac_cmd.hash(&mut h);
                    chord.modifiers.command.hash(&mut h);
                    chord.key.hash(&mut h);
                }
                None => 0u8.hash(&mut h),
            }
        }
        if !empty_query {
            self.command_search.hash(&mut h);
            self.store.projects.len().hash(&mut h);
            for p in &self.store.projects {
                p.id.hash(&mut h);
                p.name.hash(&mut h);
                p.path.hash(&mut h);
                p.added_at.hash(&mut h);
            }
            self.store.sessions.len().hash(&mut h);
            for s in &self.store.sessions {
                s.id.hash(&mut h);
                s.project_id.hash(&mut h);
                s.name.hash(&mut h);
                s.goal.hash(&mut h);
                s.agent.hash(&mut h);
                s.branch.hash(&mut h);
                s.launched_at.hash(&mut h);
                s.created_at.hash(&mut h);
                std::mem::discriminant(&s.status).hash(&mut h);
                self.attention_since.contains_key(&s.id).hash(&mut h);
                self.cancellation_pending(s.id).hash(&mut h);
                self.is_session_unread(s.id).hash(&mut h);
                std::mem::discriminant(&self.session_status_kind_for(s)).hash(&mut h);
                self.fresh_hook_status(s.id)
                    .map(|hs| (&hs.tool, &hs.last_message))
                    .hash(&mut h);
                self.session_prompt_turns
                    .get(&s.id)
                    .and_then(|t| t.first())
                    .map(|t| t.prompt.as_str())
                    .hash(&mut h);
            }
            if let Some(proj) = self
                .selected_project()
                .filter(|project| !project.is_unsorted())
                .or_else(|| registered_projects(&self.store.projects).next())
            {
                proj.id.hash(&mut h);
                if let Some(scan) = self.file_cache.get(&proj.id) {
                    scan.paths.hash(&mut h);
                }
            }
            self.open_documents.len().hash(&mut h);
            for d in &self.open_documents {
                d.project.hash(&mut h);
                d.path.hash(&mut h);
                d.viewer.is_some().hash(&mut h);
                d.buffer.is_empty().hash(&mut h);
                let active_text = if d.buffer.is_empty() && d.viewer.is_some() {
                    &d.disk
                } else {
                    &d.buffer
                };
                active_text.hash(&mut h);
            }
        }
        h.finish()
    }

    pub(crate) fn palette_visible_entries_cached(&mut self) -> (Arc<Vec<PaletteEntry>>, usize) {
        let fp = self.compute_palette_fingerprint();
        if self.palette_cache.fingerprint == Some(fp) {
            self.palette_cache.hits += 1;
            return (
                Arc::clone(&self.palette_cache.entries),
                self.palette_cache.overflow,
            );
        }
        let (entries, overflow) = self.palette_visible_entries();
        let entries = Arc::new(entries);
        self.palette_cache.fingerprint = Some(fp);
        self.palette_cache.entries = Arc::clone(&entries);
        self.palette_cache.overflow = overflow;
        self.palette_cache.builds += 1;
        (entries, overflow)
    }

    /// Opens one row. The click path and the `Enter` path both come here, so a
    /// row cannot behave differently depending on how it was chosen.
    pub(crate) fn activate_palette_entry(&mut self, kind: &PaletteKind) {
        match kind {
            PaletteKind::Action("New session") => self.open_new_session(),
            PaletteKind::Action("New terminal tab") => {
                self.launch_workspace_terminal(self.workspace.focused);
            }
            PaletteKind::Action("Reopen closed tab") => self.reopen_closed_tab(),
            PaletteKind::Action("Open history") => {
                self.page = Page::Sessions;
                self.session_library_open = true;
            }
            PaletteKind::Action("Open Projects") => self.open_chosen_project_detail(),
            PaletteKind::Action("Open Sessions") => self.page = Page::Sessions,
            PaletteKind::Action("Open Settings") => self.page = Page::Settings,
            PaletteKind::Action("Add a project") => self.choose_project_folder(),
            PaletteKind::Action("Scan a workspace") => self.choose_workspace_folder(),
            PaletteKind::Action("Open the keymap file") => self.open_keymap_file(),
            PaletteKind::Action("Send to idle agents") => self.open_broadcast_sheet(),
            PaletteKind::Action(_) => {}
            PaletteKind::Session(session_id) => self.open_session_in_terminal(*session_id),
            PaletteKind::Project(project_id) => self.open_project_detail(*project_id),
            PaletteKind::File {
                project,
                path,
                line,
            } => {
                if let Some(proj) = self
                    .store
                    .projects
                    .iter()
                    .find(|p| p.id == *project)
                    .cloned()
                {
                    let root = self
                        .open_documents
                        .iter()
                        .find(|d| d.project == proj.id && d.path == *path)
                        .map(|d| d.root.clone())
                        .unwrap_or_else(|| proj.path.clone());
                    self.select_project(Some(proj.id));
                    self.page = Page::Project;
                    self.navigate_to_file(&proj, root, path.clone(), *line);
                }
            }
        }
        self.close_command_palette();
    }

    /// Moves the selection and, on `Enter`, opens what it points at.
    ///
    /// Handled here rather than inside the window so that the keys never reach
    /// the text field — an arrow that moved the caret instead of the selection
    /// is the whole reason this is not drawn-and-handled in one place.
    pub(crate) fn handle_palette_keys(&mut self, ctx: &egui::Context) {
        if !self.command_palette_open {
            return;
        }
        let (entries, _) = self.palette_visible_entries_cached();
        if entries.is_empty() {
            self.command_selection = 0;
            return;
        }
        // The results change as the query does, so the selection is put back
        // inside them every frame rather than only when a key moves it.
        self.command_selection = self.command_selection.min(entries.len() - 1);
        let (down, up, enter) = ctx.input_mut(|input| {
            (
                input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                input.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        });
        if down {
            self.command_selection = (self.command_selection + 1).min(entries.len() - 1);
        }
        if up {
            self.command_selection = self.command_selection.saturating_sub(1);
        }
        if enter {
            let kind = entries[self.command_selection].kind.clone();
            self.activate_palette_entry(&kind);
        }
    }

    pub(crate) fn ui_command_palette(&mut self, ctx: &egui::Context) {
        if !self.command_palette_open {
            return;
        }
        let mut open = true;
        egui::Window::new(tr("検索・操作"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 68.0])
            .default_width(520.0)
            .show(ctx, |ui| {
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.command_search)
                        .hint_text(tr("操作・セッション・プロジェクトを検索"))
                        .desired_width(f32::INFINITY),
                );
                if self.command_palette_needs_focus {
                    search.request_focus();
                    self.command_palette_needs_focus = false;
                }
                let palette = self.store.theme.palette();
                let (entries, overflow) = self.palette_visible_entries_cached();
                if entries.is_empty() {
                    ui.add_space(SPACE_SM);
                    ui.label(RichText::new(tr("一致する項目がありません")).weak());
                }
                let mut chosen = None;
                for (index, entry) in entries.iter().enumerate() {
                    let selected = index == self.command_selection;
                    // The chord sits at the right of the row it belongs to,
                    // drawn from the same map the frame loop listens with, so
                    // the palette cannot name a key the application ignores.
                    let row = ui
                        .horizontal(|ui| {
                            let row = ui.selectable_label(
                                selected,
                                RichText::new(&entry.label).size(14.0).color(palette.text),
                            );
                            if !entry.chord.is_empty() {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(&entry.chord)
                                                .size(12.0)
                                                .color(palette.text_muted),
                                        );
                                    },
                                );
                            }
                            row
                        })
                        .inner;
                    if !entry.detail.is_empty() {
                        ui.label(
                            RichText::new(&entry.detail)
                                .size(11.5)
                                .color(palette.text_muted),
                        );
                    }
                    if row.clicked() {
                        chosen = Some(entry.kind.clone());
                    }
                    if selected {
                        row.scroll_to_me(None);
                    }
                }
                // The cap is not a scrollbar: a query is how the list gets
                // shorter, so say what is being left out rather than hiding it.
                if overflow > 0 {
                    ui.add_space(SPACE_XS);
                    ui.label(
                        RichText::new(tf!(
                            "ほかに {p0} 件あります。検索語を足してください。",
                            p0 = overflow
                        ))
                        .small()
                        .weak(),
                    );
                }
                if let Some(kind) = chosen {
                    self.activate_palette_entry(&kind);
                }
            });
        if !open {
            self.command_palette_open = false;
            self.command_search.clear();
        }
    }

    pub(crate) fn ui_home(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        let project_count = registered_projects(&self.store.projects).count();
        // The sidebar's count, so a tile and the chip it opens agree.
        let group_counts = self.status_group_counts();

        let awaiting_input_count = self.attention_count();

        // No start button here: the toolbar's 「新しいセッション」 is on every
        // page, and a second primary action beside it would be a second way to
        // do one thing that did it differently.
        page_header(
            ui,
            palette,
            tr("ホーム"),
            Some(tr("いま何が動いていて、どれがあなたを待っているか。")),
            |_| {},
        );

        // The one state worth interrupting for goes above the counts, because
        // a number nobody has to act on should never be read before the one
        // somebody does. It is drawn with nothing waiting too: an empty line
        // that says so is how "nothing waits" differs from "not looked".
        if awaiting_input_count > 0 {
            let mut waiting: Vec<&Session> = self
                .store
                .sessions
                .iter()
                .filter(|session| {
                    self.session_in_status_group(session, SessionStatusGroup::NeedsYou)
                })
                .collect();
            waiting.sort_by_key(|session| std::cmp::Reverse(session.created_at));
            // Owned only for the five drawn: a row takes `&mut self`.
            let waiting: Vec<Session> = waiting.into_iter().take(5).cloned().collect();
            // A neutral card, not the selection surface: this banner is a
            // warning, and wearing the selection colour would say the wrong
            // thing twice (change 246).
            card_frame(palette)
                .fill(palette.card)
                .stroke(egui::Stroke::new(1.0_f32, palette.warning))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(ICON_ATTENTION)
                                .size(16.0)
                                .color(palette.warning),
                        );
                        // Not "waiting for an answer": this counts the 要対応
                        // group, and a session blocked on a prerequisite that
                        // failed has no terminal to answer in.
                        ui.label(
                            RichText::new(tf!(
                                "{awaiting_input_count} 件のセッションがあなたを待っています",
                                awaiting_input_count = awaiting_input_count
                            ))
                            .color(palette.warning)
                            .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if secondary_button(ui, tr("要対応のセッションを見る")).clicked()
                            {
                                self.show_sessions_needing_you();
                            }
                        });
                    });
                    ui.add_space(SPACE_SM);
                    for session in &waiting {
                        self.home_session_row(ui, session, "waiting");
                    }
                });
        } else {
            card_frame(palette).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(ICON_STATUS_DONE)
                            .size(16.0)
                            .color(palette.success),
                    );
                    ui.label(
                        RichText::new(tr("あなたを待っているセッションはありません"))
                            .color(palette.text_strong)
                            .strong(),
                    );
                    ui.label(
                        RichText::new(tr("要対応になったセッションは、ここの一番上に表示されます"))
                            .size(12.0)
                            .color(palette.text_muted),
                    );
                });
            });
        }
        ui.add_space(SPACE_MD);

        // One tile per group, in the chips' order, named with the chips' words:
        // Home and the session list describe a session the same way.
        let mut go = None;
        ui.columns(SessionStatusGroup::GROUPS.len(), |columns| {
            for (column, group) in columns.iter_mut().zip(SessionStatusGroup::GROUPS) {
                let tile = metric_tile(
                    column,
                    palette,
                    group.icon(),
                    tr(group.message_id()),
                    group_counts[group.index()],
                    palette.status(group.tone()),
                );
                if tile.clicked() {
                    go = Some(group);
                }
            }
        });
        if let Some(group) = go {
            self.show_status_group(group);
        }
        self.ui_home_efficiency_summary(ui, palette);

        ui.add_space(SPACE_XL);
        // The recent list and, beside it, one way into each project. Under
        // 720 px the column would squeeze the rows onto two lines, so it
        // goes underneath instead.
        const PROJECT_COLUMN: f32 = 300.0;
        if project_count == 0 {
            self.home_recent_sessions(ui);
        } else if ui.available_width() < 720.0 {
            self.home_recent_sessions(ui);
            ui.add_space(SPACE_XL);
            self.home_project_starts(ui);
        } else {
            let height = ui.available_height();
            let recent_width = ui.available_width() - PROJECT_COLUMN - SPACE_LG;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(recent_width, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| self.home_recent_sessions(ui),
                );
                ui.add_space(SPACE_LG);
                ui.allocate_ui_with_layout(
                    egui::vec2(PROJECT_COLUMN, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| self.home_project_starts(ui),
                );
            });
        }
    }

    fn home_recent_sessions(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("最近のセッション"))
                    .size(15.0)
                    .strong()
                    .color(palette.text_strong),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if quiet_button(ui, palette, tr("すべて表示")).clicked() {
                    self.page = Page::Sessions;
                }
            });
        });
        ui.add_space(SPACE_SM);

        let mut recent: Vec<&Session> = self.store.sessions.iter().collect();
        recent.sort_by_key(|session| std::cmp::Reverse(session.created_at));
        let recent: Vec<Session> = recent.into_iter().take(6).cloned().collect();
        if recent.is_empty() {
            let message = if registered_projects(&self.store.projects).next().is_none() {
                tr("セッションはまだありません。プロジェクトを追加すると、ここに履歴が並びます。")
            } else {
                tr("セッションはまだありません。ツールバーの「新しいセッション」から始められます。")
            };
            empty_state(ui, palette, ICON_SHOW, message);
            return;
        }
        for session in &recent {
            self.home_session_row(ui, session, "recent");
        }
    }

    /// One start per project, so a session in a project other than the one
    /// the toolbar would pick is one click from Home rather than a trip
    /// through Projects.
    fn home_project_starts(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(tr("プロジェクトから始める"))
                .size(15.0)
                .strong()
                .color(palette.text_strong),
        );
        ui.add_space(SPACE_SM);
        let mut start = None;
        for project in registered_projects(&self.store.projects) {
            card_frame(palette)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    // The button first, so a long name is cut short rather
                    // than drawn under it.
                    // `horizontal` holds the row to one line's height.
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_text_button(ui, ICON_ADD, tr("セッション")).clicked() {
                                start = Some(project.id);
                            }
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.label(RichText::new(ICON_PROJECT).color(palette.accent));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&project.name)
                                                .strong()
                                                .color(palette.text_strong),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                        });
                    });
                });
            ui.add_space(SPACE_XS);
        }
        if let Some(project_id) = start {
            self.open_project_session_setup(project_id);
        }
    }

    /// A session on one line: what it is doing, what it is, where, and the
    /// one thing to do with it. The details the old card spelled out under
    /// every session — tmux name, working directory, the resume command —
    /// are how a person attaches from a shell, which is rare, so they sit in
    /// the ··· menu with the rare actions.
    ///
    /// `list` salts the ids: a waiting session is usually a recent one too,
    /// and is drawn in both lists on the same frame.
    pub(crate) fn home_session_row(
        &mut self,
        ui: &mut egui::Ui,
        session: &Session,
        list: &'static str,
    ) {
        let palette = self.store.theme.palette();
        let status = self.status_view(session);
        let title = session_title(session);
        let project_name = self
            .store
            .projects
            .iter()
            .find(|project| project.id == session.project_id)
            .map(|project| project.name.as_str())
            .unwrap_or_else(|| tr("登録されていないプロジェクト"))
            .to_owned();
        let verb = session_verb(session, self.cancellation_pending(session.id));
        let mut open_requested = false;
        let mut verb_requested = None;
        let mut close_requested = false;
        let mut removal_requested = false;
        let row = clickable_card(ui, palette, ("home-row", list, session.id), true, |ui| {
            ui.horizontal(|ui| {
                // The state is a mark; its word is in the hover (change 287).
                session_status_icon(ui, palette, status.kind).on_hover_ui(|ui| {
                    ui.label(&status.label);
                    ui.label(&status.hint);
                });
                // Right to left first, so the action and the menu keep their
                // place and the title takes whatever width is left.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let _ = ui
                        .menu_button(RichText::new(ICON_MORE).size(14.0), |ui| {
                            if let Some(stop) = verb
                                .as_ref()
                                .filter(|verb| matches!(verb.action, SessionVerbAction::Stop))
                            {
                                if ui.button(stop.label).clicked() {
                                    verb_requested = Some(SessionVerbAction::Stop);
                                    ui.close();
                                }
                            }
                            if matches!(
                                session.status,
                                SessionStatus::Exited | SessionStatus::Failed
                            ) && ui
                                .button(if session.status == SessionStatus::Failed {
                                    tr("残ったターミナルを閉じる")
                                } else {
                                    tr("ターミナルを閉じる")
                                })
                                .clicked()
                            {
                                close_requested = true;
                                ui.close();
                            }
                            if ui.button(tr("セッションを削除")).clicked() {
                                removal_requested = true;
                                ui.close();
                            }
                            ui.separator();
                            self.home_session_details(ui, session, &title);
                        })
                        .response
                        .on_hover_text(tr("その他の操作"));
                    match verb
                        .as_ref()
                        .filter(|verb| !matches!(verb.action, SessionVerbAction::Stop))
                    {
                        Some(verb) => {
                            if verb_button(ui, palette, verb.icon, verb.label, verb.danger)
                                .on_hover_text(&verb.hint)
                                .clicked()
                            {
                                verb_requested = Some(verb.action);
                            }
                        }
                        None => {
                            if secondary_button(ui, tr("開く")).clicked() {
                                open_requested = true;
                            }
                        }
                    }
                    ui.label(
                        RichText::new(relative_time(session.created_at))
                            .size(12.0)
                            .color(palette.text_muted),
                    );
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        // A truncated label takes all the width it is offered,
                        // so each one is offered its share: a long title is cut
                        // short instead of pushing the agent, project, and
                        // branch over the time and the action.
                        let shared = (ui.available_width() - 60.0).max(0.0);
                        capped_label(
                            ui,
                            shared * 0.5,
                            RichText::new(&title).strong().color(palette.text_strong),
                        );
                        agent_chip(ui, &session.agent, 12.0, palette);
                        if let Some(account) = self
                            .accounts
                            .account_of_session(session.id)
                            .and_then(|id| self.accounts.get(id))
                        {
                            account_chip(ui, palette, account, true);
                        }
                        capped_label(
                            ui,
                            shared * 0.25,
                            RichText::new(&project_name)
                                .size(12.0)
                                .color(palette.text_muted),
                        );
                        if let Some(branch) = &session.branch {
                            capped_label(
                                ui,
                                shared * 0.25,
                                RichText::new(format!("{ICON_BRANCH} {branch}"))
                                    .size(12.0)
                                    .color(palette.branch),
                            );
                        }
                    });
                });
            });
            self.session_removal_confirmation(ui, session.id);
        });
        if removal_requested {
            self.request_session_removal(session.id);
        } else if close_requested {
            self.close_completed_terminal(session.id);
        } else if let Some(action) = verb_requested {
            match action {
                SessionVerbAction::Stop => self.stop_session(session.id),
                SessionVerbAction::Start => self.start_session(session.id),
                SessionVerbAction::ResumeNative => self.resume_managed_native_session(session.id),
            }
        } else if open_requested || row.response.clicked() {
            self.open_session_in_terminal(session.id);
        }
        ui.add_space(SPACE_XS);
    }

    /// What the old card printed under every session, drawn only while the
    /// row's menu is open.
    fn home_session_details(&self, ui: &mut egui::Ui, session: &Session, title: &str) {
        let palette = self.store.theme.palette();
        let goal = session_display_goal(&session.goal);
        if goal != title && !goal.trim().is_empty() {
            ui.label(RichText::new(goal).small().color(palette.text));
        }
        ui.label(
            RichText::new(format!("tmux: {}", session.tmux_name))
                .small()
                .weak(),
        );
        if let Some(path) = &session.worktree_path {
            ui.label(
                RichText::new(format!("cwd: {}", path.display()))
                    .small()
                    .weak(),
            );
        }
        if let (Some(provider), Some(native_session_id)) = (
            cli_provider_for_agent(&session.agent),
            &session.native_session_id,
        ) {
            // The same command the card printed and the resume verb runs,
            // launch options included.
            ui.label(
                RichText::new(format!(
                    "native resume: {}",
                    resume_command_with_launch_options(
                        provider,
                        &session.agent,
                        &session.agent_command,
                        native_session_id,
                    )
                ))
                .small()
                .weak(),
            );
        } else if cli_provider_for_agent(&session.agent).is_some() {
            ui.label(
                RichText::new(tr("ネイティブ再開 ID を待っています"))
                    .small()
                    .weak(),
            );
        }
        if !session.depends_on.is_empty() {
            ui.label(
                RichText::new(tf!(
                    "{p0} 件のセッションに依存",
                    p0 = session.depends_on.len()
                ))
                .small()
                .weak(),
            );
        }
        if let Some(parent) = blocking_dependency_label(&self.store.sessions, session) {
            ui.label(
                RichText::new(tf!(
                    "ブロック中: 前提 “{parent}” が完了していません。",
                    parent = parent
                ))
                .small()
                .color(palette.accent_soft),
            );
        }
    }

    /// The centre of the session page while it shows a project (change 329:
    /// the detail was a page of its own). With no project chosen it chooses
    /// the column's; with none at all it shows the first-launch block. The
    /// Files tab scrolls its tree and text itself, so it takes the centre
    /// directly; the other tabs scroll here, inset like any page.
    pub(crate) fn ui_project_centre(&mut self, ui: &mut egui::Ui) {
        // 「未分類」 is the home folder, never a detail (change 330).
        let Some(project) = self
            .selected_project()
            .filter(|project| !project.is_unsorted())
            .cloned()
        else {
            if registered_projects(&self.store.projects).next().is_none() {
                egui::ScrollArea::vertical()
                    .id_salt("project-first-launch")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.ui_first_launch(ui));
            } else {
                self.open_chosen_project_detail();
                ui.ctx().request_repaint();
            }
            return;
        };
        if self.project_tab == ProjectTab::Files {
            self.ui_project_detail(ui, &project);
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("project-detail")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let available = ui.available_width();
                let width = page_column_width(available);
                ui.horizontal_top(|ui| {
                    ui.add_space((available - width) / 2.0);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        self.ui_project_detail(ui, &project);
                    });
                });
            });
    }

    /// What a person with no project sees first: the folder to open and what
    /// a first session needs.
    pub(crate) fn ui_first_launch(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        ui.add_space(26.0);
        ui.vertical_centered(|ui| {
            // A build whose bundled mark will not decode draws no mark
            // and keeps its heading: an empty state that cannot say
            // what to do next is worse than one without a logo.
            if let Some(mark) = brand_mark_image(ui.ctx(), 48.0) {
                ui.add(mark);
            }
            ui.heading(tr("まずはプロジェクトを開いてください"));
            ui.label(
                RichText::new(tr("フォルダを選ぶと、その中で AI を起動できます。"))
                    .color(palette.text),
            );
            ui.add_space(14.0);
            if ui
                .add_sized(
                    [240.0, CONTROL_HEIGHT],
                    egui::Button::new(RichText::new(tr("プロジェクトフォルダを選択…")).strong()),
                )
                .clicked()
            {
                self.choose_project_folder();
            }
            ui.add_space(4.0);
            if ui
                .add_sized(
                    [240.0, CONTROL_HEIGHT],
                    egui::Button::new(tr("ワークスペースをスキャン…")),
                )
                .clicked()
            {
                self.choose_workspace_folder();
            }
            ui.add_space(10.0);
            // The chord is read from the keymap, so a rebound key is
            // the key it names.
            let hint = match self.keymap.chord_for("project.add") {
                Some(chord) => tf!(
                    "Finder からフォルダをここにドラッグすることもできます · {chord}",
                    chord = chord_label(chord)
                ),
                None => tr("Finder からフォルダをここにドラッグすることもできます").to_owned(),
            };
            ui.label(RichText::new(hint).small().color(palette.text_muted));
        });
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_min_width(380.0);
                ui.label(RichText::new(tr("最初のセッションを始める前に")).strong());
                readiness_row(
                    ui,
                    self.tools.tmux,
                    "tmux",
                    tr("セッション実行に必須"),
                    palette,
                );
                readiness_row(
                    ui,
                    self.tools.available_agent_count() > 0,
                    tr("コーディングエージェント"),
                    if self.tools.available_agent_count() > 0 {
                        tr("1 つ以上インストール済み")
                    } else {
                        tr("Codex・Claude・Antigravity のいずれかが必要です")
                    },
                    palette,
                );
                if (!self.tools.tmux || self.tools.available_agent_count() == 0)
                    && ui.button(tr("セットアップ手順を開く")).clicked()
                {
                    self.open_settings(SettingsSection::Agents);
                }
                ui.label(
                    RichText::new(tr("信頼できるフォルダでのみ起動してください。"))
                        .small()
                        .color(palette.accent_soft),
                );
            });
        });
    }

    /// A project's header and its seven tabs. 「ターミナルに戻る」 stands where
    /// the breadcrumb back to the card list stood: the column is the list.
    pub(crate) fn ui_project_detail(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        if quiet_button(ui, palette, tr("ターミナルに戻る")).clicked() {
            self.page = Page::Sessions;
        }
        ui.add_space(SPACE_XS);
        self.ui_project_detail_header(ui, project);
        if self.pending_project_removal == Some(project.id) {
            card_frame(palette)
                .stroke(egui::Stroke::new(1.0_f32, palette.danger))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new(tr("このプロジェクトを Operon から削除しますか？"))
                            .strong()
                            .color(palette.text_strong),
                    );
                    ui.label(
                        RichText::new(tr(
                            "記録だけを削除します。ファイル・ブランチ・worktree は残ります。",
                        ))
                        .size(12.5)
                        .color(palette.text_muted),
                    );
                    ui.add_space(SPACE_SM);
                    ui.horizontal(|ui| {
                        let remove_res = ui.add(
                            egui::Button::new(
                                RichText::new(tr("Operon から削除"))
                                    .color(readable_text_on(palette.danger, palette)),
                            )
                            .fill(palette.danger)
                            .stroke(egui::Stroke::NONE)
                            .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
                        );
                        paint_button_focus(ui, &remove_res, palette);
                        if remove_res.clicked() {
                            self.remove_project(project.id);
                        }
                        if secondary_button(ui, tr("キャンセル")).clicked() {
                            self.pending_project_removal = None;
                        }
                    });
                });
            ui.add_space(SPACE_MD);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_XS;
            for tab in ProjectTab::all() {
                let count = self.project_tab_count(tab, project.id);
                // Only uncommitted changes ask to be looked at; a worktree or
                // PR count is information, not a call to act.
                let emphasise = tab == ProjectTab::Git;
                if tab_item_with_count(
                    ui,
                    palette,
                    tab.label(),
                    count,
                    emphasise,
                    self.project_tab == tab,
                )
                .clicked()
                {
                    self.project_tab = tab;
                }
            }
        });
        tab_bar_rule(ui, palette);
        match self.project_tab {
            ProjectTab::Overview => self.ui_overview(ui, project),
            ProjectTab::Git => self.ui_git(ui, project),
            ProjectTab::Worktrees => self.ui_worktrees(ui, project),
            ProjectTab::PullRequests => self.ui_pull_requests(ui, project),
            ProjectTab::Files => self.ui_files(ui, project),
            ProjectTab::AgentSettings => self.ui_agent_settings(ui, project),
            ProjectTab::Knowledge => self.ui_knowledge(ui, project),
        }
    }

    /// The files the agents read about this project: its skills, then its
    /// instruction files (change 093: they were two tabs of one list each).
    pub(crate) fn ui_agent_settings(&mut self, ui: &mut egui::Ui, project: &Project) {
        self.ui_skills(ui, project);
        ui.add_space(SPACE_LG);
        self.ui_rules(ui, project);
    }

    pub(crate) fn record_current_agent_settings(&mut self) {
        let agent = self.selected_agent.clone();
        let is_custom = agent == "custom";
        let settings = AgentLaunchSettings {
            model: if is_custom {
                String::new()
            } else {
                self.agent_model_input.trim().to_owned()
            },
            mode: if is_custom {
                String::new()
            } else {
                self.agent_mode_input.trim().to_owned()
            },
            effort: if is_custom {
                String::new()
            } else {
                self.agent_effort_input.trim().to_owned()
            },
            flags: if is_custom {
                Vec::new()
            } else {
                self.agent_flag_inputs.clone()
            },
            custom_command: if is_custom {
                self.custom_command.trim().to_owned()
            } else {
                String::new()
            },
            // Only a line the gate accepts is written, the same rule the load
            // applies, so a save can never hold what the next start drops.
            extra_args: match typed_launch_arguments(&agent, self.agent_extra_args_input.trim()) {
                Ok(_) if !is_custom => self.agent_extra_args_input.trim().to_owned(),
                _ => String::new(),
            },
        };
        self.recent_agent_settings.last_selected_agent = Some(agent.clone());
        self.recent_agent_settings.agents.insert(agent, settings);
    }

    pub(crate) fn persist_recent_agent_settings(&mut self) {
        let prev = self.recent_agent_settings.clone();
        self.record_current_agent_settings();
        if prev == self.recent_agent_settings {
            return;
        }
        if let Err(error) = save_recent_agent_settings(&self.data_file, &self.recent_agent_settings)
        {
            eprintln!("Operon: failed to save recent agent settings: {error}");
        }
    }

    /// Saves the handoff options as they stand. Unlike
    /// `persist_recent_agent_settings` it records nothing from the launch
    /// sheet: a handoff is not a launch, and the sheet may be half filled in.
    pub(crate) fn persist_handoff_launch_settings(&self) {
        if let Err(error) = save_recent_agent_settings(&self.data_file, &self.recent_agent_settings)
        {
            eprintln!("Operon: failed to save recent agent settings: {error}");
        }
    }

    /// The model and reasoning depth the card's chosen destination starts with
    /// (change 180). Keyed by destination rather than by card: every card handing
    /// off to Codex CLI uses Codex CLI's options, and so does the session menu.
    pub(crate) fn ui_handoff_launch_options(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        card_id: &str,
        target: &str,
    ) {
        let efforts = agent_effort_options(target);
        // Inserted once per destination, so a frame after the first allocates
        // nothing here.
        if !self.recent_agent_settings.handoff.contains_key(target) {
            self.recent_agent_settings
                .handoff
                .insert(target.to_owned(), HandoffLaunchSettings::default());
        }
        let Some(launch) = self.recent_agent_settings.handoff.get_mut(target) else {
            return;
        };
        let mut changed = false;
        ui.horizontal(|ui| {
            if agent_accepts_model(target) {
                ui.label(
                    RichText::new(tr("モデル（任意）"))
                        .size(12.0)
                        .color(palette.text_muted),
                );
                let response = ui
                    .add(
                        egui::TextEdit::singleline(&mut launch.model)
                            .char_limit(MAX_FIELD_STRING_LEN)
                            .hint_text(tr("既定のモデルを使う"))
                            .desired_width(170.0),
                    )
                    .on_hover_ui(|ui| {
                        let name = agent_choice_copy(target).0;
                        ui.label(tf!(
                            "{p0} への Handoff で使うモデル。空欄なら {p0} の既定のモデルです。",
                            p0 = name
                        ));
                    });
                changed |= response.lost_focus();
            }
            if !efforts.is_empty() {
                ui.label(
                    RichText::new(tr("推論の深さ"))
                        .size(12.0)
                        .color(palette.text_muted),
                );
                egui::ComboBox::from_id_salt(("handoff-effort", card_id))
                    .selected_text(if launch.effort.is_empty() {
                        tr("既定（CLI に任せる）")
                    } else {
                        &launch.effort
                    })
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        changed |= ui
                            .selectable_value(
                                &mut launch.effort,
                                String::new(),
                                tr("既定（CLI に任せる）"),
                            )
                            .changed();
                        for effort in efforts {
                            changed |= ui
                                .selectable_value(&mut launch.effort, (*effort).to_owned(), *effort)
                                .changed();
                        }
                    });
            }
        });
        if changed {
            self.persist_handoff_launch_settings();
        }
    }

    pub(crate) fn apply_agent_launch_settings(&mut self, agent: &str) {
        if let Some(settings) = self.recent_agent_settings.agents.get(agent).cloned() {
            self.agent_model_input = settings.model;
            self.agent_mode_input = settings.mode;
            self.agent_effort_input = settings.effort;
            self.agent_flag_inputs = settings.flags;
            self.agent_extra_args_input = settings.extra_args;
            if agent == "custom" {
                self.custom_command = settings.custom_command;
            } else {
                self.custom_command.clear();
            }
        } else {
            self.agent_model_input.clear();
            self.agent_mode_input.clear();
            self.agent_effort_input.clear();
            self.agent_flag_inputs.clear();
            self.agent_extra_args_input.clear();
            self.custom_command.clear();
        }
    }

    /// 「この設定を毎回使う」 checked: the sheet as it stands becomes what every
    /// new sheet opens with, the acknowledgement included when it is given.
    pub(crate) fn pin_launch_settings(&mut self) {
        self.record_current_agent_settings();
        let agent = self.selected_agent.clone();
        let settings = self
            .recent_agent_settings
            .agents
            .get(&agent)
            .cloned()
            .unwrap_or_default();
        self.recent_agent_settings.pinned = Some(PinnedLaunch {
            account: self
                .agent_account_input
                .filter(|_| agent_supports_accounts(&agent)),
            acknowledged: self.launch_acknowledged(),
            agent,
            settings,
        });
        self.save_pinned_launch();
    }

    pub(crate) fn unpin_launch_settings(&mut self) {
        self.recent_agent_settings.pinned = None;
        self.save_pinned_launch();
    }

    fn save_pinned_launch(&self) {
        if let Err(error) = save_recent_agent_settings(&self.data_file, &self.recent_agent_settings)
        {
            eprintln!("Operon: failed to save recent agent settings: {error}");
        }
    }

    /// Fills the sheet from the pin. Only the form: the recents are written,
    /// as before, by an edit or a launch.
    pub(crate) fn apply_pinned_launch(&mut self) {
        let Some(pinned) = self.recent_agent_settings.pinned.clone() else {
            return;
        };
        self.selected_agent = pinned.agent;
        self.agent_model_input = pinned.settings.model;
        self.agent_mode_input = pinned.settings.mode;
        self.agent_effort_input = pinned.settings.effort;
        self.agent_flag_inputs = pinned.settings.flags;
        self.custom_command = pinned.settings.custom_command;
        self.agent_extra_args_input = pinned.settings.extra_args;
        self.agent_account_input = pinned.account.filter(|id| self.accounts.get(*id).is_some());
        // `pending_launch` is read after the form is filled, so the consent
        // covers exactly the pinned combination and nothing an edit makes.
        self.acknowledged_launch = pinned.acknowledged.then(|| self.pending_launch());
    }

    /// Whether the sheet still holds the pin. Drawn every frame the footer
    /// shows, so it compares in place rather than building a `PinnedLaunch`.
    pub(crate) fn launch_matches_pin(&self) -> bool {
        let Some(pinned) = &self.recent_agent_settings.pinned else {
            return false;
        };
        let is_custom = self.selected_agent == "custom";
        let (model, mode, effort, custom_command, extra_args) = if is_custom {
            ("", "", "", self.custom_command.trim(), "")
        } else {
            (
                self.agent_model_input.trim(),
                self.agent_mode_input.trim(),
                self.agent_effort_input.trim(),
                "",
                self.agent_extra_args_input.trim(),
            )
        };
        let flags_match = if is_custom {
            pinned.settings.flags.is_empty()
        } else {
            flags_match_ignoring_order(&pinned.settings.flags, &self.agent_flag_inputs)
        };
        let account = self
            .agent_account_input
            .filter(|_| agent_supports_accounts(&self.selected_agent));
        pinned.agent == self.selected_agent
            && pinned.settings.model == model
            && pinned.settings.mode == mode
            && pinned.settings.effort == effort
            && flags_match
            && pinned.settings.custom_command == custom_command
            && pinned.settings.extra_args == extra_args
            && pinned.account == account
            && pinned.acknowledged == self.launch_acknowledged()
    }

    pub(crate) fn select_agent(&mut self, agent: &str) {
        if self.selected_agent == agent {
            return;
        }
        self.record_current_agent_settings();
        self.selected_agent = agent.to_owned();
        self.apply_agent_launch_settings(agent);
        if let Err(error) = save_recent_agent_settings(&self.data_file, &self.recent_agent_settings)
        {
            eprintln!("Operon: failed to save recent agent settings: {error}");
        }
        // Consent given for one CLI's combination is not consent for another's,
        // even in the unlikely case the two spell out the same switches.
        self.acknowledged_launch = None;
        // A conversation ID names one CLI's conversation, and the custom agent
        // draws no field to see one in (change 156).
        self.resume_conversation_input.clear();
        self.apply_project_account_binding_to_launch();
    }

    /// What the launch form is asking to run, in the terms consent is given in.
    pub(crate) fn pending_launch(&self) -> LaunchAcknowledgement {
        let is_custom = self.selected_agent == "custom";
        let mut flags = if is_custom {
            Vec::new()
        } else {
            self.agent_flag_inputs.clone()
        };
        flags.sort();
        LaunchAcknowledgement {
            agent: self.selected_agent.clone(),
            mode: if is_custom {
                String::new()
            } else {
                self.agent_mode_input.trim().to_owned()
            },
            flags,
            custom_command: if is_custom {
                self.custom_command.trim().to_owned()
            } else {
                String::new()
            },
            extra_args: if is_custom {
                String::new()
            } else {
                self.agent_extra_args_input.trim().to_owned()
            },
        }
    }

    pub(crate) fn launch_acknowledged(&self) -> bool {
        let is_custom = self.selected_agent == "custom";
        let (mode, custom_command, extra_args) = if is_custom {
            ("", self.custom_command.trim(), "")
        } else {
            (
                self.agent_mode_input.trim(),
                "",
                self.agent_extra_args_input.trim(),
            )
        };
        let matches = |acknowledged: &LaunchAcknowledgement| {
            let flags_match = if is_custom {
                acknowledged.flags.is_empty()
            } else {
                flags_match_ignoring_order(&acknowledged.flags, &self.agent_flag_inputs)
            };
            acknowledged.agent == self.selected_agent
                && acknowledged.mode.trim() == mode
                && acknowledged.custom_command.trim() == custom_command
                && acknowledged.extra_args.trim() == extra_args
                && flags_match
        };
        self.acknowledged_launch.as_ref().is_some_and(matches)
            || self.recent_agent_settings.acknowledged.iter().any(matches)
    }

    /// The checkbox: ticked, the combination is remembered on disk so the
    /// next sheet (another project, or after a restart) does not ask again;
    /// unticked, it is forgotten there too.
    pub(crate) fn set_launch_acknowledged(&mut self, acknowledged: bool) {
        let pending = self.pending_launch();
        self.recent_agent_settings
            .acknowledged
            .retain(|held| held != &pending);
        if acknowledged {
            self.recent_agent_settings
                .acknowledged
                .push(pending.clone());
            let excess = self
                .recent_agent_settings
                .acknowledged
                .len()
                .saturating_sub(MAX_ACKNOWLEDGED_LAUNCHES);
            self.recent_agent_settings.acknowledged.drain(..excess);
        }
        self.acknowledged_launch = acknowledged.then_some(pending);
        self.save_pinned_launch();
    }

    /// One agent on the sheet's single row: its mark, its name, and whether
    /// this Mac can run it. The whole frame is the button.
    pub(crate) fn ui_agent_choice(&mut self, ui: &mut egui::Ui, agent: &str) {
        let palette = self.store.theme.palette();
        let selected = self.selected_agent == agent;
        let available = self.tools.agent_available(agent);
        let (title, _) = agent_choice_copy(agent);
        let accent = palette.agent_accent(agent);
        let (fill, stroke) = if selected {
            (
                accent.gamma_multiply(0.18),
                egui::Stroke::new(1.5_f32, accent),
            )
        } else {
            (palette.card, egui::Stroke::new(1.0_f32, palette.border))
        };
        let (dot, dot_color, dot_hint) = if available {
            (ICON_AVAILABLE, palette.success, tr("この Mac で使用可能"))
        } else {
            (
                ICON_UNAVAILABLE,
                palette.accent_soft,
                tr("未準備（設定で確認）"),
            )
        };
        launch_menu::wrap_before_choice_chip(ui, title, Some(dot));
        let response = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .id_salt(("agent-choice", agent))
                    .sense(egui::Sense::click()),
                |ui| {
                    ui.style_mut().interaction.selectable_labels = false;
                    egui::Frame::new()
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                agent_icon(ui, agent, 16.0);
                                ui.label(RichText::new(title).strong());
                                ui.label(RichText::new(dot).size(12.0).color(dot_color));
                            });
                        });
                },
            )
            .response
            .on_hover_text(dot_hint)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            self.select_agent(agent);
        }
    }

    /// The mode, the reasoning effort, and the switches the chosen CLI accepts.
    ///
    /// Change 012 removed a launch-option editor that nothing could reach, and
    /// was right to: a control nobody can open is a second answer to every
    /// question about where a launch is configured. What it left behind was the
    /// other half — `agent_mode_input`, `agent_effort_input`, and
    /// `agent_flag_inputs` stayed as state, `build_agent_launch_command` kept
    /// reading them, and the danger warning below kept asking a question about
    /// three fields nothing could fill. So the tables were complete, validated
    /// and tested, and the only way to ask this application for an unguarded
    /// run was to type one into 起動コマンド, where nothing asked anything.
    ///
    /// Every value here comes out of `src/agents.rs`. This function writes no
    /// flag and no mode of its own, which is what keeps a CLI's rename to one
    /// edit in one table.
    pub(crate) fn ui_launch_options(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        // `&'static` every one of them, so nothing here borrows `self` and the
        // closures below are free to take it mutably.
        let modes = agent_mode_options(&self.selected_agent);
        let efforts = agent_effort_options(&self.selected_agent);
        let switches = agent_flag_options(&self.selected_agent);
        let mode_label = agent_mode_label(&self.selected_agent);
        if !modes.is_empty() {
            ui.horizontal(|ui| {
                // The CLI's own word for the setting. "モード" over Codex's
                // sandbox picker would leave a person guessing which of its two
                // approval-shaped settings they were looking at.
                ui.label(mode_label);
                // Through a local and then a setter, rather than straight into
                // the field: a mode can invalidate a switch that was ticked
                // while there was no mode, and a `selectable_value` writing the
                // field directly leaves that switch on, greyed out so it cannot
                // be unticked, and the launch button enabled over a combination
                // the CLI will refuse.
                let mut chosen = self.agent_mode_input.clone();
                egui::ComboBox::from_id_salt("launch-mode")
                    .selected_text(if chosen.is_empty() {
                        tr("既定（CLI に任せる）")
                    } else {
                        &chosen
                    })
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut chosen, String::new(), tr("既定（CLI に任せる）"));
                        for mode in modes {
                            ui.selectable_value(&mut chosen, (*mode).to_owned(), *mode);
                        }
                    });
                if chosen != self.agent_mode_input {
                    self.set_launch_mode(chosen);
                }
                if is_dangerous_agent_mode(&self.agent_mode_input) {
                    ui.label(RichText::new(tr("危険")).small().color(palette.accent_soft));
                }
            });
        }
        if !efforts.is_empty() {
            ui.horizontal(|ui| {
                // Straight into the field, unlike the mode above. Effort carries
                // no exclusivity with any switch and no CLI treats it as
                // dangerous, so there is nothing for a setter to withdraw. The
                // next valued option added here should check that of itself
                // rather than copy whichever neighbour it sits beside.
                ui.label(tr("推論の深さ"));
                let mut effort_chosen = self.agent_effort_input.clone();
                egui::ComboBox::from_id_salt("launch-effort")
                    .selected_text(if effort_chosen.is_empty() {
                        tr("既定（CLI に任せる）")
                    } else {
                        &effort_chosen
                    })
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut effort_chosen,
                            String::new(),
                            tr("既定（CLI に任せる）"),
                        );
                        for effort in efforts {
                            ui.selectable_value(&mut effort_chosen, (*effort).to_owned(), *effort);
                        }
                    });
                if effort_chosen != self.agent_effort_input {
                    self.agent_effort_input = effort_chosen;
                    self.persist_recent_agent_settings();
                }
            });
        }
        for flag in switches {
            let mut on = self.agent_flag_inputs.iter().any(|id| id == flag.id);
            // The CLI refuses this switch beside its mode flag, so it is not
            // offered while a mode is set. Refusing here rather than at launch
            // is the difference between a disabled checkbox and a window that
            // opens, prints a usage error, and dies with a session record
            // already written.
            let blocked_by_mode = flag.conflicts_with_mode && !self.agent_mode_input.is_empty();
            let label = if flag.dangerous {
                RichText::new(tf!("{p0}（危険）", p0 = tr(flag.label))).color(palette.accent_soft)
            } else {
                RichText::new(tr(flag.label))
            };
            let mut response =
                ui.add_enabled(!blocked_by_mode, egui::Checkbox::new(&mut on, label));
            response = response.on_hover_text(tr(flag.detail));
            if blocked_by_mode {
                response.on_disabled_hover_text(tf!(
                    "「{label}」は{p1}の指定と同時に使えません。",
                    label = tr(flag.label),
                    p1 = mode_label
                ));
                continue;
            }
            if response.changed() {
                self.toggle_launch_flag(flag, on);
            }
        }
    }

    /// Choose the mode, dropping whatever the mode has just invalidated.
    ///
    /// The mirror of `toggle_launch_flag`: a switch marked `conflicts_with_mode`
    /// is offered only while there is no mode, so setting one has to clear it.
    /// Without this the checkbox stayed ticked and disabled — unreachable to
    /// untick — while the launch button stayed enabled over a pair the CLI
    /// refuses, and the only refusal came from `resolve_agent_flags` after the
    /// click. A screen that offers a launch it will always reject is worse than
    /// one that never offered it.
    pub(crate) fn set_launch_mode(&mut self, mode: String) {
        let agent = self.selected_agent.clone();
        if !mode.is_empty() {
            self.agent_flag_inputs
                .retain(|id| agent_flag(&agent, id).is_some_and(|flag| !flag.conflicts_with_mode));
        }
        self.agent_mode_input = mode;
        self.persist_recent_agent_settings();
        // Consent was given for the combination that was on screen when it was
        // given. This is now a different one.
        self.acknowledged_launch = None;
    }

    /// Turn one switch on or off, keeping the CLI's own exclusivity.
    ///
    /// A named method rather than eight lines inside the loop above, because
    /// the rule it keeps — at most one switch per group, because the CLI takes
    /// at most one — is the thing worth a test, and a test that re-derives it
    /// from `group` is a second copy of the rule rather than a check on the
    /// first (lesson 005).
    pub(crate) fn toggle_launch_flag(&mut self, flag: &AgentFlag, on: bool) {
        let agent = self.selected_agent.clone();
        // An id this agent's catalogue does not know is the one input
        // `resolve_agent_flags` refuses outright, so it never survives a change
        // here: the postcondition of this method is a set that resolver accepts.
        self.agent_flag_inputs
            .retain(|id| agent_flag(&agent, id).is_some());
        if on {
            if !flag.group.is_empty() {
                self.agent_flag_inputs.retain(|id| {
                    agent_flag(&agent, id).is_some_and(|other| other.group != flag.group)
                });
            }
            if !self.agent_flag_inputs.iter().any(|id| id == flag.id) {
                self.agent_flag_inputs.push(flag.id.to_owned());
            }
        } else {
            self.agent_flag_inputs.retain(|id| id != flag.id);
        }
        self.persist_recent_agent_settings();
        // Consent was given for the combination that was on screen when it was
        // given. This is now a different one.
        self.acknowledged_launch = None;
    }

    /// What the project looks like: its sessions, its uncommitted changes, and
    /// its worktrees. The counts come from the caches the 変更 and worktree
    /// tabs fill in the background; the first visit asks for them.
    pub(crate) fn ui_overview(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        if !self.git_changes_cache.contains_key(&project.id) {
            self.request_git_changes(project);
        }
        if !self.worktree_cache.contains_key(&project.id) {
            self.request_worktrees(project);
        }
        let session_count = self
            .store
            .sessions
            .iter()
            .filter(|session| session.project_id == project.id)
            .count();
        let changes = match self.git_changes_cache.get(&project.id) {
            Some(Ok(snapshot)) => snapshot.files.len().to_string(),
            _ => "—".to_owned(),
        };
        let worktrees = match self.worktree_cache.get(&project.id) {
            Some(Ok(worktrees)) => worktrees.len().to_string(),
            _ => "—".to_owned(),
        };
        ui.add_space(SPACE_MD);
        ui.columns(3, |columns| {
            overview_tile(
                &mut columns[0],
                palette,
                tr("セッション"),
                &session_count.to_string(),
            );
            overview_tile(&mut columns[1], palette, tr("未コミットの変更"), &changes);
            overview_tile(&mut columns[2], palette, "worktree", &worktrees);
        });
        ui.add_space(SPACE_MD);
        if icon_text_button(ui, ICON_ADD, tr("新しいセッション")).clicked() {
            self.open_project_session_setup(project.id);
        }
        ui.add_space(SPACE_LG);
        ui.label(
            RichText::new(tr("このプロジェクトのセッション"))
                .size(15.0)
                .strong()
                .color(palette.text_strong),
        );
        ui.add_space(SPACE_SM);
        let mut sessions: Vec<&Session> = self
            .store
            .sessions
            .iter()
            .filter(|session| session.project_id == project.id)
            .collect();
        sessions.sort_by_key(|session| std::cmp::Reverse(session.created_at));
        let sessions: Vec<Session> = sessions.into_iter().take(8).cloned().collect();
        if sessions.is_empty() {
            ui.label(RichText::new(tr("セッションはまだありません。")).weak());
        }
        for session in &sessions {
            self.home_session_row(ui, session, "project");
        }
    }

    /// The launch sheet's body: agent, request, where to work, and the folded
    /// detail. The footer — notices, the acknowledgement, the launch button —
    /// is `ui_launch_footer`, outside the sheet's scroll area.
    ///
    /// Returns whether the terminal choice was pressed: it starts a plain
    /// terminal at once, as the footer's 「ターミナルだけ開く」 does.
    pub(crate) fn ui_launch_form(&mut self, ui: &mut egui::Ui, project: &Project) -> bool {
        let palette = self.store.theme.palette();
        ui.label(
            RichText::new(tr("エージェント"))
                .strong()
                .color(palette.text_strong),
        );
        let mut terminal_only = false;
        ui.horizontal_wrapped(|ui| {
            // The same list a tab strip's + draws, so the two cannot differ.
            for choice in launch_menu::WORKSPACE_LAUNCH_CHOICES {
                if choice == "terminal" {
                    terminal_only = self.ui_terminal_choice(ui, project);
                } else {
                    self.ui_agent_choice(ui, choice);
                }
            }
            if secondary_button(ui, tr("別のコマンドを使う")).clicked() {
                self.select_agent("custom");
            }
        });
        if self.launch_sheet_is_git {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(
                        &mut self.arena_mode_enabled,
                        tr("複数エージェントで並走（別 worktree で比較）"),
                    )
                    .changed()
                    && self.arena_mode_enabled
                    && self.arena_agents.len() < 2
                {
                    self.arena_agents = [
                        CliProvider::Claude,
                        CliProvider::Codex,
                        CliProvider::Gemini,
                        CliProvider::OpenCode,
                        CliProvider::Grok,
                    ]
                    .into_iter()
                    .filter(|p| self.tools.agent_available(p.agent()))
                    .collect();
                }
                if self.arena_mode_enabled {
                    for provider in [
                        CliProvider::Claude,
                        CliProvider::Codex,
                        CliProvider::Gemini,
                        CliProvider::OpenCode,
                        CliProvider::Grok,
                    ] {
                        let available = self.tools.agent_available(provider.agent());
                        let mut selected = available && self.arena_agents.contains(&provider);
                        if ui
                            .add_enabled(
                                available,
                                egui::Checkbox::new(&mut selected, provider.label()),
                            )
                            .changed()
                        {
                            if selected {
                                if !self.arena_agents.contains(&provider) {
                                    self.arena_agents.push(provider);
                                }
                            } else {
                                self.arena_agents.retain(|p| *p != provider);
                            }
                        }
                    }
                }
            });
        }
        if self.selected_agent == "custom" {
            ui.horizontal(|ui| {
                ui.label(tr("起動コマンド（必須）"));
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.custom_command)
                        .hint_text(tr("例: aider --model ..."))
                        .desired_width(280.0),
                );
                if response.lost_focus() {
                    self.persist_recent_agent_settings();
                }
            });
        }
        // Which login this session runs under. Beside the agent rather
        // than under the optional detail below, because it is the same
        // question as the agent — which CLI, as whom — and because a
        // person with two logins has to answer it every time. It spent
        // one release folded into 「3. 詳しい設定（任意）」, where a
        // choice somebody had already made was invisible until they
        // opened a section labelled optional.
        //
        // Drawn only for the two CLIs that have a variable for it: an
        // account row for an agent that cannot be pointed anywhere
        // would be a choice with no effect.
        if agent_supports_accounts(&self.selected_agent) {
            let binding = self
                .resolve_project_account_binding(project.id, &self.selected_agent)
                .cloned();
            let locked = binding.as_ref().is_some_and(|b| b.locked);
            if locked {
                if let Some(bound) = binding.as_ref() {
                    self.agent_account_input = bound.account;
                }
            }
            let registered = self
                .accounts
                .for_agent(&self.selected_agent)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>();
            let first_plan = registered.iter().find(|a| a.is_plan()).map(|a| a.id);
            let first_api = registered.iter().find(|a| a.is_api()).map(|a| a.id);
            let current_account = self
                .agent_account_input
                .and_then(|id| self.accounts.get(id))
                .cloned();
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("アカウント"));
                if locked {
                    ui.label(
                        RichText::new(ICON_LOCK)
                            .size(12.5)
                            .color(palette.text_muted),
                    )
                    .on_hover_text(tr(
                        "このプロジェクト/グループはアカウントが固定されています",
                    ));
                    if let Some(acc) = current_account.as_ref() {
                        account_chip(ui, palette, acc, false);
                    } else {
                        ui.label(RichText::new(tr("このマシン")).strong());
                    }
                    ui.label(
                        RichText::new(tr("プロジェクト設定で固定"))
                            .small()
                            .color(palette.text_faint),
                    );
                } else {
                    let chosen = current_account
                        .as_ref()
                        .map(AgentAccount::menu_label)
                        .unwrap_or_else(|| tr("このマシン").to_owned());
                    egui::ComboBox::from_id_salt("launch-account")
                        .selected_text(chosen)
                        .width(210.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.agent_account_input,
                                None,
                                tr("このマシン"),
                            );
                            for account in &registered {
                                ui.selectable_value(
                                    &mut self.agent_account_input,
                                    Some(account.id),
                                    account.menu_label(),
                                );
                            }
                        });
                    if let Some(acc) = current_account.as_ref() {
                        account_chip(ui, palette, acc, true);
                    }
                    // Quick Plan / API mode switcher when the user has registered
                    // Plan and/or API profiles for this CLI.
                    if first_plan.is_some() && first_api.is_some() {
                        let is_api_selected =
                            current_account.as_ref().is_some_and(AgentAccount::is_api);
                        if ui
                            .selectable_label(!is_api_selected, tr("プラン"))
                            .clicked()
                            && is_api_selected
                        {
                            self.agent_account_input = first_plan;
                        }
                        if ui.selectable_label(is_api_selected, "API").clicked() && !is_api_selected
                        {
                            self.agent_account_input = first_api;
                        }
                    } else if registered.is_empty() {
                        ui.label(RichText::new(tr("「設定」で追加できます")).small().weak());
                    }
                }
            });
        }
        ui.add_space(SPACE_MD);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("依頼（任意）"))
                    .strong()
                    .color(palette.text_strong),
            );
            ui.menu_button(tr("テンプレートを挿入"), |ui| {
                let mut chosen = None;
                for t in self.cached_prompt_templates_for(Some(&project.path)) {
                    if ui.button(&t.title).clicked() {
                        chosen = Some(t.content.clone());
                        ui.close();
                    }
                }
                if let Some(content) = chosen {
                    if self.goal_input.is_empty() {
                        self.goal_input = content;
                    } else {
                        self.goal_input = format!("{}\n\n{}", self.goal_input, content);
                    }
                }
            });
            if self.tools.gh && ui.button(tr("GitHub Issue から取得…")).clicked() {
                self.fetch_github_issues(project);
            }
            ui.menu_button(tr("@ コンテキストを挿入"), |ui| {
                let candidates = self.project_context_mentions(project, "");
                let mut picked = None;
                for item in &candidates {
                    if ui
                        .button(format!("{}  ({})", item.label, item.detail))
                        .clicked()
                    {
                        picked = Some(item.token.clone());
                        ui.close();
                    }
                }
                if let Some(token) = picked {
                    let at = active_at_mention_query(&self.goal_input)
                        .map(|(idx, _)| idx)
                        .unwrap_or(self.goal_input.len());
                    self.goal_input = apply_context_mention(&self.goal_input, at, &token);
                }
            });
        });
        if let Some(issues) = self.cached_github_issues.get(&project.id) {
            if !issues.is_empty() {
                egui::CollapsingHeader::new(tf!("GitHub Issues ({count})", count = issues.len()))
                    .id_salt("launch-github-issues")
                    .default_open(false)
                    .show(ui, |ui| {
                        for issue in issues.iter().take(10) {
                            ui.horizontal(|ui| {
                                ui.monospace(format!("#{}", issue.number));
                                if ui.button(&issue.title).clicked() {
                                    self.session_name_input = format!("issue-{}", issue.number);
                                    self.goal_input = format!(
                                        "Fix #{}: {}\n\n{}",
                                        issue.number, issue.title, issue.body
                                    );
                                }
                            });
                        }
                    });
            }
        }
        let goal = ui.add(
            egui::TextEdit::multiline(&mut self.goal_input)
                .id_salt("launch-goal")
                .hint_text(tr(
                    "例: ログイン画面の不具合を調査して修正して。関連するテストも実行して。",
                ))
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        // Opening the sheet moves the keyboard here, away from a terminal
        // pane that forwards every key it holds focus for.
        if self.launch_sheet_needs_focus {
            goal.request_focus();
            self.launch_sheet_needs_focus = false;
        }
        if let Some((at_idx, query)) = active_at_mention_query(&self.goal_input) {
            let query_owned = query.to_owned();
            let suggestions = self.project_context_mentions(project, &query_owned);
            if !suggestions.is_empty() {
                let mut picked = None;
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("コンテキスト候補:")).small().weak());
                    for item in &suggestions {
                        if ui.button(&item.label).on_hover_text(&item.detail).clicked() {
                            picked = Some(item.token.clone());
                        }
                    }
                });
                if let Some(token) = picked {
                    self.goal_input = apply_context_mention(&self.goal_input, at_idx, &token);
                }
            }
        }
        ui.add_space(SPACE_MD);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("作業場所"))
                    .strong()
                    .color(palette.text_strong),
            );
            let worktree_active = !self.session_path_input.trim().is_empty();
            let target_path = if worktree_active {
                PathBuf::from(self.session_path_input.trim())
            } else {
                project.path.clone()
            };
            let folder_chip = if worktree_active {
                // From the worktree tab's cache, never from `git`: this row is
                // drawn every frame the sheet is open, and a child process here
                // would block the window on every keystroke typed into it.
                let branch = self
                    .worktree_cache
                    .get(&project.id)
                    .and_then(|worktrees| worktrees.as_ref().ok())
                    .and_then(|worktrees| {
                        worktrees
                            .iter()
                            .find(|worktree| worktree.path == target_path)
                            .and_then(|worktree| worktree.branch.clone())
                    })
                    .unwrap_or_default();
                if branch.is_empty() {
                    "worktree".to_owned()
                } else {
                    tf!("ワークツリー: {branch}", branch = branch)
                }
            } else {
                tr("プロジェクト直下").to_owned()
            };
            ui.label(RichText::new(folder_chip).color(palette.accent_text));
            if worktree_active && secondary_button(ui, tr("プロジェクト直下に戻す")).clicked()
            {
                self.session_path_input.clear();
                self.session_path_project = None;
            }
            if small_icon_button(
                ui,
                palette,
                ICON_OPEN_EXTERNAL,
                tr("作業フォルダを Finder で表示"),
            )
            .clicked()
            {
                let reveal_target = target_path.clone();
                self.request_system_action(tr("Finder で表示"), move || {
                    reveal_path(&reveal_target)
                });
            }
        });
        ui.add_space(SPACE_SM);
        egui::CollapsingHeader::new(self.launch_detail_title())
            .id_salt("launch-detail")
            .default_open(false)
            .show(ui, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(tr("セッション名（任意）"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.session_name_input)
                            .hint_text(tr("例: ログイン不具合の修正"))
                            .desired_width(240.0),
                    );
                });
                if agent_accepts_model(&self.selected_agent) {
                    ui.horizontal(|ui| {
                        ui.label(tr("モデル（任意）"));
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut self.agent_model_input)
                                .hint_text(tr("既定のモデルを使う"))
                                .desired_width(170.0),
                        );
                        if response.lost_focus() {
                            self.persist_recent_agent_settings();
                        }
                    });
                }
                self.ui_launch_options(ui, palette);
                if self.selected_agent != "custom" {
                    ui.horizontal(|ui| {
                        ui.label(tr("追加の引数（任意）"));
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut self.agent_extra_args_input)
                                .char_limit(LAUNCH_EXTRA_ARGS_MAX_CHARS)
                                .hint_text(tr("例: --add-dir=../shared --verbose"))
                                .desired_width(280.0),
                        );
                        if response.lost_focus() {
                            self.persist_recent_agent_settings();
                        }
                    });
                    ui.label(
                        RichText::new(tr(
                            "チェックした項目の後ろに付けて起動します。値は --name=value の形で書きます。",
                        ))
                        .small()
                        .weak(),
                    );
                    ui.horizontal(|ui| {
                        ui.label(tr("再開する会話 ID（任意）"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.resume_conversation_input)
                                .hint_text(tr("空なら新しい会話を始めます"))
                                .desired_width(280.0),
                        );
                    });
                }
                let dependency_choices = self
                    .store
                    .sessions
                    .iter()
                    .filter(|session| {
                        session.project_id == project.id
                            && !matches!(
                                session.status,
                                SessionStatus::Failed
                                    | SessionStatus::Cancelled
                                    | SessionStatus::Lost
                            )
                            && !self.cancellation_pending(session.id)
                    })
                    .map(|session| {
                        // The same word the sidebar says for this session.
                        let label = format!(
                            "{} ({})",
                            session_title(session),
                            self.status_view(session).label
                        );
                        (session.id, label)
                    })
                    .collect::<Vec<_>>();
                ui.horizontal(|ui| {
                    ui.label(tr("ほかのセッションの後に開始"));
                    let selected_label = self
                        .depends_on_input
                        .and_then(|id| dependency_choices.iter().find(|(choice, _)| *choice == id))
                        .map(|(_, label)| label.clone())
                        .unwrap_or_else(|| tr("すぐ開始する（既定）").into());
                    egui::ComboBox::from_id_salt("depends-on")
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.depends_on_input,
                                None,
                                tr("すぐ開始する（既定）"),
                            );
                            for (session_id, label) in &dependency_choices {
                                ui.selectable_value(
                                    &mut self.depends_on_input,
                                    Some(*session_id),
                                    label.as_str(),
                                );
                            }
                        });
                });
            });
        terminal_only
    }

    /// Under the sheet's scroll area: what the launch will do, what stops it,
    /// and the two ways to start. Returns (launch, terminal only).
    fn ui_launch_footer(&mut self, ui: &mut egui::Ui, project: &Project) -> (bool, bool) {
        let palette = self.store.theme.palette();
        let worktree_mutation_running = self.worktree_mutation_running(project.id);
        // A refusal from `launch_session` is set as the notice, which the
        // central panel draws under the scrim. Repeated here, where it is read.
        // Brief success toasts belong in the corner overlay alone.
        if !notice_is_brief(&self.notice, &self.brief_notice) {
            if let Some(notice) = &self.notice {
                ui.label(
                    RichText::new(notice.as_str())
                        .small()
                        .color(palette.accent_soft),
                );
            }
        }
        let dangerous_mode = launch_needs_acknowledgement(
            &self.selected_agent,
            &self.agent_mode_input,
            &self.agent_flag_inputs,
            &self.custom_command,
            &self.agent_extra_args_input,
        );
        ui.label(RichText::new(tr("選んだ AI は外部ツールとして実行され、プロジェクトの内容を提供元へ送信することがあります。")).small().weak());
        if agent_requires_visible_terminal(&self.selected_agent) {
            ui.label(
                RichText::new(tr("Claude Code は起動後にアプリ内ターミナルで開きます。"))
                    .small()
                    .weak(),
            );
        }
        if dangerous_mode {
            ui.label(
                RichText::new(tr(
                    "警告: 確認もサンドボックスもなしに、プロジェクトの外（書類・ダウンロード・デスクトップなど）のファイルも読み書きできます。",
                ))
                .small()
                .color(palette.accent_soft),
            );
            let mut acknowledged = self.launch_acknowledged();
            if ui
                .checkbox(&mut acknowledged, tr("理解したうえで起動する"))
                .changed()
            {
                self.set_launch_acknowledged(acknowledged);
            }
        }
        // Change 138: the next sheet opens on the pin, whatever this one does.
        let mut pinned = self.recent_agent_settings.pinned.is_some();
        if ui.checkbox(&mut pinned, tr("この設定を毎回使う")).changed() {
            if pinned {
                self.pin_launch_settings();
            } else {
                self.unpin_launch_settings();
            }
        }
        if pinned && !self.launch_matches_pin() {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(tr(
                        "固定した設定から変更しています。次回は固定した設定で開きます。",
                    ))
                    .small()
                    .weak(),
                );
                if secondary_button(ui, tr("今の設定で固定し直す")).clicked() {
                    self.pin_launch_settings();
                }
            });
        }
        let launch_ready = self.launch_ready(project);
        if !launch_ready {
            let agent_ready = self.tools.agent_available(&self.selected_agent);
            let custom_command_ready =
                self.selected_agent != "custom" || !self.custom_command.trim().is_empty();
            let input_error = self.launch_input_error();
            let reason = if !custom_command_ready {
                tr("起動コマンドを入力してください")
            } else if let Some(error) = &input_error {
                error.as_str()
            } else if !self.tools.tmux {
                tr("tmux が必要です")
            } else if !agent_ready {
                tr("選んだ AI が見つかりません")
            } else if worktree_mutation_running {
                tr("worktree 操作の完了待ち")
            } else {
                tr("上の確認にチェックを入れてください")
            };
            ui.label(RichText::new(reason).small().color(palette.accent_soft));
            if (!self.tools.tmux || !agent_ready)
                && icon_text_button(ui, ICON_SETTINGS, tr("設定を開く")).clicked()
            {
                self.open_settings(SettingsSection::Agents);
                self.launch_sheet_open = false;
            }
        }
        if !self.launch_sheet_is_git {
            ui.label(
                RichText::new(tr(
                    "Git リポジトリではありません。AI の起動とファイル閲覧は使えます。",
                ))
                .small()
                .color(palette.accent_soft),
            );
        }
        if worktree_mutation_running {
            ui.label(
                RichText::new(tr("worktree 操作中です。完了後に起動できます。"))
                    .small()
                    .color(palette.accent_soft),
            );
        }
        ui.add_space(SPACE_SM);
        let mut launch = false;
        let mut terminal_only = false;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(self.tools.tmux && !worktree_mutation_running, |ui| {
                if secondary_button(ui, tr("ターミナルだけ開く")).clicked() {
                    terminal_only = true;
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = tf!(
                    "{p0} を起動  ⌘↩",
                    p0 = agent_choice_copy(&self.selected_agent).0
                );
                ui.add_enabled_ui(launch_ready, |ui| {
                    if primary_button(ui, palette, ICON_START, &label).clicked() {
                        launch = true;
                    }
                });
            });
        });
        (launch, terminal_only)
    }

    /// The launch sheet (change 092): the form over whatever page is showing,
    /// so starting a session never navigates away. Closed by ✕ or Esc; ⌘↩
    /// presses its button. Drawn before the launch-progress modal, which a
    /// launch hands over to.
    pub(crate) fn ui_launch_sheet(&mut self, ctx: &egui::Context) {
        if !self.launch_sheet_shows() {
            return;
        }
        // No project: the sheet asks for a folder (change 294). One that has
        // lost its project while projects remain closes, as before.
        let project = self.selected_project().cloned();
        if project.is_none() && registered_projects(&self.store.projects).next().is_some() {
            self.launch_sheet_open = false;
            return;
        }
        let palette = self.store.theme.palette();
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("launch-sheet-scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                // Takes the click and does nothing: a stray click must not
                // throw away a request somebody was typing.
                let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(rect, 0.0, palette.scrim);
            });
        // An open project list takes Esc for itself (change 294).
        if !self.command_palette_open
            && !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.launch_sheet_open = false;
            return;
        }
        let command_enter = !self.command_palette_open
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        let sessions_before = self.store.sessions.len();
        let mut close = false;
        let mut pick = None;
        let mut choose_folder = false;
        let mut launch = command_enter
            && project
                .as_ref()
                .is_some_and(|project| self.launch_ready(project));
        let mut terminal_only = false;
        const WIDTH: f32 = 560.0;
        egui::Area::new(egui::Id::unique("launch-sheet"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(
                screen.center().x - WIDTH / 2.0 - 18.0,
                screen.top() + screen.height() * 0.1,
            ))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.raised)
                    .stroke(egui::Stroke::new(1.0_f32, palette.border))
                    .corner_radius(egui::CornerRadius::same(RADIUS_WINDOW))
                    .inner_margin(egui::Margin::same(18))
                    .shadow(ui.style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.set_width(WIDTH);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr("新しいセッション"))
                                    .size(16.0)
                                    .strong()
                                    .color(palette.text_strong),
                            );
                            if let Some(project) = &project {
                                pick = self.ui_launch_sheet_project_picker(ui, project);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if small_icon_button(ui, palette, ICON_CLOSE, tr("閉じる"))
                                        .clicked()
                                    {
                                        close = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(SPACE_SM);
                        let Some(project) = &project else {
                            choose_folder = self.ui_launch_sheet_without_project(ui, palette);
                            return;
                        };
                        terminal_only = egui::ScrollArea::vertical()
                            .id_salt("launch-sheet-body")
                            .max_height((screen.height() * 0.8 - 200.0).max(160.0))
                            .auto_shrink([false, true])
                            .show(ui, |ui| self.ui_launch_form(ui, project))
                            .inner;
                        ui.separator();
                        let (pressed, empty) = self.ui_launch_footer(ui, project);
                        launch |= pressed;
                        terminal_only = empty || terminal_only;
                    });
            });
        if close {
            self.launch_sheet_open = false;
            return;
        }
        if let Some(pick) = pick {
            self.apply_launch_project_pick(pick);
            return;
        }
        if choose_folder {
            self.choose_launch_project_folder();
            return;
        }
        let Some(project) = project else {
            return;
        };
        // Asked again after the form drew: a click in the same frame can have
        // changed the agent or a switch since `launch` was first computed.
        if launch && self.launch_ready(&project) {
            if self.arena_mode_enabled && parallel_arena_agents(&self.arena_agents).len() >= 2 {
                self.launch_parallel_arena_sessions(&project);
            } else {
                self.launch_session();
            }
        } else if terminal_only {
            self.launch_empty_session();
        }
        // A launch that was accepted wrote a session record; a refusal wrote
        // a notice instead, and the sheet stays to show it.
        if self.store.sessions.len() > sessions_before {
            self.launch_sheet_open = false;
        }
    }

    /// Past CLI conversations, found and restored. It lived under the launch
    /// form and moved to 履歴 (change 092): starting a session and importing
    /// an old one are two jobs.
    pub(crate) fn ui_history_cli_section(&mut self, ui: &mut egui::Ui) {
        let project_id = self
            .history_project
            .or(self.selected_project)
            .filter(|id| registered_projects(&self.store.projects).any(|project| project.id == *id))
            .or_else(|| {
                registered_projects(&self.store.projects)
                    .next()
                    .map(|project| project.id)
            });
        let Some(project) = project_id
            .and_then(|id| self.store.projects.iter().find(|project| project.id == id))
            .cloned()
        else {
            return;
        };
        let projects: Vec<(Uuid, String)> = self
            .store
            .projects
            .iter()
            .map(|project| (project.id, project.name.clone()))
            .collect();
        egui::CollapsingHeader::new(tr("CLI セッション（過去の会話の検出と復元）"))
            .id_salt("history-cli")
            .default_open(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("プロジェクト"));
                    egui::ComboBox::from_id_salt("history-project")
                        .selected_text(&project.name)
                        .show_ui(ui, |ui| {
                            for (id, name) in &projects {
                                if ui.selectable_label(*id == project.id, name).clicked()
                                    && *id != project.id
                                {
                                    self.history_project = Some(*id);
                                    // A note is written for one project's
                                    // conversation; it does not follow.
                                    self.handoff_note_input.clear();
                                }
                            }
                        });
                });
                self.ui_cli_sessions(ui, &project);
            });
        ui.separator();
    }

    pub(crate) fn ui_cli_sessions(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("CLI セッション")).strong());
            ui.label(
                RichText::new(tr("Operon の外で見つかったネイティブセッション"))
                    .small()
                    .weak(),
            );
            if icon_text_button(ui, ICON_SEARCH, tr("ローカル CLI セッションを検出"))
                .on_hover_text(tr("このプロジェクトのフォルダで会話を探す"))
                .clicked()
            {
                self.scan_cli_sessions(project);
            }
        });
        let remembered_count = self
            .store
            .native_session_references
            .iter()
            .filter(|reference| reference.project_id == project.id)
            .count();
        let recent_handoffs = self
            .store
            .cli_handoffs
            .iter()
            .filter(|handoff| handoff.project_id == project.id)
            .rev()
            .take(3)
            .cloned()
            .collect::<Vec<_>>();
        if remembered_count > 0 && !self.cli_sessions.contains_key(&project.id) {
            ui.label(
                RichText::new(tf!("ローカル参照 {remembered_count} 件を保存済み。更新すると最新の履歴が優先されます。", remembered_count = remembered_count))
                .small()
                .weak(),
            );
        }
        for handoff in recent_handoffs {
            ui.label(
                RichText::new(format!(
                    "{ICON_RESTORE} {}: {} → {} · {}",
                    if handoff.full_history {
                        tr("会話全履歴を復元")
                    } else {
                        tr("Handoff バンドルで引き継ぎ")
                    },
                    handoff.source_provider.label(),
                    agent_choice_copy(&handoff.target_agent).0,
                    relative_time(handoff.created_at)
                ))
                .size(12.0)
                .color(palette.text_muted),
            );
        }
        if let Some(cli_sessions) = self.cli_sessions.get(&project.id).cloned() {
            if cli_sessions.is_empty() {
                ui.label(
                    RichText::new(tr(
                        "このプロジェクトのローカル CLI セッションは見つかりませんでした。",
                    ))
                    .weak(),
                );
            }
            if !cli_sessions.is_empty() {
                ui.label(
                    RichText::new(tf!(
                        "{ICON_RESUME} 元の CLI で再開 · {ICON_RESTORE} コンパクトな Handoff バンドルで別 CLI または新規セッションへ引き継ぎ",
                        ICON_RESTORE = ICON_RESTORE,
                        ICON_RESUME = ICON_RESUME
                    ))
                    .size(12.0)
                    .color(palette.text),
                );
                ui.add(
                    egui::TextEdit::multiline(&mut self.handoff_note_input)
                        .hint_text(tr("Handoff メモ（任意）"))
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
            }
            for cli_session in cli_sessions.into_iter().take(12) {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(cli_session.provider.label()).small().weak());
                        ui.label(
                            RichText::new(cli_session.title.as_deref().unwrap_or(&cli_session.id))
                                .strong(),
                        );
                        ui.label(
                            RichText::new(relative_time(cli_session.updated_at))
                                .small()
                                .weak(),
                        );
                        if icon_button(ui, palette, ICON_OPEN_EXTERNAL, tr("Finder で表示"))
                            .clicked()
                        {
                            let path = cli_session.path.clone();
                            self.request_system_action(tr("Finder で表示"), move || {
                                open_path(&path)
                            });
                        }
                        if is_safe_cli_session_id(&cli_session.id)
                            && icon_button(ui, palette, ICON_RESUME, tr("元の CLI で再開"))
                                .clicked()
                        {
                            self.resume_cli_session(project, &cli_session);
                        }
                    });
                    // The ID the CLI itself resumes with. A titled card used to
                    // hide it, which left the two conversations a person is
                    // choosing between looking identical — and it is the ID
                    // that the restore names back to them.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_XS;
                        ui.label(
                            RichText::new(tf!(
                                "現在の {p0} セッション ID",
                                p0 = cli_session.provider.label()
                            ))
                            .size(11.5)
                            .color(palette.text_faint),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(&cli_session.id)
                                    .size(11.5)
                                    .monospace()
                                    .color(palette.text_faint),
                            )
                            .truncate(),
                        );
                        resume_copy_button(ui, palette, cli_session.provider, &cli_session.id);
                    });
                    if let Some(branch) = &cli_session.branch {
                        ui.label(
                            RichText::new(format!("{ICON_BRANCH} {branch}"))
                                .size(12.5)
                                .color(palette.branch),
                        );
                    }
                    if let Some(message) = &cli_session.last_user_message {
                        ui.label(
                            RichText::new(tr("この会話の最後の依頼"))
                                .size(11.5)
                                .color(palette.text_faint),
                        );
                        ui.label(
                            RichText::new(truncate_chars(message, 160))
                                .size(12.5)
                                .color(palette.text),
                        );
                    }
                    let target = ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(tr("復元先"))
                                .size(12.0)
                                .color(palette.text_muted),
                        );
                        // Every card offers its own picker: the listed sessions
                        // can come from different CLIs, and one shared choice
                        // would keep flipping as their cards render.
                        let mut target = self
                            .handoff_target_inputs
                            .get(&cli_session.id)
                            .cloned()
                            .unwrap_or_else(|| {
                                default_handoff_target(cli_session.provider, &self.tools).to_owned()
                            });
                        egui::ComboBox::from_id_salt(("handoff-target", &cli_session.id))
                            .selected_text(restore_target_label(&target, cli_session.provider))
                            .show_ui(ui, |ui| {
                                // The CLI this conversation already lives in is
                                // on the list too: restoring there forks it into
                                // a second conversation of that CLI's own, which
                                // is how a person keeps a branch of the work
                                // without abandoning the one they are in.
                                for agent in FULL_HISTORY_RESTORE_TARGETS.iter().copied() {
                                    ui.selectable_value(
                                        &mut target,
                                        agent.to_owned(),
                                        restore_target_label(agent, cli_session.provider),
                                    );
                                }
                            });
                        // The picker beside it already names the destination, so
                        // the button says what happens rather than repeating it.
                        if is_safe_cli_session_id(&cli_session.id)
                            && icon_text_button(ui, ICON_RESTORE, tr("Handoff バンドルで引き継ぐ"))
                                .on_hover_text(if target == cli_session.provider.agent() {
                                    tf!(
                                        "同じ {p0} にコンパクトな Handoff バンドルで新しい会話を開始します",
                                        p0 = cli_session.provider.label()
                                    )
                                } else {
                                    tf!(
                                        "{p0} へコンパクトな Handoff バンドルで引き継ぎます",
                                        p0 = agent_choice_copy(&target).0
                                    )
                                })
                                .clicked()
                        {
                            self.handoff_cli_session(project, &cli_session, &target);
                        }
                        target
                    })
                    .inner;
                    self.ui_handoff_launch_options(ui, palette, &cli_session.id, &target);
                    self.handoff_target_inputs
                        .insert(cli_session.id.clone(), target);
                });
                ui.add_space(4.0);
            }
        } else {
            ui.label(
                RichText::new(tr(
                    "Operon の外で起動したネイティブセッションを検出します。",
                ))
                .weak(),
            );
        }
    }

    pub(crate) fn ui_git(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        // No heading: the 変更 tab already says this is the project's
        // changes (change 247). The row is the view switch and refresh.
        ui.horizontal(|ui| {
            for view in GitView::all() {
                if ui
                    .selectable_label(self.git_view == view, view.label())
                    .clicked()
                {
                    self.git_view = view;
                }
            }
            if icon_button(ui, palette, ICON_REFRESH, tr("更新")).clicked() {
                match self.git_view {
                    GitView::Changes => {
                        self.request_git_changes(project);
                        self.request_git_diff(project, self.git_selected_file.clone());
                    }
                    GitView::Diff => self.request_git_diff(project, self.git_selected_file.clone()),
                    GitView::History => self.request_git_history(project),
                }
            }
        });
        ui.separator();
        match self.git_view {
            GitView::Changes => {
                let left_width = 280.0_f32.min((ui.available_width() * 0.4).max(200.0));
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(left_width, 0.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(left_width);
                            if !self.git_changes_cache.contains_key(&project.id) {
                                self.request_git_changes(project);
                            }
                            if self
                                .background_tasks
                                .contains(&BackgroundKey::GitChanges(project.id))
                            {
                                ui.label(RichText::new(tr("Git の状態を更新しています…")).weak());
                            }
                            // Borrowed, not cloned: the list is drawn every frame. What a
                            // click changes is done after the loop (change 208).
                            match self.git_changes_cache.get(&project.id) {
                                Some(Ok(snapshot)) => {
                                    let mut toggled = None;
                                    let mut chosen = None;
                                    let mut opened = None;
                                    ui.label(RichText::new(tr("変更されたファイル")).strong());
                                    if snapshot.files.is_empty() {
                                        ui.label(
                                            RichText::new(tr("作業ツリーに変更はありません。"))
                                                .weak(),
                                        );
                                    }
                                    for file in &snapshot.files {
                                        ui.horizontal(|ui| {
                                            let mut ticked =
                                                self.git_staged_files.get(&project.id).is_some_and(
                                                    |selected| selected.contains(&file.path),
                                                );
                                            if ui
                                                .checkbox(&mut ticked, "")
                                                .on_hover_text(tr("次のコミットに含めます"))
                                                .changed()
                                            {
                                                toggled = Some((file.path.clone(), ticked));
                                            }
                                            let (mark, colour) =
                                                git_status_badge(&file.status, palette);
                                            ui.label(RichText::new(mark).size(12.0).color(colour))
                                                .on_hover_text(git_status_wording(&file.status));
                                            if ui
                                                .selectable_label(
                                                    self.git_selected_file.as_deref()
                                                        == Some(file.path.as_str()),
                                                    &file.path,
                                                )
                                                .on_hover_text(tr(
                                                    "このファイルの差分だけを表示します",
                                                ))
                                                .clicked()
                                            {
                                                chosen = Some(file.path.clone());
                                            }
                                            // Reviewing a change is usually the step before
                                            // editing it, so the file is one click from the
                                            // editor rather than a hunt through the tree.
                                            if icon_button(
                                                ui,
                                                palette,
                                                ICON_EDIT,
                                                tr("エディタで開く"),
                                            )
                                            .clicked()
                                            {
                                                opened = Some(PathBuf::from(&file.path));
                                            }
                                        });
                                    }
                                    let has_files = !snapshot.files.is_empty();
                                    if let Some((path, ticked)) = toggled {
                                        self.toggle_staged_file(project.id, &path, ticked);
                                    }
                                    if let Some(path) = chosen {
                                        self.git_selected_file = Some(path);
                                    }
                                    if let Some(path) = opened {
                                        self.open_document(project, path);
                                    }
                                    if has_files {
                                        ui.add_space(SPACE_SM);
                                        self.ui_commit_box(ui, palette, project);
                                    }
                                    ui.add_space(SPACE_SM);
                                    self.ui_push_row(ui, palette, project);
                                }
                                Some(Err(error)) => {
                                    ui.label(tf!(
                                        "Git の状態を取得できません: {error}",
                                        error = error
                                    ));
                                }
                                None => {}
                            }
                        },
                    );
                    ui.separator();
                    let right_width = ui.available_width().max(240.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(right_width, 0.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(right_width);
                            self.ui_git_diff_view(ui, project, palette);
                        },
                    );
                });
            }
            GitView::Diff => {
                self.ui_git_diff_view(ui, project, palette);
            }
            GitView::History => {
                ui.label(RichText::new(tr("最近のコミット")).strong());
                if !self.git_history_cache.contains_key(&project.id) {
                    self.request_git_history(project);
                }
                if self
                    .background_tasks
                    .contains(&BackgroundKey::GitHistory(project.id))
                {
                    ui.label(RichText::new(tr("履歴を読み込んでいます…")).weak());
                }
                match self.git_history_cache.get(&project.id).cloned() {
                    Some(Ok(history)) => code_block(ui, &history),
                    Some(Err(error)) => {
                        ui.label(tf!("Git の履歴を取得できません: {error}", error = error));
                    }
                    None => {}
                }
            }
        }
    }

    pub(crate) fn ui_git_diff_view(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        palette: &Palette,
    ) {
        let file = self.git_selected_file.clone();
        self.ensure_diff_parsed(project, file.clone());
        let key = (project.id, file.clone());
        let totals = self
            .diff_file_cache
            .get(&key)
            .map(|files| (files.len(), diff_totals(files)));
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("作業ツリーの差分")).strong());
            if let Some((count, (added, removed))) = totals {
                ui.label(
                    RichText::new(tf!("{count} ファイル", count = count))
                        .size(12.0)
                        .color(palette.text_muted),
                );
                diff_counts(ui, added, removed, palette);
            }
            if file.is_some() && ui.button(tr("すべて表示")).clicked() {
                self.git_selected_file = None;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let reviewing = self
                    .background_tasks
                    .contains(&BackgroundKey::AiDiffReview(project.id));
                if reviewing {
                    ui.add_enabled(false, egui::Button::new(tr("AIレビュー中…")));
                } else if ui.button(tr("AIレビュー")).clicked() {
                    self.request_ai_diff_review(project);
                }
            });
        });
        if let Some(review) = self.diff_ai_review.get(&project.id).cloned() {
            ui.add_space(SPACE_XS);
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr("AIコードレビュー評価"))
                            .strong()
                            .color(palette.accent),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("閉じる")).clicked() {
                            self.diff_ai_review.remove(&project.id);
                        }
                        if ui.button(tr("コピー")).clicked() {
                            ui.ctx().copy_text(review.clone());
                            self.notice =
                                Some(tr("AIレビュー結果をクリップボードにコピーしました。").into());
                        }
                    });
                });
                egui::ScrollArea::vertical()
                    .id_salt("ai_diff_review_scroll")
                    .max_height(140.0)
                    .show(ui, |ui| {
                        code_block(ui, &review);
                    });
            });
        }
        if self
            .background_tasks
            .contains(&BackgroundKey::GitDiff(project.id, file))
        {
            ui.label(RichText::new(tr("差分を読み込んでいます…")).weak());
        }
        if let Some(Err(error)) = self.git_diff_cache.get(&key) {
            ui.label(tf!("Git の差分を取得できません: {error}", error = error));
            return;
        }
        let mut hunk_action = None;
        if let Some(files) = self.diff_file_cache.get(&key) {
            // The footer takes a row when there is anything to say, so
            // the pane above it is measured with that row already spent
            // rather than being pushed off the bottom by it.
            let footer = if self.diff_annotations.count(project.id) > 0 {
                34.0
            } else {
                0.0
            };
            let height = (ui.available_height() - 6.0 - footer).max(160.0);
            if diff_pane_with_actions(
                ui,
                files,
                &mut self.collapsed_diff_files,
                palette,
                height,
                project.id,
                &mut self.diff_annotations,
                &mut hunk_action,
            ) {
                self.diff_comments_dirty = true;
            }
        }
        if let Some(action) = hunk_action {
            self.apply_diff_hunk_action(project, &key, action);
        }
        self.ui_diff_comment_footer(ui, palette, project.id);
    }

    pub(crate) fn ui_worktrees(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        let mutation_running = self.worktree_mutation_running(project.id);
        ui.horizontal(|ui| {
            if icon_button(ui, palette, ICON_REFRESH, tr("更新")).clicked() {
                self.request_worktrees(project);
            }
        });
        ui.label(tr(
            "別ブランチの作業フォルダで、複数のセッションを並行できます。",
        ));
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.worktree_branch_input)
                    .hint_text(tr("新しいブランチ名（例: feature/my-change）"))
                    .desired_width(340.0),
            );
            if ui
                .add_enabled(
                    !mutation_running,
                    egui::Button::new(tf!("{ICON_ADD} worktree を作成", ICON_ADD = ICON_ADD)),
                )
                .on_disabled_hover_text(tr("worktree 操作の完了待ち"))
                .clicked()
            {
                self.create_worktree();
            }
        });
        ui.label(
            RichText::new(tr(
                "作成した worktree が次のセッションの作業フォルダになります。",
            ))
            .small()
            .weak(),
        );
        ui.add_space(10.0);
        if !self.worktree_cache.contains_key(&project.id) {
            self.request_worktrees(project);
        }
        if self
            .background_tasks
            .contains(&BackgroundKey::Worktrees(project.id))
        {
            ui.label(RichText::new(tr("worktree を読み込んでいます…")).weak());
        }
        match self.worktree_cache.get(&project.id).cloned() {
            Some(Ok(worktrees)) => {
                for worktree in worktrees {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(if worktree.is_main {
                                tf!(
                                    "{ICON_TREE_MAIN} メインの worktree",
                                    ICON_TREE_MAIN = ICON_TREE_MAIN
                                )
                            } else {
                                tf!(
                                    "{ICON_TREE_EXTRA} 追加の worktree",
                                    ICON_TREE_EXTRA = ICON_TREE_EXTRA
                                )
                            });
                            ui.label(
                                RichText::new(format!(
                                    "{ICON_BRANCH} {}",
                                    worktree
                                        .branch
                                        .as_deref()
                                        .unwrap_or(tr("detached HEAD（ブランチ未設定）"))
                                ))
                                .strong()
                                .size(13.5)
                                .color(palette.branch),
                            );
                            if icon_text_button(ui, ICON_ADD, tr("この場所で新規セッション"))
                                .clicked()
                            {
                                // The project first: selecting a different one
                                // clears the chosen path.
                                self.open_project_session_setup(project.id);
                                if worktree.is_main {
                                    self.session_path_input.clear();
                                    self.session_path_project = None;
                                } else {
                                    self.session_path_input = worktree.path.display().to_string();
                                    self.session_path_project = Some(project.id);
                                }
                            }
                            if icon_button(ui, palette, ICON_OPEN_EXTERNAL, tr("Finder で表示"))
                                .clicked()
                            {
                                let path = worktree.path.clone();
                                self.request_system_action(tr("Finder で表示"), move || {
                                    reveal_path(&path)
                                });
                            }
                            ui.menu_button(tr("エディタで開く"), |ui| {
                                for ide in ExternalIde::ALL {
                                    if ui.button(ide.label()).clicked() {
                                        self.open_in_external_ide_action(&worktree.path, ide, None);
                                        ui.close();
                                    }
                                }
                            });
                            if !worktree.is_main {
                                if let Some(ref branch) = worktree.branch {
                                    if ui.button(tr("main にマージ…")).clicked() {
                                        self.pending_land_worktree = Some((
                                            project.id,
                                            worktree.path.clone(),
                                            branch.clone(),
                                        ));
                                    }
                                }
                                if ui.button(tr("削除…")).clicked() {
                                    self.pending_worktree_removal = Some(worktree.path.clone());
                                }
                            }
                        });
                        ui.monospace(worktree.path.display().to_string());
                    });
                    ui.add_space(6.0);
                }
            }
            Some(Err(error)) => {
                ui.label(tf!("worktree を取得できません: {error}", error = error));
            }
            None => {}
        }
        self.ui_setup_prompt(ui, palette);
        if let Some(path) = self.pending_worktree_removal.clone() {
            ui.add_space(10.0);
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(
                    RichText::new(tr("この worktree を削除しますか？"))
                        .strong()
                        .color(palette.accent_soft),
                );
                ui.label(tr(
                    "未コミットの変更があると Git が拒否します。ブランチは残ります。",
                ));
                ui.monospace(path.display().to_string());
                ui.horizontal(|ui| {
                    if ui.button(tr("キャンセル")).clicked() {
                        self.pending_worktree_removal = None;
                    }
                    if ui
                        .button(RichText::new(tr("worktree を削除")).color(palette.danger))
                        .clicked()
                    {
                        self.remove_worktree(project, &path);
                    }
                });
            });
        }
    }

    pub(crate) fn ui_pull_requests(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("認証済み GitHub CLI 経由")).small().weak());
            if icon_button(ui, palette, ICON_REFRESH, tr("更新")).clicked() {
                self.request_pull_requests(project);
            }
        });
        if !self.tools.gh {
            ui.label(tr("GitHub CLI を利用できません。次のコマンドでインストールしてください: brew install gh"));
            return;
        }
        if !self.pull_request_cache.contains_key(&project.id) {
            self.request_pull_requests(project);
        }
        if self
            .background_tasks
            .contains(&BackgroundKey::PullRequests(project.id))
        {
            ui.label(RichText::new(tr("プルリクエストを読み込んでいます…")).weak());
        }
        match self.pull_request_cache.get(&project.id).cloned() {
            Some(Ok(pull_requests)) if pull_requests.is_empty() => {
                ui.label(RichText::new(tr("オープン中のプルリクエストはありません。")).weak());
            }
            Some(Ok(pull_requests)) => {
                for pull_request in pull_requests {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("#{}", pull_request.number)).strong());
                            ui.label(&pull_request.title);
                            if pull_request.is_draft {
                                ui.label(
                                    RichText::new(tr("下書き"))
                                        .size(12.0)
                                        .color(palette.text_muted),
                                );
                            }
                            if icon_button(ui, palette, ICON_OPEN_EXTERNAL, tr("ブラウザで開く"))
                                .clicked()
                            {
                                let url = pull_request.url.clone();
                                self.request_system_action(
                                    tr("ブラウザで開く"),
                                    move || open_url(&url),
                                );
                            }
                        });
                        let checks = summarize_checks(&pull_request.checks);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{ICON_BRANCH} {}",
                                    pull_request.head_ref_name
                                ))
                                .size(12.5)
                                .color(palette.branch),
                            );
                            ui.label(
                                RichText::new(tf!(
                                    "レビュー: {p0} · チェック: {checks}",
                                    checks = checks,
                                    p0 = review_decision_label(
                                        pull_request.review_decision.as_deref()
                                    )
                                ))
                                .size(12.5)
                                .color(palette.text),
                            );
                        });
                    });
                    ui.add_space(6.0);
                }
            }
            Some(Err(error)) => {
                ui.label(tf!(
                    "プルリクエストを読み込めませんでした: {error}",
                    error = error
                ));
            }
            None => {}
        }
    }

    /// The editor: a project tree down the left, and whatever is in the front
    /// tab on the right, shown as text, as rendered Markdown, or as its diff.
    pub(crate) fn ui_files(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        // Read the save shortcut here rather than beside the other global keys,
        // so that ⌘S only means "save" while there is something open to save.
        if ui.input_mut(|input| {
            input.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::S,
            ))
        }) {
            self.save_active_document();
        }
        if !self.file_cache.contains_key(&project.id) {
            self.request_files(project);
        }
        // The badges in the tree come from the same snapshot the Git tab reads,
        // so opening the editor is a reason to have one.
        self.refresh_editor_git_views(project);
        // On the same tick and for the same reason: an agent's write is the
        // event both of these exist to notice.
        self.watch_active_document(project);
        let height = (ui.available_height() - 6.0).max(240.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(268.0, height),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| self.ui_file_tree(ui, project, palette, height),
            );
            ui.separator();
            let width = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(width, height),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| self.ui_editor(ui, project, palette, height),
            );
        });
    }

    pub(crate) fn ui_file_tree(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        palette: &'static Palette,
        height: f32,
    ) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.file_search)
                    .hint_text(tr("ファイルを絞り込む"))
                    .desired_width(196.0),
            );
            if icon_button(
                ui,
                palette,
                ICON_REFRESH,
                tr("ファイル一覧と Git の状態を読み直す"),
            )
            .clicked()
            {
                self.request_files(project);
                self.invalidate_project_file_views(project.id);
                self.file_tree_cache = None;
            }
        });
        if self
            .background_tasks
            .contains(&BackgroundKey::Files(project.id))
            && !self.file_cache.contains_key(&project.id)
        {
            ui.label(
                RichText::new(tr("プロジェクトを読み込んでいます…"))
                    .size(12.0)
                    .color(palette.text_muted),
            );
        }
        let Some(scan) = self.file_cache.get(&project.id) else {
            return;
        };
        if let Some(warning) = file_scan_warning(scan) {
            ui.label(RichText::new(warning).size(11.5).color(palette.accent_soft));
        }
        let filter = self.file_search.to_lowercase();
        let stale = match &self.file_tree_cache {
            Some((cached, cached_filter, _)) => *cached != project.id || *cached_filter != filter,
            None => true,
        };
        if stale {
            let matching = if filter.is_empty() {
                scan.paths.clone()
            } else {
                scan.paths
                    .iter()
                    .filter(|path| path.to_string_lossy().to_lowercase().contains(&filter))
                    .cloned()
                    .collect()
            };
            self.file_tree_cache = Some((project.id, filter.clone(), build_file_tree(&matching)));
        }
        let active_doc = self.tree_highlighted_document().cloned();
        let mut row_cache = std::mem::take(&mut self.file_tree_row_cache);
        let badges = self.git_status_badge_map(project.id);
        let Some((_, _, tree)) = &self.file_tree_cache else {
            self.file_tree_row_cache = row_cache;
            return;
        };
        if tree.is_empty() {
            ui.label(
                RichText::new(if filter.is_empty() {
                    tr("読み取り可能なファイルはありません。")
                } else {
                    tr("一致するファイルはありません。")
                })
                .size(12.0)
                .color(palette.text_muted),
            );
            self.file_tree_row_cache = row_cache;
            return;
        }
        let expanded = &self.expanded_directories;
        let mut actions = Vec::new();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(height - 44.0)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                file_tree_rows_cached(
                    ui,
                    tree,
                    project.id,
                    expanded,
                    &badges,
                    // The tree shows the project, so a document rooted in a
                    // worktree highlights nothing here — it has the same
                    // relative path and is a different file.
                    active_doc.as_ref(),
                    // While a filter is on, every directory is open: a person
                    // filtering has asked to see the matches, not to go and
                    // find which folders they are in.
                    !filter.is_empty(),
                    palette,
                    &mut actions,
                    Some(&mut row_cache),
                );
            });
        self.file_tree_row_cache = row_cache;
        for action in actions {
            match action {
                FileTreeAction::Open(path) => self.open_document(project, path),
                FileTreeAction::Toggle(path) => {
                    let key = (project.id, path);
                    if !self.expanded_directories.remove(&key) {
                        self.expanded_directories.insert(key);
                    }
                }
            }
        }
    }

    pub(crate) fn ui_editor(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        palette: &'static Palette,
        height: f32,
    ) {
        if self.page != Page::Sessions {
            self.ui_editor_tabs(ui, project, palette);
        }
        let Some(document) = self.active_document.clone() else {
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(ICON_FILE)
                        .size(28.0)
                        .color(palette.text_faint),
                );
                ui.label(
                    RichText::new(tr("左のツリーからファイルを開いてください。"))
                        .color(palette.text_muted),
                );
                ui.label(
                    RichText::new(tr(
                        "Markdown はプレビュー、変更されたファイルは差分で開けます。",
                    ))
                    .size(12.0)
                    .color(palette.text_faint),
                );
            });
            return;
        };
        if document.project != project.id {
            // The tab belongs to another project. Selecting a project already
            // switches the tree; the editor follows on the next click.
            ui.label(
                RichText::new(tr("開いているファイルは別のプロジェクトのものです。"))
                    .color(palette.text_muted),
            );
            return;
        }
        let Some(index) = self.document_index(&document) else {
            return;
        };
        let path = document.path.clone();
        let markdown = is_markdown(&path);
        let is_img = is_image(&path) || self.open_documents[index].image_data.is_some();
        let loading = self
            .background_tasks
            .contains(&BackgroundKey::FileOpen(document.clone()));
        let saving = self
            .background_tasks
            .contains(&BackgroundKey::FileSave(document.clone()));
        let modified = self.open_documents[index].modified();
        let read_only = self.open_documents[index].read_only.clone();
        let save_error = self.open_documents[index].save_error.clone();
        let external_change = self.open_documents[index].external_change;
        let viewer = self.open_documents[index].viewer.clone();

        // An image document is rendered visually in Preview mode and cannot be edited.
        if is_img && self.editor_view != EditorView::Preview {
            self.editor_view = EditorView::Preview;
        }
        // A Markdown tab opens in Preview before its size is known. Past the
        // editable ceiling it is read as source: the rendered view lays out
        // every block on every frame.
        if viewer.is_some() && self.editor_view == EditorView::Preview {
            self.editor_view = EditorView::Edit;
        }

        // The diff is read from the project's working tree, and its cache is
        // keyed by the project and the relative path. A document rooted in a
        // worktree has the same relative path as the project's own copy and
        // different contents, so a diff drawn for it would be the project's
        // file — usually "変更されていません" for a file the agent just wrote,
        // and with the two sharing one cache entry either way. Change 034 made
        // such a document reachable, so it is refused here rather than shown
        // wrong; threading the root through would also have to re-key change
        // 020's notes, which is its own change.
        let project_rooted = self.document_may_have_a_diff(index);
        if !project_rooted && matches!(self.editor_view, EditorView::Diff | EditorView::Annotate) {
            self.editor_view = EditorView::Edit;
        }
        ui.horizontal(|ui| {
            for view in [
                EditorView::Edit,
                EditorView::Preview,
                EditorView::Diff,
                EditorView::Annotate,
            ] {
                // A file that is not Markdown and not an image has nothing to preview: the
                // rendered form and the source would be the same text.
                if view == EditorView::Preview && (viewer.is_some() || !markdown && !is_img) {
                    continue;
                }
                // An image cannot be edited as text or shown as unified text diff.
                if is_img && view != EditorView::Preview {
                    continue;
                }
                if matches!(view, EditorView::Diff | EditorView::Annotate) && !project_rooted {
                    continue;
                }
                // A file past the editable ceiling is read here, not edited, and
                // its first view says so.
                let (icon, label) = if view == EditorView::Edit && viewer.is_some() {
                    (ICON_PREVIEW, tr("表示"))
                } else {
                    (view.icon(), view.label())
                };
                if ui
                    .selectable_label(self.editor_view == view, format!("{icon}  {label}"))
                    .clicked()
                {
                    self.editor_view = view;
                    if view == EditorView::Diff {
                        self.invalidate_open_editor_diff(project.id);
                    }
                    // Selecting 注釈 or 差分 reads the file's history afresh:
                    // it may have been committed since (change 307).
                    if matches!(view, EditorView::Diff | EditorView::Annotate) {
                        self.forget_compare_data(project.id, &path.to_string_lossy());
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, palette, ICON_OPEN_EXTERNAL, tr("既定のアプリで開く")).clicked()
                {
                    let full = self.open_documents[index].absolute();
                    self.request_system_action(tr("ファイルを開く"), move || {
                        open_path(&full)
                    });
                }
                ui.menu_button(tr("外部エディタで開く"), |ui| {
                    let full = self.open_documents[index].absolute();
                    let line = self.editor_jump_line.or(self.editor_focus_line).or(Some(1));
                    for ide in ExternalIde::ALL {
                        if ui.button(ide.label()).clicked() {
                            self.open_in_external_ide_action(&full, ide, line);
                            ui.close();
                        }
                    }
                });
                if !is_img
                    && !loading
                    && read_only.is_none()
                    && ui.button(tr("エージェントに送る")).clicked()
                {
                    self.send_editor_context_to_agent(project.id, index);
                }
                if icon_button(
                    ui,
                    palette,
                    ICON_REFRESH,
                    tr("ディスクから読み直す（編集内容は破棄されます）"),
                )
                .clicked()
                {
                    self.reload_document(&document);
                    self.forget_compare_data(project.id, &path.to_string_lossy());
                    self.invalidate_open_editor_diff(project.id);
                }
                if saving {
                    ui.label(
                        RichText::new(tr("保存しています…"))
                            .size(12.0)
                            .color(palette.text_muted),
                    );
                } else if read_only.is_none()
                    && viewer.is_none()
                    && ui
                        .add_enabled(
                            modified,
                            egui::Button::new(tf!("{ICON_SAVE}  保存", ICON_SAVE = ICON_SAVE)),
                        )
                        .on_hover_text("⌘S")
                        .clicked()
                {
                    self.save_active_document();
                }
            });
        });
        if let Some(error) = &save_error {
            egui::Frame::group(ui.style())
                .fill(palette.diff_removed_bg)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(ICON_ATTENTION).color(palette.diff_removed));
                        ui.label(RichText::new(error).color(palette.text));
                    });
                });
        }
        // Under the view switch and above the content, in the frame the save
        // error already uses: the two are the same kind of statement about the
        // same document, and when both are true both are shown — the save
        // error first, because it is about something the person just tried.
        if external_change {
            egui::Frame::group(ui.style())
                .fill(palette.card)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(ICON_ATTENTION).color(palette.warning));
                        ui.label(
                            RichText::new(tr(
                                "このファイルはエディタの外で変更されました。保存すると、その変更を上書きします。",
                            ))
                            .color(palette.text),
                        );
                        if ui.button(tr("読み直す")).clicked() {
                            self.reload_document(&document);
                        }
                        // The diff of the working tree against the last commit,
                        // which is where the write that raised this bar is —
                        // for a document rooted at the project. For one rooted
                        // in a worktree it would be somebody else's file, so
                        // the way in is not offered at all.
                        if project_rooted && ui.button(tr("差分を見る")).clicked() {
                            self.editor_view = EditorView::Diff;
                            self.invalidate_open_editor_diff(project.id);
                        }
                    });
                });
        }
        if loading {
            ui.label(
                RichText::new(tr("読み込んでいます…"))
                    .size(12.0)
                    .color(palette.text_muted),
            );
            return;
        }
        if let Some(reason) = read_only {
            ui.add_space(12.0);
            ui.label(RichText::new(reason).color(palette.text_muted));
            return;
        }
        let remaining = (height - 84.0).max(120.0);
        match self.editor_view {
            EditorView::Edit => match viewer {
                Some(rows) => self.ui_editor_viewer(ui, index, &rows, palette, remaining),
                None => self.ui_editor_text(ui, index, palette, remaining),
            },
            EditorView::Preview => {
                if let Some(image_data) = self.open_documents[index].image_data.clone() {
                    self.ui_editor_image_preview(ui, &document, &image_data, palette, remaining);
                } else {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .max_height(remaining)
                        .show(ui, |ui| {
                            let document = self
                                .markdown_preview_cache
                                .document_for(&self.open_documents[index].buffer, palette);
                            markdown_view(ui, document, palette);
                        });
                }
            }
            EditorView::Diff => {
                self.ui_editor_diff(ui, project, &document, palette, remaining);
            }
            EditorView::Annotate => {
                self.ui_editor_annotate(ui, project, &document, palette, remaining);
            }
        }
    }

    pub(crate) fn ui_editor_image_preview(
        &mut self,
        ui: &mut egui::Ui,
        document: &DocumentId,
        image_data: &ImageDocumentData,
        palette: &Palette,
        height: f32,
    ) {
        let Some(texture) = document_image_texture(ui.ctx(), document, &image_data.bytes) else {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(tr("画像データを読み込めませんでした。"))
                        .size(13.5)
                        .color(palette.text_muted),
                );
            });
            return;
        };

        let orig_w = image_data.width as f32;
        let orig_h = image_data.height as f32;
        let avail_w = (ui.available_width() - 32.0).max(100.0);
        let avail_h = (height - 48.0).max(100.0);

        let scale = if orig_w > 0.0 && orig_h > 0.0 {
            (avail_w / orig_w).min(avail_h / orig_h).min(1.0)
        } else {
            1.0
        };
        let display_w = (orig_w * scale).max(1.0);
        let display_h = (orig_h * scale).max(1.0);

        egui::ScrollArea::both()
            .id_salt(("editor-image-preview-scroll", document))
            .auto_shrink([false, false])
            .max_height(height)
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.vertical_centered(|ui| {
                    egui::Frame::default()
                        .fill(palette.raised)
                        .stroke(egui::Stroke::new(1.0_f32, palette.border_subtle))
                        .corner_radius(egui::CornerRadius::same(RADIUS_CARD))
                        .inner_margin(egui::Margin::same(12))
                        .show(ui, |ui| {
                            ui.add(egui::Image::new((
                                texture.id(),
                                egui::vec2(display_w, display_h),
                            )));
                        });
                    ui.add_space(8.0);
                    let zoom_pct = (scale * 100.0).round() as i32;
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
            });
    }

    /// The read-only pane for a text file past `EDITOR_FILE_MAX_BYTES`.
    ///
    /// The editable pane lays out its whole buffer as one galley, which is why
    /// it has a ceiling at all. This one lays out only the rows on screen, each
    /// already highlighted by its chunk, so its cost is the viewport whatever
    /// the file's size. A long line arrives as several rows, which is what
    /// keeps a minified file readable.
    pub(crate) fn ui_editor_viewer(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        rows: &Arc<ViewerRows>,
        palette: &'static Palette,
        height: f32,
    ) {
        ui.label(
            RichText::new(tf!(
                "{p0} KiB のファイルのため、読み取り専用で表示しています。編集できるのは {p1} KiB までです。",
                p0 = self.open_documents[index].disk.len() / 1024,
                p1 = EDITOR_FILE_MAX_BYTES / 1024
            ))
            .size(12.0)
            .color(palette.text_muted),
        );
        let height = (height - 24.0).max(120.0);
        let language = editor_language(&self.open_documents[index].path);
        let cell = monospace_cell_size(ui);
        let digits = rows.lines.checked_ilog10().unwrap_or(0) as usize + 1;
        // A row is at most `VIEWER_ROW_MAX_CHARS` characters, and a CJK one is
        // two cells wide: the width the widest row could need, so the sideways
        // scroll does not change length as rows come and go.
        let width = cell.x * (digits + 1 + rows.widest * 2) as f32;
        let text = &self.open_documents[index].disk;
        // Spent by this frame, as in the editable pane.
        let jump_line = self.editor_jump_line.take();
        if let Some(line) = jump_line {
            self.editor_focus_line = Some(line);
        }
        let jump = jump_line
            .map(|line| (rows.row_of_line(text, line) as f32 * cell.y - height / 3.0).max(0.0));
        let cache = &mut self.editor_text_layout_cache.viewer;
        egui::Frame::new()
            .fill(palette.inset)
            .stroke(egui::Stroke::new(1.0_f32, palette.border_subtle))
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                // Rows sit directly on one another; `show_rows` counts this
                // spacing into every row's height.
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut area = egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .max_height(height);
                if let Some(offset) = jump {
                    area = area.vertical_scroll_offset(offset);
                }
                area.show_rows(ui, cell.y, rows.len(), |ui, visible| {
                    ui.set_min_width(width);
                    for row in visible {
                        let Some(layout) = cache.row_mut(rows, text, language, palette, row) else {
                            break;
                        };
                        let galley = layout.galley_for(ui, palette, f32::INFINITY);
                        ui.add(egui::Label::new(galley).wrap_mode(egui::TextWrapMode::Extend));
                    }
                });
            });
    }

    /// The editable pane: a gutter of line numbers beside the text itself.
    ///
    /// Neither side wraps. A wrapped line would put the numbers out of step
    /// with the lines they count, and a line number that points at the wrong
    /// line is worse than none — so the pane scrolls sideways, as an editor
    /// with line numbers has to.
    pub(crate) fn ui_editor_text(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        palette: &'static Palette,
        height: f32,
    ) {
        let language = editor_language(&self.open_documents[index].path);
        let (lines, widest) = {
            let layout = self.editor_text_layout_cache.layout_for(
                &self.open_documents[index].buffer,
                language,
                palette,
            );
            (layout.line_count, layout.widest_line)
        };
        let gutter_galley = self.editor_text_layout_cache.gutter_galley_for(ui, palette);
        let cell = monospace_cell_size(ui);
        // How far the text scrolls sideways, and how wide the gutter has to be
        // for its largest number. A monospaced digit is exactly as wide as a
        // space, so padding each number to the same width right-aligns the
        // column without a layout having to.
        let digits = lines.to_string().len();
        let gutter = cell.x * digits as f32 + 8.0;
        let _text_width = (widest as f32 * cell.x + 12.0).max(ui.available_width() - gutter - 24.0);
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
            self.editor_text_layout_cache.galley_for(
                ui,
                text.as_str(),
                language,
                palette,
                wrap_width,
            )
        };
        // A jump asked for by a click on a stack trace. Spent by this frame, so
        // scrolling by hand afterwards is not undone on the next one; a third
        // of the way down rather than at the very top, so the lines above the
        // named one are readable.
        let jump_line = self.editor_jump_line.take();
        if let Some(line) = jump_line {
            self.editor_focus_line = Some(line);
        }
        let jump =
            jump_line.map(|line| (line.saturating_sub(1) as f32 * cell.y - height / 3.0).max(0.0));
        egui::Frame::new()
            .fill(palette.inset)
            .stroke(egui::Stroke::new(1.0_f32, palette.border_subtle))
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                let mut area = egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .max_height(height);
                if let Some(offset) = jump {
                    area = area.vertical_scroll_offset(offset);
                }
                area.show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.allocate_ui_with_layout(
                            egui::vec2(gutter, cell.y * lines as f32),
                            egui::Layout::top_down(egui::Align::RIGHT),
                            |ui| {
                                ui.add(
                                    egui::Label::new(gutter_galley)
                                        .wrap_mode(egui::TextWrapMode::Extend),
                                );
                            },
                        );
                        ui.add_space(8.0);
                        let output =
                            egui::TextEdit::multiline(&mut self.open_documents[index].buffer)
                                .code_editor()
                                .frame(egui::Frame::NONE)
                                .margin(egui::Margin::ZERO)
                                .desired_width(f32::INFINITY)
                                .desired_rows(lines)
                                .layouter(&mut layouter)
                                .show(ui);
                        if jump.is_none() && output.response.has_focus() {
                            if let Some(range) = output.cursor_range {
                                let char_idx = range.primary.index.0;
                                let buf = &self.open_documents[index].buffer;
                                let mut h = std::hash::DefaultHasher::new();
                                std::hash::Hash::hash(buf, &mut h);
                                let buf_hash = std::hash::Hasher::finish(&h);
                                let cursor_line =
                                    if let Some((cached_hash, cached_idx, cached_line)) =
                                        self.editor_cursor_line_cache
                                    {
                                        if cached_hash == buf_hash && cached_idx == char_idx {
                                            cached_line
                                        } else {
                                            let line = buf
                                                .chars()
                                                .take(char_idx)
                                                .filter(|&c| c == '\n')
                                                .count()
                                                + 1;
                                            self.editor_cursor_line_cache =
                                                Some((buf_hash, char_idx, line));
                                            line
                                        }
                                    } else {
                                        let line = buf
                                            .chars()
                                            .take(char_idx)
                                            .filter(|&c| c == '\n')
                                            .count()
                                            + 1;
                                        self.editor_cursor_line_cache =
                                            Some((buf_hash, char_idx, line));
                                        line
                                    };
                                self.editor_focus_line = Some(cursor_line);
                            }
                        }
                    });
                });
            });
    }

    /// The tab strip. Tabs are per project, so switching projects does not
    /// leave another project's files sitting above this one's tree.
    pub(crate) fn ui_editor_tabs(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        palette: &'static Palette,
    ) {
        let documents = self
            .open_documents
            .iter()
            .filter(|document| document.project == project.id)
            .map(|document| {
                let id = document.id();
                (
                    id.clone(),
                    document.modified(),
                    self.background_tasks.contains(&BackgroundKey::FileSave(id)),
                    // Decided when the document was opened, not here: this
                    // row draws every frame.
                    document.branch.clone(),
                )
            })
            .collect::<Vec<_>>();
        if documents.is_empty() {
            return;
        }
        let mut close = None;
        let mut select = None;
        egui::ScrollArea::horizontal()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (document, modified, saving, branch) in &documents {
                        let active = self.active_document.as_ref() == Some(document);
                        let path = &document.path;
                        let name = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string());
                        egui::Frame::new()
                            .fill(if active { palette.raised } else { palette.card })
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                if active {
                                    palette.accent
                                } else {
                                    palette.border_subtle
                                },
                            ))
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let label = ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("{}  {name}", file_tree_icon(&name)))
                                            .size(12.5)
                                            .color(if active {
                                                palette.text_strong
                                            } else {
                                                palette.text
                                            }),
                                    )
                                    .sense(egui::Sense::click()),
                                );
                                if label.on_hover_text(document.absolute_display()).clicked() {
                                    select = Some(document.clone());
                                }
                                // Which copy this is. Drawn only for a document
                                // that is not the project's own, so an ordinary
                                // tab looks exactly as it did.
                                if let Some(branch) = branch {
                                    ui.label(
                                        RichText::new(branch).size(11.5).color(palette.text_muted),
                                    );
                                }
                                if *saving {
                                    ui.label(
                                        RichText::new(ICON_PENDING)
                                            .size(11.5)
                                            .color(palette.text_muted),
                                    );
                                } else if *modified {
                                    ui.label(
                                        RichText::new(ICON_UNSAVED)
                                            .size(11.5)
                                            .color(palette.accent_text),
                                    )
                                    .on_hover_text(tr("未保存の変更があります"));
                                }
                                if small_icon_button(ui, palette, ICON_CLOSE, tr("タブを閉じる"))
                                    .clicked()
                                {
                                    close = Some(document.clone());
                                }
                            });
                    }
                });
            });
        if let Some(document) = select {
            self.active_document = Some(document);
        }
        if let Some(document) = close {
            // Closing a tab with unsaved edits would throw them away without
            // asking, so it does not: the tab stays and says why.
            if self
                .document_index(&document)
                .is_some_and(|index| self.open_documents[index].modified())
            {
                self.active_document = Some(document);
                self.notice = Some(
                    tr("未保存の変更があります。保存するか、ディスクから読み直してから閉じてください。")
                        .into(),
                );
            } else {
                self.close_document(&document);
            }
        }
    }

    pub(crate) fn ui_skills(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("スキル"))
                    .size(15.0)
                    .strong()
                    .color(palette.text_strong),
            );
            if icon_button(ui, palette, ICON_REFRESH, tr("更新")).clicked() {
                self.request_skills(project);
            }
        });
        ui.label(tr(
            "プロジェクトと各エージェントのフォルダで見つかった SKILL.md です。",
        ));
        if !self.skill_cache.contains_key(&project.id) {
            self.request_skills(project);
        }
        if self
            .background_tasks
            .contains(&BackgroundKey::Skills(project.id))
        {
            ui.label(RichText::new(tr("スキルを検索しています…")).weak());
        }
        let skills = self.skill_cache.get(&project.id).cloned();
        if let Some(warning) = skills.as_ref().and_then(file_scan_warning) {
            ui.label(RichText::new(warning).small().color(palette.accent_soft));
        }
        if skills.as_ref().is_some_and(|scan| scan.paths.is_empty()) {
            ui.label(RichText::new(tr("SKILL.md は見つかりませんでした。")).weak());
        }
        for skill in skills.unwrap_or_default().paths {
            ui.horizontal(|ui| {
                ui.label(ICON_SKILL);
                ui.monospace(skill.display().to_string());
                if icon_button(ui, palette, ICON_SHOW, tr("「ファイル」タブで開く")).clicked()
                {
                    self.selected_file = Some(skill);
                    self.project_tab = ProjectTab::Files;
                }
            });
        }
    }

    pub(crate) fn ui_rules(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("ルールと指示"))
                    .size(15.0)
                    .strong()
                    .color(palette.text_strong),
            );
            if icon_button(ui, palette, ICON_REFRESH, tr("更新")).clicked() {
                self.request_rules(project);
            }
        });
        if !self.rule_cache.contains_key(&project.id) {
            self.request_rules(project);
        }
        if self
            .background_tasks
            .contains(&BackgroundKey::Rules(project.id))
        {
            ui.label(RichText::new(tr("指示ファイルを検索しています…")).weak());
        }
        let rules = self.rule_cache.get(&project.id).cloned();
        if let Some(warning) = rules.as_ref().and_then(file_scan_warning) {
            ui.label(RichText::new(warning).small().color(palette.accent_soft));
        }
        if rules.as_ref().is_some_and(|scan| scan.paths.is_empty()) {
            ui.label(
                RichText::new(tr("プロジェクトの指示ファイルは見つかりませんでした。")).weak(),
            );
        }
        for rule in rules.unwrap_or_default().paths {
            ui.horizontal(|ui| {
                ui.label("≡");
                ui.monospace(rule.display().to_string());
                if icon_button(ui, palette, ICON_SHOW, tr("「ファイル」タブで開く")).clicked()
                {
                    self.selected_file = Some(rule);
                    self.project_tab = ProjectTab::Files;
                }
            });
        }
    }

    fn ui_sessions(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        ui.horizontal(|ui| {
            if icon_button(ui, palette, ICON_REFRESH, tr("更新")).clicked() {
                self.request_session_poll();
            }
            for (view, label) in [
                (SessionView::List, tr("プロジェクト別")),
                (SessionView::Grid, tr("グリッド")),
            ] {
                if ui
                    .selectable_label(self.session_view == view, label)
                    .clicked()
                {
                    self.pending_history_open = None;
                    self.session_view = view;
                }
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text(tr("セッションを検索"))
                    .desired_width(260.0),
            );
        });
        ui.horizontal(|ui| {
            ui.label(tr("ローカル履歴"));
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.transcript_search_input)
                    .hint_text(tr("Codex と Claude の履歴を検索"))
                    .desired_width(330.0),
            );
            let submit =
                response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if icon_text_button(ui, ICON_SEARCH, tr("履歴を検索"))
                .on_hover_text(tr("ローカル履歴を全文検索"))
                .clicked()
                || submit
            {
                self.search_local_transcripts();
            }
        });
        self.ui_indexed_session_matches(ui);
        if !self.transcript_matches.is_empty() {
            ui.add_space(8.0);
            ui.label(
                RichText::new(if self.knowledge.session_hits.is_empty() {
                    tr("履歴の一致")
                } else {
                    tr("キーワードで一致")
                })
                .strong(),
            );
            let transcript_matches = self.transcript_matches.clone();
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .show(ui, |ui| {
                    for transcript in &transcript_matches {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&transcript.provider).small().weak());
                                if let Some(score) = transcript.score {
                                    if score < 0.999 {
                                        let pct = (score * 100.0).round() as u64;
                                        ui.label(RichText::new(format!("({pct}%)")).small().weak());
                                    }
                                }
                                ui.label(
                                    RichText::new(
                                        transcript
                                            .title
                                            .as_deref()
                                            .unwrap_or(&transcript.session_id),
                                    )
                                    .strong(),
                                );
                                if icon_button(ui, palette, ICON_OPEN_EXTERNAL, tr("Finder で表示"))
                                    .clicked()
                                {
                                    let path = transcript.path.clone();
                                    self.request_system_action(tr("Finder で表示"), move || {
                                        open_path(&path)
                                    });
                                }
                            });
                            if transcript.title.is_some() {
                                ui.label(RichText::new(&transcript.session_id).small().weak());
                            }
                            ui.label(&transcript.snippet);
                        });
                        ui.add_space(4.0);
                    }
                });
        } else if self.transcript_search_input.trim().is_empty() {
        } else if self
            .background_tasks
            .contains(&BackgroundKey::TranscriptSearch)
            || self
                .background_tasks
                .contains(&BackgroundKey::KnowledgeSessionSearch)
        {
            ui.add_space(4.0);
            ui.label(RichText::new(tr("履歴を検索しています…")).weak());
        } else if self.transcript_searched.as_deref() == Some(self.transcript_search_input.trim())
            && self.knowledge.session_hits.is_empty()
        {
            ui.add_space(4.0);
            ui.label(RichText::new(tr("一致する履歴はありませんでした。")).weak());
            if !self.knowledge.model_ready()
                || self.store.search_engine_mode == SearchEngineMode::Keyword
            {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr("💡 意味検索を有効にすると表記揺れも検索できます。"))
                            .small()
                            .weak(),
                    );
                    if ui.link(tr("設定で有効化する")).clicked() {
                        self.open_settings(SettingsSection::Data);
                    }
                });
            }
        }
        ui.separator();
        if self.session_view == SessionView::Grid {
            self.ui_session_grid(ui);
            return;
        }
        self.ui_terminal_session_tabs(ui);
    }

    /// 「セッションを検索」 as the match reads it: trimmed, lower-cased.
    pub(crate) fn session_search_needle(&self) -> String {
        self.search.trim().to_lowercase()
    }

    /// Whether `needle` — from `session_search_needle` — is in what the
    /// session's row shows: its listed title, name, request, agent, project,
    /// or branch. Lower-cases only while a search is on, the title last.
    pub(crate) fn session_matches_search(&self, session: &Session, needle: &str) -> bool {
        if needle.is_empty() {
            return true;
        }
        let has = |text: &str| text.to_lowercase().contains(needle);
        let projects = &self.store.projects;
        has(&session.name)
            || has(&session.goal)
            || has(&session.agent)
            || has(agent_short_label(&session.agent))
            || (matches!(session.agent.as_str(), "codex" | "claude" | "gemini")
                && has(agent_choice_copy(&session.agent).0))
            || session.branch.as_deref().is_some_and(has)
            || projects
                .iter()
                .any(|project| project.id == session.project_id && has(&project.name))
            || has(&session_list_title(
                session,
                self.session_prompt_turns
                    .get(&session.id)
                    .and_then(|turns| turns.first())
                    .map(|turn| turn.prompt.as_str()),
            ))
    }

    fn ui_session_grid(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        ui.label(tr("エージェント一覧"));
        let needle = self.session_search_needle();
        let projects = registered_projects(&self.store.projects)
            .cloned()
            .collect::<Vec<_>>();
        let sessions = self.store.sessions.clone();
        let session_names = sessions
            .iter()
            .map(|session| (session.id, session.name.clone()))
            .collect::<HashMap<_, _>>();
        if projects.is_empty() {
            ui.label(RichText::new(tr("プロジェクトはまだありません。")).weak());
            return;
        }
        if self.has_session_filters()
            && !sessions
                .iter()
                .any(|session| self.session_matches_filters(session))
        {
            ui.label(RichText::new(tr("一致するセッションはありません。")).weak());
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for project in projects {
                let mut project_sessions = sessions
                    .iter()
                    .filter(|session| self.session_matches_filters(session))
                    .filter(|session| {
                        session.project_id == project.id
                            && self.session_matches_search(session, &needle)
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                if self.has_session_filters() && project_sessions.is_empty() {
                    continue;
                }
                project_sessions.sort_by_key(|session| session.created_at);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        // A long name shares this row with two actions and
                        // the path; it cannot claim their space first.
                        let name_width = ui.available_width() * 0.45;
                        ui.scope(|ui| {
                            ui.set_max_width(name_width);
                            ui.add(
                                egui::Label::new(RichText::new(&project.name).strong()).truncate(),
                            );
                        });
                        // Beside the name, ahead of the path: pinned right, the
                        // cards below widen the scroll area past the view and a
                        // later project's ＋ lands off screen; after the path, a
                        // long one pushes it there.
                        if icon_button(ui, palette, ICON_ADD, tr("セッションを開始")).clicked()
                        {
                            self.open_project_session_setup(project.id);
                        }
                        // The path gets the row less room for the glyph after
                        // it, and truncates past that, so a long one cannot
                        // push 「プロジェクトを開く」 off screen. The button is
                        // a glyph no wider than a control is tall, plus its
                        // padding: wider than its 28px minimum, never less.
                        let glyph_room = CONTROL_HEIGHT
                            + 2.0 * ui.spacing().button_padding.x
                            + ui.spacing().item_spacing.x;
                        ui.scope(|ui| {
                            ui.set_max_width((ui.available_width() - glyph_room).max(0.0));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(project.path.display().to_string())
                                        .small()
                                        .weak(),
                                )
                                .truncate(),
                            );
                        });
                        if icon_button(ui, palette, ICON_SHOW, tr("プロジェクトを開く")).clicked()
                        {
                            self.open_project_detail(project.id);
                        }
                    });
                    ui.add_space(4.0);
                    if project_sessions.is_empty() && !needle.is_empty() {
                        ui.label(
                            RichText::new(tr("一致するセッションはありません。"))
                                .small()
                                .weak(),
                        );
                    } else if !project_sessions.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            // A frame places itself at the cursor and never
                            // wraps, and the right-to-left rows inside a card
                            // fill whatever width it is offered: unbounded, the
                            // first card took the whole row and the second
                            // began past the edge, widening the history. The
                            // row's own height, so a card is not centred in it
                            // and slipped half a row down.
                            let row_height = ui.spacing().interact_size.y;
                            for session in project_sessions {
                                ui.allocate_ui(
                                    egui::vec2(Self::SESSION_GRID_CARD_WIDTH, row_height),
                                    |ui| {
                                        self.session_grid_node(ui, &session, &session_names);
                                    },
                                );
                            }
                        });
                    }
                });
                ui.add_space(8.0);
            }
        });
    }

    /// One card in the 「グリッド」, frame included: its content keeps the 205px
    /// minimum it always had, and as many as fit share a row.
    pub(crate) const SESSION_GRID_CARD_WIDTH: f32 = 220.0;

    fn session_grid_node(
        &mut self,
        ui: &mut egui::Ui,
        session: &Session,
        session_names: &HashMap<Uuid, String>,
    ) {
        let palette = self.store.theme.palette();
        let status = self.status_view(session);
        let failed_dependency = blocking_dependency_label(&self.store.sessions, session);
        let mut removal_requested = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_width(205.0);
            ui.horizontal(|ui| {
                status_chip(ui, &status, 13.5, palette);
                // Laid out from the right first, so a long title truncates
                // inside the card instead of widening it.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_icon_button(ui, palette, ICON_CLOSE, tr("セッションを削除")).clicked()
                    {
                        removal_requested = true;
                    }
                    agent_chip(ui, &session.agent, 12.0, palette);
                    if let Some(account) = self
                        .accounts
                        .account_of_session(session.id)
                        .and_then(|id| self.accounts.get(id))
                    {
                        account_chip(ui, palette, account, true);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(session_title(session)).strong())
                                .truncate(),
                        );
                    });
                });
            });
            if session.depends_on.is_empty() {
                ui.label(RichText::new(tr("単独で開始します")).small().weak());
            } else {
                let parents = session
                    .depends_on
                    .iter()
                    .filter_map(|id| session_names.get(id))
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                ui.label(
                    RichText::new(format!("{ICON_DEPENDS_ON} {parents}"))
                        .size(12.0)
                        .color(palette.text),
                );
            }
            if let Some(parent) = &failed_dependency {
                ui.label(
                    RichText::new(tf!("{parent} によりブロック中", parent = parent))
                        .small()
                        .color(palette.accent_soft),
                );
            }
            ui.horizontal(|ui| {
                if icon_button(ui, palette, ICON_SHOW, tr("ターミナルを表示")).clicked() {
                    self.open_session_in_terminal(session.id);
                }
                if matches!(
                    session.status,
                    SessionStatus::Exited | SessionStatus::Failed
                ) && icon_button(
                    ui,
                    palette,
                    ICON_CLOSE,
                    if session.status == SessionStatus::Failed {
                        tr("残ったターミナルを閉じる")
                    } else {
                        tr("ターミナルを閉じる")
                    },
                )
                .clicked()
                {
                    self.close_completed_terminal(session.id);
                }
                if let Some(verb) = session_verb(session, self.cancellation_pending(session.id)) {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let response = verb_button(ui, palette, verb.icon, verb.label, verb.danger)
                            .on_hover_text(verb.hint);
                        if response.clicked() {
                            match verb.action {
                                SessionVerbAction::Stop => self.stop_session(session.id),
                                SessionVerbAction::Start => self.start_session(session.id),
                                SessionVerbAction::ResumeNative => {
                                    self.resume_managed_native_session(session.id)
                                }
                            }
                        }
                    });
                }
            });
            self.session_removal_confirmation(ui, session.id);
        });
        if removal_requested {
            self.request_session_removal(session.id);
        }
    }

    /// Settings as a list of five sections and the chosen one beside it
    /// (change 094). It was one page, and a person scrolled past the fonts to
    /// find the tool that was missing.
    pub(crate) fn ui_settings(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        let ready = self.tools.tmux && self.tools.available_agent_count() > 0;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(200.0);
                ui.label(
                    RichText::new(tr("設定"))
                        .size(12.5)
                        .color(palette.text_muted),
                );
                ui.add_space(SPACE_SM);
                for section in SettingsSection::all() {
                    ui.horizontal(|ui| {
                        let chosen = self.settings_section == section;
                        if nav_tab(ui, palette, "", section.label(), chosen).clicked() {
                            self.settings_section = section;
                        }
                        if section == SettingsSection::Agents {
                            let (word, ink) = if ready {
                                (tr("準備完了"), palette.success)
                            } else {
                                (tr("要対応"), palette.accent_soft)
                            };
                            ui.label(RichText::new(word).size(12.0).color(ink));
                        }
                    });
                }
            });
            ui.add_space(SPACE_LG);
            ui.vertical(|ui| {
                let section = self.settings_section;
                page_header(
                    ui,
                    palette,
                    section.label(),
                    Some(section.summary()),
                    |_| {},
                );
                match section {
                    SettingsSection::Appearance => self.ui_settings_appearance(ui, palette),
                    SettingsSection::Agents => self.ui_settings_agents(ui, palette),
                    SettingsSection::Notifications => self.ui_settings_notifications(ui),
                    SettingsSection::Data => self.ui_settings_data(ui),
                    SettingsSection::Keys => self.ui_settings_keys(ui, palette),
                    SettingsSection::Remote => self.ui_settings_remote(ui, palette),
                }
            });
        });
    }

    fn ui_settings_appearance(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            let previous_theme = self.store.theme;
            let mut theme_changed = false;
            ui.horizontal(|ui| {
                ui.label(tr("テーマ"));
                egui::ComboBox::from_id_salt("app-theme")
                    .selected_text(self.store.theme.label())
                    .show_ui(ui, |ui| {
                        for theme in AppTheme::all() {
                            theme_changed |= ui
                                .selectable_value(&mut self.store.theme, theme, theme.label())
                                .changed();
                        }
                    });
                theme_swatches(ui, self.store.theme.palette());
            });
            ui.label(
                RichText::new(self.store.theme.detail())
                    .small()
                    .color(palette.text_muted),
            );
            if theme_changed && !self.persist() {
                self.store.theme = previous_theme;
            }

            let previous_terminal_font = self.store.terminal_font;
            let mut font_changed = false;
            ui.horizontal(|ui| {
                ui.label(tr("ターミナルとコードのフォント"));
                egui::ComboBox::from_id_salt("terminal-font")
                    .selected_text(self.store.terminal_font.label())
                    .show_ui(ui, |ui| {
                        for font in [
                            TerminalFont::SarasaMonoJ,
                            TerminalFont::SarasaMonoK,
                            TerminalFont::SarasaTermJ,
                            TerminalFont::SarasaFixedJ,
                        ] {
                            font_changed |= ui
                                .selectable_value(&mut self.store.terminal_font, font, font.label())
                                .changed();
                        }
                    });
            });
            // Every Sarasa face is 1:2, so the cell rule belongs to the picker
            // rather than to each of the four entries in it.
            ui.label(
                RichText::new(tf!(
                    "{p0} · ASCII は 1 セル、日本語／韓国語は 2 セル",
                    p0 = self.store.terminal_font.detail()
                ))
                .small()
                .weak(),
            );
            if font_changed && !self.persist() {
                self.store.terminal_font = previous_terminal_font;
            }

            let previous_language = self.store.language;
            let mut language_changed = false;
            ui.horizontal(|ui| {
                ui.label(tr("言語"));
                egui::ComboBox::from_id_salt("app-language")
                    .selected_text(self.store.language.native_label())
                    .show_ui(ui, |ui| {
                        for language in Language::all() {
                            language_changed |= ui
                                .selectable_value(
                                    &mut self.store.language,
                                    language,
                                    language.native_label(),
                                )
                                .changed();
                            if language_changed && language != previous_language {
                                set_active_language(language);
                            }
                        }
                    });
            });
            ui.label(
                RichText::new(self.store.language.detail())
                    .small()
                    .color(palette.text_muted),
            );
            if language_changed && !self.persist() {
                self.store.language = previous_language;
                set_active_language(previous_language);
            }
        });
    }

    /// Each tool on one row — there or not, its hook, its accounts, and what
    /// to do when it is missing — then what happens when a session starts.
    /// These were three places on the old page, with English verdicts.
    fn ui_settings_agents(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let tools = self.tools.clone();
        let present = [
            tools.tmux,
            tools.codex,
            tools.claude,
            tools.antigravity,
            tools.opencode,
            tools.grok,
            tools.git,
            tools.gh,
        ]
        .into_iter()
        .filter(|present| *present)
        .count();
        let mut open_setup: Option<(&'static str, &'static str)> = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("ツール")).strong());
                ui.label(
                    RichText::new(tf!("{p0}/8 使用可能", p0 = present))
                        .size(12.5)
                        .color(if present == 8 {
                            palette.success
                        } else {
                            palette.accent_soft
                        }),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_text_button(ui, ICON_REFRESH, tr("ツールを再確認"))
                        .on_hover_text(tr("PATH を再確認"))
                        .clicked()
                    {
                        self.request_tool_status();
                    }
                });
            });
            for (agent, label, available, setup) in [
                (
                    "codex",
                    "Codex CLI",
                    tools.codex,
                    (
                        tr("Codex のセットアップを開く"),
                        "https://developers.openai.com/codex/cli/",
                    ),
                ),
                (
                    "claude",
                    "Claude Code",
                    tools.claude,
                    (
                        tr("Claude Code のセットアップを開く"),
                        "https://docs.anthropic.com/en/docs/claude-code/getting-started",
                    ),
                ),
                (
                    "gemini",
                    "Antigravity CLI (agy)",
                    tools.antigravity,
                    (
                        tr("Antigravity のセットアップを開く"),
                        "https://antigravity.google/",
                    ),
                ),
                (
                    "opencode",
                    "OpenCode",
                    tools.opencode,
                    (
                        tr("OpenCode のセットアップを開く"),
                        "https://opencode.ai/docs/",
                    ),
                ),
                (
                    "grok",
                    "Grok Build (grok)",
                    tools.grok,
                    (
                        tr("Grok Build のセットアップを開く"),
                        "https://docs.grok.com/build",
                    ),
                ),
            ] {
                let hook = self
                    .hooks_enabled
                    .then(|| {
                        self.hook_installs
                            .iter()
                            .find(|install| install.provider.agent() == agent)
                    })
                    .flatten();
                let accounts = agent_supports_accounts(agent).then(|| {
                    self.accounts
                        .accounts
                        .iter()
                        .filter(|account| account.agent == agent)
                        .count()
                });
                tool_status_row(
                    ui,
                    Some(agent),
                    label,
                    available,
                    tr("コーディングエージェント"),
                    palette,
                    |ui| {
                        // Drawn right to left, beside the verdict.
                        if !available && secondary_button(ui, tr("導入手順")).clicked() {
                            open_setup = Some(setup);
                        }
                        if let Some(count) = accounts {
                            ui.label(
                                RichText::new(tf!("アカウント {p0}", p0 = count))
                                    .size(12.0)
                                    .color(palette.text_muted),
                            );
                        }
                        if let Some(install) = hook {
                            hook_cell(ui, &install.state, palette);
                            // Where the install skipped a registered folder
                            // that is gone, beside the verdict it qualifies.
                            for notice in &install.missing_accounts {
                                ui.label(RichText::new(notice).size(12.0).color(palette.warning));
                            }
                        }
                    },
                );
            }
            tool_status_row(
                ui,
                None,
                "tmux",
                tools.tmux,
                tr("セッションの実行に必須"),
                palette,
                |ui| {
                    if !tools.tmux {
                        ui.monospace("brew install tmux");
                    }
                },
            );
            tool_status_row(
                ui,
                None,
                "Git",
                tools.git,
                tr("worktree・変更内容・履歴の表示"),
                palette,
                |_| {},
            );
            tool_status_row(
                ui,
                None,
                "GitHub CLI",
                tools.gh,
                tr("任意: プルリクエストの詳細"),
                palette,
                |_| {},
            );
        });
        if let Some((label, url)) = open_setup {
            self.request_system_action(label, move || open_url(url));
        }
        if !tools.tmux || tools.available_agent_count() == 0 {
            ui.label(
                RichText::new(
                    tr("Finder から起動したアプリは Homebrew・~/.local/bin・~/.cargo/bin も参照します。"),
                )
                .small()
                .weak(),
            );
        }
        ui.add_space(SPACE_MD);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(tr("起動時の動作")).strong());
            ui.add_space(SPACE_XS);
            if ui
                .checkbox(
                    &mut self.hooks_enabled,
                    tr("エージェント CLI のフックで状態を検知する"),
                )
                .changed()
            {
                let enabled = self.hooks_enabled;
                if enabled {
                    let ctx = ui.ctx().clone();
                    self.bind_hook_listener(&ctx);
                }
                self.request_hook_apply(enabled);
            }
            ui.label(
                RichText::new(tr(
                    "各 CLI の設定ファイルに Operon 用の項目を追加し、ターンの開始と完了をその CLI 自身に報告させます。オフにすると項目を取り除き、画面の読み取りだけで判定します。",
                ))
                .small()
                .weak(),
            );
            let previous_auto_approve_workspace_prompts = self.store.auto_approve_workspace_prompts;
            ui.horizontal(|ui| {
                if ui
                    .checkbox(
                        &mut self.store.auto_approve_workspace_prompts,
                        tr("初回起動時のフォルダ信頼プロンプトを自動承認する"),
                    )
                    .changed()
                    && !self.persist()
                {
                    self.store.auto_approve_workspace_prompts =
                        previous_auto_approve_workspace_prompts;
                }
                ui.label(
                    RichText::new(tr("フォルダ信頼のみ"))
                        .size(12.0)
                        .color(palette.text_faint),
                );
            });
        });
        ui.add_space(SPACE_LG);
        self.ui_agent_accounts(ui, palette);
    }

    fn ui_settings_notifications(&mut self, ui: &mut egui::Ui) {
        let previous_notifications_enabled = self.store.notifications_enabled;
        if ui
            .checkbox(
                &mut self.store.notifications_enabled,
                tr("ターンの完了・入力待ち・終了を通知する"),
            )
            .changed()
        {
            if !self.persist() {
                self.store.notifications_enabled = previous_notifications_enabled;
            } else if self.store.notifications_enabled {
                request_notification_authorization();
            }
        }
    }

    fn ui_settings_data(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("ローカルデータ")).strong());
        ui.label(tr(
            "メタデータはこの Mac に留まります。ソースコードは送信しません。",
        ));
        ui.monospace(self.data_file.display().to_string());
        ui.add_space(SPACE_SM);
        if icon_text_button(ui, ICON_OPEN_EXTERNAL, tr("データフォルダを表示"))
            .on_hover_text(tr("Finder で開く"))
            .clicked()
        {
            if let Some(parent) = self.data_file.parent() {
                let path = parent.to_path_buf();
                self.request_system_action(tr("Finder で表示"), move || reveal_path(&path));
            }
        }
        ui.add_space(18.0);
        ui.separator();
        ui.add_space(8.0);
        self.ui_model_block(ui);

        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("ターミナル復旧")).strong());
            if icon_text_button(ui, ICON_SEARCH, tr("tmux をスキャン"))
                .on_hover_text(tr("記録が失われた tmux セッションを探す"))
                .clicked()
            {
                self.scan_orphaned_tmux_sessions();
            }
        });
        let orphaned = self.orphaned_tmux_sessions.clone();
        for orphan in orphaned {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(RichText::new(&orphan.name).strong());
                ui.label(
                    RichText::new(orphan.cwd.display().to_string())
                        .small()
                        .weak(),
                );
                if registered_projects(&self.store.projects).next().is_some() {
                    let checking = self
                        .background_tasks
                        .contains(&BackgroundKey::RecoveryAdopt(orphan.name.clone()));
                    if ui
                        .add_enabled(!checking, egui::Button::new(tr("セッションを引き継ぐ")))
                        .clicked()
                    {
                        self.adopt_orphaned_tmux_session(&orphan);
                    }
                    if checking {
                        ui.label(
                            RichText::new(tr("プロジェクトを確認しています…"))
                                .small()
                                .weak(),
                        );
                    }
                } else {
                    ui.label(
                        RichText::new(tr("引き継ぐ前に、このプロジェクトを登録してください。"))
                            .small()
                            .weak(),
                    );
                }
            });
        }
    }

    /// Every chord the window answers to, as the palette draws it. The file is
    /// how they change, so the one action here opens it.
    fn ui_settings_keys(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        egui::Grid::new("settings-keys")
            .num_columns(2)
            .spacing(egui::vec2(SPACE_LG, SPACE_SM))
            .show(ui, |ui| {
                for action in KEYMAP_ACTIONS {
                    ui.label(tr(action.label));
                    let chord = self.keymap.label_for(action.id);
                    if chord.is_empty() {
                        ui.label(RichText::new(tr("なし")).color(palette.text_faint));
                    } else {
                        ui.monospace(chord);
                    }
                    ui.end_row();
                }
            });
        ui.add_space(SPACE_MD);
        if icon_text_button(ui, ICON_OPEN_EXTERNAL, tr("キー割り当てファイルを開く")).clicked()
        {
            self.open_keymap_file();
        }
    }

    /// Registering a login. It sits under the hook setting because that is what
    /// it changes the reach of: every account added here gets the managed hooks
    /// too, which is what keeps the state chip moving for a session that is not
    /// running as the machine's own login.
    pub(crate) fn ui_agent_accounts(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.label(RichText::new(tr("エージェントのアカウント")).strong());
        ui.label(
            RichText::new(tr(
                "CLI ごとに会社用・個人用のプランログインや API キーを分けて管理できます。プランアカウントはフォルダ分離で実行し、API キーは macOS Keychain または環境変数から注入します。",
            ))
            .small()
            .weak(),
        );
        ui.add_space(6.0);
        let registered = self.accounts.accounts.clone();
        let mut login_requested = None;
        let mut forget_requested = None;
        for account in &registered {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(agent_short_label(&account.agent))
                        .size(12.0)
                        .color(palette.text_muted),
                );
                account_chip(ui, palette, account, false);
                let detail = if account.is_plan() {
                    account.path.display().to_string()
                } else {
                    let target = account.effective_api_key_env().unwrap_or("API_KEY");
                    if account.use_keychain {
                        format!("{target} · Keychain")
                    } else if !account.source_env.trim().is_empty() {
                        format!("{target} ← ${}", account.source_env.trim())
                    } else {
                        format!("{target} (env)")
                    }
                };
                ui.add(
                    egui::Label::new(RichText::new(detail).small().color(palette.text_muted))
                        .truncate(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_icon_button(ui, palette, ICON_CLOSE, tr("このアカウントを削除"))
                        .clicked()
                    {
                        forget_requested = Some(account.id);
                    }
                    if account.is_plan()
                        && small_icon_button(ui, palette, ICON_LOGIN, tr("Terminal.app でログイン"))
                            .clicked()
                    {
                        login_requested = Some(account.id);
                    }
                });
            });
        }
        if let Some(id) = login_requested {
            self.open_plan_account_login(id);
        }
        if let Some(id) = forget_requested {
            self.forget_agent_account(id);
        }
        if registered.is_empty() {
            ui.label(RichText::new(tr("まだ登録されていません")).small().weak());
        }
        ui.add_space(8.0);
        // Add-account form
        ui.horizontal_wrapped(|ui| {
            let previous_agent = self.account_agent_input.clone();
            egui::ComboBox::from_id_salt("account-agent")
                .selected_text(agent_short_label(&self.account_agent_input))
                .width(120.0)
                .show_ui(ui, |ui| {
                    for agent in AGENTS.iter().filter(|agent| agent_supports_accounts(agent)) {
                        ui.selectable_value(
                            &mut self.account_agent_input,
                            (*agent).to_owned(),
                            agent_short_label(agent),
                        );
                    }
                });
            if self.account_agent_input != previous_agent {
                if !agent_supports_plan_accounts(&self.account_agent_input) {
                    self.account_auth_mode_input = AccountAuthMode::Api;
                }
                self.account_api_env_input = default_api_key_env(&self.account_agent_input)
                    .unwrap_or_default()
                    .to_owned();
            }
            let plan_supported = agent_supports_plan_accounts(&self.account_agent_input);
            if !plan_supported {
                self.account_auth_mode_input = AccountAuthMode::Api;
            }
            ui.add_enabled(
                plan_supported,
                egui::Button::selectable(
                    self.account_auth_mode_input == AccountAuthMode::Plan,
                    tr("プラン"),
                ),
            )
            .clicked()
            .then(|| self.account_auth_mode_input = AccountAuthMode::Plan);
            if ui
                .selectable_label(self.account_auth_mode_input == AccountAuthMode::Api, "API")
                .clicked()
            {
                self.account_auth_mode_input = AccountAuthMode::Api;
                if self.account_api_env_input.is_empty() {
                    self.account_api_env_input = default_api_key_env(&self.account_agent_input)
                        .unwrap_or_default()
                        .to_owned();
                }
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.account_name_input)
                    .hint_text(tr("例: 仕事"))
                    .desired_width(130.0),
            );
            egui::ComboBox::from_id_salt("account-badge")
                .selected_text(format!(
                    "{} {}",
                    self.account_badge_input.icon(),
                    self.account_badge_input.label()
                ))
                .width(96.0)
                .show_ui(ui, |ui| {
                    for badge in AccountBadge::ALL {
                        ui.selectable_value(
                            &mut self.account_badge_input,
                            badge,
                            format!("{} {}", badge.icon(), badge.label()),
                        );
                    }
                });
            egui::ComboBox::from_id_salt("account-color")
                .selected_text(
                    RichText::new(self.account_color_input.label())
                        .color(self.account_color_input.resolve(palette)),
                )
                .width(88.0)
                .show_ui(ui, |ui| {
                    for color in AccountColor::ALL {
                        ui.selectable_value(
                            &mut self.account_color_input,
                            color,
                            RichText::new(color.label()).color(color.resolve(palette)),
                        );
                    }
                });
        });
        ui.add_space(4.0);
        match self.account_auth_mode_input {
            AccountAuthMode::Plan => {
                ui.horizontal_wrapped(|ui| {
                    if icon_text_button(ui, ICON_LOGIN, tr("新規作成してログイン")).clicked()
                    {
                        self.create_and_login_plan_account();
                    }
                    if icon_text_button(ui, ICON_ADD, tr("フォルダを選んで追加")).clicked()
                    {
                        self.choose_agent_account_folder();
                    }
                });
            }
            AccountAuthMode::Api => {
                ui.horizontal_wrapped(|ui| {
                    let current_env = if self.account_api_env_input.is_empty() {
                        default_api_key_env(&self.account_agent_input)
                            .unwrap_or(CLAUDE_API_KEY_ENV)
                            .to_owned()
                    } else {
                        self.account_api_env_input.clone()
                    };
                    egui::ComboBox::from_id_salt("account-api-env")
                        .selected_text(&current_env)
                        .width(175.0)
                        .show_ui(ui, |ui| {
                            for env_name in SUPPORTED_API_KEY_ENVS {
                                ui.selectable_value(
                                    &mut self.account_api_env_input,
                                    (*env_name).to_owned(),
                                    *env_name,
                                );
                            }
                        });
                    ui.checkbox(&mut self.account_use_keychain_input, tr("Keychain に保存"));
                    if self.account_use_keychain_input {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.account_api_secret_input)
                                .password(true)
                                .hint_text(tr("API キーを入力"))
                                .desired_width(180.0),
                        );
                    } else {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.account_source_env_input)
                                .hint_text(tr("参照する環境変数名（任意）"))
                                .desired_width(190.0),
                        );
                    }
                    if icon_text_button(ui, ICON_ADD, tr("API アカウントを追加")).clicked()
                    {
                        self.add_api_agent_account();
                    }
                });
            }
        }
        // Project & Project Group account bindings
        if !self.accounts.accounts.is_empty()
            && (!self.session_arrangement.groups.is_empty() || !self.store.projects.is_empty())
        {
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(RichText::new(tr("プロジェクト・グループ別のアカウント固定")).strong());
            ui.label(
                RichText::new(tr(
                    "会社用・個人用のグループやプロジェクトごとに使うアカウントを割り当てられます。「固定」をオンにすると他のアカウントでの誤起動を防ぎます。",
                ))
                .small()
                .weak(),
            );
            ui.add_space(6.0);
            let groups = self
                .session_arrangement
                .groups
                .iter()
                .map(|g| {
                    (
                        AccountBindingScope::Group(g.id),
                        format!("[{}] {}", tr("グループ"), g.name),
                    )
                })
                .collect::<Vec<_>>();
            let projects = self
                .store
                .projects
                .iter()
                .map(|p| (AccountBindingScope::Project(p.id), p.name.clone()))
                .collect::<Vec<_>>();
            let scopes = groups.into_iter().chain(projects).collect::<Vec<_>>();
            let agents_with_accounts = AGENTS
                .iter()
                .copied()
                .filter(|agent| !self.accounts.for_agent(agent).is_empty())
                .collect::<Vec<_>>();
            for (scope, scope_label) in scopes {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&scope_label).strong());
                    for agent in &agents_with_accounts {
                        let current = self.accounts.binding_for(scope, agent).cloned();
                        let selected_account = current.as_ref().and_then(|b| b.account);
                        let is_bound = current.is_some();
                        let mut locked = current.as_ref().is_some_and(|b| b.locked);
                        let candidates = self
                            .accounts
                            .for_agent(agent)
                            .into_iter()
                            .cloned()
                            .collect::<Vec<_>>();
                        let selected_text = if !is_bound {
                            format!("{}: {}", agent_short_label(agent), tr("未設定"))
                        } else if let Some(acc) =
                            selected_account.and_then(|id| self.accounts.get(id))
                        {
                            format!("{}: {}", agent_short_label(agent), acc.menu_label())
                        } else {
                            format!("{}: {}", agent_short_label(agent), tr("このマシン"))
                        };
                        let mut next_choice: Option<Option<Option<Uuid>>> = None;
                        egui::ComboBox::from_id_salt(("acct-bind", scope, *agent))
                            .selected_text(selected_text)
                            .width(175.0)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(!is_bound, tr("未設定")).clicked() {
                                    next_choice = Some(None);
                                }
                                if ui
                                    .selectable_label(
                                        is_bound && selected_account.is_none(),
                                        tr("このマシン"),
                                    )
                                    .clicked()
                                {
                                    next_choice = Some(Some(None));
                                }
                                for acc in &candidates {
                                    if ui
                                        .selectable_label(
                                            selected_account == Some(acc.id),
                                            acc.menu_label(),
                                        )
                                        .clicked()
                                    {
                                        next_choice = Some(Some(Some(acc.id)));
                                    }
                                }
                            });
                        if let Some(choice) = next_choice {
                            match choice {
                                None => self.clear_account_binding(scope, agent),
                                Some(acc_id) => {
                                    self.set_account_binding(scope, agent, acc_id, locked);
                                }
                            }
                        }
                        if is_bound && ui.checkbox(&mut locked, tr("固定")).changed() {
                            self.set_account_binding(scope, agent, selected_account, locked);
                        }
                    }
                });
            }
        }
    }

    pub(crate) fn ui_terminal_session_tabs(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        struct IndexedProject<'a>(usize, &'a Project);
        impl std::borrow::Borrow<Project> for IndexedProject<'_> {
            fn borrow(&self) -> &Project {
                self.1
            }
        }
        let mut indexed_projects: Vec<IndexedProject<'_>> = self
            .store
            .projects
            .iter()
            .enumerate()
            .map(|(idx, p)| IndexedProject(idx, p))
            .collect();
        sort_column_projects(&mut indexed_projects, &self.session_arrangement);
        let project_indices: Vec<(Uuid, usize)> = indexed_projects
            .into_iter()
            .map(|IndexedProject(idx, p)| (p.id, idx))
            .collect();
        let needle = self.session_search_needle();
        let matching_indices: Vec<usize> = self
            .store
            .sessions
            .iter()
            .enumerate()
            .filter(|(_, session)| self.session_matches_agent_filter(session))
            .filter(|(_, session)| self.session_matches_search(session, &needle))
            .map(|(idx, _)| idx)
            .collect();
        // One pass over the sessions for all three numbers. `status_view` would
        // have built two `String`s per session to tell us the same thing, in a
        // path that runs sixty times a second.
        let mut group_counts = [0usize; 3];
        for &idx in &matching_indices {
            let session = &self.store.sessions[idx];
            let kind = self.session_status_kind_for(session);
            for group in SessionStatusGroup::GROUPS {
                group_counts[group.index()] +=
                    usize::from(self.kind_in_status_group(kind, session, group));
            }
        }
        // A panel label, not a page heading (change 247): this list is
        // also the docked session panel, where this is its only name.
        ui.label(
            RichText::new(tr("プロジェクト別セッション"))
                .size(12.5)
                .color(palette.text_muted),
        );
        // The four things a person can do about a session, as four independent
        // toggles on one row, behind a 「すべて」 that says no filter is on and
        // clears one that is. The icon each group used to carry is the status
        // dot on every row below, so the chip says the word and, when there
        // is anything to count, the count — a row of zeros read as four more
        // things to look at.
        //
        // The count that used to sit beside the title as `⚠ n` is the 要対応
        // chip now: two counts of "needs me" side by side, defined differently,
        // is worse than one.
        let filtering = self.has_session_filters();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if ui
                .selectable_label(
                    !self.status_filter.iter().any(|selected| *selected),
                    RichText::new(tf!("すべて {count}", count = matching_indices.len()))
                        .size(11.5)
                        .color(palette.text),
                )
                .clicked()
            {
                self.clear_status_filter();
            }
            for group in SessionStatusGroup::GROUPS {
                let index = group.index();
                let count = group_counts[index];
                let selected = self.status_filter[index];
                let ink = if count == 0 {
                    palette.text_faint
                } else {
                    palette.status(group.tone())
                };
                let label = if count == 0 {
                    tr(group.message_id()).to_owned()
                } else {
                    format!("{} {count}", tr(group.message_id()))
                };
                let chip = ui
                    .selectable_label(selected, RichText::new(label).size(11.5).color(ink))
                    .on_hover_text(tr(group.hint_id()));
                if chip.clicked() {
                    self.toggle_status_filter(group);
                }
            }
        });
        ui.separator();
        let mut shown = 0usize;
        // The queue is drawn first unless the chips leave 要対応 out, and a
        // session drawn there is not drawn again in its project.
        let pinning = !self.status_filter.iter().any(|selected| *selected)
            || self.status_filter[SessionStatusGroup::NeedsYou.index()];
        // A move inside the column ends as a dock move does: Escape, or a
        // release the window never saw because focus left mid-drag.
        if self.column_drag.is_some() {
            let (escaped, lost) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Escape),
                    !i.pointer.primary_down() && !i.pointer.primary_released(),
                )
            });
            if escaped || lost {
                self.column_drag = None;
            }
        }
        let column_drag = self.column_drag;
        let pointer = ui.input(|i| i.pointer.latest_pos());
        if column_drag.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            // Held at the column's top or bottom edge, a drag scrolls it, so
            // a row can be taken past what is on screen (change 181).
            let view = ui.clip_rect();
            if let Some(pointer) = pointer.filter(|pointer| {
                column_drag.is_some() && view.x_range().contains(pointer.x)
            }) {
                let step = if pointer.y < view.top() + COLUMN_DRAG_EDGE {
                    COLUMN_DRAG_SCROLL_STEP
                } else if pointer.y > view.bottom() - COLUMN_DRAG_EDGE {
                    -COLUMN_DRAG_SCROLL_STEP
                } else {
                    0.0
                };
                if step != 0.0 {
                    ui.scroll_with_delta_animation(
                        egui::vec2(0.0, step),
                        egui::style::ScrollAnimation::none(),
                    );
                    // No input arrives while the pointer is held still.
                    ui.ctx().request_repaint();
                }
            }
            if pinning && !self.attention_order.is_empty() {
                let pinned_sessions: Vec<Session> = matching_indices
                    .iter()
                    .map(|&idx| self.store.sessions[idx].clone())
                    .collect();
                shown += self.ui_pinned_sessions(ui, &pinned_sessions);
            }
            let mut project_targets = ColumnTargets::default();
            for (project_id, proj_idx) in project_indices {
                // Sessions of this project drawn in the pinned section above:
                // still the project's, so they count in its header and keep
                // it from claiming it has none.
                let mut pinned_here = 0;
                let mut project_sessions = matching_indices
                    .iter()
                    .map(|&idx| &self.store.sessions[idx])
                    .filter(|session| session.project_id == project_id)
                    .filter(|session| self.session_matches_filters(session))
                    .filter(|session| {
                        let pinned = pinning && self.attention_since.contains_key(&session.id);
                        pinned_here += usize::from(pinned);
                        !pinned
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                sort_column_sessions(&mut project_sessions, &self.session_arrangement);
                shown += project_sessions.len();
                // A project with nothing to show contributes nothing: not its
                // name, not its path, not its empty line. Four lines each, and
                // the whole point of the filter is the length of this column.
                if filtering && project_sessions.is_empty() && pinned_here == 0 {
                    continue;
                }
                // The rows a session dragged in this project can land among.
                let mut session_targets = ColumnTargets::default();
                let dragging_here = matches!(
                    column_drag,
                    Some(ColumnDrag::Session { project: dragged, .. }) if dragged == project_id
                );
                // A project and its sessions are one card (change 163). Space
                // alone did not group them: the gap between two sessions was
                // the gap between two projects, so the column read as one list.
                let card = card_frame(palette)
                    .inner_margin(egui::Margin::same(SPACE_SM as i8))
                    .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                // One line, laid out from the right so the ＋ and the count
                // keep their place and a long name is what gets cut. The full
                // path is what tells two checkouts of the same name apart, and
                // that is a question asked rarely enough to live under the
                // pointer rather than on every group.
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if small_icon_button(ui, palette, ICON_ADD, tr("セッションを開始")).clicked() {
                            self.open_project_session_setup(project_id);
                        }
                        ui.label(
                            RichText::new(tf!("{p0} 件", p0 = project_sessions.len() + pinned_here))
                                .small()
                                .weak(),
                        );
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new(ICON_PROJECT).color(palette.accent_text));
                            let project = &self.store.projects[proj_idx];
                            // The strongest text in its card: the name used to
                            // be drawn smaller than its own sessions' titles.
                            // It is also the card's grip (change 181).
                            let name = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(&project.name)
                                            .size(15.0)
                                            .strong()
                                            .color(palette.text_strong),
                                    )
                                    .truncate()
                                    .selectable(false)
                                    .sense(egui::Sense::drag()),
                                )
                                .on_hover_ui(|ui| {
                                    ui.label(project.path.display().to_string());
                                    ui.label(tr("ドラッグで並べ替え"));
                                });
                            if name.hovered() && column_drag.is_none() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                            }
                            if name.drag_started() {
                                self.column_drag = Some(ColumnDrag::Project(project_id));
                            }
                        });
                    });
                });
                if project_sessions.is_empty() {
                    if !needle.is_empty() && pinned_here == 0 {
                        ui.label(RichText::new(tr("一致するセッションはありません。")).small().weak());
                    }
                    // The header's ＋ is the whole offer: its count says 0 件,
                    // and a second start below it would say the same twice.
                    return;
                }
                let is_importing = self.background_tasks.iter().any(|key| {
                    matches!(key, BackgroundKey::FullHistoryImport(_))
                });
                // A copy, because the row menus outlive borrows of `self` that
                // the rows take mutably. At most one entry per destination.
                let handoff_launches = self.recent_agent_settings.handoff.clone();
                for (index, candidate) in project_sessions.into_iter().enumerate() {
                    // A hairline between two sessions, none around them: the
                    // card is the edge of the group.
                    if index > 0 {
                        ui.add_space(SPACE_XS);
                        let (rule, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 1.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().hline(
                            rule.x_range(),
                            rule.center().y,
                            egui::Stroke::new(1.0_f32, palette.border_subtle),
                        );
                        ui.add_space(SPACE_XS);
                    }
                    let is_selected = self.selected_session == Some(candidate.id);
                    let is_unread = self.is_session_unread(candidate.id);
                    let cancellation_pending = self.cancellation_pending(candidate.id);
                    let mut select_requested = false;
                    let mut unread_requested = false;
                    let mut requested_handoff = None;
                    let mut close_requested = false;
                    let mut stop_requested = false;
                    let mut worktree_requested = false;
                    let mut row_choice = None;
                    let status = self.status_view(&candidate);
                    let title = session_list_title(
                        &candidate,
                        self.session_prompt_turns
                            .get(&candidate.id)
                            .and_then(|turns| turns.first())
                            .map(|turn| turn.prompt.as_str()),
                    );
                    let renaming = self.renaming_session == Some(candidate.id);
                    let mut rename_requested = false;
                    let mut title_clicked = false;
                    let mut rename_finished = None;
                    let render_restore_options = |ui: &mut egui::Ui, handoff_target: &mut Option<String>| {
                        if cli_provider_for_agent(&candidate.agent).is_some() {
                            ui.separator();
                            for agent in FULL_HISTORY_RESTORE_TARGETS.iter().copied() {
                                if agent != candidate.agent.as_str() {
                                    let button = egui::Button::new(handoff_menu_label(
                                        agent,
                                        handoff_launches.get(agent),
                                    ));
                                    if ui
                                        .add_enabled(!is_importing, button)
                                        .on_hover_text(tf!(
                                            "{p0} へコンパクトな Handoff バンドルで引き継ぎます",
                                            p0 = agent_choice_copy(agent).0
                                        ))
                                        .clicked()
                                    {
                                        *handoff_target = Some(agent.to_owned());
                                        ui.close();
                                    }
                                }
                            }
                        }
                    };
                    // `···`, a right click on the row, and a right click on
                    // its title all open this one list.
                    let row_menu = |ui: &mut egui::Ui,
                                    choice: &mut Option<SessionRowChoice>,
                                    handoff_target: &mut Option<String>| {
                        if let Some(chosen) = session_row_menu(ui, &candidate, cancellation_pending) {
                            *choice = Some(chosen);
                        }
                        render_restore_options(ui, handoff_target);
                    };
                    let mut menu_used = false;
                    // The row's `✕` stands where its time does while the
                    // pointer is on the row or the row is open, so a list of
                    // idle sessions reads as names and ages rather than as a
                    // column of delete buttons. `···` stays put: a menu whose
                    // button vanished under it would close as it opened.
                    let row_active =
                        is_selected || self.hovered_session_row == Some(candidate.id);
                    let session_card = ui.scope_builder(
                        egui::UiBuilder::new()
                            .id_salt(("terminal-session-card", candidate.id))
                            // A drag moves the row among its project's
                            // (change 181); a click still opens it, since
                            // egui counts a click until the pointer moves.
                            .sense(egui::Sense::click_and_drag()),
                        |ui| {
                            // A selectable label takes the click for itself:
                            // the row's second line opened nothing on a click
                            // and no menu on a right click (change 163).
                            ui.style_mut().interaction.selectable_labels = false;
                            egui::Frame::default()
                                .fill(if is_selected {
                                    palette.row_selected
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                                .inner_margin(egui::Margin::symmetric(6, 5))
                                .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.horizontal(|ui| {
                                // The corner first, right to left, so the time
                                // and the controls keep their width and the
                                // title is what gets cut (change 163: the time
                                // used to run past the column's edge).
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 0.0;
                                        // The rare actions sit behind the dots,
                                        // pinned to the far right: the pointer
                                        // leaving the row for an open menu turns
                                        // ✕ and ■ back into the time, and a
                                        // button that moved would carry its menu
                                        // with it.
                                        let menu_res = menu_custom_button(
                                            ui,
                                            egui::Button::new(
                                                RichText::new(ICON_MORE)
                                                    .size(14.0)
                                                    .color(if is_selected {
                                                        palette.selected_secondary_ink()
                                                    } else {
                                                        palette.text_muted
                                                    }),
                                            )
                                            .frame(false)
                                            .min_size(egui::vec2(CONTROL_HEIGHT_SMALL, CONTROL_HEIGHT_SMALL)),
                                            |ui| row_menu(ui, &mut row_choice, &mut requested_handoff),
                                        )
                                        .on_hover_text(tr("その他の操作"));
                                        paint_button_focus(ui, &menu_res, palette);
                                        if row_active {
                                            let close_res = ui.add(
                                                egui::Button::new(
                                                    RichText::new(ICON_CLOSE).size(15.0),
                                                )
                                                .frame(false)
                                                .min_size(egui::vec2(CONTROL_HEIGHT_SMALL, CONTROL_HEIGHT_SMALL)),
                                            );
                                            paint_button_focus(ui, &close_res, palette);
                                            if close_res
                                                .on_hover_text(tr("セッションを削除"))
                                                .clicked()
                                            {
                                                close_requested = true;
                                            }
                                            // Stopping a session no longer
                                            // means opening it first: the
                                            // header's verb, on its row.
                                            // Only a running session can stop:
                                            // ask for the verb, which allocates,
                                            // only then.
                                            if let Some(stop) = (candidate.status
                                                == SessionStatus::Active
                                                || cancellation_pending)
                                                .then(|| session_verb(&candidate, cancellation_pending))
                                                .flatten()
                                                .filter(|verb| verb.action == SessionVerbAction::Stop)
                                            {
                                                if small_icon_button(ui, palette, ICON_STOP, &stop.hint).clicked() {
                                                    stop_requested = true;
                                                }
                                            }
                                        } else {
                                            ui.label(
                                                RichText::new(relative_time(candidate.created_at))
                                                    .size(11.5)
                                                    .color(palette.text_faint),
                                            );
                                        }
                                        // A cut title stops short of the time.
                                        ui.add_space(SPACE_XS);
                                        // A scope of its own, keyed by the
                                        // row, so the title keeps its `Id`
                                        // when hovering swaps the time for ✕:
                                        // a child's `Id` otherwise counts its
                                        // elder siblings, and egui 0.37
                                        // forgets a press on a widget whose
                                        // `Id` moved by the release
                                        // (change 295).
                                        ui.scope_builder(
                                            egui::UiBuilder::new()
                                                .scope_id(ui.scope_id().with("session-row-title"))
                                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                            |ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_XS + 2.0;
                                // The status as a dot in its own colour. The
                                // word is on the line below; the dot is what a
                                // glance down the column reads. On the selected
                                // row the dot is ringed in the selected ink:
                                // a tone's fill alone can measure under the
                                // non-text ratio against the selection colour,
                                // and the ring is what keeps the mark findable
                                // (change 246).
                                let (dot, _) = ui.allocate_exact_size(
                                    egui::vec2(8.0, 8.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(
                                    dot.center(),
                                    4.0,
                                    palette.status(status.tone),
                                );
                                if is_selected {
                                    ui.painter().circle_stroke(
                                        dot.center(),
                                        4.0,
                                        egui::Stroke::new(1.0_f32, palette.selected_ink()),
                                    );
                                }
                                if renaming {
                                    let editor = ui.add(
                                        egui::TextEdit::singleline(&mut self.rename_input)
                                            .hint_text(tr("セッション名"))
                                            .desired_width(ui.available_width()),
                                    );
                                    if self.rename_needs_focus {
                                        editor.request_focus();
                                        self.rename_needs_focus = false;
                                    }
                                    let cancelled = ui
                                        .input(|input| input.key_pressed(egui::Key::Escape));
                                    if cancelled {
                                        rename_finished = Some(false);
                                    } else if editor.lost_focus() {
                                        // Committing on blur as well as on Enter
                                        // keeps a typed name from being lost by
                                        // clicking away from the editor.
                                        rename_finished = Some(true);
                                    }
                                } else {
                                    let title = ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(&title)
                                                .strong()
                                                .size(13.5)
                                                // Every title on this list is
                                                // already bold, so an unread one
                                                // is told apart by ink rather
                                                // than by weight: the row a
                                                // person has not read yet is the
                                                // one written in the strongest
                                                // ink the theme has. On the
                                                // selected row the two arms
                                                // are the selected inks, which
                                                // are these same values taken
                                                // by their selected names.
                                                .color(if is_unread {
                                                    palette.text_strong
                                                } else if is_selected {
                                                    palette.selected_secondary_ink()
                                                } else {
                                                    palette.text
                                                }),
                                            )
                                            .truncate()
                                            .sense(egui::Sense::click()),
                                        )
                                        .on_hover_text(if is_unread {
                                            tf!("{title}\n\n未読 · ダブルクリックで名前を変更", title = title)
                                        } else {
                                            tf!("{title}\n\nダブルクリックで名前を変更", title = title)
                                        });
                                    if title.double_clicked() {
                                        self.pending_history_open = None;
                                        rename_requested = true;
                                    } else if title.clicked() {
                                        title_clicked = true;
                                        let delay = ui.ctx().options(|options| options.input_options.max_double_click_delay);
                                        self.pending_history_open = Some((candidate.id, ui.input(|input| input.time) + delay));
                                        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(delay));
                                    }
                                    // The title takes clicks for its rename,
                                    // so a right click on it would otherwise
                                    // open nothing.
                                    title.context_menu(|ui| {
                                        menu_used = true;
                                        row_menu(ui, &mut row_choice, &mut requested_handoff);
                                    });
                                }
                                            },
                                        );
                                    },
                                );
                            });
                            // On the selected row the whole second line
                            // takes the selected secondary ink: the muted,
                            // tone, and branch inks measure under AA against
                            // the selection colour, and the state is still
                            // carried by the word and the ringed dot above
                            // (change 246).
                            let second_ink = if is_selected {
                                palette.selected_secondary_ink()
                            } else {
                                palette.text_muted
                            };
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_XS;
                                ui.add_space(14.0);
                                if is_selected {
                                    // `agent_chip` with the row's ink for its
                                    // fallback word, spelled out here: the
                                    // helper's vendor ink measures under AA
                                    // on the selection colour, and the
                                    // helper itself lives behind the launch
                                    // gates in `src/agents.rs`, which this
                                    // change does not touch (change 246).
                                    let label = agent_short_label(&candidate.agent);
                                    // The chip's size, as `agent_chip` takes
                                    // it: a parameter, not a `.size(…)` of
                                    // its own, so it stays the helper's call.
                                    let chip_size = 10.5;
                                    match agent_icon_texture(ui.ctx(), &candidate.agent) {
                                        Some(texture) => {
                                            ui.add(egui::Image::new((
                                                texture.id(),
                                                egui::vec2(chip_size + 4.0, chip_size + 4.0),
                                            )))
                                            .on_hover_text(label);
                                        }
                                        None => {
                                            ui.label(
                                                RichText::new(label)
                                                    .size(chip_size)
                                                    .color(second_ink),
                                            )
                                            .on_hover_text(label);
                                        }
                                    }
                                } else {
                                    agent_chip(ui, &candidate.agent, 10.5, palette);
                                }
                                ui.label(RichText::new("·").size(11.5).color(second_ink));
                                // Four words for fourteen states: which one it
                                // is, is the hover's to say.
                                // A working agent also says for how long
                                // (change 278).
                                let state = self.with_working_time(
                                    &status.label,
                                    candidate.id,
                                    Instant::now(),
                                );
                                ui.label(RichText::new(state).size(11.5).color(
                                    if is_selected {
                                        second_ink
                                    } else {
                                        palette.status(status.tone)
                                    },
                                ))
                                .on_hover_text(&status.hint);
                                // The branch only when the session runs in a
                                // worktree: in the project's own checkout it is
                                // the project row's branch and says nothing new.
                                if let Some(path) = &candidate.worktree_path {
                                    let location = candidate
                                        .branch
                                        .as_deref()
                                        .map(str::to_owned)
                                        .or_else(|| {
                                            path.file_name()
                                                .and_then(|name| name.to_str())
                                                .map(str::to_owned)
                                        })
                                        .unwrap_or_else(|| path.display().to_string());
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!("{ICON_BRANCH} {location}"))
                                                .size(11.5)
                                                .color(if is_selected {
                                                    second_ink
                                                } else {
                                                    palette.branch
                                                }),
                                        )
                                        .truncate(),
                                    );
                                }
                            });
                            self.session_removal_confirmation(ui, candidate.id);
                                });
                        },
                    );
                    // Geometric, not `hovered()`: the pointer on the row's own
                    // buttons is still on the row.
                    if ui.rect_contains_pointer(session_card.response.rect) {
                        self.hovered_session_row = Some(candidate.id);
                    } else if self.hovered_session_row == Some(candidate.id) {
                        self.hovered_session_row = None;
                    }
                    if dragging_here {
                        session_targets.push(candidate.id, session_card.response.rect);
                    }
                    if session_card.response.drag_started() {
                        self.column_drag = Some(ColumnDrag::Session {
                            project: project_id,
                            session: candidate.id,
                        });
                    }
                    let session_card_response = session_card.response.on_hover_text(tr(
                        "クリックでターミナル表示 · ダブルクリックで名前を変更 · ドラッグで並べ替え",
                    ));
                    // A double click is easy to miss, and the title it lands on
                    // is small. The same actions are on the card's context menu so
                    // they can be found without knowing the gesture.
                    session_card_response.context_menu(|ui| {
                        menu_used = true;
                        row_menu(ui, &mut row_choice, &mut requested_handoff);
                    });
                    if menu_used {
                        self.pending_history_open = None;
                    }
                    match row_choice {
                        Some(SessionRowChoice::Rename) => rename_requested = true,
                        Some(SessionRowChoice::Worktree) => worktree_requested = true,
                        Some(SessionRowChoice::MarkUnread) => unread_requested = true,
                        Some(SessionRowChoice::Stop) => stop_requested = true,
                        Some(SessionRowChoice::Remove) => close_requested = true,
                        None => {}
                    }
                    if session_card_response.clicked()
                        && !title_clicked
                        && !close_requested
                        && !stop_requested
                        && !worktree_requested
                        && !rename_requested
                        && !menu_used
                        && requested_handoff.is_none()
                    {
                        select_requested = true;
                    }
                    match rename_finished {
                        Some(true) => self.commit_session_rename(),
                        Some(false) => self.cancel_session_rename(),
                        None => {}
                    }
                    if rename_requested {
                        self.pending_history_open = None;
                        self.begin_session_rename(&candidate);
                    }
                    if unread_requested {
                        self.mark_session_unread(candidate.id);
                    }
                    if select_requested {
                        self.open_session_in_terminal(candidate.id);
                    }
                    if let Some(target) = requested_handoff {
                        self.handoff_managed_session(candidate.id, &target);
                    }
                    if stop_requested {
                        self.stop_session(candidate.id);
                    }
                    if close_requested {
                        self.request_session_removal(candidate.id);
                    }
                    if worktree_requested {
                        self.open_project_worktrees(project_id);
                    }
                }
                    });
                if let Some(drag) = column_drag.filter(|_| dragging_here) {
                    // Only over its own card: a session never changes project.
                    let inside = pointer.filter(|pointer| card.response.rect.contains(*pointer));
                    let slot = session_targets.slot(drag.moved(), inside);
                    let span = card.response.rect.shrink(SPACE_SM).x_range();
                    self.ui_column_drop(
                        ui,
                        drag,
                        &session_targets,
                        slot,
                        span,
                        2.0 * SPACE_XS + 1.0,
                        false,
                    );
                }
                if matches!(column_drag, Some(ColumnDrag::Project(_))) {
                    project_targets.push(project_id, card.response.rect);
                }
                ui.add_space(SPACE_SM);
            }
            if let Some(drag) = column_drag.filter(|drag| matches!(drag, ColumnDrag::Project(_))) {
                let inside = pointer.filter(|pointer| view.contains(*pointer));
                let slot = project_targets.slot(drag.moved(), inside);
                self.ui_column_drop(ui, drag, &project_targets, slot, view.x_range(), SPACE_SM, false);
            }
            if !needle.is_empty() && matching_indices.is_empty() {
                ui.label(RichText::new(tr("検索条件に一致するセッションはありません。")).weak());
            } else if self.store.sessions.is_empty() {
                // A person with no sessions is not being filtered, so this
                // wins over anything the filter would have said.
                ui.label(RichText::new(tr("セッションはまだありません。プロジェクトから起動してください。")).weak());
            } else if filtering {
                // A list that hides things says so, and says how to stop.
                // Anything less is a list that has silently lost sessions.
                if shown == 0 {
                    ui.label(
                        RichText::new(tr("選んだ状態のセッションはありません"))
                            .small()
                            .color(palette.text_muted),
                    );
                    if ui.button(tr("フィルタを解除")).clicked() {
                        self.clear_session_filters();
                    }
                } else {
                    ui.label(
                        RichText::new(tf!("{p0} 件を非表示中", p0 = self.store.sessions.len().saturating_sub(shown)))
                            .size(11.5)
                            .color(palette.text_faint),
                    );
                }
            }
        });
        if let Some((session, deadline)) = self.pending_history_open {
            let now = ui.input(|input| input.time);
            if !self.session_library_open {
                self.pending_history_open = None;
            } else if now >= deadline {
                self.pending_history_open = None;
                self.open_session_in_terminal(session);
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(deadline - now));
            }
        }
        // Wherever it was released, the drag is over.
        if self.column_drag.is_some() && ui.input(|i| i.pointer.primary_released()) {
            self.column_drag = None;
        }
    }

    pub(crate) fn ui_terminal_panel(&mut self, ui: &mut egui::Ui, session: &Session) {
        self.ui_terminal_pane(ui, session, false);
    }

    /// One terminal with its header. `split` when it is one of several
    /// (change 226): it then carries a grip and ✕, the focused one is framed,
    /// and only the focused one types, polls for its echo, and resolves paths.
    pub(crate) fn ui_terminal_pane(&mut self, ui: &mut egui::Ui, session: &Session, split: bool) {
        let palette = self.store.theme.palette();
        let session_id = session.id;
        let focused = if self.workspace_initialized {
            self.workspace.active() == Some(&WorkspaceTab::Session(session_id))
        } else {
            !split || self.selected_session == Some(session_id)
        };
        if focused {
            self.focused_terminal_pane_frame(ui.ctx(), session);
        }
        let cancellation_pending = self.cancellation_pending(session_id);
        let project = self
            .store
            .projects
            .iter()
            .find(|project| project.id == session.project_id)
            .cloned();
        let project_name = project
            .as_ref()
            .map(|project| project.name.clone())
            .unwrap_or_else(|| tr("登録されていないプロジェクト").into());
        let mut status = self.status_view(session);
        // The open pane's heading says how long its agent has worked
        // (change 278).
        status.label = self.with_working_time(&status.label, session_id, Instant::now());
        let title = session_list_title(
            session,
            self.session_prompt_turns
                .get(&session_id)
                .and_then(|turns| turns.first())
                .map(|turn| turn.prompt.as_str()),
        );
        let activity = self.session_activity_for(session_id);
        // The place, once, small: the header below names the session, so the
        // project is said here and nowhere else in the pane. Each step opens
        // the column down to it and scrolls there.
        self.ui_session_crumb(ui, palette, session, &project_name, &title);
        // The pane's own header, on one line: what you are looking at on the
        // left, what you can do to it pinned to the right. The actions never
        // move as the status changes, because a control that walks along the
        // row as a session runs is a control that has to be found again each
        // time. The agent and project used to be said twice, in the title and
        // again on a line of their own; the title is the conversation now, so
        // the rest follows it once.
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                // The state verb owns the corner. Its word is visible outright,
                // and the slot does not move as the status changes — the verb
                // that lives there is what changes.
                if let Some(verb) = session_verb(session, cancellation_pending) {
                    let loud = verb_is_loud(&verb, &session.status, cancellation_pending, activity);
                    let response = verb_button(ui, palette, verb.icon, verb.label, loud)
                        .on_hover_text(verb.hint);
                    if response.clicked() {
                        match verb.action {
                            SessionVerbAction::Stop => self.stop_session(session_id),
                            SessionVerbAction::Start => self.start_session(session_id),
                            SessionVerbAction::ResumeNative => {
                                self.resume_managed_native_session(session_id)
                            }
                        }
                    }
                }
                if split && small_icon_button(ui, palette, ICON_CLOSE, tr("画面から外す")).clicked()
                {
                    self.close_pane(session_id);
                }
                let _ = ui
                    .menu_button(RichText::new(ICON_MORE).size(16.0), |ui| {
                        // The pane covers reading and typing. What is left is
                        // what only a real terminal window can do, and the item
                        // says so rather than naming the app twice next to
                        // "ターミナルを表示".
                        if ui
                            .button(tr("Terminal.app で開く（マウス操作・tmux 操作用）"))
                            .clicked()
                        {
                            let tmux_name = session.tmux_name.clone();
                            self.request_system_action(tr("ターミナルを開く"), move || {
                                open_tmux(&tmux_name)
                            });
                            ui.close();
                        }
                        // Selecting text covers what is on screen. Everything
                        // tmux still holds is more than a drag can reach, so it
                        // gets its own item.
                        if ui.button(tr("表示中のログをすべてコピー")).clicked() {
                            let text = self.pty_terminals.plain_text(session_id).or_else(|| {
                                self.terminal_layouts
                                    .get(&session_id)
                                    .map(|lines| terminal_plain_text(lines))
                            });
                            if let Some(text) = text {
                                ui.ctx().copy_text(text);
                                self.notice_briefly(tr("ターミナルのログをコピーしました。"));
                            }
                            ui.close();
                        }
                        if ui.button(tr("今すぐ同期")).clicked() {
                            self.sync_session_output_now(session_id);
                            ui.close();
                        }
                        if ui.button(tr("直近のエラーをエージェントに送る")).clicked()
                        {
                            self.send_recent_terminal_error_to_agent(session_id);
                            ui.close();
                        }
                        if let Some(ref wt) = session.worktree_path {
                            ui.separator();
                            ui.label(RichText::new(tr("外部エディタで開く")).small().weak());
                            for ide in ExternalIde::ALL {
                                if ui.button(ide.label()).clicked() {
                                    self.open_in_external_ide_action(wt, ide, None);
                                    ui.close();
                                }
                            }
                        }
                        if let (Some(project), Some(ref wt), Some(ref branch)) =
                            (&project, &session.worktree_path, &session.branch)
                        {
                            ui.separator();
                            if ui.button(tr("worktree を main にマージ…")).clicked() {
                                self.pending_land_worktree =
                                    Some((project.id, wt.clone(), branch.clone()));
                                ui.close();
                            }
                            if self.tools.gh && ui.button(tr("プルリクエストを作成…")).clicked()
                            {
                                self.pending_pr_modal = Some((
                                    project.id,
                                    wt.clone(),
                                    format!("feat: changes from {branch}"),
                                    String::new(),
                                    false,
                                ));
                                ui.close();
                            }
                        }
                        if let Some(project) = &project {
                            let wt_to_check =
                                session.worktree_path.as_deref().unwrap_or(&project.path);
                            if let Some(running) = self.running_run_session(wt_to_check) {
                                ui.separator();
                                if ui.button(tr("実行スクリプトを停止")).clicked() {
                                    self.stop_session(running);
                                    ui.close();
                                }
                            } else if let Some(script) = self.cached_run_script_for(wt_to_check) {
                                ui.separator();
                                if ui
                                    .button(tr("実行スクリプト (.operon/run.sh) を起動…"))
                                    .clicked()
                                {
                                    let script = script.clone();
                                    self.pending_run_script = Some(PendingRunScript {
                                        project: project.id,
                                        worktree: wt_to_check.to_path_buf(),
                                        script,
                                    });
                                    ui.close();
                                }
                            }
                        }
                        if let Some(ref _wt) = session.worktree_path {
                            if !self.session_checkpoints.contains_key(&session_id) {
                                self.refresh_checkpoints(session_id);
                            }
                            ui.separator();
                            ui.label(RichText::new(tr("チェックポイント")).small().weak());
                            if ui.button(tr("手動チェックポイントを作成")).clicked() {
                                self.capture_checkpoint(session_id, tr("手動作成"));
                                self.notice_briefly(tr("チェックポイントを作成しました。"));
                                ui.close();
                            }
                            let checkpoints = self
                                .session_checkpoints
                                .get(&session_id)
                                .cloned()
                                .unwrap_or_default();
                            if !checkpoints.is_empty() {
                                let mut restore_commit = None;
                                let mut copy_diff_commit = None;
                                ui.menu_button(
                                    tr("チェックポイントへロールバック"),
                                    |ui| {
                                        for cp in checkpoints.iter().rev().take(5) {
                                            let label =
                                                format!("{} (Turn {})", cp.summary, cp.turn_index);
                                            ui.horizontal(|ui| {
                                                if ui.button(&label).clicked() {
                                                    restore_commit = Some(cp.commit.clone());
                                                    ui.close();
                                                }
                                                if ui.button(tr("差分")).clicked() {
                                                    copy_diff_commit = Some(cp.commit.clone());
                                                    ui.close();
                                                }
                                            });
                                        }
                                    },
                                );
                                if let Some(commit) = restore_commit {
                                    self.restore_checkpoint(session_id, &commit);
                                }
                                if let Some(commit) = copy_diff_commit {
                                    self.copy_checkpoint_diff(session_id, commit);
                                }
                            }
                        }
                    })
                    .response
                    .on_hover_text(tr("その他の操作"));
                // A folded side panel is reopened from here; an open one is
                // folded from its own tab row, next to what it hides.
                if !self.show_session_inspector
                    && icon_button(ui, palette, ICON_FOLDER_OPEN, tr("サイドパネルを表示"))
                        .clicked()
                {
                    self.show_session_inspector = true;
                }
                ui.add_space(SPACE_SM);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_XS;
                    if split {
                        let grip = ui
                            .add(
                                egui::Label::new(
                                    RichText::new(ICON_DRAG_HANDLE)
                                        .size(13.5)
                                        .color(palette.text_muted),
                                )
                                .selectable(false)
                                .sense(egui::Sense::click_and_drag()),
                            )
                            .on_hover_text(tr("ドラッグして分割位置を変更"));
                        if grip.dragged() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        } else if grip.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                        }
                        if grip.drag_started() {
                            self.workspace_drag = Some(WorkspaceTab::Session(session_id));
                        }
                    }
                    agent_chip(ui, &session.agent, 12.0, palette);
                    if let Some(account) = self
                        .accounts
                        .account_of_session(session_id)
                        .and_then(|id| self.accounts.get(id))
                    {
                        account_chip(ui, palette, account, split);
                    }
                    if split {
                        // The tab already names the session. Keep a narrow
                        // group's action row bounded instead of repeating it.
                        status_chip(ui, &status, 12.5, palette);
                        if let Some(branch) = &session.branch {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(branch).size(12.0).color(palette.branch),
                                )
                                .truncate(),
                            )
                            .on_hover_text(format!("{project_name} / {branch}"));
                        }
                    } else {
                        let goal = session_display_goal(&session.goal);
                        let heading = ui.add(
                            egui::Label::new(
                                RichText::new(&title)
                                    .size(15.0)
                                    .strong()
                                    .color(palette.text_strong),
                            )
                            .truncate(),
                        );
                        // Truncated, the label shows the title itself.
                        if !goal.trim().is_empty() && goal != title {
                            heading.on_hover_text(goal);
                        }
                        status_chip(ui, &status, 12.5, palette);
                        if let Some(branch) = &session.branch {
                            meta_separator(ui, palette);
                            ui.label(
                                RichText::new(format!("{ICON_BRANCH} {branch}"))
                                    .size(12.0)
                                    .color(palette.branch),
                            );
                        }
                        self.ui_session_ports(ui, palette, session);
                        self.ui_session_meter(ui, palette, session);
                    }
                });
            });
        });
        // One rule and nothing either side of it: the terminal is what the
        // header is about, so it starts right under it (change 139).
        hairline(ui, palette);
        self.ensure_initial_prompt_turn(session_id);
        // The views about this session are docked around the workspace, not
        // in this row: the terminal takes all of it (change 145).
        let terminal_w = ui.available_width();

        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(terminal_w, ui.available_height()),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    // This frame deliberately consumes every remaining pixel in the right
                    // workspace. It is the terminal viewport itself, not a preview card.
                    // Named from the session alone, not derived from this `Ui`:
                    // the pane and the timeline beside it are anonymous siblings
                    // and therefore share `ui.id`, so anything hashed off it is
                    // one careless key away from colliding with the other pane.
                    let terminal_id = egui::Id::unique(("terminal-pane", session_id));
                    // Among several, each terminal is already held to its
                    // minimum by the layout; the floor is the single one's.
                    let terminal_height =
                        ui.available_height().max(if split { 0.0 } else { 320.0 });
                    ui.set_min_width(terminal_w);
                    let cell = terminal_cell_size(ui);
                    if focused {
                        self.switch_terminal_path_cache(session_id);
                    }
                    if self.selected_session.is_none() {
                        self.selected_session = Some(session_id);
                    }
                    // Read before the frame: the caret the rows draw is a row of
                    // the buffer, so the rows themselves have to know it.
                    let cursor = self.terminal_cursors.get(&session_id).copied();
                    if self.try_ui_vt_terminal_pane(
                        ui,
                        session,
                        split,
                        focused,
                        terminal_id,
                        terminal_w,
                        terminal_height,
                        cell,
                        palette,
                    ) {
                        return;
                    }

                    self.request_initial_pane_output_if_needed(session);
                    let pane = egui::vec2(terminal_w, terminal_height);
                    self.forward_terminal_wheel(ui, session_id, cursor, pane, cell);

                    let fallback_holder = if self.terminal_layouts.contains_key(&session_id)
                        || self.terminal_fallback_layouts.contains_key(&session_id)
                    {
                        None
                    } else {
                        self.session_output
                            .get(&session_id)
                            .map(|raw| terminal_line_layouts(raw, palette))
                    };
                    let lines = if let Some(lines) = self.terminal_layouts.get(&session_id) {
                        Some(lines.as_slice())
                    } else if let Some(fallback) = self.terminal_fallback_layouts.get(&session_id) {
                        Some(fallback.as_slice())
                    } else {
                        fallback_holder.as_deref()
                    };

                    let generation = self
                        .terminal_output_generations
                        .get(&session_id)
                        .copied()
                        .unwrap_or(0);
                    let search_overlay = terminal_search_overlay_from(
                        self.terminal_search.get(&session_id),
                        palette,
                    );
                    let no_paths = HashMap::new();
                    let resolved_paths_ref: &HashMap<String, Option<PathBuf>> = if focused {
                        &self.resolved_paths
                    } else if let Some(cache) = self.terminal_path_caches.get(&session_id) {
                        cache
                    } else {
                        &no_paths
                    };
                    let theme = self.store.theme;
                    let line_ids = if self.terminal_layouts.contains_key(&session_id) {
                        self.terminal_line_ids.get(&session_id).map(Vec::as_slice)
                    } else {
                        None
                    };
                    let raw_output = self.session_output.get(&session_id).map(String::as_str);
                    let cache = &mut self.terminal_pane_render_cache;

                    let (terminal_rect, (hovered_target, unresolved, caret, caret_glyph)) = {
                        let border = if split {
                            egui::Stroke::new(
                                2.0_f32,
                                if focused {
                                    palette.accent
                                } else {
                                    palette.terminal_border
                                },
                            )
                        } else {
                            egui::Stroke::new(1.0_f32, palette.terminal_border)
                        };
                        let terminal = egui::Frame::default()
                            .fill(palette.terminal_bg)
                            .stroke(border)
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                let viewport = egui::vec2(
                                    ui.available_width(),
                                    (terminal_height - 18.0).max(1.0),
                                );
                                ui.set_min_size(viewport);
                                match lines {
                                    Some(lines) => {
                                        let mut unresolved = Vec::new();
                                        let context = TerminalPaneContext {
                                            session_id,
                                            output_generation: generation,
                                            theme,
                                            line_ids,
                                            cache,
                                        };
                                        let hovered = terminal_rows(
                                            ui,
                                            lines,
                                            viewport,
                                            cell.y,
                                            search_overlay,
                                            &mut TerminalLinkOverlay {
                                                resolved: resolved_paths_ref,
                                                unresolved: &mut unresolved,
                                                palette,
                                                raw_output,
                                            },
                                            cursor,
                                            Some(context),
                                        );
                                        (
                                            hovered.hovered,
                                            unresolved,
                                            hovered.caret,
                                            hovered.caret_glyph,
                                        )
                                    }
                                    None => {
                                        let placeholder = terminal_empty_placeholder(
                                            &session.status,
                                            self.terminal_capture_missing.contains(&session_id),
                                        );
                                        ui.label(
                                            RichText::new(placeholder).color(palette.text_muted),
                                        );
                                        (None, Vec::new(), None, TerminalCaretGlyph::default())
                                    }
                                }
                            });
                        (terminal.response.rect, terminal.inner)
                    };
                    // Once the pane has jumped, the request is spent: keeping it would undo
                    // the next scroll a person makes by hand.
                    if let Some(search) = self.terminal_search.get_mut(&session_id) {
                        search.scroll_to = None;
                    }
                    self.ui_terminal_search(ui, palette, session_id);
                    // A size still settling is sent from a later frame; wake
                    // for it, or a window left still would keep the old grid
                    // until something else repaints.
                    if let Some(wait) = self.request_terminal_resize(
                        session_id,
                        terminal_grid_size(terminal_rect.size(), cell),
                    ) {
                        ui.ctx().request_repaint_after(wait);
                    }
                    if focused {
                        self.unresolved_paths.extend(unresolved);
                    }
                    let terminal_response =
                        ui.interact(terminal_rect, terminal_id, egui::Sense::click());
                    let modifiers = ui.input(|input| input.modifiers);
                    let has_open_modifier = is_terminal_open_modifier(&modifiers);
                    // Keys go to the focused terminal only, whichever egui
                    // last gave the keyboard to.
                    if !focused && terminal_response.has_focus() {
                        terminal_response.surrender_focus();
                    }

                    // The pane owns typing, so an ordinary click still only takes focus: an
                    // agent being talked to must not lose the keyboard because a stack
                    // trace happened to be under the pointer. Holding ⌘ (Command) or ⌥ (Option)
                    // says "open this", which is the gesture the screen was agreed on.
                    if let Some(kind) = hovered_target.clone() {
                        if has_open_modifier {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if terminal_response.clicked() {
                            self.open_clicked_terminal_target(&modifiers, kind.clone());
                        }
                        if terminal_response.secondary_clicked() {
                            let pointer = ui.input(|input| input.pointer.interact_pos());
                            self.open_terminal_path_menu(session_id, &kind, pointer);
                        }
                    }
                    // Only a pane that lacks the keyboard asks for it: egui
                    // 0.37's `request_focus` interrupts the IME, and a click
                    // into the pane already composing would drop the
                    // half-typed text (change 295).
                    let has_focus = terminal_response.has_focus();
                    if terminal_response.clicked()
                        && !has_open_modifier
                        && session.status == SessionStatus::Active
                        && !has_focus
                    {
                        terminal_response.request_focus();
                    }
                    // ⌘J opened this session for an answer: the keyboard
                    // follows, once, so the reply can be typed straight away.
                    if self.terminal_focus_request == Some(session_id) {
                        self.terminal_focus_request = None;
                        if session.status == SessionStatus::Active && !has_focus {
                            terminal_response.request_focus();
                        }
                    }
                    self.ui_terminal_path_menu(ui, session_id);

                    // Where a composition parks: on the caret the rows drew
                    // this frame, and when the caret's row was scrolled out
                    // of the viewport, clamped inside the pane as before —
                    // a box off the pane's edge is worse than an approximate
                    // anchor.
                    let padded = egui::Rect::from_min_max(
                        egui::pos2(terminal_rect.min.x + 8.0, terminal_rect.min.y + 8.0),
                        egui::pos2(terminal_rect.max.x - 8.0, terminal_rect.max.y - 8.0),
                    );
                    let fallback = egui::Rect::from_min_size(
                        egui::pos2(
                            padded.max.x.min(
                                terminal_rect.min.x
                                    + 8.0
                                    + cursor.as_ref().map_or(0, |cursor| cursor.x) as f32 * cell.x,
                            ),
                            padded.max.y.min(
                                terminal_rect.min.y
                                    + 8.0
                                    + cursor.as_ref().map_or(0, |cursor| cursor.y) as f32 * cell.y,
                            ),
                        ),
                        cell,
                    )
                    .intersect(padded);
                    let anchor = caret.unwrap_or(fallback);
                    // A composition belongs to the pane that holds the keyboard,
                    // and to no frame after it lets go. Leaving the pane ends the
                    // composition, but the IME says so in a frame this pane no
                    // longer reads input in; kept, the half-typed text stayed on
                    // screen and, on return, read as "still composing" — which
                    // swallows Backspace with nothing left to clear it (change 153).
                    if !terminal_response.has_focus() || terminal_response.gained_focus() {
                        self.terminal_preedits.remove(&session_id);
                    }
                    let preedit = self
                        .terminal_preedits
                        .get(&session_id)
                        .cloned()
                        .unwrap_or_default();

                    if session.status == SessionStatus::Active {
                        // Composition text sits on the same rect the IME claims,
                        // so the candidate window and the underlay agree even
                        // when the caret row was scrolled out of the pane.
                        if !preedit.is_empty() {
                            draw_terminal_preedit(ui, anchor, &preedit, palette);
                        } else if let Some(caret) = caret {
                            // Only a caret in a row this frame drew gets a box:
                            // the rows report nothing when the cursor's row was
                            // scrolled away (change 155). Focused panes paint a
                            // solid theme block with inverted glyph; unfocused
                            // panes paint a 1px hollow outline (change 290).
                            draw_terminal_cursor(
                                ui,
                                caret,
                                caret_glyph.as_str(),
                                terminal_response.has_focus(),
                                palette,
                            );
                        }
                    }

                    if terminal_response.has_focus() {
                        // Unlike a hidden TextEdit, the terminal pane owns IME input too.
                        // This keeps Japanese text committed by macOS available to tmux.
                        // Claimed the way a TextEdit claims it, through the platform
                        // output: egui-winit then allows the IME while the pane is
                        // focused and disallows it — cancelling any composition —
                        // once nothing claims it. A window command here would ask for
                        // a repaint every frame and bypass that record (change 153).
                        // `rect` is where egui-winit puts the candidate window:
                        // on the caret the rows report it inside the
                        // viewport, clamped inside the pane otherwise.
                        ui.ctx().output_mut(|output| {
                            output.ime = Some(egui::output::IMEOutput {
                                // 0.31 had no purpose and egui-winit asked for
                                // `Normal`; `Terminal` would change how macOS
                                // composes (change 295).
                                purpose: egui::IMEPurpose::Normal,
                                rect: anchor,
                                cursor_rect: anchor,
                                should_interrupt_composition: false,
                            });
                        });
                        ui.memory_mut(|memory| {
                            memory.set_focus_lock_filter(
                                terminal_id,
                                egui::EventFilter {
                                    tab: true,
                                    horizontal_arrows: true,
                                    vertical_arrows: true,
                                    escape: true,
                                },
                            );
                        });
                        let is_preediting = !preedit.is_empty();
                        let (inputs, preedit_update) =
                            terminal_input_events(ui.ctx(), is_preediting);
                        match preedit_update {
                            TerminalPreeditUpdate::Set(text) => {
                                self.terminal_preedits.insert(session_id, text);
                            }
                            TerminalPreeditUpdate::Clear => {
                                self.terminal_preedits.remove(&session_id);
                            }
                            TerminalPreeditUpdate::Unchanged => {}
                        }
                        self.queue_terminal_input(session_id, inputs);
                    }
                    // The jump to the newest line belongs to the pane it
                    // scrolls, in the corner a reader's eye ends at.
                    let jump = egui::Rect::from_min_size(
                        terminal_rect.right_bottom() - egui::vec2(96.0, 36.0),
                        egui::vec2(84.0, CONTROL_HEIGHT_SMALL),
                    );
                    if ui
                        .put(
                            jump,
                            egui::Button::new(
                                RichText::new(format!("{ICON_NEXT} {}", tr("最新へ")))
                                    .size(11.5)
                                    .color(palette.text_muted),
                            )
                            .fill(palette.raised)
                            .sense(egui::Sense::click_and_drag()),
                        )
                        .on_hover_text(tr("ターミナルの最新行へ移動"))
                        .clicked()
                    {
                        let total_lines = self.terminal_total_lines(session_id);
                        let search = self.terminal_search.entry(session_id).or_default();
                        search.scroll_to = Some(total_lines.saturating_sub(1));
                        ui.ctx().request_repaint();
                    }
                },
            );
        });
    }

    pub(crate) fn select_default_terminal_session(&mut self) {
        let selected_is_available = self.selected_session.is_some_and(|session_id| {
            self.store
                .sessions
                .iter()
                .any(|session| session.id == session_id)
        });
        if selected_is_available {
            return;
        }
        // A terminal workspace must not open to an empty state while a
        // managed agent is running. Prefer the newest live session, then the
        // newest remaining record when all sessions are finished.
        let session_id = self
            .store
            .sessions
            .iter()
            .rev()
            .find(|session| {
                matches!(
                    session.status,
                    SessionStatus::Starting | SessionStatus::Active | SessionStatus::Unknown
                )
            })
            .or_else(|| self.store.sessions.last())
            .map(|session| session.id);
        if self.selected_session != session_id {
            self.resolved_paths.clear();
            self.negative_path_probed_at.clear();
            self.resolved_paths_generation += 1;
            self.unresolved_paths.clear();
            self.resolved_paths_session = session_id;
            self.selected_session = session_id;
        }
        if let Some(session_id) = session_id {
            self.refresh_session_output(session_id);
        }
    }

    /// The session workspace: the terminal in the middle and every panel on
    /// the edge it is docked to (change 145).
    pub(crate) fn ui_terminal_workspace(&mut self, ui: &mut egui::Ui) {
        self.ui_tab_workspace(ui, false);
    }

    /// The session column with the chosen project's detail in the centre
    /// (change 329), for `Page::Project`.
    pub(crate) fn ui_project_workspace(&mut self, ui: &mut egui::Ui) {
        self.ui_tab_workspace(ui, true);
    }

    /// The central workspace shares one navigation model for sessions and files.
    /// `project_detail` puts the chosen project's detail in the centre in place
    /// of the terminals; the column and the docks are the same either way.
    pub(crate) fn ui_tab_workspace(&mut self, ui: &mut egui::Ui, project_detail: bool) {
        self.take_launch_menu_escape(ui);
        if !self.session_library_open
            || ui.input(|input| input.pointer.any_pressed() || input.key_pressed(egui::Key::Escape))
        {
            self.pending_history_open = None;
        }
        if !self.workspace_initialized {
            self.select_default_terminal_session();
        }
        if self.workspace_project.is_none() {
            let project = self
                .workspace
                .active()
                .and_then(|tab| self.workspace_tab_project(tab))
                .or_else(|| {
                    self.selected_session.and_then(|id| {
                        self.store
                            .sessions
                            .iter()
                            .find(|session| session.id == id)
                            .map(|session| session.project_id)
                    })
                })
                .or(self.selected_project)
                .or_else(|| {
                    registered_projects(&self.store.projects)
                        .next()
                        .map(|project| project.id)
                });
            if let Some(project) = project {
                self.switch_workspace_project(project);
            }
            self.workspace_initialized = true;
        }
        self.sync_workspace_live_sessions();
        // Beside a project's detail no terminal is on screen, and choosing
        // the active tab's session could choose another project's.
        if !self.session_library_open && !project_detail {
            if let Some(WorkspaceTab::Session(id)) = self.workspace.active().cloned() {
                if self.selected_session != Some(id) {
                    self.select_session(id);
                }
            }
        }
        let sessions = &self.store.sessions;
        let documents = &self.open_documents;
        self.workspace.retain(|tab| match tab {
            WorkspaceTab::Session(id) => sessions.iter().any(|s| s.id == *id),
            WorkspaceTab::Document(id) => documents.iter().any(|d| d.id() == *id),
        });
        self.workspace_editor_caches
            .retain(|id, _| self.workspace.groups.iter().any(|group| group.id == *id));
        self.workspace_scrolled_active_tabs
            .retain(|id, _| self.workspace.groups.iter().any(|group| group.id == *id));
        let palette = self.store.theme.palette();
        let area = ui.available_rect_before_wrap();
        // The project column stays on the left; inspector views retain their
        // existing movable docks and shared geometry/size checks.
        self.dock.move_panel(DockPanel::Sessions, DockEdge::Left);
        let selected = self.selected_session.and_then(|id| {
            self.store
                .sessions
                .iter()
                .find(|session| session.id == id)
                .cloned()
        });
        let has_project = selected.as_ref().is_some_and(|session| {
            self.store
                .projects
                .iter()
                .any(|project| project.id == session.project_id)
        });
        let views = (self.show_session_inspector
            && !self.session_library_open
            && !project_detail
            && selected.is_some())
        .then_some(has_project);
        self.dock_area = Some(area);
        let rects = self.dock.rects(area, views);
        let center = rects.center;
        let mut sidebar =
            rects.edges[DockEdge::Left.index()].unwrap_or_else(|| area.with_max_x(area.left()));
        let mut dock_resize_active = false;
        for edge in DockEdge::ALL {
            let Some(rect) = rects.edges[edge.index()] else {
                continue;
            };
            let view = views
                .and_then(|has_project| self.dock.shown_view(edge, has_project))
                .zip(selected.as_ref());
            if edge == DockEdge::Left {
                if let Some(view) = view {
                    let length = rect.height() - DOCK_GAP;
                    let (height, _) =
                        stacked_sidebar_heights(length, self.dock.splits[edge.index()]);
                    sidebar = rect.with_max_y(rect.top() + height);
                    let rule = egui::Rect::from_min_size(
                        sidebar.left_bottom(),
                        egui::vec2(rect.width(), DOCK_GAP),
                    );
                    let inspector = rect.with_min_y(rule.bottom());
                    let response = ui
                        .interact(
                            rule,
                            egui::Id::unique(("dock-split", edge.index())),
                            egui::Sense::drag(),
                        )
                        .on_hover_text(tr("ドラッグして大きさを調整"));
                    let active = response.hovered() || response.dragged();
                    if active {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                    }
                    if response.dragged() {
                        dock_resize_active = true;
                        if length >= SIDEBAR_SECTION_MIN_H + SIDEBAR_PANEL_MIN_H {
                            let delta = response.drag_delta().y;
                            if delta.is_finite() {
                                self.dock.splits[edge.index()] =
                                    ((height + delta) / length).clamp(0.0, 1.0);
                            }
                        }
                    }
                    paint_splitter_h(ui, rule, palette, active);
                    if self.ui_dock_edge(ui, edge, inspector, false, Some(view), palette) {
                        dock_resize_active = true;
                    }
                }
            } else if self.ui_dock_edge(ui, edge, rect, false, view, palette) {
                dock_resize_active = true;
            }
            if self.ui_dock_edge_rule(ui, edge, rect, palette) {
                dock_resize_active = true;
            }
        }
        let escape_drag = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if escape_drag {
            dock_resize_active = false;
        }
        let dock_drag_ended = self.dock_resize_drag && !dock_resize_active;
        self.dock_resize_drag = dock_resize_active;
        if dock_drag_ended {
            self.finish_layout_drag();
        }
        let mut left = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("workspace-projects")
                .max_rect(sidebar)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        left.shrink_clip_rect(sidebar);
        self.ui_workspace_projects(&mut left);
        let mut body = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("workspace-body")
                .max_rect(center)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        body.shrink_clip_rect(center);
        if project_detail {
            self.ui_project_centre(&mut body);
            self.ui_dock_drop(ui, area, palette);
            return;
        }
        if self.session_library_open {
            if self.workspace_divider_drag
                || self.workspace_drag.is_some()
                || self.workspace_column_drag.is_some()
            {
                self.workspace_divider_drag = false;
                self.workspace_drag = None;
                self.workspace_column_drag = None;
                self.finish_layout_drag();
            }
            if body.button(tr("ターミナルに戻る")).clicked() {
                self.session_library_open = false;
            }
            self.ui_history_cli_section(&mut body);
            self.ui_sessions(&mut body);
            self.ui_dock_drop(ui, area, palette);
            return;
        }
        // ⌘W and ⌃Tab are `handle_app_shortcuts`'s, through the keymap
        // (change 272); ⌘S stays with the editor it saves.
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            if let Some(WorkspaceTab::Document(id)) = self.workspace.active().cloned() {
                self.active_document = Some(id);
                self.save_active_document();
            }
        }
        self.terminal_pane_render_cache
            .retain(|id, _| self.store.sessions.iter().any(|s| s.id == *id));
        let layout = self.workspace.rects(center);
        if layout.panes.is_empty() {
            // One row at the top left, where the first tab will appear. A
            // centred right-to-left layout took the whole body and pushed the
            // heading below the window (change 260).
            body.horizontal(|ui| {
                ui.add_enabled_ui(self.workspace_project.is_some(), |ui| {
                    let add = icon_button(ui, palette, ICON_ADD, tr("ターミナルや AI を起動"));
                    add.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            ui.is_enabled(),
                            tr("ターミナルや AI を起動"),
                        )
                    });
                    self.ui_workspace_launch_menu(&add, None);
                });
            });
            body.heading(tr("セッションを選択"));
            body.label(tr("一覧からセッションを選んでください。"));
        }
        let mut any_divider_dragged = false;
        for rule in &layout.rules {
            let response = ui
                .interact(
                    rule.rect,
                    egui::Id::unique(("workspace-divider", rule.index)),
                    egui::Sense::drag(),
                )
                .on_hover_text(tr("ドラッグして大きさを調整"));
            if response.hovered() || response.dragged() {
                ui.ctx().set_cursor_icon(if rule.side_by_side {
                    egui::CursorIcon::ResizeHorizontal
                } else {
                    egui::CursorIcon::ResizeVertical
                });
            }
            if response.dragged() {
                any_divider_dragged = true;
                if let Some(pos) = response.interact_pointer_pos() {
                    let share = if rule.side_by_side {
                        (pos.x - rule.span.left()) / (rule.span.width() - DOCK_GAP)
                    } else {
                        (pos.y - rule.span.top()) / (rule.span.height() - DOCK_GAP)
                    };
                    if share.is_finite() {
                        self.workspace.layout.set_share(rule.index, share);
                    }
                }
            }
            if rule.side_by_side {
                paint_splitter_v(
                    ui,
                    rule.rect,
                    palette,
                    response.hovered() || response.dragged(),
                );
            } else {
                paint_splitter_h(
                    ui,
                    rule.rect,
                    palette,
                    response.hovered() || response.dragged(),
                );
            }
        }
        if escape_drag {
            any_divider_dragged = false;
        }
        let drag_ended = self.workspace_divider_drag && !any_divider_dragged;
        self.workspace_divider_drag = any_divider_dragged;
        if drag_ended {
            self.finish_layout_drag();
        }
        // Each pane's tab row and its tabs, for the reorder drop below.
        let mut tab_strips: Vec<(Uuid, egui::Rect, Vec<egui::Rect>)> = Vec::new();
        for (group, rect) in &layout.panes {
            let mut pane = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("workspace-group", group))
                    .max_rect(*rect)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            pane.shrink_clip_rect(*rect);
            let Some(tabs) = self
                .workspace
                .groups
                .iter()
                .find(|g| g.id == *group)
                .cloned()
            else {
                continue;
            };
            let mut chosen = None;
            let mut close = None;
            let mut tab_rects = Vec::with_capacity(tabs.tabs.len());
            let strip = pane.horizontal(|ui| {
                // Keep the action outside the scrolling and clipped tab region.
                // The region shrinks to its tabs, so the + follows the last
                // one, and grows only to `width`, where the + holds the pane's
                // right edge and the tabs scroll beneath the clip (change 260).
                let width = (ui.available_width() - CONTROL_HEIGHT - SPACE_SM).max(0.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, CONTROL_HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_max_width(width);
                        // Horizontal overflow stops before the plus; the row keeps its natural height.
                        let tab_clip = ui.clip_rect().with_min_x(ui.max_rect().left()).with_max_x(ui.max_rect().right());
                        ui.shrink_clip_rect(tab_clip);
                        egui::ScrollArea::horizontal()
                        .id_salt(("workspace-tabs", group))
                        .auto_shrink([true, true])
                        .animated(false)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                // Compact tabs (change 273): 4px between them.
                                ui.spacing_mut().item_spacing.x = SPACE_XS;
                                for (index, tab) in tabs.tabs.iter().enumerate() {
                                    let (title, hover, dirty) = self.workspace_tab_title(tab);
                                    let active = tabs.active == index;
                                    let tab_frame = egui::Frame::new()
                                        .fill(if active { palette.row_selected } else { palette.card })
                                        .inner_margin(egui::Margin::symmetric(6, 2))
                                        .show(ui, |ui| {
                                            // 4px inside, a 24px row rather than the shared
                                            // 28px one, and the close button at its own 24px
                                            // rather than grown by the shared padding: with the
                                            // margin the tab is the 28px strip (change 273).
                                            ui.spacing_mut().item_spacing.x = SPACE_XS;
                                            ui.spacing_mut().interact_size.y = CONTROL_HEIGHT_SMALL;
                                            ui.spacing_mut().button_padding = egui::Vec2::ZERO;
                                            ui.horizontal(|ui| {
                                                // State wording belongs in the hover, not the tab.
                                                if let WorkspaceTab::Session(id) = tab {
                                                    if self.is_session_pinned(*id) {
                                                        ui.add_sized(
                                                            egui::vec2(SESSION_PIN_SLOT_W, CONTROL_HEIGHT_SMALL),
                                                            egui::Label::new(
                                                                RichText::new(ICON_PIN)
                                                                    .size(11.5)
                                                                    .color(if active {
                                                                        palette.selected_secondary_ink()
                                                                    } else {
                                                                        palette.text_muted
                                                                    }),
                                                            )
                                                            .selectable(false),
                                                        )
                                                        .on_hover_text(tr("ピン留め中"));
                                                    }
                                                    if let Some(session) =
                                                        self.store.sessions.iter().find(|s| s.id == *id)
                                                    {
                                                        let kind = self.session_status_kind_for(session);
                                                        // One mark: the CLI's, its state a dot on it (change 283).
                                                        let surface = if active { palette.row_selected } else { palette.card };
                                                        let session_account = self
                                                            .accounts
                                                            .account_of_session(*id)
                                                            .and_then(|acc_id| self.accounts.get(acc_id));
                                                        session_badge_with_account(ui, palette, &session.agent, kind, SESSION_MARK_SIZE, surface, session_account).on_hover_ui(
                                                            |ui| {
                                                                ui.label(agent_short_label(&session.agent));
                                                                if let Some(acc) = session_account {
                                                                    ui.label(acc.menu_label());
                                                                }
                                                                let view = session_status_view(
                                                                    &self.store.sessions,
                                                                    session,
                                                                    self.cancellation_pending(*id),
                                                                    self.session_activity_for(*id),
                                                                    self.awaiting_first_request.contains(id),
                                                                );
                                                                ui.label(&view.label);
                                                                ui.label(self.with_working_time(
                                                                    &view.hint,
                                                                    *id,
                                                                    Instant::now(),
                                                                ));
                                                            },
                                                        );
                                                        if let Some(acc) = session_account {
                                                            let accent = if acc.color == AccountColor::None {
                                                                if acc.is_api() {
                                                                    AccountColor::Amber.resolve(palette)
                                                                } else {
                                                                    palette.text_muted
                                                                }
                                                            } else {
                                                                acc.color.resolve(palette)
                                                            };
                                                            ui.add(
                                                                egui::Label::new(
                                                                    RichText::new(acc.badge_icon())
                                                                        .size(11.0)
                                                                        .color(accent),
                                                                )
                                                                .selectable(false),
                                                            )
                                                            .on_hover_text(acc.menu_label());
                                                        }
                                                    }
                                                }
                                                let editing = matches!(tab, WorkspaceTab::Session(id)
                                                    if self.renaming_session == Some(*id) && self.rename_in_workspace_tab);
                                                if editing {
                                                    match workspace_session_name_editor(ui, &mut self.rename_input, &mut self.rename_needs_focus, 160.0) {
                                                        Some(true) => self.commit_session_rename(),
                                                        Some(false) => self.cancel_session_rename(),
                                                        None => {}
                                                    }
                                                } else {
                                                let title_color = if active {
                                                    palette.text_strong
                                                } else {
                                                    palette.text
                                                };
                                                let title_galley = ui.fonts_mut(|fonts| {
                                                    fonts.layout_no_wrap(
                                                        title.clone(),
                                                        egui::FontId::proportional(12.0),
                                                        title_color,
                                                    )
                                                });
                                                let raw_width = title_galley.size().x;
                                                let title_width = raw_width.clamp(40.0, 132.0);
                                                let title_widget: egui::WidgetText =
                                                    if raw_width <= 132.0 {
                                                        title_galley.into()
                                                    } else {
                                                        RichText::new(&title)
                                                            .size(12.0)
                                                            .color(title_color)
                                                            .into()
                                                    };
                                                let mut label = ui.add_sized(
                                                    egui::vec2(title_width, CONTROL_HEIGHT_SMALL),
                                                    egui::Label::new(title_widget)
                                                        .truncate()
                                                        .halign(egui::Align::Min)
                                                        .sense(egui::Sense::click_and_drag()),
                                                );
                                                // A truncated label already shows its
                                                // full text on hover; add only what it
                                                // does not say.
                                                if let Some(hover) = hover {
                                                    label = label.on_hover_text(hover);
                                                }
                                                if let WorkspaceTab::Session(id) = tab {
                                                    let mut rename = label.double_clicked();
                                                    let pinned = self.is_session_pinned(*id);
                                                    let mut toggle_pin = false;
                                                    let mut close_from_menu = false;
                                                    label.context_menu(|ui| {
                                                        if menu_item(ui, palette, ICON_EDIT, tr("名前を変更"), false).clicked() {
                                                            rename = true;
                                                            ui.close();
                                                        }
                                                        let (pin_icon, pin) = if pinned { (ICON_UNPIN, tr("ピン留めを外す")) } else { (ICON_PIN, tr("ピン留め")) };
                                                        if menu_item(ui, palette, pin_icon, pin, false).clicked() {
                                                            toggle_pin = true;
                                                            ui.close();
                                                        }
                                                        // As the ×: not on a pinned tab (change 286).
                                                        if !pinned && menu_item(ui, palette, ICON_CLOSE, tr("閉じる"), false).clicked() {
                                                            close_from_menu = true;
                                                            ui.close();
                                                        }
                                                    });
                                                    if close_from_menu {
                                                        close = Some(tab.clone());
                                                    }
                                                    if toggle_pin {
                                                        self.toggle_session_pin(*id);
                                                    }
                                                    if rename {
                                                        if let Some(session) = self.store.sessions.iter().find(|s|s.id==*id).cloned() {
                                                            self.begin_session_rename(&session);
                                                            self.rename_in_workspace_tab = true;
                                                        }
                                                    }
                                                }
                                                if label.clicked() {
                                                    chosen = Some(tab.clone());
                                                }
                                                if label.drag_started() {
                                                    self.workspace_drag = Some(tab.clone());
                                                }
                                                }
                                                if dirty {
                                                    ui.label(
                                                        RichText::new(ICON_UNSAVED)
                                                            .color(palette.accent_text),
                                                    );
                                                }
                                                // A pinned session cannot be closed (change 285); its pin
                                                // sits left of the agent mark (change 321), and × is omitted.
                                                if !matches!(tab, WorkspaceTab::Session(id) if self.is_session_pinned(*id))
                                                    && small_icon_button(
                                                        ui,
                                                        palette,
                                                        ICON_CLOSE,
                                                        tr("タブを閉じる"),
                                                    )
                                                    .clicked()
                                                {
                                                    close = Some(tab.clone());
                                                }
                                            });
                                        });
                                    tab_rects.push(tab_frame.response.rect);
                                    if active {
                                        if self.workspace_scrolled_active_tabs.get(group)
                                            != Some(tab)
                                        {
                                            tab_frame.response.scroll_to_me(None);
                                            self.workspace_scrolled_active_tabs
                                                .insert(*group, tab.clone());
                                        }
                                        let rect = tab_frame.response.rect;
                                        ui.painter().line_segment(
                                            [
                                                egui::pos2(rect.left(), rect.bottom() - 1.0),
                                                egui::pos2(rect.right(), rect.bottom() - 1.0),
                                            ],
                                            egui::Stroke::new(2.0_f32, palette.accent),
                                        );
                                    }
                                }
                            });
                        });
                });
                let add = ui.scope(|ui| {
                    ui.spacing_mut().button_padding.x = 0.0;
                    icon_button(ui, palette, ICON_ADD, tr("ターミナルや AI を起動"))
                }).inner;
                add.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tr("ターミナルや AI を起動")));
                self.ui_workspace_launch_menu(&add, Some(*group));
            });
            tab_strips.push((*group, strip.response.rect, tab_rects));
            if let Some(tab) = chosen {
                self.workspace.select(*group, &tab);
                self.activate_workspace_tab(&tab);
            }
            if let Some(tab) = close {
                self.close_workspace_tab(&tab);
            }
            hairline(&mut pane, palette);
            let active = self
                .workspace
                .groups
                .iter()
                .find(|g| g.id == *group)
                .and_then(|g| g.tabs.get(g.active))
                .cloned();
            if pane.input(|i| {
                i.pointer.primary_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| rect.contains(p))
            }) {
                if let Some(tab) = &active {
                    self.workspace.select(*group, tab);
                    self.activate_workspace_tab(tab);
                }
            }
            match active {
                Some(WorkspaceTab::Session(id)) => {
                    if let Some(session) = self.store.sessions.iter().find(|s| s.id == id).cloned()
                    {
                        if layout.panes.len() == 1 {
                            self.ui_terminal_panel(&mut pane, &session);
                        } else {
                            self.ui_terminal_pane(&mut pane, &session, true);
                        }
                    }
                }
                Some(WorkspaceTab::Document(id)) => {
                    self.active_document = Some(id.clone());
                    self.editor_view = self
                        .workspace_editor_views
                        .get(&id)
                        .copied()
                        .unwrap_or_else(|| {
                            if is_markdown(&id.path) || is_image(&id.path) {
                                EditorView::Preview
                            } else {
                                EditorView::Edit
                            }
                        });
                    if let Some(project) = self
                        .store
                        .projects
                        .iter()
                        .find(|p| p.id == id.project)
                        .cloned()
                    {
                        if self.workspace.active() == Some(&WorkspaceTab::Document(id.clone())) {
                            self.watch_active_document(&project);
                        }
                        let height = pane.available_height();
                        // Existing editor code uses one cache; each visible
                        // group loans its own so siblings cannot evict it.
                        let caches = self.workspace_editor_caches.entry(*group).or_default();
                        std::mem::swap(&mut self.editor_text_layout_cache, &mut caches.0);
                        std::mem::swap(&mut self.markdown_preview_cache, &mut caches.1);
                        self.editor_jump_line = self.workspace_editor_jumps.remove(&id);
                        self.ui_editor(&mut pane, &project, palette, height);
                        if let Some(line) = self.editor_jump_line.take() {
                            self.workspace_editor_jumps.insert(id.clone(), line);
                        }
                        let caches = self.workspace_editor_caches.entry(*group).or_default();
                        std::mem::swap(&mut self.editor_text_layout_cache, &mut caches.0);
                        std::mem::swap(&mut self.markdown_preview_cache, &mut caches.1);
                        self.workspace_editor_views.insert(id, self.editor_view);
                    }
                }
                None => {}
            }
        }
        self.ui_dock_drop(ui, area, palette);
        if let Some(WorkspaceTab::Document(id)) = self.workspace.active().cloned() {
            self.active_document = Some(id);
        }
        if let Some(tab) = self.workspace_drag.clone() {
            let (cancel, released, pos) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Escape)
                        || (!i.pointer.primary_down() && !i.pointer.primary_released()),
                    i.pointer.primary_released(),
                    i.pointer.hover_pos(),
                )
            });
            if cancel {
                self.workspace_drag = None;
                self.finish_layout_drag();
            } else if let Some((p, (group, strip, rects))) = pos.and_then(|p| {
                tab_strips
                    .iter()
                    .find(|(_, strip, _)| strip.contains(p))
                    .map(|found| (p, found))
            }) {
                // Reorder within a tab row (change 354): a vertical bar marks
                // the gap the tab will land in, and the release puts it there.
                let (group, strip) = (*group, *strip);
                let slot = tab_insert_slot(rects, p.x);
                let x =
                    tab_slot_x(rects, slot, strip).clamp(strip.left() + 1.0, strip.right() - 1.0);
                ui.ctx()
                    .layer_painter(egui::LayerId::new(
                        egui::Order::Foreground,
                        egui::Id::unique("workspace-tab-insert"),
                    ))
                    .line_segment(
                        [
                            egui::pos2(x, strip.top() + 2.0),
                            egui::pos2(x, strip.bottom() - 2.0),
                        ],
                        egui::Stroke::new(2.0_f32, palette.accent),
                    );
                if released {
                    let index = self
                        .workspace
                        .groups
                        .iter()
                        .find(|g| g.id == group)
                        .map_or(slot, |g| tab_insert_index(&g.tabs, &tab, slot));
                    if self.workspace.insert_tab(&tab, group, index) {
                        self.follow_tab_drop(group);
                        self.activate_workspace_tab(&tab);
                    }
                    self.workspace_drag = None;
                    self.finish_layout_drag();
                }
            } else {
                let landing = pos.and_then(|p| {
                    layout
                        .panes
                        .iter()
                        .find_map(|(id, r)| pane_drop(p, *r).map(|drop| (*id, *r, drop)))
                });
                if let Some((id, rect, drop)) = landing {
                    let fits = self.workspace.can_move_tab(&tab, id, drop, center);
                    ui.ctx()
                        .layer_painter(egui::LayerId::new(
                            egui::Order::Foreground,
                            egui::Id::unique("workspace-drop"),
                        ))
                        .rect_filled(
                            pane_drop_zone(rect, drop).shrink(SPACE_XS),
                            RADIUS_CARD,
                            if fits {
                                palette.accent.gamma_multiply(0.12)
                            } else {
                                palette.warning.gamma_multiply(0.12)
                            },
                        );
                    egui::Tooltip::always_open(
                        ui.ctx().clone(),
                        ui.layer_id(),
                        egui::Id::unique("workspace-drop-tip"),
                        egui::PopupAnchor::Pointer,
                    )
                    .show(|ui| {
                        ui.label(pane_drop_hint(drop, !fits));
                    });
                    if released && fits && self.workspace.move_tab(&tab, id, drop, center) {
                        self.activate_workspace_tab(&tab);
                    }
                }
                if released {
                    self.workspace_drag = None;
                    self.finish_layout_drag();
                }
            }
        }
    }

    pub(crate) fn ui_workspace_projects(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        ui.spacing_mut().item_spacing.y = SPACE_XS;
        // One start per project, on its own header: the toolbar holds the
        // column-wide one (change 237).
        // The column's own + (change 319). Its top label is a quiet eyebrow
        // below the project names (change 321).
        let mut column_add = None;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(DockPanel::Sessions.label())
                    .size(12.5)
                    .color(palette.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // 履歴 stays at the edge, where the column has always ended.
                if quiet_button(ui, palette, tr("履歴")).clicked() {
                    self.session_library_open = !self.session_library_open;
                }
                let add = small_icon_button(ui, palette, ICON_ADD, tr("追加"));
                column_add = egui::Popup::menu(&add)
                    .id(column_add_menu_id())
                    .show(|ui| Self::ui_column_add_items(ui, palette))
                    .and_then(|response| response.inner);
            });
        });
        if self.workspace_column_drag.is_some()
            && ui.input(|i| {
                i.key_pressed(egui::Key::Escape)
                    || (!i.pointer.primary_down() && !i.pointer.primary_released())
            })
        {
            self.workspace_column_drag = None;
        }
        let drag = self.workspace_column_drag;
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let view_cache = self.ensure_sidebar_view_cache();
        let mut open = None;
        let mut open_status: Option<(Uuid, SidebarGroupCount)> = None;
        let mut fold = None;
        let mut pin = None;
        let mut close = None;
        let mut start_in = None;
        let mut open_detail = None;
        let mut remove_from = None;
        let mut rename_project = None;
        let mut reset_project_name = None;
        let mut project_rename_finished = None;
        let mut move_to: Option<(Uuid, Uuid)> = None;
        let mut regroup = None;
        if !view_cache.has_any_projects {
            ui.label(RichText::new(tr("プロジェクトがありません")).weak());
            if secondary_button(ui, ColumnAdd::Project.label()).clicked() {
                column_add = Some(ColumnAdd::Project);
            }
        }
        egui::ScrollArea::vertical()
            .id_salt("workspace-project-scroll")
            .show(ui, |ui| {
                self.ui_sidebar_session_filters(ui);
                let filtering = view_cache.filtering;
                if filtering && !view_cache.has_matches && view_cache.has_any_projects {
                    ui.label(RichText::new(tr("一致するセッションはありません。")).weak());
                }
                let view = ui.clip_rect();
                if let Some(pos) =
                    pointer.filter(|pos| drag.is_some() && view.x_range().contains(pos.x))
                {
                    let step = if pos.y < view.top() + COLUMN_DRAG_EDGE {
                        COLUMN_DRAG_SCROLL_STEP
                    } else if pos.y > view.bottom() - COLUMN_DRAG_EDGE {
                        -COLUMN_DRAG_SCROLL_STEP
                    } else {
                        0.0
                    };
                    if step != 0.0 {
                        ui.scroll_with_delta_animation(
                            egui::vec2(0.0, step),
                            egui::style::ScrollAnimation::none(),
                        );
                        ui.ctx().request_repaint();
                    }
                }
                let mut targets = ProjectTargets::new(filtering);
                // The rows a dragged session can land among: its project's,
                // of its own pin state.
                let mut session_targets = ColumnTargets::default();
                let dragged_session = match drag {
                    Some(ColumnDrag::Session { project, session }) => {
                        Some((project, self.is_session_pinned(session)))
                    }
                    _ => None,
                };
                // A dragged session that may change project, and the project
                // it came from: every other block is a place to drop it
                // (change 330). A worktree session has none.
                let mut over_other = false;
                let movable = match drag {
                    Some(ColumnDrag::Session { project, session }) => self
                        .store
                        .sessions
                        .iter()
                        .find(|s| s.id == session)
                        .filter(|s| session_can_move(s, &self.store.projects))
                        .map(|_| (project, session)),
                    _ => None,
                };
                for line in &view_cache.lines {
                    let Some((i, in_group)) = self.ui_sidebar_line(ui, line, &mut targets) else {
                        continue;
                    };
                    let project = &view_cache.projects[i];
                    let project_id = project.id;
                    let renaming_project_here = !project.unsorted
                        && self.renaming_project == Some(project_id)
                        && !self.project_rename_in_detail;
                    // Folded until opened (change 311); a filter lists its
                    // matches whatever the fold, and does not change it.
                    let unfolded = project.unfolded;
                    let selected = self.selected_project == Some(project_id);
                    // A heading, not a card (change 245): the project groups
                    // its sessions here; its name opens the detail beside
                    // the column, and no fill makes it look like a card.
                    let card = egui::Frame::new()
                        .inner_margin(project_heading_margin(in_group))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = SIDEBAR_ROW_GAP;
                            ui.spacing_mut().interact_size.y = CONTROL_HEIGHT_SMALL;
                            let heading = ui.horizontal(|ui| {
                                // The app's button padding makes a 14px
                                // icon 25px tall; the heading is 24.
                                ui.spacing_mut().button_padding.y = SPACE_XS;
                                let (icon, tip) = if filtering {
                                    (ICON_DISCLOSURE_OPEN, tr("フィルタ中はすべて表示されます"))
                                } else if unfolded {
                                    (ICON_DISCLOSURE_OPEN, tr("折りたたむ"))
                                } else {
                                    (ICON_DISCLOSURE_CLOSED, tr("展開する"))
                                };
                                if small_icon_button(ui, palette, icon, tip).clicked() && !filtering
                                {
                                    fold = Some(project_id);
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if !renaming_project_here {
                                            if project.unsorted {
                                                // Starts at once at the home
                                                // folder, as a tab strip's +
                                                // does in a pane (change 330).
                                                let add = small_icon_button(
                                                    ui,
                                                    palette,
                                                    ICON_ADD,
                                                    tr("ターミナルや AI を起動"),
                                                );
                                                self.ui_workspace_launch_menu(
                                                    &add,
                                                    LaunchPlace::Unsorted,
                                                );
                                            } else if small_icon_button(
                                                ui,
                                                palette,
                                                ICON_ADD,
                                                tr("セッションを開始"),
                                            )
                                            .clicked()
                                            {
                                                self.open_project_session_setup(project.id);
                                            }
                                            // Drawn right to left, so 要対応
                                            // lands leftmost, nearest the name.
                                            for item in &project.group_counts {
                                                let group = item.group;
                                                let count = item.count;
                                                // Tight, so a short name stays whole
                                                // beside three counts.
                                                let chip =
                                                    status_count_chip(ui, palette, group, count)
                                                        .on_hover_ui(|ui| {
                                                            ui.label(tr(group.message_id()));
                                                            ui.label(tf!("{p0} 件", p0 = count));
                                                        });
                                                if chip.hovered() {
                                                    ui.ctx().set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                if chip.clicked() {
                                                    open_status = Some((project_id, item.clone()));
                                                }
                                            }
                                        }
                                        ui.with_layout(
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                if project.unsorted {
                                                    // Not a drag handle, no
                                                    // detail, no removal.
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&project.name)
                                                                .size(15.0)
                                                                .strong()
                                                                .color(palette.text),
                                                        )
                                                        .truncate()
                                                        .selectable(false),
                                                    )
                                                    .on_hover_text(tr(
                                                        "プロジェクトに属さないセッション · ホームフォルダで動きます",
                                                    ));
                                                    return;
                                                }
                                                if renaming_project_here {
                                                    project_rename_finished =
                                                        workspace_inline_name_editor(
                                                            ui,
                                                            &mut self.project_rename_input,
                                                            &mut self.project_rename_needs_focus,
                                                            ui.available_width().max(48.0),
                                                            CONTROL_HEIGHT_SMALL,
                                                            None,
                                                            tr("プロジェクト名"),
                                                        );
                                                } else {
                                                    let slot = ui.available_rect_before_wrap();
                                                    let label = ui.add(
                                                        // Section level above both the 12.5px panel
                                                        // label and 12px rows (change 321).
                                                        egui::Label::new(
                                                            RichText::new(&project.name)
                                                                .size(15.0)
                                                                .strong()
                                                                .color(if selected {
                                                                    palette.accent_text
                                                                } else {
                                                                    palette.text
                                                                }),
                                                        )
                                                        .truncate()
                                                        .selectable(false),
                                                    );
                                                    let hit_rect = egui::Rect::from_min_max(
                                                        label.rect.min,
                                                        egui::pos2(
                                                            slot.right().max(label.rect.right()),
                                                            label.rect.max.y,
                                                        ),
                                                    );
                                                    let response = ui
                                                        .interact(
                                                            hit_rect,
                                                            egui::Id::unique((
                                                                "workspace-project-heading",
                                                                project_id,
                                                            )),
                                                            egui::Sense::click_and_drag(),
                                                        )
                                                        .on_hover_ui(|ui| {
                                                            ui.label(&project.name);
                                                            ui.label(
                                                                project.path.display().to_string(),
                                                            );
                                                            ui.label(tr(
                                                                "ダブルクリックで名前を変更 · ドラッグで並べ替え",
                                                            ));
                                                        });
                                                    let mut rename_this = response.double_clicked();
                                                    let custom_named = project.name
                                                        != project_default_name(&project.path);
                                                    response.context_menu(|ui| {
                                                        match ui_project_heading_menu(
                                                            ui,
                                                            palette,
                                                            custom_named,
                                                            (&view_cache.groups, in_group),
                                                        ) {
                                                            Some(ProjectHeadingMenuAction::StartSession) => {
                                                                start_in = Some(project_id);
                                                            }
                                                            Some(ProjectHeadingMenuAction::Rename) => {
                                                                rename_this = true;
                                                            }
                                                            Some(ProjectHeadingMenuAction::ResetName) => {
                                                                reset_project_name = Some(project_id);
                                                            }
                                                            Some(ProjectHeadingMenuAction::AddProject) => {
                                                                column_add = Some(ColumnAdd::Project);
                                                            }
                                                            Some(ProjectHeadingMenuAction::Regroup(choice)) => {
                                                                regroup = Some((project_id, choice));
                                                            }
                                                            Some(ProjectHeadingMenuAction::Remove) => {
                                                                remove_from = Some(project_id);
                                                            }
                                                            None => {}
                                                        }
                                                    });
                                                    // The name opens the project's
                                                    // detail beside the column
                                                    // (change 329).
                                                    if rename_this {
                                                        rename_project = Some(project_id);
                                                    } else if response.clicked() {
                                                        open_detail = Some(project_id);
                                                    }
                                                    if response.hovered() && drag.is_none() {
                                                        ui.ctx().set_cursor_icon(
                                                            egui::CursorIcon::Grab,
                                                        );
                                                    }
                                                    if response.drag_started() {
                                                        let next =
                                                            Some(ColumnDrag::Project(project.id));
                                                        self.workspace_column_drag = next;
                                                    }
                                                }
                                            },
                                        );
                                    },
                                );
                            });
                            let heading = heading.response.rect.expand2(egui::vec2(SPACE_XS, 1.0));
                            self.mark_column_heading(ui, heading, selected, project_id);
                            // A folded project is its heading alone: the
                            // rule parts a heading from its rows.
                            if !unfolded {
                                return;
                            }
                            hairline(ui, palette);
                            let mut any = false;
                            for row_data in &project.rows {
                                let id = row_data.id;
                                let kind = row_data.kind;
                                let pinned = row_data.pinned;
                                any = true;
                                let title = row_data.title.clone();
                                let mut rename_finished = None;
                                let row = egui::Frame::new()
                                    .fill(if self.selected_session == Some(id) {
                                        palette.row_selected
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .corner_radius(egui::CornerRadius::same(RADIUS_CARD))
                                    // A CONTROL_HEIGHT row, its mark under the
                                    // project's name; pinned rows place ICON_PIN
                                    // in the left gutter so marks stay aligned (change 321).
                                    .inner_margin(egui::Margin {
                                        left: if pinned {
                                            (SIDEBAR_ROW_INDENT - SESSION_PIN_SLOT_W - SPACE_XS)
                                                as i8
                                        } else {
                                            SIDEBAR_ROW_INDENT as i8
                                        },
                                        right: SPACE_XS as i8,
                                        top: SIDEBAR_ROW_PAD_Y as i8,
                                        bottom: SIDEBAR_ROW_PAD_Y as i8,
                                    })
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.spacing_mut().interact_size.y = COLUMN_SESSION_MARK_SIZE;
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = SPACE_XS;
                                            if pinned {
                                                ui.add_sized(
                                                    egui::vec2(
                                                        SESSION_PIN_SLOT_W,
                                                        COLUMN_SESSION_MARK_SIZE,
                                                    ),
                                                    egui::Label::new(
                                                        RichText::new(ICON_PIN).size(11.5).color(
                                                            if self.selected_session == Some(id) {
                                                                palette.selected_secondary_ink()
                                                            } else {
                                                                palette.text_muted
                                                            },
                                                        ),
                                                    )
                                                    .selectable(false),
                                                )
                                                .on_hover_text(tr("ピン留め中"));
                                            }
                                            if session_mark_texture(ui.ctx(), &row_data.agent)
                                                .is_some()
                                            {
                                                // The tab's mark and dot (change 283).
                                                let surface = if self.selected_session == Some(id) {
                                                    palette.row_selected
                                                } else {
                                                    palette.panel
                                                };
                                                let session_account = self
                                                    .accounts
                                                    .account_of_session(id)
                                                    .and_then(|acc_id| self.accounts.get(acc_id));
                                                session_badge_with_account(
                                                    ui,
                                                    palette,
                                                    &row_data.agent,
                                                    kind,
                                                    COLUMN_SESSION_MARK_SIZE,
                                                    surface,
                                                    session_account,
                                                )
                                                .on_hover_ui(|ui| {
                                                    ui.label(agent_short_label(&row_data.agent));
                                                    if let Some(acc) = session_account {
                                                        ui.label(acc.menu_label());
                                                    }
                                                    ui.label(tr(kind.label()));
                                                });
                                                if let Some(acc) = session_account {
                                                    let accent = if acc.color == AccountColor::None {
                                                        if acc.is_api() {
                                                            AccountColor::Amber.resolve(palette)
                                                        } else {
                                                            palette.text_muted
                                                        }
                                                    } else {
                                                        acc.color.resolve(palette)
                                                    };
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(acc.badge_icon())
                                                                .size(10.5)
                                                                .color(accent),
                                                        )
                                                        .selectable(false),
                                                    )
                                                    .on_hover_text(acc.menu_label());
                                                }
                                            } else {
                                                session_status_icon_sized(
                                                    ui,
                                                    palette,
                                                    kind,
                                                    COLUMN_SESSION_MARK_SIZE,
                                                );
                                                // Legacy commands can be arbitrarily long;
                                                // keep space for the session's title.
                                                let width = ui.available_width().min(72.0);
                                                ui.allocate_ui_with_layout(
                                                    egui::vec2(width, COLUMN_SESSION_MARK_SIZE),
                                                    egui::Layout::left_to_right(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        let label =
                                                            agent_short_label(&row_data.agent);
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(label).size(11.5),
                                                            )
                                                            .truncate(),
                                                        )
                                                        .on_hover_text(label);
                                                    },
                                                );
                                            }
                                            if self.renaming_session == Some(id)
                                                && !self.rename_in_workspace_tab
                                            {
                                                rename_finished = workspace_session_name_editor(
                                                    ui,
                                                    &mut self.rename_input,
                                                    &mut self.rename_needs_focus,
                                                    ui.available_width(),
                                                );
                                            } else {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&title)
                                                            .size(12.0)
                                                            .strong()
                                                            .color(
                                                                if self.selected_session == Some(id)
                                                                {
                                                                    palette.text_strong
                                                                } else {
                                                                    palette.text
                                                                },
                                                            ),
                                                    )
                                                    .truncate()
                                                    .selectable(false),
                                                );
                                            }
                                        });
                                    })
                                    .response;
                                if self.selected_session == Some(id) {
                                    let x = row.rect.left() + 1.0;
                                    ui.painter().line_segment(
                                        [
                                            egui::pos2(x, row.rect.top() + 2.0),
                                            egui::pos2(x, row.rect.bottom() - 2.0),
                                        ],
                                        egui::Stroke::new(2.0_f32, palette.accent),
                                    );
                                }
                                let row = ui
                                    .interact(
                                        row.rect,
                                        egui::Id::unique(("workspace-project-session", id)),
                                        if self.renaming_session == Some(id)
                                            && !self.rename_in_workspace_tab
                                        {
                                            egui::Sense::hover()
                                        } else {
                                            egui::Sense::click_and_drag()
                                        },
                                    )
                                    .on_hover_ui(|ui| {
                                        if let Some(session) =
                                            self.store.sessions.iter().find(|s| s.id == id)
                                        {
                                            let view = session_status_view(
                                                &self.store.sessions,
                                                session,
                                                self.cancellation_pending(id),
                                                self.session_activity_for(id),
                                                self.awaiting_first_request.contains(&id),
                                            );
                                            ui.label(&title);
                                            ui.label(&view.label);
                                            ui.label(self.with_working_time(
                                                &view.hint,
                                                id,
                                                Instant::now(),
                                            ));
                                        } else {
                                            ui.label(&title);
                                        }
                                        if pinned {
                                            ui.label(tr("ピン留め中"));
                                        }
                                        ui.label(tr("ドラッグで並べ替え"));
                                    });
                                if row.hovered() && drag.is_none() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if row.drag_started() {
                                    self.workspace_column_drag = Some(ColumnDrag::Session {
                                        project: project_id,
                                        session: id,
                                    });
                                }
                                if dragged_session == Some((project_id, pinned)) {
                                    session_targets.push(id, row.rect);
                                }
                                self.reveal_here(ui, row.rect, id);
                                let mut rename = row.double_clicked();
                                let mut toggle_pin = false;
                                let mut close_row = false;
                                row.context_menu(|ui| {
                                    if menu_item(ui, palette, ICON_EDIT, tr("名前を変更"), false)
                                        .clicked()
                                    {
                                        rename = true;
                                        ui.close();
                                    }
                                    let (pin_icon, pin) = if pinned {
                                        (ICON_UNPIN, tr("ピン留めを外す"))
                                    } else {
                                        (ICON_PIN, tr("ピン留め"))
                                    };
                                    if menu_item(ui, palette, pin_icon, pin, false).clicked() {
                                        toggle_pin = true;
                                        ui.close();
                                    }
                                    // As the tab's ×: not on a pinned session (change 286).
                                    if !pinned
                                        && menu_item(ui, palette, ICON_CLOSE, tr("閉じる"), false)
                                            .clicked()
                                    {
                                        close_row = true;
                                        ui.close();
                                    }
                                    // The drag's other way (change 330):
                                    // every other block, 「未分類」 first as
                                    // the column draws it.
                                    let title =
                                        menu_item_text(ICON_MOVE, tr("プロジェクトへ移動"), palette.link);
                                    ui.menu_button(title, |ui| {
                                        for other in view_cache
                                            .projects
                                            .iter()
                                            .filter(|other| other.id != project_id)
                                        {
                                            let icon = move_target_icon(other.unsorted);
                                            if menu_item(ui, palette, icon, &other.name, false)
                                                .clicked()
                                            {
                                                move_to = Some((id, other.id));
                                                ui.close();
                                            }
                                        }
                                    });
                                });
                                if toggle_pin {
                                    pin = Some(id);
                                }
                                if close_row {
                                    close = Some(id);
                                }
                                let rename_candidate = rename.then(|| {
                                    self.store.sessions.iter().find(|s| s.id == id).cloned()
                                });
                                match rename_finished {
                                    Some(true) => self.commit_session_rename(),
                                    Some(false) => self.cancel_session_rename(),
                                    None => {}
                                }
                                if let Some(Some(session)) = rename_candidate {
                                    self.begin_session_rename(&session);
                                } else if row.clicked() {
                                    open = Some(id);
                                }
                            }
                            if !any {
                                ui.label(
                                    RichText::new(tr("開いているセッションはありません"))
                                        .small()
                                        .weak(),
                                );
                            }
                        });
                    // 「未分類」 stays first, so no project lands above it.
                    targets.push_project(project_id, card.response.rect, in_group, project.unsorted);
                    // Another project's block under a dragged session: an
                    // outline, the hint, and on release the move.
                    if let Some((_, session)) = movable.filter(|(from, _)| *from != project_id) {
                        let rect = card.response.rect;
                        if pointer.is_some_and(|pos| rect.contains(pos) && view.contains(pos)) {
                            ui.painter().rect_stroke(
                                rect,
                                RADIUS_CONTROL,
                                egui::Stroke::new(2.0_f32, palette.accent),
                                egui::StrokeKind::Inside,
                            );
                            egui::Tooltip::always_open(
                                ui.ctx().clone(),
                                ui.layer_id(),
                                egui::Id::unique("column-move-tip"),
                                egui::PopupAnchor::Pointer,
                            )
                            .show(|ui| {
                                ui.label(tf!("{project} に移動", project = project.name));
                            });
                            over_other = true;
                            if ui.input(|i| i.pointer.primary_released()) {
                                move_to = Some((session, project_id));
                            }
                        }
                    }
                }
                // The rest of the column, below every row, offers what the +
                // does (change 319); the rows keep their own menus.
                let rest = ui.available_rect_before_wrap();
                if rest.height() > 0.0 {
                    ui.allocate_rect(rest, egui::Sense::click())
                        .context_menu(|ui| {
                            if let Some(choice) = Self::ui_column_add_items(ui, palette) {
                                column_add = Some(choice);
                            }
                        });
                }
                // Over another project the drop is a move, not a reorder.
                if let Some(drag) = drag.filter(|_| !over_other) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    let pos = pointer.filter(|pos| view.contains(*pos));
                    self.ui_project_column_drop(ui, drag, pos, (&targets, &session_targets), view);
                }
            });
        if ui.input(|i| i.pointer.primary_released()) {
            self.workspace_column_drag = None;
        }
        // Asked for once: a step the column could not draw is not chased.
        self.column_reveal = None;
        match project_rename_finished {
            Some(true) => self.commit_project_rename(),
            Some(false) => self.cancel_project_rename(),
            None => {}
        }
        if let Some(project) = rename_project {
            self.begin_project_rename(project);
        }
        if let Some(project) = reset_project_name {
            self.reset_project_name_to_folder(project);
        }
        if let Some(project) = fold {
            self.toggle_project_fold(project);
        }
        self.regroup_project(regroup);
        if let Some(project) = start_in {
            self.open_project_session_setup(project);
        }
        if let Some(project) = open_detail {
            self.open_project_detail(project);
        }
        if let Some(project) = remove_from {
            self.open_project_detail(project);
            self.pending_project_removal = Some(project);
        }
        if let Some(choice) = column_add {
            self.apply_column_add(choice);
        }
        if let Some(session) = pin {
            self.toggle_session_pin(session);
        }
        if let Some(session) = close {
            self.close_session_tab(session);
        }
        if let Some(id) = open {
            self.open_waiting_session(id);
        }
        if let Some((project, item)) = open_status {
            self.open_status_chip_session(project, item.group, &item.sessions);
        }
        if let Some((session, project)) = move_to {
            self.move_session_to_project(session, project);
        }
    }

    /// Unfolds or folds one project in the session page's column, and saves
    /// it with the column's order. A failed write leaves the fold in effect
    /// for this run and says so.
    pub(crate) fn toggle_project_fold(&mut self, project: Uuid) {
        let unfolded = &mut self.session_arrangement.unfolded;
        if let Some(at) = unfolded.iter().position(|id| *id == project) {
            unfolded.remove(at);
        } else {
            unfolded.push(project);
        }
        let projects = &self.store.projects;
        unfolded.retain(|id| projects.iter().any(|project| project.id == *id));
        if let Err(error) = save_session_arrangement(&self.data_file, &self.session_arrangement) {
            self.notice = Some(tf!("並び順を保存できませんでした: {error}", error = error));
        }
    }

    fn workspace_tab_title(&self, tab: &WorkspaceTab) -> (String, Option<String>, bool) {
        match tab {
            WorkspaceTab::Session(id) => {
                let title = self
                    .store
                    .sessions
                    .iter()
                    .find(|s| s.id == *id)
                    .map(|s| {
                        session_list_title(
                            s,
                            self.session_prompt_turns
                                .get(id)
                                .and_then(|turns| turns.first())
                                .map(|turn| turn.prompt.as_str()),
                        )
                    })
                    .unwrap_or_default();
                (title, None, false)
            }
            WorkspaceTab::Document(id) => {
                let mut name = id
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let index = self.document_index(id);
                if let Some(branch) = index.and_then(|i| self.open_documents[i].branch.as_ref()) {
                    name.push_str(" / ");
                    name.push_str(branch);
                }
                let dirty = index.is_some_and(|i| self.open_documents[i].modified());
                (name, Some(id.absolute_display()), dirty)
            }
        }
    }

    /// One edge: the session list, a group of views, or both split by a
    /// draggable rule — stacked on the left and right, side by side on the
    /// top and bottom, the list first.
    /// The rule between a split edge's list and views, plus both child UIs.
    /// Returns whether any edge split divider was actively dragged this frame.
    fn ui_dock_edge(
        &mut self,
        ui: &mut egui::Ui,
        edge: DockEdge,
        rect: egui::Rect,
        has_sessions: bool,
        view: Option<(InspectorTab, &Session)>,
        palette: &Palette,
    ) -> bool {
        let mut dragged = false;
        let horizontal = edge.is_horizontal();
        let (list_rect, view_rect) = match (has_sessions, view.is_some()) {
            (true, true) => {
                let length = if horizontal {
                    rect.width()
                } else {
                    rect.height()
                } - DOCK_GAP;
                let (first, _) = if horizontal {
                    split_lengths(
                        length,
                        self.dock.splits[edge.index()],
                        SIDEBAR_MIN_W,
                        SIDEBAR_MIN_W,
                    )
                } else {
                    stacked_sidebar_heights(length, self.dock.splits[edge.index()])
                };
                let (list, rest) = if horizontal {
                    (
                        egui::Rect::from_min_size(rect.min, egui::vec2(first, rect.height())),
                        egui::Rect::from_min_max(
                            egui::pos2(rect.left() + first, rect.top()),
                            rect.max,
                        ),
                    )
                } else {
                    (
                        egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), first)),
                        egui::Rect::from_min_max(
                            egui::pos2(rect.left(), rect.top() + first),
                            rect.max,
                        ),
                    )
                };
                let (rule, views) = if horizontal {
                    (
                        egui::Rect::from_min_size(rest.min, egui::vec2(DOCK_GAP, rest.height())),
                        rest.with_min_x(rest.left() + DOCK_GAP),
                    )
                } else {
                    (
                        egui::Rect::from_min_size(rest.min, egui::vec2(rest.width(), DOCK_GAP)),
                        rest.with_min_y(rest.top() + DOCK_GAP),
                    )
                };
                let response = ui
                    .interact(
                        rule,
                        egui::Id::unique(("dock-split", edge.index())),
                        egui::Sense::drag(),
                    )
                    .on_hover_text(tr("ドラッグして大きさを調整"));
                let active = response.hovered() || response.dragged();
                if active {
                    ui.ctx().set_cursor_icon(if horizontal {
                        egui::CursorIcon::ResizeHorizontal
                    } else {
                        egui::CursorIcon::ResizeVertical
                    });
                }
                if response.dragged() {
                    dragged = true;
                    let delta = if horizontal {
                        response.drag_delta().x
                    } else {
                        response.drag_delta().y
                    };
                    let floor = if horizontal {
                        2.0 * SIDEBAR_MIN_W
                    } else {
                        SIDEBAR_SECTION_MIN_H + SIDEBAR_PANEL_MIN_H
                    };
                    // An edge too short for both minimums is halved whatever
                    // the split says; a drag there would only overwrite it.
                    if delta.is_finite() && length >= floor {
                        self.dock.splits[edge.index()] = ((first + delta) / length).clamp(0.0, 1.0);
                    }
                }
                if horizontal {
                    paint_splitter_v(ui, rule, palette, active);
                } else {
                    paint_splitter_h(ui, rule, palette, active);
                }
                (Some(list), Some(views))
            }
            (true, false) => (Some(rect), None),
            (false, true) => (None, Some(rect)),
            (false, false) => (None, None),
        };
        // Each section is its own child named by what it holds — the list, or
        // the view showing — not by the edge, so scroll positions and folded
        // folders survive a move.
        if let Some(list_rect) = list_rect {
            let mut list = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("dock-sessions")
                    .max_rect(list_rect)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            list.shrink_clip_rect(list_rect);
            self.ui_terminal_session_tabs(&mut list);
        }
        if let (Some(view_rect), Some((tab, session))) = (view_rect, view) {
            let mut views = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("dock-view", tab))
                    .max_rect(view_rect)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            views.shrink_clip_rect(view_rect);
            self.ui_session_inspector(
                &mut views,
                session,
                palette,
                edge,
                tab,
                view_rect.width(),
                view_rect.height(),
            );
        }
        dragged
    }

    /// The rule between `edge` and the terminal, which resizes the edge.
    /// Returns whether the edge rule was dragged this frame.
    fn ui_dock_edge_rule(
        &mut self,
        ui: &mut egui::Ui,
        edge: DockEdge,
        rect: egui::Rect,
        palette: &Palette,
    ) -> bool {
        let rule = match edge {
            DockEdge::Left => {
                egui::Rect::from_min_size(rect.right_top(), egui::vec2(DOCK_GAP, rect.height()))
            }
            DockEdge::Right => egui::Rect::from_min_size(
                rect.left_top() - egui::vec2(DOCK_GAP, 0.0),
                egui::vec2(DOCK_GAP, rect.height()),
            ),
            DockEdge::Top => {
                egui::Rect::from_min_size(rect.left_bottom(), egui::vec2(rect.width(), DOCK_GAP))
            }
            DockEdge::Bottom => egui::Rect::from_min_size(
                rect.left_top() - egui::vec2(0.0, DOCK_GAP),
                egui::vec2(rect.width(), DOCK_GAP),
            ),
        };
        let response = ui
            .interact(
                rule,
                egui::Id::unique(("dock-edge-rule", edge.index())),
                egui::Sense::drag(),
            )
            .on_hover_text(tr("ドラッグして大きさを調整"));
        let active = response.hovered() || response.dragged();
        let horizontal = edge.is_horizontal();
        if active {
            ui.ctx().set_cursor_icon(if horizontal {
                egui::CursorIcon::ResizeVertical
            } else {
                egui::CursorIcon::ResizeHorizontal
            });
        }
        let dragged = response.dragged();
        if dragged {
            let delta = response.drag_delta();
            // Dragging toward the terminal grows the edge. The base is the size
            // drawn, not the one stored: a narrow window may be showing less,
            // and the edge should follow the pointer from where it is.
            let (now, grow, min, max) = match edge {
                DockEdge::Left => (rect.width(), delta.x, SIDEBAR_MIN_W, SIDEBAR_MAX_W),
                DockEdge::Right => (rect.width(), -delta.x, SIDEBAR_MIN_W, SIDEBAR_MAX_W),
                DockEdge::Top => (rect.height(), delta.y, DOCK_MIN_H, DOCK_MAX_H),
                DockEdge::Bottom => (rect.height(), -delta.y, DOCK_MIN_H, DOCK_MAX_H),
            };
            if grow.is_finite() {
                self.dock.sizes[edge.index()] = (now + grow).clamp(min, max);
            }
        }
        if horizontal {
            paint_splitter_h(ui, rule, palette, active);
        } else {
            paint_splitter_v(ui, rule, palette, active);
        }
        dragged
    }

    /// A panel being dragged: a drop zone on each edge of `area`, the one
    /// under the pointer highlighted, a hint beside the pointer, and on
    /// release the move. Escape cancels.
    fn ui_dock_drop(&mut self, ui: &egui::Ui, area: egui::Rect, palette: &Palette) {
        let Some(panel) = self.dock_drag else {
            return;
        };
        // A release the window never saw — focus left mid-drag — would leave
        // the drag armed for the next click; no button down ends it too.
        let (escaped, lost) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                !i.pointer.primary_down() && !i.pointer.primary_released(),
            )
        });
        if escaped || lost {
            self.dock_drag = None;
            return;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        let pos = ui.input(|i| i.pointer.hover_pos());
        let from = self.dock.edge_of(panel);
        let at = pos.and_then(|pos| dock_drop_edge(pos, area));
        let target = at.filter(|edge| *edge != from);
        let fits = DockEdge::ALL.map(|edge| {
            let mut after = self.dock;
            after.move_panel(panel, edge) && self.dock_fits(&after)
        });
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("dock-drop-zones"),
        ));
        for edge in DockEdge::ALL {
            let span = if edge.is_horizontal() {
                area.height()
            } else {
                area.width()
            };
            // As deep as `dock_drop_edge` reaches, so the frame is where a
            // release lands.
            let depth = span * DOCK_DROP_BAND;
            let zone = match edge {
                DockEdge::Left => area.with_max_x(area.left() + depth),
                DockEdge::Right => area.with_min_x(area.right() - depth),
                DockEdge::Top => area.with_max_y(area.top() + depth),
                DockEdge::Bottom => area.with_min_y(area.bottom() - depth),
            };
            let under = target == Some(edge);
            // An edge with no room for the panel says so before the pointer
            // reaches it.
            let refused = edge != from && !fits[edge.index()];
            let (fill, stroke) = if refused {
                (
                    palette.raised.gamma_multiply(0.04),
                    egui::Stroke::new(if under { 2.0 } else { 1.0_f32 }, palette.warning),
                )
            } else if under {
                (
                    palette.accent.gamma_multiply(0.12),
                    egui::Stroke::new(2.0_f32, palette.accent),
                )
            } else {
                (
                    palette.raised.gamma_multiply(0.04),
                    egui::Stroke::new(1.0_f32, palette.border_subtle),
                )
            };
            painter.rect(
                zone.shrink(SPACE_XS),
                egui::CornerRadius::same(RADIUS_CARD),
                fill,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        egui::Tooltip::always_open(
            ui.ctx().clone(),
            ui.layer_id(),
            egui::Id::unique("dock-drag-tooltip"),
            egui::PopupAnchor::Pointer,
        )
        .show(|ui| {
            let fits = at.is_some_and(|edge| fits[edge.index()]);
            let hint = dock_drop_hint(panel, from, at, fits);
            ui.label(RichText::new(hint).color(palette.text_strong));
        });
        if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary)) {
            self.finish_dock_drag(target);
        }
    }

    /// Ends the drag in progress: the panel goes to `target` and the person
    /// is told, or — no target, or the edge it is already on — nothing moves.
    pub(crate) fn finish_dock_drag(&mut self, target: Option<DockEdge>) {
        if let (Some(panel), Some(edge)) = (self.dock_drag.take(), target) {
            self.dock_panel_to(panel, edge);
        }
    }
}

/// The message field and the two buttons under the file list.
impl OperonApp {
    pub(crate) fn ui_commit_box(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        project: &Project,
    ) {
        if let Some((_msg, _files, error)) = self.last_commit_failure.get(&project.id).cloned() {
            let summary = summarize_commit_failure(&error);
            ui.add_space(SPACE_XS);
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            ICON_ATTENTION,
                            tf!("コミット失敗: {summary}", summary = summary)
                        ))
                        .color(palette.warning)
                        .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("閉じる")).clicked() {
                            self.last_commit_failure.remove(&project.id);
                        }
                        if ui.button(tr("AI で修正")).clicked() {
                            self.fix_commit_failure_with_ai(project, ui.ctx());
                        }
                    });
                });
            });
            ui.add_space(SPACE_XS);
        }
        let selected = self
            .git_staged_files
            .get(&project.id)
            .map_or(0, HashSet::len);
        ui.add(
            egui::TextEdit::multiline(self.commit_messages.entry(project.id).or_default())
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .hint_text(tr("コミットメッセージ")),
        );
        ui.horizontal(|ui| {
            let drafting = self
                .background_tasks
                .contains(&BackgroundKey::CommitMessage(project.id));
            // Both buttons write the same index, so both go dark while either
            // is working. The word on the button still says which one it is.
            let busy = OperonApp::git_worktree_busy(&self.background_tasks, project.id);
            // Drawn only when there is something to draw it with. There is
            // nothing to explain from this screen and nothing to fix here.
            if let Some(agent) = commit_message_agent(&self.tools) {
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(if drafting {
                            tr("書いています…")
                        } else {
                            tr("AI に書かせる")
                        }),
                    )
                    .clicked()
                {
                    self.draft_commit_message(project);
                }
                ui.label(
                    RichText::new(agent_short_label(agent))
                        .size(11.5)
                        .color(palette.text_muted),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        selected > 0 && !busy,
                        egui::Button::new(tf!("{p0} ファイルをコミット", p0 = selected)),
                    )
                    .clicked()
                {
                    self.record_staged_change(project);
                }
            });
        });
    }

    /// Where this branch stands against the remote, and the one button that
    /// changes it. Drawn even with a clean tree, because a branch can be ahead
    /// with nothing left to commit — which is exactly when somebody forgets.
    pub(crate) fn ui_push_row(&mut self, ui: &mut egui::Ui, palette: &Palette, project: &Project) {
        if !self.upstream_cache.contains_key(&project.id) {
            self.request_upstream_state(project);
        }
        let Some(state) = self.upstream_cache.get(&project.id).cloned() else {
            return;
        };
        ui.horizontal(|ui| {
            let sentence = match (&state.upstream, state.ahead, state.behind) {
                (None, _, _) => tr("このブランチは origin にまだありません。").into(),
                (Some(upstream), 0, 0) => {
                    tf!("{p0} と同じ状態です。", p0 = upstream)
                }
                (Some(upstream), ahead, 0) => tf!(
                    "{p0} より {p1} コミット先行しています。",
                    p0 = upstream,
                    p1 = ahead
                ),
                (Some(upstream), 0, behind) => tf!(
                    "{p0} より {p1} コミット遅れています。",
                    p0 = upstream,
                    p1 = behind
                ),
                (Some(upstream), ahead, behind) => tf!(
                    "{p0} より {p1} コミット先行・{p2} コミット遅れています。",
                    p0 = upstream,
                    p1 = ahead,
                    p2 = behind
                ),
            };
            ui.label(RichText::new(sentence).size(12.0).color(palette.text_muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let running = OperonApp::git_worktree_busy(&self.background_tasks, project.id);
                let pushable = state.behind == 0 && (state.upstream.is_none() || state.ahead > 0);
                if ui
                    .add_enabled(pushable && !running, egui::Button::new(tr("push")))
                    .clicked()
                {
                    self.push_project(project);
                }
                if self.tools.gh && ui.button(tr("PR を作成…")).clicked() {
                    let branch = state.upstream.as_deref().unwrap_or("HEAD");
                    self.pending_pr_modal = Some((
                        project.id,
                        project.path.clone(),
                        format!("feat: changes from {branch}"),
                        String::new(),
                        false,
                    ));
                }
            });
        });
    }

    pub(crate) fn request_upstream_state(&mut self, project: &Project) {
        let project_id = project.id;
        let path = project.path.clone();
        self.spawn_background(BackgroundKey::Upstream(project_id), move || {
            BackgroundResult::UpstreamRead {
                project_id,
                result: git_upstream_state(&path).map_err(|error| error.to_string()),
            }
        });
    }

    pub(crate) fn ui_prompt_timeline(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        session_id: Uuid,
    ) {
        let turns = self
            .session_prompt_turns
            .get(&session_id)
            .cloned()
            .unwrap_or_default();
        let turns_count = turns.len();

        // The frame, the title, and the count are the side panel's tab now,
        // and the jump to the newest line is on the terminal it scrolls.

        if turns.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(SPACE_LG);
                ui.label(
                    RichText::new(tr("プロンプトの入力を待っています…"))
                        .color(palette.text_muted)
                        .size(12.0),
                );
            });
            return;
        }

        // The other half of the id the terminal pane names in
        // `terminal_rows`: these two scroll areas are siblings under one
        // `horizontal_top`, and an unnamed pair there shares an id.
        egui::ScrollArea::vertical()
            .id_salt("prompt-timeline")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = SPACE_SM;
                for turn in turns.iter().rev() {
                    let is_latest = turn.turn == turns_count;
                    let card_fill = if is_latest && !turn.completed {
                        palette.card
                    } else {
                        palette.panel
                    };
                    let card_stroke = if is_latest && !turn.completed {
                        egui::Stroke::new(1.0_f32, palette.accent)
                    } else {
                        egui::Stroke::new(1.0_f32, palette.border_subtle)
                    };

                    let mut jump_target = None;
                    let card_response = egui::Frame::default()
                        .fill(card_fill)
                        .stroke(card_stroke)
                        .inner_margin(egui::Margin::symmetric(10, 8))
                        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let badge_text = tf!("#{p0} ターン", p0 = turn.turn);
                                ui.label(RichText::new(badge_text).strong().size(12.0).color(
                                    if is_latest {
                                        palette.accent
                                    } else {
                                        palette.text_muted
                                    },
                                ));
                                let elapsed_secs = turn.timestamp.elapsed().as_secs();
                                let time_str = if elapsed_secs < 60 {
                                    format!("{elapsed_secs}s")
                                } else if elapsed_secs < 3600 {
                                    format!("{}m", elapsed_secs / 60)
                                } else {
                                    format!("{}h", elapsed_secs / 3600)
                                };
                                ui.label(
                                    RichText::new(time_str).size(11.5).color(palette.text_faint),
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if turn.completed {
                                            ui.label(
                                                RichText::new(tr("✓ 完了"))
                                                    .size(11.5)
                                                    .color(palette.success),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new(tr("● 実行中"))
                                                    .size(11.5)
                                                    .color(palette.accent),
                                            );
                                        }
                                    },
                                );
                            });

                            ui.add_space(2.0);
                            let first_line = turn.prompt.lines().next().unwrap_or(&turn.prompt);
                            let excerpt: String = first_line.chars().take(80).collect();
                            ui.add(
                                egui::Label::new(
                                    RichText::new(excerpt).size(12.0).color(palette.text_strong),
                                )
                                .truncate(),
                            );
                        });

                    let card_interact = ui.interact(
                        card_response.response.rect,
                        ui.make_persistent_id(("turn-card", session_id, turn.turn)),
                        egui::Sense::click(),
                    );
                    if card_interact.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if card_interact.clicked() {
                        jump_target = Some(turn.line);
                    }

                    if let Some(target_line) = jump_target {
                        self.pty_terminals.maybe_sync_history(session_id, true);
                        let total_lines = self.terminal_total_lines(session_id);
                        let line = target_line.min(total_lines.saturating_sub(1));
                        let search = self.terminal_search.entry(session_id).or_default();
                        search.scroll_to = Some(line);
                        ui.ctx().request_repaint();
                    }
                }
            });
    }
}

/// Whether modifiers include Command (⌘) to trigger opening a terminal target externally.
pub(crate) fn is_terminal_cmd_modifier(modifiers: &egui::Modifiers) -> bool {
    modifiers.command || modifiers.mac_cmd
}

/// Whether modifiers include Command (⌘) or Option (⌥) to trigger opening a terminal target.
pub(crate) fn is_terminal_open_modifier(modifiers: &egui::Modifiers) -> bool {
    is_terminal_cmd_modifier(modifiers) || modifiers.alt
}

/// What a session row's menu was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionRowChoice {
    Rename,
    Worktree,
    MarkUnread,
    Stop,
    Remove,
}

/// The one list behind a session row's `···` and its right click, so the two
/// cannot drift apart. 停止 is there only while the session's state verb is
/// a stop — running, or a stop still landing — the same verb the terminal
/// header shows.
fn session_row_menu(
    ui: &mut egui::Ui,
    session: &Session,
    cancellation_pending: bool,
) -> Option<SessionRowChoice> {
    let mut chosen = None;
    let mut item = |ui: &mut egui::Ui, label: &str, choice| {
        if ui.button(label).clicked() {
            chosen = Some(choice);
            ui.close();
        }
    };
    item(ui, tr("名前を変更"), SessionRowChoice::Rename);
    item(ui, "worktree", SessionRowChoice::Worktree);
    item(ui, tr("未読にする"), SessionRowChoice::MarkUnread);
    if let Some(stop) = session_verb(session, cancellation_pending)
        .filter(|verb| verb.action == SessionVerbAction::Stop)
    {
        item(ui, stop.label, SessionRowChoice::Stop);
    }
    item(ui, tr("セッションを削除"), SessionRowChoice::Remove);
    chosen
}

/// A one-line label cut short at `max_width` rather than at whatever width is
/// left, for a row that has more than one label to fit.
fn capped_label(ui: &mut egui::Ui, max_width: f32, text: RichText) {
    ui.scope(|ui| {
        ui.set_max_width(max_width);
        ui.add(egui::Label::new(text).truncate());
    });
}

/// One number on the 概要 tab, under what it counts. A string, because a
/// count still loading is 「—」 rather than a zero that is not true yet.
fn overview_tile(ui: &mut egui::Ui, palette: &Palette, title: &str, value: &str) {
    card_frame(palette).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(RichText::new(title).size(12.0).color(palette.text_muted));
        ui.label(
            RichText::new(value)
                .size(20.0)
                .strong()
                .color(palette.text_strong),
        );
    });
}

impl OperonApp {
    pub(crate) fn ui_land_worktree_modal(&mut self, ctx: &egui::Context, palette: &Palette) {
        let Some((project_id, worktree_path, branch)) = self.pending_land_worktree.clone() else {
            return;
        };
        let Some(project) = self
            .store
            .projects
            .iter()
            .find(|p| p.id == project_id)
            .cloned()
        else {
            self.pending_land_worktree = None;
            return;
        };

        let mut open = true;
        egui::Window::new(tr("worktree を main にマージ"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([520.0, 240.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(tr("現在の worktree の変更を main ブランチにマージします。"))
                        .strong(),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(tr("マージ元:"));
                    ui.monospace(&branch);
                });
                ui.horizontal(|ui| {
                    ui.label(tr("マージ先:"));
                    let base_name = self.cached_land_worktree_base(&project);
                    ui.monospace(base_name);
                });
                ui.add_space(8.0);
                ui.checkbox(
                    &mut self.land_auto_cleanup,
                    tr("マージ成功後に worktree とブランチを自動で削除する"),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("キャンセル")).clicked() {
                        self.pending_land_worktree = None;
                        self.cached_land_base = None;
                    }
                    if ui
                        .button(
                            RichText::new(tr("マージを実行する"))
                                .strong()
                                .color(palette.accent_soft),
                        )
                        .clicked()
                    {
                        self.land_worktree(
                            &project,
                            &worktree_path,
                            &branch,
                            self.land_auto_cleanup,
                        );
                    }
                });
            });
        if !open {
            self.pending_land_worktree = None;
            self.cached_land_base = None;
        }
    }

    pub(crate) fn ui_create_pr_modal(&mut self, ctx: &egui::Context, palette: &Palette) {
        let Some((project_id, worktree_path, mut title, mut body, mut draft)) =
            self.pending_pr_modal.clone()
        else {
            return;
        };
        let Some(project) = self
            .store
            .projects
            .iter()
            .find(|p| p.id == project_id)
            .cloned()
        else {
            self.pending_pr_modal = None;
            return;
        };

        let mut open = true;
        egui::Window::new(tr("プルリクエストを作成"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([560.0, 320.0])
            .show(ctx, |ui| {
                ui.label(tr("タイトル:"));
                ui.add(egui::TextEdit::singleline(&mut title).desired_width(f32::INFINITY));
                ui.add_space(6.0);
                ui.label(tr("説明:"));
                ui.add(
                    egui::TextEdit::multiline(&mut body)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("AI でドラフト生成")).clicked() {
                        if let Ok(diff) = git_working_tree_diff(&worktree_path, None) {
                            if !diff.is_empty() {
                                body = tf!(
                                    "## 概要\n\nAIエージェントによる変更内容:\n\n{diff_summary}",
                                    diff_summary = truncate_chars(&diff, 500)
                                );
                            }
                        }
                    }
                    ui.checkbox(&mut draft, tr("下書き (Draft PR) として作成"));
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("キャンセル")).clicked() {
                        self.pending_pr_modal = None;
                    }
                    if ui
                        .button(
                            RichText::new(tr("PR を作成する"))
                                .strong()
                                .color(palette.accent_soft),
                        )
                        .clicked()
                    {
                        self.create_pull_request(&project, &worktree_path, &title, &body, draft);
                    }
                });
            });
        if !open {
            self.pending_pr_modal = None;
        } else if let Some(ref mut modal) = self.pending_pr_modal {
            modal.2 = title;
            modal.3 = body;
            modal.4 = draft;
        }
    }

    pub(crate) fn ui_run_script_modal(&mut self, ctx: &egui::Context, palette: &Palette) {
        let Some(pending) = self.pending_run_script.clone() else {
            return;
        };
        let mut open = true;
        egui::Window::new(tr("実行スクリプトの確認"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([520.0, 300.0])
            .show(ctx, |ui| {
                ui.label(RichText::new(tr(".operon/run.sh を実行しようとしています。")).strong());
                ui.label(tr("内容を確認して実行を承認してください:"));
                ui.add_space(6.0);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(140.0)
                        .show(ui, |ui| {
                            for line in &pending.script.preview {
                                ui.monospace(line);
                            }
                        });
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("キャンセル")).clicked() {
                        self.pending_run_script = None;
                    }
                    if ui
                        .button(
                            RichText::new(tr("承認して実行"))
                                .strong()
                                .color(palette.accent_soft),
                        )
                        .clicked()
                    {
                        match crate::git::setup::decide_run_script_run(&pending.worktree, &pending.script.digest) {
                            crate::git::setup::SetupRunDecision::Run(script) => {
                                self.run_approved_script(pending.project, &pending.worktree, &script);
                                self.pending_run_script = None;
                            }
                            crate::git::setup::SetupRunDecision::Changed(script) => {
                                self.notice = Some(tf!(
                                    "{p0} の内容が変わったため実行しませんでした。もう一度確認してください。",
                                    p0 = RUN_SCRIPT_RELATIVE_PATH
                                ));
                                self.pending_run_script = Some(PendingRunScript {
                                    script,
                                    ..pending
                                });
                            }
                            crate::git::setup::SetupRunDecision::Unreadable => {
                                self.notice = Some(tf!(
                                    "{p0} を読み直せませんでした。実行していません。",
                                    p0 = RUN_SCRIPT_RELATIVE_PATH
                                ));
                                self.pending_run_script = None;
                            }
                        }
                    }
                });
            });
        if !open {
            self.pending_run_script = None;
        }
    }
}

/// What the account has left, as the CLI itself reported it.
impl OperonApp {
    /// The chip in the toolbar. Absent until something has been said, which is
    /// most of the time on a machine that has not run Claude Code today.
    pub(crate) fn ui_rate_limits(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
    ) -> Option<egui::Rect> {
        let (limits, at) = self.rate_limits?;
        let age = at.elapsed().as_secs();
        let stale = age >= STATUSLINE_STALE_AFTER_SECONDS;
        let windows = [
            (tr("5 時間枠"), "5h", limits.five_hour),
            (tr("7 日枠"), "7d", limits.seven_day),
        ];
        let mut hover = Vec::new();
        for (name, _, window) in windows {
            let Some(window) = window else {
                continue;
            };
            hover.push(match window.resets_at {
                Some(resets_at) => tf!(
                    "{p0} {p1}%（{p2}でリセット）",
                    p0 = name,
                    p1 = window.used_percent.round(),
                    p2 = time_until(resets_at)
                ),
                None => tf!("{p0} {p1}%", p0 = name, p1 = window.used_percent.round()),
            });
        }
        if hover.is_empty() {
            return None;
        }
        if stale {
            hover.push(tf!(
                "{p0}の値です",
                p0 = relative_time(now().saturating_sub(age))
            ));
        }
        let hover = hover.join("\n");
        let inner = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_XS;
            let mut first = true;
            for (_, short, window) in windows {
                let Some(window) = window else {
                    continue;
                };
                if !first {
                    ui.label(RichText::new("·").size(11.5).color(palette.text_faint));
                }
                first = false;
                // Only the number that is worth noticing changes colour, so a
                // busy window does not make the quiet one look urgent too.
                let colour = if stale {
                    palette.text_faint
                } else if window.used_percent >= STATUSLINE_WARN_PERCENT {
                    palette.warning
                } else {
                    palette.text_muted
                };
                ui.label(
                    RichText::new(tf!(
                        "{p0} {p1}%",
                        p0 = short,
                        p1 = window.used_percent.round()
                    ))
                    .size(11.5)
                    .color(colour),
                )
                .on_hover_text(&hover);
            }
        });
        Some(inner.response.rect)
    }
}

fn flags_match_ignoring_order(a: &[String], b: &[String]) -> bool {
    a.len() == b.len()
        && (a == b
            || a.iter().all(|flag| {
                a.iter().filter(|item| *item == flag).count()
                    == b.iter().filter(|item| *item == flag).count()
            }))
}

impl OperonApp {
    pub(crate) fn project_context_mentions(
        &self,
        project: &Project,
        query: &str,
    ) -> Vec<ContextMentionCandidate> {
        let files = self
            .file_cache
            .get(&project.id)
            .map(|scan| scan.paths.as_slice())
            .unwrap_or(&[]);
        let knowledge_titles: Vec<String> = self
            .knowledge
            .views
            .get(&project.id)
            .and_then(|v| v.snapshot.as_deref())
            .map(|s| s.entries.iter().map(|e| e.title.clone()).collect())
            .unwrap_or_default();
        rank_context_mentions(query, self.launch_sheet_is_git, files, &knowledge_titles)
    }

    pub(crate) fn apply_diff_hunk_action(
        &mut self,
        project: &Project,
        key: &(Uuid, Option<String>),
        action: DiffHunkAction,
    ) {
        if Self::git_worktree_busy(&self.background_tasks, project.id) {
            self.notice = Some(tr("Git の操作が既に実行中です。").into());
            return;
        }
        let (file_idx, hunk_idx, is_stage) = match action {
            DiffHunkAction::Stage {
                file_index,
                hunk_line_index,
            } => (file_index, hunk_line_index, true),
            DiffHunkAction::Discard {
                file_index,
                hunk_line_index,
            } => (file_index, hunk_line_index, false),
        };
        let Some(diff_file) = self
            .diff_file_cache
            .get(key)
            .and_then(|f| f.get(file_idx))
            .cloned()
        else {
            return;
        };
        let res = if is_stage {
            git_stage_hunk(&project.path, &diff_file, hunk_idx)
        } else {
            git_discard_hunk(&project.path, &diff_file, hunk_idx)
        };
        match res {
            Ok(()) => {
                if is_stage {
                    self.toggle_staged_file(project.id, &diff_file.path, true);
                    self.hunk_staged_files
                        .entry(project.id)
                        .or_default()
                        .insert(diff_file.path.clone());
                    self.notice = Some(tr("ハンクをステージしました。").into());
                } else {
                    self.notice = Some(tr("ハンクの変更を破棄しました。").into());
                    let rel = PathBuf::from(&diff_file.path);
                    let ids: Vec<DocumentId> = self
                        .open_documents
                        .iter()
                        .filter(|d| d.project == project.id && d.path == rel && !d.modified())
                        .map(OpenDocument::id)
                        .collect();
                    for id in ids {
                        self.reload_document(&id);
                    }
                }
                self.request_git_changes(project);
                self.invalidate_open_editor_diff(project.id);
                self.request_git_diff(project, key.1.clone());
            }
            Err(error) => {
                self.notice = Some(tf!("ハンクを操作できませんでした: {error}", error = error))
            }
        }
    }

    pub(crate) fn open_in_external_ide_action(
        &mut self,
        path: &Path,
        ide: ExternalIde,
        line: Option<usize>,
    ) {
        if line.is_none() {
            if let Some(legacy) = ide.legacy_editor() {
                self.open_in_editor(path, legacy);
                return;
            }
        }
        let target = path.to_path_buf();
        let label = ide.label();
        self.request_system_action(&tf!("{label} で開く", label = label), move || {
            open_in_external_ide(&target, ide, line)
        });
    }

    pub(crate) fn send_editor_context_to_agent(&mut self, project_id: Uuid, doc_index: usize) {
        let Some(doc) = self.open_documents.get(doc_index) else {
            return;
        };
        if doc.image_data.is_some()
            || doc.read_only.is_some()
            || (doc.buffer.is_empty() && doc.disk.is_empty())
        {
            return;
        }
        let text = if doc.buffer.is_empty() && doc.viewer.is_some() {
            &doc.disk
        } else {
            &doc.buffer
        };
        let total = text.lines().count().max(1);
        let focus = self
            .editor_jump_line
            .or(self.editor_focus_line)
            .unwrap_or(1)
            .clamp(1, total);
        let (start, end) = (focus.saturating_sub(15).max(1), (focus + 15).min(total));
        let snippet: String = text
            .lines()
            .skip(start - 1)
            .take(end - start + 1)
            .collect::<Vec<_>>()
            .join("\n");
        let msg = format_code_context_for_agent(&doc.path, start, end, &snippet, None);
        if let Some(target) = self.diff_comment_target(project_id) {
            let (tid, tmux) = (target.id, target.tmux_name.clone());
            if self.session_activity_for(tid) == Some(AgentActivity::Working) {
                self.notice = Some(tr("エージェントの応答が終わるまで待ってください。").into());
                return;
            }
            self.send_to_agent(tid, tmux, AgentSend::CodeContext, move || msg);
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

    pub(crate) fn launch_parallel_arena_sessions(&mut self, project: &Project) {
        let providers = parallel_arena_agents(&self.arena_agents);
        if providers.len() < 2 {
            self.launch_session();
            return;
        }
        if self.worktree_mutation_running(project.id) {
            self.notice = Some(tr("worktree 操作の完了を待ってください。").into());
            return;
        }
        if let Some(p) = providers
            .iter()
            .find(|p| !self.tools.agent_available(p.agent()))
        {
            self.notice = Some(tf!("{selected_agent} が PATH 上に見つかりません。インストールしてから、「設定」で「ツールを再確認」を押してください。", selected_agent = p.agent()));
            return;
        }
        let slug: String = self
            .session_name_input
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .trim_matches('-')
            .to_string();
        let base_branch = if slug.is_empty() {
            format!("feature/arena-{}", now() % 100_000)
        } else {
            format!("feature/{slug}")
        };
        let (saved_goal, saved_depends, saved_agent, saved_acc, saved_name, saved_path, saved_proj) = (
            self.goal_input.clone(),
            self.depends_on_input,
            self.selected_agent.clone(),
            self.agent_account_input,
            self.session_name_input.clone(),
            self.session_path_input.clone(),
            self.session_path_project,
        );
        for provider in providers {
            let branch = arena_worktree_branch_name(&base_branch, provider);
            match create_worktree_from_mainline(&project.path, &branch) {
                Ok(created) => {
                    self.session_path_input = created.destination.display().to_string();
                    self.session_path_project = Some(project.id);
                }
                Err(error) => {
                    self.select_agent(&saved_agent);
                    self.agent_account_input = saved_acc;
                    self.goal_input = saved_goal;
                    self.depends_on_input = saved_depends;
                    self.session_name_input = saved_name;
                    self.session_path_input = saved_path;
                    self.session_path_project = saved_proj;
                    self.notice = Some(tf!(
                        "worktree を作成できませんでした: {error}",
                        error = error
                    ));
                    return;
                }
            }
            self.select_agent(provider.agent());
            if !self
                .accounts
                .for_agent(provider.agent())
                .iter()
                .any(|a| Some(a.id) == self.agent_account_input)
            {
                self.agent_account_input = None;
            }
            self.goal_input = saved_goal.clone();
            self.depends_on_input = saved_depends;
            self.resume_conversation_input.clear();
            if self.launch_input_error().is_some() {
                self.agent_extra_args_input.clear();
                self.agent_flag_inputs.clear();
            }
            self.session_name_input = if saved_name.trim().is_empty() {
                format!("arena-{}", provider.agent())
            } else {
                format!("{}-{}", saved_name.trim(), provider.agent())
            };
            self.launch_session();
        }
        self.select_agent(&saved_agent);
        self.agent_account_input = saved_acc;
        self.goal_input.clear();
        self.session_name_input.clear();
        self.session_path_input.clear();
        self.session_path_project = None;
        self.arena_mode_enabled = false;
        self.request_worktrees(project);
    }
}
