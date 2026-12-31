//! One contiguous run lifted out of `src/app.rs`, from the toolbar through the
//! terminal workspace: the pages, the session lists, the editor, settings, the
//! terminal, and the handful of helpers only that run calls — the palette's
//! ranking and key handling among them, which decide rather than draw but have
//! no caller outside this file.
//!
//! It is a line range, not a rule. `ui_setup_prompt` and
//! `ui_diff_comment_footer` stayed in `src/app.rs`, because they sit in impl
//! blocks with the state they read, and the dialogs are in
//! `src/app/dialogs.rs`. Say "this run moved" rather than "drawing lives here":
//! the second is a rule a reader would follow to the wrong file.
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

#[cfg(test)]
pub(crate) use super::terminal_output::prompt_turn_line_for_provider;

/// What a terminal's header has room for (change 430).
struct HeaderRoom {
    /// The widest the title may be.
    heading: f32,
    /// Whether the state says its word beside its mark.
    word: bool,
    /// Whether the state says how long it has lasted.
    time: bool,
    /// The widest the branch may be, or none of it.
    branch: Option<f32>,
    ports: bool,
    meter: bool,
}

/// How a session's row shares its line (change 430). What stands at the row's
/// right does not stop what stands at its left, so with an account's name on it
/// a row ran under its own time and buttons.
struct SessionRowRoom {
    /// The widest the title may be: half of the line at the least.
    title: f32,
    /// An account's name goes before the title is hard to tell from another.
    account: AccountChip,
    /// The widest the project's name may be.
    project: f32,
    /// Whether enough is left to tell a branch by.
    branch: bool,
}

impl SessionRowRoom {
    /// What the time, the marks and a title short but readable take. A verb
    /// says its word where this is left beside it.
    const BESIDE_VERB: f32 = 240.0;

    fn of(
        ui: &egui::Ui,
        session: &Session,
        account: Option<&AgentAccount>,
        project: Option<&str>,
    ) -> Self {
        const TITLE_COMFORT: f32 = 160.0;
        const BRANCH_LEAST: f32 = 72.0;
        let gap = ui.spacing().item_spacing.x;
        let mut room = ui.available_width() - agent_chip_width(ui, &session.agent, 12.0) - gap;
        let mut shown = AccountChip::Name;
        if let Some(account) = account {
            shown = shown.within(ui, account, room - 2.0 * TITLE_COMFORT - gap);
            room -= shown.width(ui, account) + gap;
        }
        // Each of the two has a quarter at the most, so the title has half.
        let share = |text: &str| (text_width(ui, text, 12.0), room / 4.0);
        let project = project.map(|name| {
            let (wanted, quarter) = share(name);
            wanted.min(quarter)
        });
        let branch = session.branch.as_ref().and_then(|branch| {
            let (wanted, quarter) = share(&format!("{ICON_BRANCH} {branch}"));
            (quarter >= wanted.min(BRANCH_LEAST)).then_some(wanted.min(quarter))
        });
        let taken = |fact: Option<f32>| fact.map_or(0.0, |width| width + gap);
        Self {
            title: room - taken(project) - taken(branch),
            account: shown,
            project: project.unwrap_or(0.0),
            branch: branch.is_some(),
        }
    }
}

/// What was pressed in the last line of the New session sheet.
struct LaunchAnswer {
    launch: bool,
    terminal_only: bool,
    cancelled: bool,
}

impl OperonApp {
    /// The fixed actions: the key the dispatch matches, the label a person reads
    /// and searches, and the keymap id whose chord is drawn beside it.
    ///
    /// The rows that have a chord take their label from the keymap
    /// registry rather than writing it a second time, and none of them has a
    /// shortcut typed into the label any more. That was a place the application
    /// told a person which key to press and was under no obligation to be
    /// right; the chord is now read from the map the frame loop listens with.
    pub(crate) fn palette_actions() -> [(&'static str, &'static str, &'static str); 13] {
        [
            (
                "New session",
                tr(action_label("session.new")),
                "session.new",
            ),
            ("Open history", tr("履歴を開く"), ""),
            ("Open Home", tr(action_label("page.home")), "page.home"),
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
            // Change 392.
            (
                "Stop unused sessions",
                tr("使っていないセッションを停止…"),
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
                let title = self.shown_title(session);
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
                let path = if project.has_folder() {
                    project.path.display().to_string()
                } else {
                    String::new()
                };
                let haystack = format!("{} {path}", project.name);
                let Some(score) = palette_rank(&project.name, &haystack, &query) else {
                    continue;
                };
                entries.push((
                    PaletteEntry {
                        kind: PaletteKind::Project(project.id),
                        label: project.name.clone(),
                        detail: project.path_summary(),
                        chord: String::new(),
                        score,
                    },
                    project.added_at,
                    false,
                ));
            }
            if let Some(project) = self
                .selected_project()
                .filter(|project| project.has_folder())
                .or_else(|| folder_projects(&self.store.projects).next())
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
                self.file_cache.generation().hash(&mut h);
                if let Some(scan) = self.file_cache.get(&proj.id) {
                    scan.paths.len().hash(&mut h);
                }
            }
            self.open_documents.len().hash(&mut h);
            for d in &self.open_documents {
                d.project.hash(&mut h);
                h.write(d.path.as_os_str().as_encoded_bytes());
                d.viewer.is_some().hash(&mut h);
                d.buffer.is_empty().hash(&mut h);
                if d.buffer.is_empty() {
                    if let Some(viewer) = &d.viewer {
                        // Read-only viewer snapshots are immutable; `palette_cache.pinned_viewers`
                        // keeps the `Arc<ViewerRows>` alive so its pointer cannot be reused.
                        (Arc::as_ptr(viewer) as usize).hash(&mut h);
                        d.disk.len().hash(&mut h);
                    } else {
                        d.buffer.hash(&mut h);
                    }
                } else {
                    d.buffer.hash(&mut h);
                }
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
        self.palette_cache.pinned_viewers = self
            .open_documents
            .iter()
            .filter(|d| d.buffer.is_empty())
            .filter_map(|d| d.viewer.as_ref().map(Arc::clone))
            .collect();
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
            PaletteKind::Action("Open Home") => self.page = Page::Home,
            PaletteKind::Action("Open Projects") => self.open_chosen_project_detail(),
            PaletteKind::Action("Open Sessions") => self.page = Page::Sessions,
            PaletteKind::Action("Open Settings") => self.page = Page::Settings,
            PaletteKind::Action("Add a project") => self.choose_project_folder(),
            PaletteKind::Action("Scan a workspace") => self.choose_workspace_folder(),
            PaletteKind::Action("Open the keymap file") => self.open_keymap_file(),
            PaletteKind::Action("Send to idle agents") => self.open_broadcast_sheet(),
            PaletteKind::Action("Stop unused sessions") => self.open_idle_stop_sheet(),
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
                        .or_else(|| proj.folder_path().map(Path::to_path_buf));
                    if let Some(root) = root {
                        self.select_project(Some(proj.id));
                        self.page = Page::Project;
                        self.navigate_to_file(&proj, root, path.clone(), *line);
                    }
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
        if !dialog_in_front(ctx, "command-palette") {
            return;
        }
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
        let palette = self.store.theme.palette();
        let mut close = dialog_escape(ctx, "command-palette");
        let shown = dialog(ctx, palette, "command-palette", DIALOG_WIDTH, |ui| {
            close |= dialog_title(ui, palette, DialogMark::Plain, tr("検索・操作"), |_| {});
            ui.add_space(SPACE_SM);
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.command_search)
                    .hint_text(tr("操作・セッション・プロジェクトを検索"))
                    .desired_width(f32::INFINITY),
            );
            if self.command_palette_needs_focus {
                search.request_focus();
                self.command_palette_needs_focus = false;
            }
            ui.add_space(SPACE_XS);
            let (entries, overflow) = self.palette_visible_entries_cached();
            if entries.is_empty() {
                ui.label(RichText::new(tr("一致する項目がありません。")).color(palette.text_muted));
            }
            let mut chosen = None;
            dialog_body(ui, f32::INFINITY, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (index, entry) in entries.iter().enumerate() {
                    let selected = index == self.command_selection;
                    // The chord comes from the map the frame loop listens
                    // with, so the palette cannot name a key the
                    // application ignores.
                    let row = PickRow {
                        label: &entry.label,
                        badge: None,
                        aside: &entry.chord,
                        aside_mono: false,
                        detail: &entry.detail,
                        marks_chosen: false,
                    };
                    let row = pick_row(ui, palette, &row, selected, false);
                    if row.clicked() {
                        chosen = Some(entry.kind.clone());
                    }
                    if selected {
                        row.scroll_to_me(None);
                    }
                }
            });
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
                    .color(palette.text_muted),
                );
            }
            chosen
        });
        if let Some(kind) = shown.inner {
            self.activate_palette_entry(&kind);
        } else if close || shown.outside {
            self.close_command_palette();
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
            Some(tr("いま何が動いていて、どれがあなたを待っているか")),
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
            wide_card(ui, palette, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(ICON_STATUS_DONE)
                            .size(16.0)
                            .color(palette.success),
                    );
                    ui.label(
                        RichText::new(tr("あなたを待っているセッションはありません。"))
                            .color(palette.text_strong)
                            .strong(),
                    );
                    let where_to = tr("要対応になったセッションは、ここの一番上に表示されます。");
                    let room = text_width(ui, where_to, 12.0);
                    keep_together(ui, room);
                    ui.label(RichText::new(where_to).size(12.0).color(palette.text_muted));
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
                // The row already put its own gap after the list; a full one
                // more pushed the projects past the page's right edge.
                ui.add_space(SPACE_LG - ui.spacing().item_spacing.x);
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
            section_title(ui, palette, tr("最近のセッション"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if trailing_quiet_button(ui, palette, tr("すべて表示")).clicked() {
                    self.show_history_list();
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
        // A row, so it is as tall as the recent list's heading beside it.
        ui.horizontal(|ui| {
            section_title(ui, palette, tr("プロジェクトから始める"));
        });
        ui.add_space(SPACE_SM);
        let mut start = None;
        for project in registered_projects(&self.store.projects) {
            wide_card(ui, palette, |ui| {
                let begin = title_row(
                    ui,
                    |ui| {
                        icon_text_button(ui, ICON_ADD, tr("開始"))
                            .on_hover_text(tr("セッションを開始"))
                            .clicked()
                    },
                    |ui| {
                        self.ui_project_mark(ui, palette, project);
                        let name = RichText::new(&project.name).strong();
                        ui.add(egui::Label::new(name.color(palette.text_strong)).truncate());
                    },
                );
                if begin {
                    start = Some(project.id);
                }
            });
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
        let title = self.shown_title(session);
        let project_name = self
            .store
            .projects
            .iter()
            .find(|project| project.id == session.project_id)
            .map(|project| project.name.as_str())
            .unwrap_or_else(|| tr("登録されていないプロジェクト"))
            .to_owned();
        let pending = self.cancellation_pending(session.id);
        let verb = session_verb(session, pending);
        let mut open_requested = false;
        let mut verb_requested = None;
        let mut close_requested = false;
        let mut removal_requested = false;
        let row = clickable_card(ui, palette, ("home-row", list, session.id), true, |ui| {
            ui.horizontal(|ui| {
                // The state is a mark; its word is in the hover (change 287).
                session_status_mark(ui, palette, &status);
                // Right to left first, so the action and the menu keep their
                // place and the title takes whatever width is left.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let _ = more_menu(ui, |ui| {
                        if let Some(stop) = verb
                            .as_ref()
                            .filter(|verb| matches!(verb.action, SessionVerbAction::Stop))
                        {
                            let activity = self.session_activity_for(session.id);
                            let mut words = RichText::new(stop.label);
                            if verb_is_loud(stop, &session.status, pending, activity) {
                                words = words.color(palette.danger);
                            }
                            if ui.button(words).clicked() {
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
                        if ui
                            .button(RichText::new(tr("セッションを削除")).color(palette.danger))
                            .clicked()
                        {
                            removal_requested = true;
                            ui.close();
                        }
                        ui.separator();
                        self.home_session_details(ui, session, &title);
                    });
                    match verb
                        .as_ref()
                        .filter(|verb| !matches!(verb.action, SessionVerbAction::Stop))
                    {
                        Some(verb) => {
                            let room = ui.available_width() - SessionRowRoom::BESIDE_VERB;
                            let (icon, danger) = (verb.icon, verb.danger);
                            if verb_button_in(ui, palette, room, icon, verb.label, danger)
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
                        let account = self
                            .accounts
                            .account_of_session(session.id)
                            .and_then(|id| self.accounts.get(id));
                        // A project's own page is not told its name per row.
                        let project = (list != "project").then_some(project_name.as_str());
                        let room = SessionRowRoom::of(ui, session, account, project);
                        capped_label(
                            ui,
                            room.title,
                            RichText::new(&title).strong().color(palette.text_strong),
                        );
                        agent_chip(ui, &session.agent, 12.0, palette);
                        if let Some(account) = account {
                            account_chip(ui, palette, account, room.account);
                        }
                        if let Some(project) = project {
                            let project = RichText::new(project).size(12.0);
                            capped_label(ui, room.project, project.color(palette.text_muted));
                        }
                        // Last on the line, so it has what the others left.
                        if let Some(branch) = session.branch.as_ref().filter(|_| room.branch) {
                            let branch = RichText::new(format!("{ICON_BRANCH} {branch}"))
                                .size(12.0)
                                .color(palette.branch);
                            ui.add(egui::Label::new(branch).truncate());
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
    }

    /// What the old card printed under every session, drawn only while the
    /// row's menu is open.
    fn home_session_details(&self, ui: &mut egui::Ui, session: &Session, title: &str) {
        let palette = self.store.theme.palette();
        let goal = session_display_goal(&session.goal);
        if goal != title && !goal.trim().is_empty() {
            ui.label(RichText::new(goal).small().color(palette.text));
        }
        plumbing_row(ui, palette, tr("tmux セッション"), &session.tmux_name);
        if let Some(branch) = &session.branch {
            plumbing_row(ui, palette, tr("ブランチ"), branch);
        }
        if let Some(path) = &session.worktree_path {
            plumbing_row(ui, palette, tr("作業フォルダ"), &path.display().to_string());
        }
        if let (Some(provider), Some(native_session_id)) = (
            cli_provider_for_agent(&session.agent),
            &session.native_session_id,
        ) {
            // The same command the card printed and the resume verb runs,
            // launch options included.
            plumbing_row(
                ui,
                palette,
                tr("再開コマンド"),
                &resume_command_with_launch_options(
                    provider,
                    &session.agent,
                    &session.agent_command,
                    native_session_id,
                ),
            );
        } else if cli_provider_for_agent(&session.agent).is_some() {
            ui.label(RichText::new(tr("会話 ID を待っています…")).small().weak());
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
                    "ブロック中: 前提「{parent}」が完了していません。",
                    parent = parent
                ))
                .small()
                .color(palette.warning),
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
            // Its tree and its editor scroll by themselves.
            let mut column = page_column(ui, "project-files");
            self.ui_project_detail(&mut column, &project);
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("project-detail")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let available = ui.available_width();
                let width = page_column_width(available);
                // Read out here: inside the row there is one line's height,
                // and a pane that fills what is left was drawn at its minimum.
                let height = ui.available_height();
                ui.horizontal_top(|ui| {
                    ui.add_space((available - width) / 2.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, height),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(width);
                            self.ui_project_detail(ui, &project);
                        },
                    );
                });
            });
    }

    /// What a person with no project sees first: the folder to open and what
    /// a first session needs.
    pub(crate) fn ui_first_launch(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        ui.add_space(SPACE_XL);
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
            ui.add_space(SPACE_MD);
            if ui
                .add_sized(
                    [240.0, CONTROL_HEIGHT],
                    egui::Button::new(RichText::new(tr("プロジェクトフォルダを選択…")).strong()),
                )
                .clicked()
            {
                self.choose_project_folder();
            }
            ui.add_space(SPACE_XS);
            if ui
                .add_sized(
                    [240.0, CONTROL_HEIGHT],
                    egui::Button::new(tr("フォルダなしでプロジェクトを作成…")),
                )
                .clicked()
            {
                self.open_pathless_project_sheet(PathlessProjectTarget::Projects);
            }
            ui.add_space(SPACE_XS);
            if ui
                .add_sized(
                    [240.0, CONTROL_HEIGHT],
                    egui::Button::new(tr("ワークスペースをスキャン…")),
                )
                .clicked()
            {
                self.choose_workspace_folder();
            }
            ui.add_space(SPACE_SM);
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
        ui.add_space(SPACE_XL);
        ui.vertical_centered(|ui| {
            card_frame(palette).show(ui, |ui| {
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
                        tr("Claude Code・Codex・Antigravity・OpenCode・Grok Build のいずれかが必要です")
                    },
                    palette,
                );
                if (!self.tools.tmux || self.tools.available_agent_count() == 0)
                    && secondary_button(ui, tr("セットアップ手順を開く")).clicked()
                {
                    self.open_settings(SettingsSection::Agents);
                }
                ui.label(
                    RichText::new(tr("信頼できるフォルダでのみ起動してください。"))
                        .small()
                        .color(palette.warning),
                );
            });
        });
    }

    /// A project's header and its seven tabs. 「ターミナルに戻る」 stands where
    /// the breadcrumb back to the card list stood: the column is the list.
    pub(crate) fn ui_project_detail(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        if back_button(ui, palette, tr("ターミナルに戻る")).clicked() {
            self.page = Page::Sessions;
        }
        ui.add_space(SPACE_XS);
        self.ui_project_detail_header(ui, project);
        if self.pending_project_removal == Some(project.id) {
            match delete_question(
                ui,
                palette,
                tr("このプロジェクトを Operon から削除しますか？"),
                tr("記録だけを削除します。ファイル・ブランチ・worktree は残ります。"),
                tr("Operon から削除"),
            ) {
                Some(true) => self.remove_project(project.id),
                Some(false) => self.pending_project_removal = None,
                None => {}
            }
            ui.add_space(SPACE_MD);
        }
        if project.has_folder() {
            self.ensure_knowledge_loaded(project.id);
        }
        tab_bar(ui, palette, |ui| {
            for tab in ProjectTab::all() {
                let count = self.project_tab_count(tab, project.id);
                // Uncommitted changes and pending Knowledge promotion proposals
                // ask to be looked at; worktree or PR counts are information.
                let emphasise = tab == ProjectTab::Git
                    || (tab == ProjectTab::Knowledge
                        && self.knowledge_proposal_count(project.id) > 0);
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
        if !project.has_folder() {
            match self.project_tab {
                ProjectTab::Overview => self.ui_pathless_overview(ui, project),
                tab => self.ui_pathless_tab_placeholder(ui, project, tab),
            }
            return;
        }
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
        record_recent_model(&mut self.recent_agent_settings, &agent, &settings.model);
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
    /// as before, by an edit or a launch. A different AI chosen since the pin
    /// was made wins (change 375): the sheet opens on what was last chosen,
    /// with that AI's own last options, and the pin waits until it is chosen
    /// again.
    pub(crate) fn apply_pinned_launch(&mut self) {
        let Some(pinned) = self.recent_agent_settings.pinned.clone() else {
            return;
        };
        if let Some(last) = self
            .recent_agent_settings
            .last_selected_agent
            .clone()
            .filter(|last| *last != pinned.agent)
        {
            if self.selected_agent != last {
                self.selected_agent = last.clone();
                self.apply_agent_launch_settings(&last);
                self.acknowledged_launch = None;
                self.resume_conversation_input.clear();
                self.agent_account_input = None;
            }
            return;
        }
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
        // The AI just chosen is the one the next sheet opens on (change 375),
        // not the one whose options were recorded on the way out.
        self.recent_agent_settings.last_selected_agent = Some(agent.to_owned());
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
        let agent = self.selected_agent.as_str();
        let matches = |acknowledged: &LaunchAcknowledgement| {
            if agent == "custom" {
                acknowledged.covers(agent, "", &[], &self.custom_command, "")
            } else {
                acknowledged.covers(
                    agent,
                    &self.agent_mode_input,
                    &self.agent_flag_inputs,
                    "",
                    &self.agent_extra_args_input,
                )
            }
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

    /// One agent on the sheet's row of choices: its mark, its name, and whether
    /// this Mac can run it.
    pub(crate) fn ui_agent_choice(&mut self, ui: &mut egui::Ui, agent: &str) {
        let palette = self.store.theme.palette();
        // Not the × of 「未検出」 in the settings: at the end of a chip that
        // reads as the button that takes the chip away.
        let (note, hint) = if self.tools.agent_available(agent) {
            ((ICON_AVAILABLE, palette.success), tr("この Mac で使用可能"))
        } else {
            (
                (ICON_ATTENTION, palette.warning),
                tr("未準備（設定で確認）"),
            )
        };
        let mark = agent_icon_texture(ui.ctx(), agent);
        let (name, _) = agent_choice_copy(agent);
        let selected = self.selected_agent == agent;
        if launch_chip(ui, palette, mark, name, Some(note), true, selected)
            .on_hover_text(hint)
            .clicked()
        {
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
            // The CLI's own word for the setting. "モード" over Codex's
            // sandbox picker would leave a person guessing which of its two
            // approval-shaped settings they were looking at.
            launch_field(ui, mode_label, |ui| {
                // Through a local and then a setter, rather than straight into
                // the field: a mode can invalidate a switch that was ticked
                // while there was no mode, and a `selectable_value` writing the
                // field directly leaves that switch on, greyed out so it cannot
                // be unticked, and the launch button enabled over a combination
                // the CLI will refuse.
                let mut chosen = self.agent_mode_input.clone();
                choice_box("launch-mode")
                    .selected_text(if chosen.is_empty() {
                        tr("既定（CLI に任せる）")
                    } else {
                        &chosen
                    })
                    .width(LAUNCH_FIELD_WIDTH)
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
                    ui.label(RichText::new(tr("危険")).small().color(palette.warning));
                }
            });
        }
        if !efforts.is_empty() {
            launch_field(ui, tr("推論の深さ"), |ui| {
                // Straight into the field, unlike the mode above. Effort carries
                // no exclusivity with any switch and no CLI treats it as
                // dangerous, so there is nothing for a setter to withdraw. The
                // next valued option added here should check that of itself
                // rather than copy whichever neighbour it sits beside.
                let mut effort_chosen = self.agent_effort_input.clone();
                choice_box("launch-effort")
                    .selected_text(if effort_chosen.is_empty() {
                        tr("既定（CLI に任せる）")
                    } else {
                        &effort_chosen
                    })
                    .width(LAUNCH_FIELD_WIDTH)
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
                RichText::new(tf!("{p0}（危険）", p0 = tr(flag.label))).color(palette.warning)
            } else {
                RichText::new(tr(flag.label))
            };
            // Its own words are its name, so the names' column stays empty.
            let response = launch_field(ui, "", |ui| {
                choice_mark(ui, palette, |ui| {
                    ui.add_enabled(!blocked_by_mode, egui::Checkbox::new(&mut on, label))
                })
            })
            .on_hover_text(tr(flag.detail));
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
            Some(Ok(snapshot)) => Some(snapshot.files.len()),
            _ => None,
        };
        let worktrees = match self.worktree_cache.get(&project.id) {
            Some(Ok(worktrees)) => Some(worktrees.len()),
            _ => None,
        };
        let counts = [
            (tr("セッション"), Some(session_count)),
            (tr("未コミットの変更"), changes),
            (tr("worktree"), worktrees),
        ];
        ui.columns(counts.len(), |columns| {
            for (column, (label, count)) in columns.iter_mut().zip(counts) {
                number_tile(column, palette, label, count, palette.text_strong);
            }
        });
        let proposal_count = self.knowledge_proposal_count(project.id);
        if proposal_count > 0 {
            ui.add_space(SPACE_SM);
            wide_card(ui, palette, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(ICON_KNOWLEDGE).color(palette.accent_text));
                    ui.label(
                        RichText::new(tf!(
                            "ルール反映の提案が {count} 件あります",
                            count = proposal_count
                        ))
                        .color(palette.text_strong),
                    );
                    if secondary_button(ui, tr("ナレッジで確認")).clicked() {
                        self.project_tab = ProjectTab::Knowledge;
                    }
                });
            });
        }
        ui.add_space(SPACE_MD);
        if icon_text_button(ui, ICON_ADD, tr("新しいセッション")).clicked() {
            self.open_project_session_setup(project.id);
        }
        ui.add_space(SPACE_LG);
        section_title(ui, palette, tr("このプロジェクトのセッション"));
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
            empty_state(ui, palette, ICON_SHOW, tr("セッションはまだありません。"));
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
            let custom = self.selected_agent == "custom";
            if launch_chip(
                ui,
                palette,
                None,
                tr("別のコマンドを使う"),
                None,
                true,
                custom,
            )
            .clicked()
            {
                self.select_agent("custom");
            }
        });
        if self.launch_sheet_is_git {
            self.ui_launch_arena_row(ui);
        }
        if self.selected_agent == "custom" {
            launch_field(ui, tr("起動コマンド（必須）"), |ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.custom_command)
                        .hint_text(tr("例: aider --model …"))
                        .desired_width(LAUNCH_FIELD_WIDTH),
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
        // one release folded into 「詳しい設定（任意）」, where a
        // choice somebody had already made was invisible until they
        // opened a section labelled optional.
        //
        // Drawn only for a CLI that can be pointed at an account
        // (`agent_supports_accounts`): for any other agent the row would be a
        // choice with no effect.
        self.ui_launch_account_row(ui, palette, project.id);
        // The model, for the same reason: which model runs is part of
        // choosing the agent, not an optional detail (change 373).
        self.ui_launch_model_row(ui, palette);
        ui.add_space(SPACE_MD);
        ui.label(
            RichText::new(tr("依頼（任意）"))
                .strong()
                .color(palette.text_strong),
        );
        ui.horizontal_wrapped(|ui| {
            named_menu(ui, tr("テンプレートを挿入"), |ui| {
                let templates = self
                    .cached_prompt_templates_for(project.folder_path())
                    .to_vec();
                let is_classic = |t: &PromptTemplate| {
                    !t.is_custom
                        && matches!(
                            t.id.as_str(),
                            "review-diff" | "fix-ci" | "resolve-conflicts" | "write-tests"
                        )
                };
                let custom: Vec<&PromptTemplate> =
                    templates.iter().filter(|t| t.is_custom).collect();
                let classic: Vec<&PromptTemplate> =
                    templates.iter().filter(|t| is_classic(t)).collect();
                let workflows: Vec<&PromptTemplate> = templates
                    .iter()
                    .filter(|t| !t.is_custom && !is_classic(t))
                    .collect();
                let mut chosen = None;
                let mut render_group =
                    |ui: &mut egui::Ui, heading: &str, items: &[&PromptTemplate]| {
                        ui.label(RichText::new(heading).size(11.5).color(palette.text_muted));
                        for t in items {
                            if ui
                                .button(&t.title)
                                .on_hover_text(truncate_chars(&t.content, 180))
                                .clicked()
                            {
                                chosen = Some(t.content.clone());
                                ui.close();
                            }
                        }
                    };
                if !custom.is_empty() {
                    render_group(ui, tr("プロジェクトのテンプレート"), &custom);
                    ui.separator();
                }
                if !classic.is_empty() {
                    render_group(ui, tr("よく使う依頼"), &classic);
                    ui.separator();
                }
                if !workflows.is_empty() {
                    render_group(ui, tr("ワークフロー"), &workflows);
                }
                if let Some(content) = chosen {
                    if self.goal_input.is_empty() {
                        self.goal_input = content;
                    } else {
                        self.goal_input = format!("{}\n\n{}", self.goal_input, content);
                    }
                }
            });
            if project.has_folder()
                && self.tools.gh
                && ui.button(tr("GitHub Issue から取得…")).clicked()
            {
                self.fetch_github_issues(project);
            }
            if project.has_folder() {
                named_menu(ui, tr("@ コンテキストを挿入"), |ui| {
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
            }
        });
        if let Some(issues) = self.cached_github_issues.get(&project.id) {
            if !issues.is_empty() {
                fold(tf!("GitHub Issues ({count})", count = issues.len()))
                    .id_salt("launch-github-issues")
                    .default_open(false)
                    .show(ui, |ui| {
                        for issue in issues.iter().take(10) {
                            ui.horizontal(|ui| {
                                ui.monospace(format!("#{}", issue.number));
                                let title = egui::Button::new(&issue.title).truncate();
                                if ui.add(title).clicked() {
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
        if project.has_folder() {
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
        }
        ui.add_space(SPACE_MD);
        self.ui_launch_location_row(ui, palette, project);
        ui.add_space(SPACE_SM);
        fold(self.launch_detail_title())
            .id_salt("launch-detail")
            .default_open(false)
            .show_unindented(ui, |ui| {
                ui.add_space(SPACE_XS);
                launch_field(ui, tr("セッション名（任意）"), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.session_name_input)
                            .hint_text(tr("例: ログイン不具合の修正"))
                            .desired_width(LAUNCH_FIELD_WIDTH),
                    );
                });
                self.ui_launch_options(ui, palette);
                if self.selected_agent != "custom" {
                    launch_field(ui, tr("追加の引数（任意）"), |ui| {
                        ui.vertical(|ui| {
                            let response = ui.add(
                                egui::TextEdit::singleline(&mut self.agent_extra_args_input)
                                    .char_limit(LAUNCH_EXTRA_ARGS_MAX_CHARS)
                                    .hint_text(tr("例: --add-dir=../shared --verbose"))
                                    .desired_width(LAUNCH_FIELD_WIDTH),
                            );
                            if response.lost_focus() {
                                self.persist_recent_agent_settings();
                            }
                            ui.label(
                                RichText::new(tr(
                                    "チェックした項目の後ろに付けて起動します。値は --name=value の形で書きます。",
                                ))
                                .small()
                                .weak(),
                            );
                        });
                    });
                    launch_field(ui, tr("再開する会話 ID（任意）"), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.resume_conversation_input)
                                .hint_text(tr("空なら新しい会話を始めます"))
                                .desired_width(LAUNCH_FIELD_WIDTH),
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
                            self.shown_title(session),
                            self.status_view(session).label
                        );
                        (session.id, label)
                    })
                    .collect::<Vec<_>>();
                launch_field(ui, tr("ほかのセッションの後に開始"), |ui| {
                    let selected_label = self
                        .depends_on_input
                        .and_then(|id| dependency_choices.iter().find(|(choice, _)| *choice == id))
                        .map(|(_, label)| label.clone())
                        .unwrap_or_else(|| tr("すぐ開始する（既定）").into());
                    choice_box("depends-on")
                        .selected_text(selected_label)
                        .width(LAUNCH_FIELD_WIDTH)
                        .truncate()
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
    /// the two ways to start and the way out.
    fn ui_launch_footer(&mut self, ui: &mut egui::Ui, project: &Project) -> LaunchAnswer {
        let palette = self.store.theme.palette();
        let worktree_mutation_running = self.worktree_mutation_running(project.id);
        // A refusal from `launch_session` is set as the notice, which the
        // central panel draws under the scrim. Repeated here, where it is read.
        // Brief success toasts belong in the corner overlay alone.
        if !notice_is_brief(&self.notice, &self.brief_notice) {
            if let Some(notice) = &self.notice {
                let (icon, tone) = self.notice_tone(palette);
                banner(ui, palette, icon, tone, notice);
            }
        }
        let dangerous_mode = launch_needs_acknowledgement(
            &self.selected_agent,
            &self.agent_mode_input,
            &self.agent_flag_inputs,
            &self.custom_command,
            &self.agent_extra_args_input,
        );
        ui.label(RichText::new(tr("選んだエージェントは外部ツールとして実行され、プロジェクトの内容を提供元へ送信することがあります。")).small().weak());
        if dangerous_mode {
            ui.label(
                RichText::new(tr(
                    "警告: 確認もサンドボックスもなしに、プロジェクトの外（書類・ダウンロード・デスクトップなど）のファイルも読み書きできます。",
                ))
                .small()
                .color(palette.warning),
            );
            let mut acknowledged = self.launch_acknowledged();
            if choice_mark(ui, palette, |ui| {
                ui.checkbox(&mut acknowledged, tr("理解したうえで起動する"))
            })
            .changed()
            {
                self.set_launch_acknowledged(acknowledged);
            }
        }
        // Change 138: the next sheet opens on the pin, whatever this one does.
        let mut pinned = self.recent_agent_settings.pinned.is_some();
        if choice_mark(ui, palette, |ui| {
            ui.checkbox(&mut pinned, tr("この設定を毎回使う"))
        })
        .changed()
        {
            if pinned {
                self.pin_launch_settings();
            } else {
                self.unpin_launch_settings();
            }
        }
        if pinned && !self.launch_matches_pin() {
            // Another AI than the pinned one is what the next sheet opens on
            // (change 375), so only an edit of the pinned AI's options goes
            // back to the pin.
            let note = if self
                .recent_agent_settings
                .pinned
                .as_ref()
                .is_some_and(|pin| pin.agent != self.selected_agent)
            {
                tr("固定したエージェントとは別のエージェントを選んでいます。次回もこのエージェントで開きます。")
            } else {
                tr("固定した設定から変更しています。次回は固定した設定で開きます。")
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(note).small().weak());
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
            // First what also holds back 「ターミナルだけ開く」, whose button
            // has no line of its own.
            let reason = if worktree_mutation_running {
                tr("worktree 操作中です。完了後に起動できます。").into()
            } else if !self.tools.tmux {
                tr("tmux が必要です。").into()
            } else if !custom_command_ready {
                tr("起動コマンドを入力してください。").into()
            } else if let Some(error) = input_error {
                error
            } else if !agent_ready {
                tr("選んだエージェントが見つかりません。").into()
            } else if dangerous_mode && !self.launch_acknowledged() {
                tr("上の確認にチェックを入れてください。").into()
            } else if let Some(provider) = self.unaccepted_arena_agent() {
                tf!(
                    "{p0} の設定に、まだ確認していない危険な項目があります。上で {p0} を選んで確認してください。",
                    p0 = provider.label()
                )
            } else {
                String::new()
            };
            ui.label(RichText::new(reason).small().color(palette.warning));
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
                    "Git リポジトリではありません。エージェントの起動とファイル閲覧は使えます。",
                ))
                .small()
                .weak(),
            );
        }
        ui.add_space(SPACE_SM);
        let terminal_ready = self.tools.tmux && !worktree_mutation_running;
        let label = match self.arena_launch_agents().len() {
            0 => tf!(
                "{p0} を起動  ⌘↩",
                p0 = agent_choice_copy(&self.selected_agent).0
            ),
            agents => tf!("{p0} 個のエージェントを起動  ⌘↩", p0 = agents),
        };
        let (terminal_only, (launch, cancelled)) = dialog_buttons(
            ui,
            |ui| {
                ui.add_enabled_ui(terminal_ready, |ui| {
                    quiet_button(ui, palette, tr("ターミナルだけ開く")).clicked()
                })
                .inner
            },
            |ui| {
                let launch = ui
                    .add_enabled_ui(launch_ready, |ui| {
                        primary_button(ui, palette, ICON_START, &label).clicked()
                    })
                    .inner;
                (launch, secondary_button(ui, tr("キャンセル")).clicked())
            },
        );
        LaunchAnswer {
            launch,
            terminal_only,
            cancelled,
        }
    }

    /// The launch sheet (change 092): the form over whatever page is showing,
    /// so starting a session never navigates away. Closed by ✕, 「キャンセル」 or
    /// Esc; ⌘↩ presses its button. Drawn before the modal of a launch that failed,
    /// which takes its place.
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
        if dialog_escape(ctx, "launch-sheet") {
            self.launch_sheet_open = false;
            return;
        }
        let command_enter = dialog_in_front(ctx, "launch-sheet")
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        let sessions_before = self.store.sessions.len();
        let mut close = false;
        let mut pick = None;
        let mut launch = command_enter
            && project
                .as_ref()
                .is_some_and(|project| self.launch_ready(project));
        let mut terminal_only = false;
        dialog(ctx, palette, "launch-sheet", DIALOG_WIDTH, |ui| {
            let title = tr("新しいセッション");
            close = dialog_title(ui, palette, DialogMark::Plain, title, |ui| {
                if let Some(project) = &project {
                    pick = self.ui_launch_sheet_project_picker(ui, project);
                }
            });
            ui.add_space(SPACE_SM);
            let Some(project) = &project else {
                let (picked, cancelled) = self.ui_launch_sheet_without_project(ui, palette);
                pick = picked;
                close |= cancelled;
                return;
            };
            terminal_only = dialog_body(ui, f32::INFINITY, |ui| self.ui_launch_form(ui, project));
            dialog_rule(ui, palette);
            let answer = self.ui_launch_footer(ui, project);
            launch |= answer.launch;
            terminal_only |= answer.terminal_only;
            close |= answer.cancelled;
        });
        if close {
            self.launch_sheet_open = false;
            return;
        }
        if let Some(pick) = pick {
            self.apply_launch_project_pick(pick);
            return;
        }
        let Some(project) = project else {
            return;
        };
        // Asked again after the form drew: a click in the same frame can have
        // changed the agent or a switch since `launch` was first computed.
        if launch && self.launch_ready(&project) {
            if self.arena_launch_agents().is_empty() {
                self.launch_session();
            } else {
                self.launch_parallel_arena_sessions(&project);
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
            .filter(|id| folder_projects(&self.store.projects).any(|project| project.id == *id))
            .or_else(|| {
                folder_projects(&self.store.projects)
                    .next()
                    .map(|project| project.id)
            });
        let Some(project) = project_id
            .and_then(|id| self.store.projects.iter().find(|project| project.id == id))
            .cloned()
        else {
            return;
        };
        let projects: Vec<(Uuid, String)> = folder_projects(&self.store.projects)
            .map(|project| (project.id, project.name.clone()))
            .collect();
        fold(tr("CLI セッション（過去の会話の検出と復元）"))
            .id_salt("history-cli")
            .default_open(false)
            .show(ui, |ui| {
                let find = ui.horizontal_wrapped(|ui| {
                    ui.label(tr("プロジェクト"));
                    choice_box("history-project")
                        .selected_text(&project.name)
                        .truncate()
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
                    let find = tr("ローカル CLI セッションを検出");
                    let room = button_width(ui, &format!("{ICON_SEARCH}  {find}"));
                    keep_together(ui, room);
                    icon_text_button(ui, ICON_SEARCH, find)
                        .on_hover_text(tr("このプロジェクトのフォルダで会話を探す"))
                        .clicked()
                });
                let find = find.inner;
                if find {
                    self.scan_cli_sessions(&project);
                }
                self.ui_cli_sessions(ui, &project);
            });
        ui.separator();
    }

    pub(crate) fn ui_cli_sessions(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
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
                        "{ICON_RESUME} 元の CLI で再開 · {ICON_RESTORE} コンパクトな Handoff バンドルで別 CLI または新しいセッションへ引き継ぎ",
                        ICON_RESTORE = ICON_RESTORE,
                        ICON_RESUME = ICON_RESUME
                    ))
                    .size(12.0)
                    .color(palette.text),
                );
                if self.tools.grok {
                    ui.label(
                        RichText::new(tr(
                            "Grok Build は会話の応答をローカルの履歴ファイルに保存しないため、ナレッジ収集・他 CLI への引き継ぎには対応していません。",
                        ))
                        .size(11.5)
                        .color(palette.text_muted),
                    );
                }
                ui.add(
                    egui::TextEdit::multiline(&mut self.handoff_note_input)
                        .hint_text(tr("Handoff メモ（任意）"))
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
            }
            let found = cli_sessions.len();
            for cli_session in cli_sessions.into_iter().take(CLI_SESSIONS_SHOWN) {
                wide_card(ui, palette, |ui| {
                    let (resume, show_file) = title_row(
                        ui,
                        |ui| {
                            let resume = is_safe_cli_session_id(&cli_session.id)
                                && icon_button(ui, palette, ICON_RESUME, tr("元の CLI で再開"))
                                    .clicked();
                            let show_file =
                                icon_button(ui, palette, ICON_FOLDER_OPEN, tr("Finder で表示"))
                                    .clicked();
                            ui.label(
                                RichText::new(relative_time(cli_session.updated_at))
                                    .small()
                                    .weak(),
                            );
                            (resume, show_file)
                        },
                        |ui| {
                            ui.label(RichText::new(cli_session.provider.label()).small().weak());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        cli_session.title.as_deref().unwrap_or(&cli_session.id),
                                    )
                                    .strong(),
                                )
                                .truncate(),
                            );
                        },
                    );
                    if show_file {
                        let path = cli_session.path.clone();
                        self.request_system_action(tr("Finder で表示"), move || {
                            reveal_path(&path)
                        });
                    }
                    if resume {
                        self.resume_cli_session(project, &cli_session);
                    }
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
                        let copy = CONTROL_HEIGHT_SMALL + ui.spacing().item_spacing.x;
                        capped_label(
                            ui,
                            ui.available_width() - copy,
                            RichText::new(&cli_session.id)
                                .size(11.5)
                                .monospace()
                                .color(palette.text_faint),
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
                    if cli_session.provider == CliProvider::Grok {
                        ui.label(
                            RichText::new(tr(
                                "Grok Build は元の CLI で再開のみ対応しています（会話の応答をローカルに保存しないため、Handoff・ナレッジ収集には非対応）。",
                            ))
                            .size(12.0)
                            .color(palette.text_muted),
                        );
                    } else {
                        let target = ui.horizontal_wrapped(|ui| {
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
                                    default_handoff_target(cli_session.provider, &self.tools)
                                        .to_owned()
                                });
                            choice_box(("handoff-target", &cli_session.id))
                                .selected_text(restore_target_label(&target, cli_session.provider))
                                .truncate()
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
                            let hand_over = tr("Handoff バンドルで引き継ぐ");
                            let room = button_width(ui, &format!("{ICON_RESTORE}  {hand_over}"));
                            keep_together(ui, room);
                            if is_safe_cli_session_id(&cli_session.id)
                                && icon_text_button(ui, ICON_RESTORE, hand_over)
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
                    }
                });
                ui.add_space(SPACE_XS);
            }
            if found > CLI_SESSIONS_SHOWN {
                ui.label(
                    RichText::new(tf!(
                        "{total} 件のうち新しい {shown} 件を表示しています。",
                        total = found,
                        shown = CLI_SESSIONS_SHOWN
                    ))
                    .small()
                    .weak(),
                );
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
        let refresh = refresh_row(ui, palette, |ui| {
            for view in GitView::all() {
                if ui
                    .selectable_label(self.git_view == view, view.label())
                    .clicked()
                {
                    self.git_view = view;
                }
            }
        });
        if refresh {
            match self.git_view {
                GitView::Changes => {
                    self.request_git_changes(project);
                    self.request_git_diff(project, self.git_selected_file.clone());
                }
                GitView::Diff => self.request_git_diff(project, self.git_selected_file.clone()),
                GitView::History => self.request_git_history(project),
            }
        }
        ui.separator();
        match self.git_view {
            GitView::Changes => {
                let left_width = 280.0_f32.min((ui.available_width() * 0.4).max(200.0));
                // Measured out here: inside the row there is one row of height,
                // and the diff used to stop at its minimum.
                let height = ui.available_height();
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(left_width, height),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(left_width);
                            self.ui_changed_files(ui, palette, project);
                        },
                    );
                    ui.separator();
                    let right_width = ui.available_width().max(160.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(right_width, height),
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
                section_title(ui, palette, tr("最近のコミット"));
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
                        let words = tf!("Git の履歴を取得できません: {error}", error = error);
                        banner(ui, palette, ICON_ATTENTION, palette.danger, &words);
                    }
                    None => {}
                }
            }
        }
    }

    /// The left of 変更ファイル: what changed, and under it the commit box and
    /// the push row. The list scrolls and the two under it do not, so the
    /// commit button is in reach however many files there are (change 430).
    fn ui_changed_files(&mut self, ui: &mut egui::Ui, palette: &Palette, project: &Project) {
        if !self.git_changes_cache.contains_key(&project.id) {
            self.request_git_changes(project);
        }
        if self
            .background_tasks
            .contains(&BackgroundKey::GitChanges(project.id))
        {
            ui.label(RichText::new(tr("Git の状態を更新しています…")).weak());
        }
        // Borrowed, not cloned: the list is drawn every frame. What a click
        // changes is done after the loop (change 208).
        match self.git_changes_cache.get(&project.id) {
            Some(Ok(snapshot)) => {
                let mut toggled = None;
                let mut chosen = None;
                let mut opened = None;
                // A row, so that it stands level with the diff's beside it.
                ui.horizontal(|ui| section_title(ui, palette, tr("変更されたファイル")));
                if snapshot.files.is_empty() {
                    ui.label(RichText::new(tr("未コミットの変更はありません。")).weak());
                }
                // What stands under the list is as tall as it drew last frame:
                // a failed commit and a long sentence both change it.
                let under = ui.scope_id().with("git-under-the-files");
                let reserved: f32 = ui.data(|data| data.get_temp(under)).unwrap_or(0.0);
                egui::ScrollArea::vertical()
                    .id_salt("git-changed-files")
                    .max_height((ui.available_height() - reserved).max(120.0))
                    .show(ui, |ui| {
                        for file in &snapshot.files {
                            ui.horizontal(|ui| {
                                let mut ticked = self
                                    .git_staged_files
                                    .get(&project.id)
                                    .is_some_and(|selected| selected.contains(&file.path));
                                if choice_mark(ui, palette, |ui| ui.checkbox(&mut ticked, ""))
                                    .on_hover_text(tr("次のコミットに含めます"))
                                    .changed()
                                {
                                    toggled = Some((file.path.clone(), ticked));
                                }
                                let (mark, colour) = git_status_badge(&file.status, palette);
                                ui.label(RichText::new(mark).size(12.0).color(colour))
                                    .on_hover_text(git_status_wording(&file.status));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        // Reviewing a change is usually the step before editing
                                        // it, so the file is one click from the editor. First,
                                        // so a long name gives way to it.
                                        if icon_button(ui, palette, ICON_EDIT, tr("エディタで開く"))
                                            .clicked()
                                        {
                                            opened = Some(PathBuf::from(&file.path));
                                        }
                                        ui.with_layout(
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                let selected = self.git_selected_file.as_deref()
                                                    == Some(file.path.as_str());
                                                let label =
                                                    path_label(ui, palette, &file.path, selected);
                                                if ui
                                                    .add(
                                                        egui::Button::selectable(selected, label)
                                                            .truncate(),
                                                    )
                                                    .on_hover_text(format!(
                                                        "{}\n{}",
                                                        file.path,
                                                        tr("このファイルの差分だけを表示します")
                                                    ))
                                                    .clicked()
                                                {
                                                    chosen = Some(file.path.clone());
                                                }
                                            },
                                        );
                                    },
                                );
                            });
                        }
                    });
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
                let top = ui.min_rect().bottom();
                if has_files {
                    ui.add_space(SPACE_SM);
                    self.ui_commit_box(ui, palette, project);
                }
                ui.add_space(SPACE_SM);
                self.ui_push_row(ui, palette, project);
                let drawn = ui.min_rect().bottom() - top;
                if (drawn - reserved).abs() > 0.5 {
                    ui.data_mut(|data| data.insert_temp(under, drawn));
                    ui.ctx().request_repaint();
                }
            }
            Some(Err(error)) => {
                let words = tf!("Git の状態を取得できません: {error}", error = error);
                banner(ui, palette, ICON_ATTENTION, palette.danger, &words);
            }
            None => {}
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
        let reviewing = self
            .background_tasks
            .contains(&BackgroundKey::AiDiffReview(project.id));
        let review = if reviewing {
            tr("AI レビュー中…")
        } else {
            tr("AI レビュー")
        };
        let mut show_all = false;
        let review = heading_row(
            ui,
            palette,
            tr("未コミットの差分"),
            &[review],
            |ui| {
                if let Some((count, (added, removed))) = totals {
                    let files = tf!("{count} ファイル", count = count);
                    keep_together(ui, text_width(ui, &files, 12.0));
                    ui.label(RichText::new(files).size(12.0).color(palette.text_muted));
                    diff_counts(ui, added, removed, palette);
                }
                show_all = file.is_some() && ui.button(tr("すべて表示")).clicked();
            },
            |ui| ui.add_enabled(!reviewing, egui::Button::new(review)),
        );
        if show_all {
            self.git_selected_file = None;
        }
        if review.clicked() {
            self.request_ai_diff_review(project);
        }
        if let Some(review) = self.diff_ai_review.get(&project.id).cloned() {
            ui.add_space(SPACE_XS);
            wide_card(ui, palette, |ui| {
                heading_row(
                    ui,
                    palette,
                    tr("AI コードレビュー評価"),
                    &[tr("コピー"), tr("閉じる")],
                    |_| {},
                    |ui| {
                        if ui.button(tr("閉じる")).clicked() {
                            self.diff_ai_review.remove(&project.id);
                        }
                        if ui.button(tr("コピー")).clicked() {
                            ui.ctx().copy_text(review.clone());
                            self.notice_briefly(tr(
                                "AI レビュー結果をクリップボードにコピーしました。",
                            ));
                        }
                    },
                );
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
            let words = tf!("Git の差分を取得できません: {error}", error = error);
            banner(ui, palette, ICON_ATTENTION, palette.danger, &words);
            return;
        }
        let mut hunk_action = None;
        if let Some(files) = self.diff_file_cache.get(&key) {
            let files_fp = self.diff_files_fp(&key, files);
            // The footer takes its rows when there is anything to say, so
            // the pane above it is measured with them already spent
            // rather than being pushed off the bottom by it.
            let footer = self.diff_comment_footer_height(ui, project.id);
            let height = (ui.available_height() - 6.0 - footer).max(160.0);
            if with_diff_files_fp(files, files_fp, || {
                diff_pane_with_actions(
                    ui,
                    files,
                    &mut self.collapsed_diff_files,
                    palette,
                    height,
                    project.id,
                    &mut self.diff_annotations,
                    &mut hunk_action,
                )
            }) {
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
        let refresh = refresh_row(ui, palette, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(tr(
                        "別ブランチの作業フォルダで、複数のセッションを並行できます。",
                    ))
                    .size(12.5)
                    .color(palette.text_muted),
                )
                .truncate(),
            );
        });
        if refresh {
            self.request_worktrees(project);
        }
        ui.horizontal(|ui| {
            // The field gives way: the button's words are not folded.
            let label = tr("worktree を作成");
            let button = button_width(ui, &format!("{ICON_ADD}  {label}"));
            let room = ui.available_width() - button - 2.0 * ui.spacing().item_spacing.x;
            ui.add(
                egui::TextEdit::singleline(&mut self.worktree_branch_input)
                    .hint_text(tr("新しいブランチ名（例: feature/my-change）"))
                    .desired_width(room.min(340.0)),
            );
            let create = ui
                .add_enabled_ui(!mutation_running, |ui| {
                    icon_text_button(ui, ICON_ADD, label)
                })
                .inner;
            if create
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
        ui.add_space(SPACE_SM);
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
                    wide_card(ui, palette, |ui| {
                        self.ui_worktree_card(ui, palette, project, &worktree);
                    });
                }
            }
            Some(Err(error)) => {
                let words = tf!("worktree を取得できません: {error}", error = error);
                banner(ui, palette, ICON_ATTENTION, palette.danger, &words);
            }
            None => {}
        }
        self.ui_setup_prompt(ui, palette);
    }

    /// One worktree: which it is and its branch, with what can be done with it
    /// at the right end — on a line of its own where the card is too narrow for
    /// both — and its folder.
    fn ui_worktree_card(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        project: &Project,
        worktree: &Worktree,
    ) {
        const ONE_LINE_WIDTH: f32 = 900.0;
        let name = |ui: &mut egui::Ui| {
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
            let branch = worktree
                .branch
                .as_deref()
                .unwrap_or(tr("detached HEAD（ブランチ未設定）"));
            ui.add(
                egui::Label::new(
                    RichText::new(format!("{ICON_BRANCH} {branch}"))
                        .strong()
                        .size(13.5)
                        .color(palette.branch),
                )
                .truncate(),
            );
        };
        if ui.available_width() >= ONE_LINE_WIDTH {
            title_row(
                ui,
                |ui| self.ui_worktree_actions(ui, palette, project, worktree),
                name,
            );
        } else {
            ui.horizontal(name);
            let right = egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true);
            ui.horizontal(|ui| {
                ui.with_layout(right, |ui| {
                    self.ui_worktree_actions(ui, palette, project, worktree);
                });
            });
        }
        ui.monospace(friendly_path(&worktree.path));
        if self.pending_worktree_removal.as_ref() == Some(&worktree.path) {
            ui.add_space(SPACE_XS);
            match delete_question(
                ui,
                palette,
                tr("この worktree を削除しますか？"),
                tr("未コミットの変更があると Git が拒否します。ブランチは残ります。"),
                tr("worktree を削除"),
            ) {
                Some(true) => self.remove_worktree(project, &worktree.path),
                Some(false) => self.pending_worktree_removal = None,
                None => {}
            }
        }
    }

    /// 「外部エディタで開く」 with the editors it can be.
    fn ui_external_editor_menu(&mut self, ui: &mut egui::Ui, path: &Path, line: Option<usize>) {
        named_menu(ui, tr("外部エディタで開く"), |ui| {
            for ide in ExternalIde::ALL {
                if ui.button(ide.label()).clicked() {
                    self.open_in_external_ide_action(path, ide, line);
                    ui.close();
                }
            }
        });
    }

    /// What can be done with a worktree, drawn from the right.
    fn ui_worktree_actions(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        project: &Project,
        worktree: &Worktree,
    ) {
        if !worktree.is_main {
            if verb_button(ui, palette, ICON_DELETE, tr("削除…"), true).clicked() {
                self.pending_worktree_removal = Some(worktree.path.clone());
            }
            if let Some(branch) = &worktree.branch {
                if ui.button(tr("メインラインにマージ…")).clicked() {
                    self.pending_land_worktree =
                        Some((project.id, worktree.path.clone(), branch.clone()));
                }
            }
        }
        self.ui_external_editor_menu(ui, &worktree.path, None);
        if icon_button(ui, palette, ICON_FOLDER_OPEN, tr("Finder で表示")).clicked() {
            let path = worktree.path.clone();
            self.request_system_action(tr("Finder で表示"), move || reveal_path(&path));
        }
        if icon_text_button(ui, ICON_ADD, tr("この場所で新しいセッション")).clicked() {
            // The project first: selecting a different one clears the chosen
            // path.
            self.open_project_session_setup(project.id);
            if worktree.is_main {
                self.session_path_input.clear();
                self.session_path_project = None;
            } else {
                self.session_path_input = worktree.path.display().to_string();
                self.session_path_project = Some(project.id);
            }
        }
    }

    pub(crate) fn ui_pull_requests(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        let refresh = refresh_row(ui, palette, |ui| {
            ui.label(
                RichText::new(tr("認証済み GitHub CLI 経由"))
                    .size(12.5)
                    .color(palette.text_muted),
            );
        });
        if refresh {
            self.request_pull_requests(project);
        }
        if !self.tools.gh {
            let words = tr("GitHub CLI を利用できません。次のコマンドでインストールしてください: brew install gh");
            banner(ui, palette, ICON_ATTENTION, palette.warning, words);
            return;
        }
        if !self.pull_request_cache.contains_key(&project.id) {
            self.request_pull_requests(project);
        }
        if self
            .background_tasks
            .contains(&BackgroundKey::PullRequests(project.id))
        {
            ui.label(RichText::new(tr("PR を読み込んでいます…")).weak());
        }
        match self.pull_request_cache.get(&project.id).cloned() {
            Some(Ok(pull_requests)) if pull_requests.is_empty() => {
                empty_state(
                    ui,
                    palette,
                    ICON_BRANCH,
                    tr("オープン中の PR はありません。"),
                );
            }
            Some(Ok(pull_requests)) => {
                for pull_request in pull_requests {
                    wide_card(ui, palette, |ui| {
                        let open = title_row(
                            ui,
                            |ui| icon_button(ui, palette, ICON_WEB, tr("ブラウザで開く")),
                            |ui| {
                                let number = format!("#{}", pull_request.number);
                                ui.label(RichText::new(number).strong());
                                if pull_request.is_draft {
                                    ui.label(
                                        RichText::new(tr("下書き"))
                                            .size(12.0)
                                            .color(palette.text_muted),
                                    );
                                }
                                ui.add(egui::Label::new(&pull_request.title).truncate());
                            },
                        );
                        if open.clicked() {
                            let url = pull_request.url.clone();
                            self.request_system_action(tr("ブラウザで開く"), move || {
                                open_url(&url)
                            });
                        }
                        let checks = summarize_checks(&pull_request.checks);
                        let checks_ink = if failed_checks(&pull_request.checks) > 0 {
                            palette.danger
                        } else {
                            palette.text
                        };
                        let review = pull_request.review_decision.as_deref();
                        let review_ink = if review == Some("CHANGES_REQUESTED") {
                            palette.warning
                        } else {
                            palette.text
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{ICON_BRANCH} {}",
                                    pull_request.head_ref_name
                                ))
                                .size(12.0)
                                .color(palette.branch),
                            );
                            let review = tf!("レビュー: {p0}", p0 = review_decision_label(review));
                            meta_fact(ui, palette, &review, review_ink);
                            let checks = tf!("チェック: {checks}", checks = checks);
                            meta_fact(ui, palette, &checks, checks_ink);
                        });
                    });
                }
            }
            Some(Err(error)) => {
                let words = tf!("PR を読み込めませんでした: {error}", error = error);
                banner(ui, palette, ICON_ATTENTION, palette.danger, &words);
            }
            None => {}
        }
    }

    /// The editor: a project tree down the left, and whatever is in the front
    /// tab on the right, shown as text, as rendered Markdown, or as its diff.
    pub(crate) fn ui_files(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        // Read the save shortcut here rather than beside the other global keys,
        // so that ⌘S only means "save" while there is something open to save,
        // and no dialog over it.
        if !self.dialog_is_open()
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::S))
        {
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
        let tree_width = 268.0_f32.min((ui.available_width() * 0.4).max(200.0));
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(tree_width, height),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| self.ui_file_tree(ui, project, palette),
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
    ) {
        let reread = title_row(
            ui,
            |ui| {
                let tooltip = tr("ファイル一覧と Git の状態を読み直す");
                icon_button(ui, palette, ICON_REFRESH, tooltip).clicked()
            },
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.file_search)
                        .hint_text(tr("ファイルを絞り込む"))
                        .desired_width(f32::INFINITY),
                );
            },
        );
        if reread {
            self.request_files(project);
            self.invalidate_project_file_views(project.id);
            self.file_tree_cache = None;
            self.file_tree_cache_fp = None;
        }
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
            ui.label(RichText::new(warning).size(11.5).color(palette.warning));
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
            let tree = build_file_tree(&matching);
            let fp = file_tree_fingerprint(&tree);
            self.file_tree_cache_fp = Some((tree.as_ptr() as usize, tree.len(), fp));
            self.file_tree_cache = Some((project.id, filter.clone(), tree));
        }
        let active_doc = self.tree_highlighted_document().cloned();
        let mut row_cache = std::mem::take(&mut self.file_tree_row_cache);
        let badges = self.git_status_badge_map(project.id);
        let Some((_, _, tree)) = &self.file_tree_cache else {
            self.file_tree_row_cache = row_cache;
            return;
        };
        let tree_fp = self.file_tree_cache_fp.and_then(|(ptr, len, fp)| {
            (ptr == tree.as_ptr() as usize && len == tree.len()).then_some(fp)
        });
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
            .id_salt(("project-file-tree", project.id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                file_tree_rows_cached_with_fp(
                    ui,
                    tree,
                    tree_fp,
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
                FileTreeAction::Context {
                    path,
                    is_dir,
                    action,
                } => {
                    self.apply_right_pane_file_action(
                        project,
                        project.path.clone(),
                        path,
                        is_dir,
                        action,
                        ui.ctx(),
                    );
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
        self.ui_editor_body(ui, project, palette, height, self.page != Page::Sessions);
    }

    pub(crate) fn ui_editor_body(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        palette: &'static Palette,
        height: f32,
        show_tabs: bool,
    ) {
        let top = ui.cursor().top();
        if show_tabs {
            self.ui_editor_tabs(ui, project, palette);
        }
        let Some(document) = self.active_document.clone() else {
            let message = format!(
                "{}\n{}",
                tr("左のツリーからファイルを開いてください。"),
                tr("Markdown はプレビュー、変更されたファイルは差分で開けます。")
            );
            empty_state(ui, palette, ICON_FILE, &message);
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
        // The views and the document's actions share a row while there is room
        // for both; a narrow pane has the actions on the row below.
        let one_row = ui.available_width() >= EDITOR_BAR_ONE_ROW;
        ui.horizontal_wrapped(|ui| {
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
            if one_row {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.ui_editor_actions(ui, palette, project.id, index);
                });
            }
        });
        if !one_row {
            let right = egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true);
            ui.horizontal(|ui| {
                ui.with_layout(right, |ui| {
                    self.ui_editor_actions(ui, palette, project.id, index);
                });
            });
        }
        if let Some(error) = &save_error {
            banner(ui, palette, ICON_ATTENTION, palette.danger, error);
        }
        // Under the view switch and above the content, as the save error is:
        // the two are the same kind of statement about the same document, and
        // when both are true both are shown — the save error first, because it
        // is about something the person just tried.
        if external_change {
            let words = tr(
                "このファイルはエディタの外で変更されました。保存すると、その変更を上書きします。",
            );
            banner_frame(ui, palette, palette.warning, |ui| {
                notice_row(
                    ui,
                    palette,
                    ICON_ATTENTION,
                    palette.warning,
                    words,
                    true,
                    None,
                );
                banner_actions(ui, |ui| {
                    if secondary_button(ui, tr("読み直す")).clicked() {
                        self.reload_document(&document);
                    }
                    // The diff of the working tree against the last commit,
                    // which is where the write that raised this bar is — for a
                    // document rooted at the project. For one rooted in a
                    // worktree it would be somebody else's file, so the way in
                    // is not offered at all.
                    if project_rooted && secondary_button(ui, tr("差分を見る")).clicked() {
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
        if !matches!(self.editor_view, EditorView::Diff | EditorView::Annotate) {
            if let Some(reason) = read_only {
                ui.add_space(SPACE_MD);
                ui.label(RichText::new(reason).color(palette.text_muted));
                return;
            }
        }
        // Measured, because the notices above come and go: with one of them
        // showing, the last lines of the file lay below the pane.
        let used = ui.cursor().top() - top;
        let remaining = (height - used - EDITOR_FRAME - SPACE_XS).max(120.0);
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
                        .id_salt(("document-preview", &document))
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

    pub(crate) fn ui_detached_document_windows(
        &mut self,
        ctx: &egui::Context,
        palette: &'static Palette,
    ) {
        if self.detached_documents.is_empty() {
            return;
        }
        let mut windows = std::mem::take(&mut self.detached_documents);
        let mut retained = Vec::with_capacity(windows.len());
        for mut win in windows.drain(..) {
            let Some(project) = self
                .store
                .projects
                .iter()
                .find(|project| project.id == win.id.project)
                .cloned()
            else {
                self.detached_editor_caches.remove(&win.viewport_id);
                continue;
            };
            let Some(doc_index) = self.document_index(&win.id) else {
                self.detached_editor_caches.remove(&win.viewport_id);
                continue;
            };
            let file_name = win
                .id
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| win.id.path.display().to_string());
            let branch = self.open_documents[doc_index].branch.clone();
            let title = match branch.as_deref() {
                Some(branch) => format!("{file_name} — {branch}"),
                None => file_name,
            };
            let builder = egui::ViewportBuilder::default()
                .with_title(title)
                .with_inner_size([860.0, 680.0])
                .with_min_inner_size([480.0, 320.0]);
            let mut should_close = false;
            let mut open_in_main = false;
            ctx.show_viewport_immediate(win.viewport_id, builder, |ui, class| {
                if win.focus_requested {
                    if class != egui::ViewportClass::EmbeddedWindow {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    win.focus_requested = false;
                }
                if !self.dialog_is_open()
                    && ui
                        .ctx()
                        .input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S))
                {
                    self.save_document_by_id(&win.id);
                }
                let close_requested = ui.ctx().input(|i| i.viewport().close_requested());
                if close_requested {
                    should_close = true;
                }
                if class != egui::ViewportClass::EmbeddedWindow {
                    egui::CentralPanel::default()
                        .frame(
                            egui::Frame::central_panel(ui.style())
                                .fill(palette.panel)
                                .inner_margin(egui::Margin::same(SPACE_MD as i8)),
                        )
                        .show(ui, |ui| {
                            self.ui_detached_document_inner(
                                ui,
                                &project,
                                &mut win,
                                palette,
                                branch.as_deref(),
                                &mut open_in_main,
                                &mut should_close,
                            );
                        });
                } else {
                    self.ui_detached_document_inner(
                        ui,
                        &project,
                        &mut win,
                        palette,
                        branch.as_deref(),
                        &mut open_in_main,
                        &mut should_close,
                    );
                }
                if should_close && !open_in_main {
                    let in_workspace = self
                        .workspace
                        .groups
                        .iter()
                        .any(|g| g.tabs.contains(&WorkspaceTab::Document(win.id.clone())));
                    let is_modified = self
                        .document_index(&win.id)
                        .is_some_and(|i| self.open_documents[i].modified());
                    if is_modified && !in_workspace {
                        if close_requested {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
                        }
                        self.notice = Some(
                            tr("未保存の変更があります。保存するか、ディスクから読み直してから閉じてください。")
                                .into(),
                        );
                        should_close = false;
                    }
                }
            });
            if open_in_main {
                self.navigate_to_file(
                    &project,
                    win.id.root.clone(),
                    win.id.path.clone(),
                    win.focus_line,
                );
                should_close = true;
            }
            if should_close {
                self.detached_editor_caches.remove(&win.viewport_id);
                let in_workspace = self
                    .workspace
                    .groups
                    .iter()
                    .any(|g| g.tabs.contains(&WorkspaceTab::Document(win.id.clone())));
                let is_active = self.active_document.as_ref() == Some(&win.id);
                let is_modified = self
                    .document_index(&win.id)
                    .is_some_and(|i| self.open_documents[i].modified());
                if !in_workspace && !is_active && !is_modified {
                    self.close_document(&win.id);
                }
            } else {
                retained.push(win);
            }
        }
        let extra = std::mem::take(&mut self.detached_documents);
        retained.extend(extra);
        self.detached_documents = retained;
    }

    #[allow(clippy::too_many_arguments)]
    fn ui_detached_document_inner(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        win: &mut DetachedDocumentWindow,
        palette: &'static Palette,
        branch: Option<&str>,
        open_in_main: &mut bool,
        should_close: &mut bool,
    ) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_SM;
            ui.label(
                RichText::new(friendly_path(Path::new(&win.id.absolute_display())))
                    .size(12.0)
                    .color(palette.text_muted),
            );
            if let Some(branch) = branch {
                ui.label(RichText::new(branch).size(11.5).color(palette.accent_text));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("閉じる")).clicked() {
                    *should_close = true;
                }
                if ui.button(tr("メインで開く")).clicked() {
                    *open_in_main = true;
                }
            });
        });
        hairline(ui, palette);
        ui.add_space(SPACE_XS);

        let saved_active = self.active_document.take();
        let saved_view = self.editor_view;
        let saved_jump = self.editor_jump_line.take();
        let saved_focus = self.editor_focus_line.take();
        let saved_cursor_cache = self.editor_cursor_line_cache.take();

        self.active_document = Some(win.id.clone());
        self.editor_view = win.view;
        self.editor_jump_line = win.jump_line.take();
        self.editor_focus_line = win.focus_line;
        self.editor_cursor_line_cache = win.cursor_line_cache;

        let caches = self
            .detached_editor_caches
            .entry(win.viewport_id)
            .or_default();
        std::mem::swap(&mut self.editor_text_layout_cache, &mut caches.0);
        std::mem::swap(&mut self.markdown_preview_cache, &mut caches.1);

        let height = ui.available_height().max(120.0);
        self.ui_editor_body(ui, project, palette, height, false);

        let caches = self
            .detached_editor_caches
            .entry(win.viewport_id)
            .or_default();
        std::mem::swap(&mut self.editor_text_layout_cache, &mut caches.0);
        std::mem::swap(&mut self.markdown_preview_cache, &mut caches.1);

        win.view = self.editor_view;
        win.jump_line = self.editor_jump_line.take();
        win.focus_line = self.editor_focus_line.take();
        win.cursor_line_cache = self.editor_cursor_line_cache.take();

        self.active_document = saved_active;
        self.editor_view = saved_view;
        self.editor_jump_line = saved_jump;
        self.editor_focus_line = saved_focus;
        self.editor_cursor_line_cache = saved_cursor_cache;
    }

    /// What can be done with the document in front, drawn from the right.
    fn ui_editor_actions(
        &mut self,
        ui: &mut egui::Ui,
        palette: &'static Palette,
        project: Uuid,
        index: usize,
    ) {
        let open = &self.open_documents[index];
        let (document, full) = (open.id(), open.absolute());
        let is_img = is_image(&document.path) || open.image_data.is_some();
        let (modified, read_only) = (open.modified(), open.read_only.is_some());
        let editable = !read_only && open.viewer.is_none();
        let loading = BackgroundKey::FileOpen(document.clone());
        let saving = BackgroundKey::FileSave(document.clone());
        if icon_button(ui, palette, ICON_OPEN_EXTERNAL, tr("既定のアプリで開く")).clicked()
        {
            let full = full.clone();
            self.request_system_action(tr("ファイルを開く"), move || open_path(&full));
        }
        let line = self.editor_jump_line.or(self.editor_focus_line).or(Some(1));
        self.ui_external_editor_menu(ui, &full, line);
        if !is_img
            && !read_only
            && !self.background_tasks.contains(&loading)
            && ui.button(tr("エージェントに送る")).clicked()
        {
            self.send_editor_context_to_agent(project, index);
        }
        let reload = tr("ディスクから読み直す（編集内容は破棄されます）");
        if icon_button(ui, palette, ICON_REFRESH, reload).clicked() {
            self.reload_document(&document);
            self.forget_compare_data(project, &document.path.to_string_lossy());
            self.invalidate_open_editor_diff(project);
        }
        if self.background_tasks.contains(&saving) {
            ui.label(
                RichText::new(tr("保存しています…"))
                    .size(12.0)
                    .color(palette.text_muted),
            );
        } else if editable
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
            empty_state(
                ui,
                palette,
                ICON_FILE,
                tr("画像データを読み込めませんでした。"),
            );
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
                ui.add_space(SPACE_SM);
                ui.vertical_centered(|ui| {
                    card_frame(palette).show(ui, |ui| {
                        ui.add(egui::Image::new((
                            texture.id(),
                            egui::vec2(display_w, display_h),
                        )));
                    });
                    ui.add_space(SPACE_SM);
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
        let document = self.open_documents[index].id();
        let cache = &mut self.editor_text_layout_cache.viewer;
        editor_frame(palette).show(ui, |ui| {
            // Rows sit directly on one another; `show_rows` counts this
            // spacing into every row's height.
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut area = egui::ScrollArea::both()
                .id_salt(("document-text", document))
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
        let widest = widest as f32 * cell.x + 12.0;
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _wrap_width: f32| {
            self.editor_text_layout_cache.galley_for(
                ui,
                text.as_str(),
                language,
                palette,
                f32::INFINITY,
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
        let document = self.open_documents[index].id();
        editor_frame(palette).show(ui, |ui| {
            let mut area = egui::ScrollArea::both()
                .id_salt(("document-text", document))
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
                    ui.add_space(SPACE_SM);
                    let output = egui::TextEdit::multiline(&mut self.open_documents[index].buffer)
                        .code_editor()
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::ZERO)
                        .desired_width(widest.max(ui.available_width()))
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
                            let cursor_line = if let Some((cached_hash, cached_idx, cached_line)) =
                                self.editor_cursor_line_cache
                            {
                                if cached_hash == buf_hash && cached_idx == char_idx {
                                    cached_line
                                } else {
                                    let line =
                                        buf.chars().take(char_idx).filter(|&c| c == '\n').count()
                                            + 1;
                                    self.editor_cursor_line_cache =
                                        Some((buf_hash, char_idx, line));
                                    line
                                }
                            } else {
                                let line =
                                    buf.chars().take(char_idx).filter(|&c| c == '\n').count() + 1;
                                self.editor_cursor_line_cache = Some((buf_hash, char_idx, line));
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
            .id_salt(("document-tabs", project.id))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_XS;
                    for (document, modified, saving, branch) in &documents {
                        let active = self.active_document.as_ref() == Some(document);
                        let path = &document.path;
                        let name = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string());
                        tab_frame(ui, palette, active, |ui| {
                            let label = ui.add(
                                egui::Label::new(
                                    RichText::new(format!("{}  {name}", file_tree_icon(&name)))
                                        .size(12.0)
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
        let refresh = refresh_row(ui, palette, |ui| {
            section_title(ui, palette, tr("スキル"));
        });
        if refresh || !self.skill_cache.contains_key(&project.id) {
            self.request_skills(project);
        }
        ui.label(
            RichText::new(tr("プロジェクトのフォルダで見つかった SKILL.md です。"))
                .size(12.5)
                .color(palette.text_muted),
        );
        let searching = self
            .background_tasks
            .contains(&BackgroundKey::Skills(project.id))
            .then(|| tr("スキルを検索しています…"));
        let found = self.skill_cache.get(&project.id).cloned();
        self.ui_found_files(
            ui,
            project,
            ICON_SKILL,
            found,
            searching,
            tr("SKILL.md は見つかりませんでした。"),
        );
    }

    pub(crate) fn ui_rules(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        let refresh = refresh_row(ui, palette, |ui| {
            section_title(ui, palette, tr("ルールと指示"));
        });
        if refresh || !self.rule_cache.contains_key(&project.id) {
            self.request_rules(project);
        }
        ui.label(
            RichText::new(tr(
                "プロジェクトのフォルダで見つかった、AGENTS.md や CLAUDE.md などの指示ファイルです。",
            ))
            .size(12.5)
            .color(palette.text_muted),
        );
        let searching = self
            .background_tasks
            .contains(&BackgroundKey::Rules(project.id))
            .then(|| tr("指示ファイルを検索しています…"));
        let found = self.rule_cache.get(&project.id).cloned();
        self.ui_found_files(
            ui,
            project,
            ICON_FILE,
            found,
            searching,
            tr("プロジェクトの指示ファイルは見つかりませんでした。"),
        );
    }

    /// The files one section of 「スキル」 found, in one card. `searching` is
    /// said while a scan runs, `nothing` once it came back empty.
    fn ui_found_files(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        icon: &str,
        found: Option<FileScanSnapshot>,
        searching: Option<&str>,
        nothing: &str,
    ) {
        let palette = self.store.theme.palette();
        if let Some(searching) = searching {
            ui.label(RichText::new(searching).color(palette.text_muted));
        }
        let Some(found) = found else {
            return;
        };
        if let Some(warning) = file_scan_warning(&found) {
            banner(ui, palette, ICON_ATTENTION, palette.warning, &warning);
        }
        if found.paths.is_empty() {
            empty_state(ui, palette, icon, nothing);
            return;
        }
        wide_card(ui, palette, |ui| {
            for path in found.paths {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let open = icon_button(ui, palette, ICON_EDIT, tr("エディタで開く"));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new(icon).color(palette.text_muted));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(path.display().to_string()).monospace(),
                                )
                                .truncate(),
                            );
                        });
                        if open.clicked() {
                            self.open_document(project, path);
                        }
                    });
                });
            }
        });
    }

    fn ui_sessions(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        let refresh = refresh_row(ui, palette, |ui| {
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
        if refresh {
            self.request_session_poll();
        }
        let mut submitted = false;
        let pressed = title_row(
            ui,
            |ui| {
                icon_text_button(ui, ICON_SEARCH, tr("履歴を検索"))
                    .on_hover_text(tr("ローカル履歴を全文検索"))
                    .clicked()
            },
            |ui| {
                ui.label(tr("ローカル履歴"));
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.transcript_search_input)
                        .hint_text(tr("Claude Code と Codex の履歴を検索"))
                        .desired_width(f32::INFINITY),
                );
                submitted =
                    field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            },
        );
        if pressed || submitted {
            self.search_local_transcripts();
        }
        self.ui_indexed_session_matches(ui);
        if !self.transcript_matches.is_empty() {
            ui.add_space(SPACE_SM);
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
                .id_salt("history-transcripts")
                .max_height(220.0)
                .show(ui, |ui| {
                    for transcript in &transcript_matches {
                        wide_card(ui, palette, |ui| {
                            let title = transcript.title.as_deref();
                            let show_file = title_row(
                                ui,
                                |ui| {
                                    icon_button(ui, palette, ICON_FOLDER_OPEN, tr("Finder で表示"))
                                        .clicked()
                                },
                                |ui| {
                                    let score = transcript.score.filter(|score| *score < 0.999);
                                    match_source(ui, palette, &transcript.provider, score);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(title.unwrap_or(&transcript.session_id))
                                                .strong(),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                            if show_file {
                                let path = transcript.path.clone();
                                self.request_system_action(tr("Finder で表示"), move || {
                                    reveal_path(&path)
                                });
                            }
                            if transcript.title.is_some() {
                                ui.label(RichText::new(&transcript.session_id).small().weak());
                            }
                            ui.label(&transcript.snippet);
                        });
                        ui.add_space(SPACE_XS);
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
            ui.add_space(SPACE_XS);
            ui.label(RichText::new(tr("履歴を検索しています…")).weak());
        } else if self.transcript_searched.as_deref() == Some(self.transcript_search_input.trim())
            && self.knowledge.session_hits.is_empty()
        {
            ui.add_space(SPACE_XS);
            ui.label(RichText::new(tr("一致する履歴はありませんでした。")).weak());
            if !self.knowledge.model_ready()
                || self.store.search_engine_mode == SearchEngineMode::Keyword
            {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{ICON_KNOWLEDGE} {}",
                            tr("意味検索を有効にすると表記揺れも検索できます。")
                        ))
                        .small()
                        .weak(),
                    );
                    if quiet_button(ui, palette, tr("設定で有効化する")).clicked() {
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
            || has(&self.shown_title(session))
    }

    fn ui_session_grid(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        ui.label(
            RichText::new(tr("プロジェクト別セッション"))
                .size(12.5)
                .color(palette.text_muted),
        );
        let needle = self.session_search_needle();
        let projects = registered_projects(&self.store.projects)
            .cloned()
            .collect::<Vec<_>>();
        let sessions = self.store.sessions.clone();
        let session_names = sessions
            .iter()
            .map(|session| (session.id, self.shown_title(session)))
            .collect::<HashMap<_, _>>();
        if projects.is_empty() {
            empty_state(
                ui,
                palette,
                ICON_PROJECT,
                tr("プロジェクトはまだありません。"),
            );
            return;
        }
        if self.has_session_filters()
            && !sessions
                .iter()
                .any(|session| self.session_matches_filters(session))
        {
            ui.label(RichText::new(tr("一致するセッションはありません。")).weak());
        }
        let area = egui::ScrollArea::vertical().id_salt("history-grid");
        area.show(ui, |ui| {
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
                wide_card(ui, palette, |ui| {
                    ui.horizontal(|ui| {
                        self.ui_project_mark(ui, palette, &project);
                        // A long name shares this row with two actions and
                        // the path; it cannot claim their space first.
                        let name_width = ui.available_width() * 0.45;
                        capped_label(ui, name_width, RichText::new(&project.name).strong());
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
                        // push 「プロジェクトを開く」 off screen.
                        let glyph_room = CONTROL_HEIGHT + ui.spacing().item_spacing.x;
                        let path = RichText::new(project.path_summary()).small().weak();
                        capped_label(ui, ui.available_width() - glyph_room, path);
                        if icon_button(ui, palette, ICON_PROJECT, tr("プロジェクトを開く"))
                            .clicked()
                        {
                            self.open_project_detail(project.id);
                        }
                    });
                    ui.add_space(SPACE_XS);
                    if project_sessions.is_empty() && !needle.is_empty() {
                        ui.label(
                            RichText::new(tr("一致するセッションはありません。"))
                                .small()
                                .weak(),
                        );
                    } else if !project_sessions.is_empty() {
                        // A frame places itself at the cursor and never wraps,
                        // and the rows inside a card fill whatever width it is
                        // offered, so each is offered a card's. Rows from the
                        // top, so a short card does not hang in the middle of
                        // a tall one's row; and a card stacks what is in it,
                        // whatever the row does: laid out as the row is, its
                        // lines ran beside each other (change 430).
                        let row =
                            egui::Layout::left_to_right(egui::Align::TOP).with_main_wrap(true);
                        let stacked = egui::Layout::top_down(egui::Align::LEFT);
                        let card =
                            egui::vec2(Self::SESSION_GRID_CARD_WIDTH, ui.spacing().interact_size.y);
                        // One card tall, or the next row starts under the page.
                        let rows = egui::vec2(ui.available_width(), card.y);
                        ui.allocate_ui_with_layout(rows, row, |ui| {
                            for session in project_sessions {
                                ui.allocate_ui_with_layout(card, stacked, |ui| {
                                    self.session_grid_node(ui, &session, &session_names);
                                });
                            }
                        });
                    }
                });
                ui.add_space(SPACE_SM);
            }
        });
    }

    /// One card in the 「グリッド」, frame included: its content keeps the 205px
    /// minimum it always had, and as many as fit share a row.
    pub(crate) const SESSION_GRID_CARD_WIDTH: f32 = 235.0;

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
        card_frame(palette).show(ui, |ui| {
            ui.set_min_width(205.0);
            // The title is what a card is looked for by, so it has the first
            // line; what the session is and does is the second.
            removal_requested = title_row(
                ui,
                |ui| small_icon_button(ui, palette, ICON_DELETE, tr("セッションを削除")).clicked(),
                |ui| {
                    let title = RichText::new(self.shown_title(session)).strong();
                    ui.add(egui::Label::new(title).truncate());
                },
            );
            ui.horizontal_wrapped(|ui| {
                agent_chip(ui, &session.agent, 12.0, palette);
                status_chip(ui, &status, 12.5, palette);
                if let Some(account) = self
                    .accounts
                    .account_of_session(session.id)
                    .and_then(|id| self.accounts.get(id))
                {
                    keep_together(ui, AccountChip::Name.width(ui, account));
                    account_chip(ui, palette, account, AccountChip::Name);
                }
            });
            if session.depends_on.is_empty() {
                ui.label(RichText::new(tr("単独で開始します。")).small().weak());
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
                        .color(palette.warning),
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
                let pending = self.cancellation_pending(session.id);
                if let Some(verb) = session_verb(session, pending) {
                    let activity = self.session_activity_for(session.id);
                    let loud = verb_is_loud(&verb, &session.status, pending, activity);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let room = ui.available_width();
                        let response =
                            verb_button_in(ui, palette, room, verb.icon, verb.label, loud)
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

    /// Settings as a list of six sections and the chosen one beside it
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
                    let chosen = self.settings_section == section;
                    let note = (section == SettingsSection::Agents).then_some(if ready {
                        (tr("準備完了"), palette.success)
                    } else {
                        (tr("要対応"), palette.warning)
                    });
                    if nav_row(ui, palette, section.label(), note, chosen).clicked() {
                        self.settings_section = section;
                    }
                }
            });
            ui.add_space(SPACE_LG);
            ui.vertical(|ui| {
                let section = self.settings_section;
                let mut open_keymap = false;
                page_header(
                    ui,
                    palette,
                    section.label(),
                    Some(section.summary()),
                    |ui| {
                        // The list of chords is long; what changes it stands
                        // over it, not under its last line.
                        open_keymap = section == SettingsSection::Keys
                            && icon_text_button(
                                ui,
                                ICON_FOLDER_OPEN,
                                tr("キー割り当てファイルを開く"),
                            )
                            .clicked();
                    },
                );
                if open_keymap {
                    self.open_keymap_file();
                }
                match section {
                    SettingsSection::Appearance => self.ui_settings_appearance(ui, palette),
                    SettingsSection::Agents => self.ui_settings_agents(ui, palette),
                    SettingsSection::Notifications => self.ui_settings_notifications(ui, palette),
                    SettingsSection::Data => self.ui_settings_data(ui, palette),
                    SettingsSection::Keys => self.ui_settings_keys(ui, palette),
                    SettingsSection::Remote => self.ui_settings_remote(ui, palette),
                }
            });
        });
    }

    fn ui_settings_appearance(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        wide_card(ui, palette, |ui| {
            let previous_theme = self.store.theme;
            setting_row(ui, palette, tr("テーマ"), previous_theme.detail(), |ui| {
                setting_choice(
                    ui,
                    "app-theme",
                    APPEARANCE_CHOICE_W,
                    previous_theme.label(),
                    |ui| {
                        for theme in AppTheme::all() {
                            ui.selectable_value(&mut self.store.theme, theme, theme.label());
                        }
                    },
                );
                // The words come first: beside the colours a narrow window
                // left them a column of four characters.
                if ui.available_width() > 400.0 {
                    theme_swatches(ui, self.store.theme.palette());
                }
            });
            if self.store.theme != previous_theme && !self.persist() {
                self.store.theme = previous_theme;
            }

            let previous_terminal_font = self.store.terminal_font;
            // Every Sarasa face is 1:2, so the cell rule belongs to the picker
            // rather than to each of the four entries in it.
            let cells = tf!(
                "{p0} · ASCII は 1 セル、日本語／韓国語は 2 セル",
                p0 = previous_terminal_font.detail()
            );
            setting_row(
                ui,
                palette,
                tr("ターミナルとコードのフォント"),
                &cells,
                |ui| {
                    setting_choice(
                        ui,
                        "terminal-font",
                        APPEARANCE_CHOICE_W,
                        previous_terminal_font.label(),
                        |ui| {
                            for font in [
                                TerminalFont::SarasaMonoJ,
                                TerminalFont::SarasaMonoK,
                                TerminalFont::SarasaTermJ,
                                TerminalFont::SarasaFixedJ,
                            ] {
                                ui.selectable_value(
                                    &mut self.store.terminal_font,
                                    font,
                                    font.label(),
                                );
                            }
                        },
                    );
                },
            );
            if self.store.terminal_font != previous_terminal_font && !self.persist() {
                self.store.terminal_font = previous_terminal_font;
            }

            let previous_language = self.store.language;
            // Not a description of the choice, as the rows above have: a
            // language's name says all of it, and it is in the button.
            setting_row(
                ui,
                palette,
                tr("言語"),
                tr("画面と通知に使う言語"),
                |ui| {
                    setting_choice(
                        ui,
                        "app-language",
                        APPEARANCE_CHOICE_W,
                        previous_language.native_label(),
                        |ui| {
                            for language in Language::all() {
                                ui.selectable_value(
                                    &mut self.store.language,
                                    language,
                                    language.native_label(),
                                );
                            }
                        },
                    );
                },
            );
            if self.store.language != previous_language {
                set_active_language(self.store.language);
                if !self.persist() {
                    self.store.language = previous_language;
                    set_active_language(previous_language);
                }
            }
        });
    }

    /// Each tool on one row — there or not, its hook, its accounts, and what
    /// to do when it is missing — then what happens when a session starts.
    /// These were three places on the old page, with English verdicts.
    fn ui_settings_agents(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let tools = self.tools.clone();
        let db_status = self.opencode_db_status;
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
        wide_card(ui, palette, |ui| {
            let check = title_row(
                ui,
                |ui| {
                    icon_text_button(ui, ICON_REFRESH, tr("ツールを再確認"))
                        .on_hover_text(tr("PATH を再確認"))
                        .clicked()
                },
                |ui| {
                    section_title(ui, palette, tr("ツール"));
                    ui.label(
                        RichText::new(tf!("{p0}/8 使用可能", p0 = present))
                            .size(12.5)
                            .color(if present == 8 {
                                palette.success
                            } else {
                                palette.text_muted
                            }),
                    );
                },
            );
            if check {
                self.request_tool_status();
            }
            ui.add_space(SPACE_XS);
            for (agent, label, available, setup) in [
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
                    "codex",
                    "Codex CLI",
                    tools.codex,
                    (
                        tr("Codex のセットアップを開く"),
                        "https://developers.openai.com/codex/cli/",
                    ),
                ),
                (
                    "gemini",
                    "Antigravity CLI",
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
                    "Grok Build",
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
                        if !available && secondary_button(ui, tr("導入手順")).clicked() {
                            open_setup = Some(setup);
                        }
                    },
                    |ui| {
                        if let Some(count) = accounts {
                            let accounts = tf!("アカウント {p0}", p0 = count);
                            meta_fact(ui, palette, &accounts, palette.text_muted);
                        }
                        if agent == "opencode" {
                            let (word, ink, tip) = match db_status {
                                OpenCodeDbStatus::Readable => (
                                    tr("会話・ナレッジ収集: 対応"),
                                    palette.success,
                                    tr("OpenCode のローカル SQLite データベース（OPENCODE_DB または ~/.local/share/opencode/opencode.db）から会話を読み取ります。"),
                                ),
                                OpenCodeDbStatus::NotFound => (
                                    tr("会話・ナレッジ収集: DB 未検出"),
                                    palette.warning,
                                    tr("OPENCODE_DB または ~/.local/share/opencode/opencode.db が見つからないため、会話・ナレッジ収集を実行できません。"),
                                ),
                                OpenCodeDbStatus::Unreadable => (
                                    tr("会話・ナレッジ収集: DB 読取不可"),
                                    palette.warning,
                                    tr("OPENCODE_DB または ~/.local/share/opencode/opencode.db を読み取れないため、会話・ナレッジ収集を実行できません。"),
                                ),
                            };
                            if available || word == tr("会話・ナレッジ収集: 対応") {
                                meta_fact(ui, palette, word, ink).on_hover_text(tip);
                            }
                        } else if agent == "grok" {
                            meta_fact(
                                ui,
                                palette,
                                tr("会話・ナレッジ収集: 非対応"),
                                if available {
                                    palette.warning
                                } else {
                                    palette.text_muted
                                },
                            )
                            .on_hover_text(tr(
                                "Grok Build は会話の応答をローカルの履歴ファイルに保存しないため、ナレッジ収集・他 CLI への引き継ぎには対応していません。",
                            ));
                        }
                        let Some(install) = hook else {
                            return;
                        };
                        hook_cell(ui, &install.state, palette);
                        let (green, muted) = (palette.success, palette.text_muted);
                        let statusline = match &install.statusline_state {
                            StatusLineInstallState::Installed => {
                                Some((tr("StatusLine 導入済み"), green, None))
                            }
                            StatusLineInstallState::Wrapped(command) => {
                                Some((tr("StatusLine ラップ中"), green, Some(command)))
                            }
                            StatusLineInstallState::UserOwned(command) => {
                                Some((tr("StatusLine 既存保持"), muted, Some(command)))
                            }
                            StatusLineInstallState::BuiltinOnly => {
                                Some((tr("StatusLine 設定済み"), green, None))
                            }
                            StatusLineInstallState::Off => None,
                        };
                        if let Some((word, ink, command)) = statusline {
                            let fact = meta_fact(ui, palette, word, ink);
                            if let Some(command) = command {
                                fact.on_hover_text(command);
                            }
                        }
                        // Where the install skipped a registered folder that
                        // is gone, under the verdict it qualifies.
                        for notice in &install.missing_accounts {
                            ui.end_row();
                            ui.label(RichText::new(notice).size(12.0).color(palette.warning));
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
                |_| {},
            );
            tool_status_row(
                ui,
                None,
                "Git",
                tools.git,
                tr("worktree・変更内容・履歴の表示"),
                palette,
                |_| {},
                |_| {},
            );
            tool_status_row(
                ui,
                None,
                "GitHub CLI",
                tools.gh,
                tr("任意: PR の詳細"),
                palette,
                |ui| {
                    if !tools.gh {
                        ui.monospace("brew install gh");
                    }
                },
                |_| {},
            );
            if !tools.tmux || tools.available_agent_count() == 0 {
                ui.add_space(SPACE_XS);
                ui.label(
                    RichText::new(
                        tr("Finder から起動したアプリは Homebrew・~/.local/bin・~/.cargo/bin も参照します。"),
                    )
                    .small()
                    .color(palette.text_muted),
                );
            }
        });
        if let Some((label, url)) = open_setup {
            self.request_system_action(label, move || open_url(url));
        }
        ui.add_space(SPACE_MD);
        self.ui_agent_accounts(ui, palette);
        ui.add_space(SPACE_MD);
        self.ui_hooks_setup_card(ui, palette, &tools);
    }

    fn ui_settings_notifications(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        wide_card(ui, palette, |ui| {
            let previous_notifications_enabled = self.store.notifications_enabled;
            if choice_mark(ui, palette, |ui| {
                ui.checkbox(
                    &mut self.store.notifications_enabled,
                    tr("ターンの完了・入力待ち・終了を通知する"),
                )
            })
            .changed()
            {
                if !self.persist() {
                    self.store.notifications_enabled = previous_notifications_enabled;
                } else if self.store.notifications_enabled {
                    request_notification_authorization();
                }
            }
            if !self.store.notifications_enabled {
                return;
            }
            // macOS keeps a switch of its own, and drops what is sent while that
            // one is off without a word to the person (change 409).
            if self.notification_permission == Some(false) {
                // Back from System Settings, the answer may be another one.
                let returned = ui.input(|input| {
                    input
                        .events
                        .iter()
                        .any(|event| matches!(event, egui::Event::WindowFocused(true)))
                });
                if returned {
                    request_notification_authorization();
                }
                let words =
                    tr("macOS が Operon の通知を許可していないため、通知は表示されません。");
                banner(ui, palette, ICON_ATTENTION, palette.warning, words);
            } else {
                ui.label(
                    RichText::new(tr(
                        "通知が表示されないときは、macOS のシステム設定で Operon の通知を許可してください。",
                    ))
                    .small()
                    .color(palette.text_muted),
                );
            }
            if icon_text_button(ui, ICON_OPEN_EXTERNAL, tr("macOS の通知設定を開く")).clicked()
            {
                let url = notification_settings_url(channel());
                self.request_system_action(tr("macOS の通知設定を開く"), move || {
                    open_url(&url)
                });
            }
        });
    }

    fn ui_settings_data(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        wide_card(ui, palette, |ui| {
            let show = title_row(
                ui,
                |ui| {
                    icon_text_button(ui, ICON_FOLDER_OPEN, tr("データフォルダを表示"))
                        .on_hover_text(tr("Finder で表示"))
                        .clicked()
                },
                |ui| section_title(ui, palette, tr("ローカルデータ")),
            );
            if show {
                if let Some(parent) = self.data_file.parent() {
                    let path = parent.to_path_buf();
                    self.request_system_action(tr("Finder で表示"), move || reveal_path(&path));
                }
            }
            ui.label(
                RichText::new(tr(
                    "記録はこの Mac に保存します。リモート接続をオンにすると、セッションの状態と画面の内容、端末で開いたファイルを暗号化して、ペアリングした端末へ送ります。",
                ))
                .small()
                .color(palette.text_muted),
            );
            ui.monospace(self.data_file.display().to_string());
        });
        ui.add_space(SPACE_MD);
        wide_card(ui, palette, |ui| {
            section_title(ui, palette, tr("セッションの自動整理"));
            ui.label(
                RichText::new(tr(
                    "一定時間使っていないセッションを自動停止し、古い終了済みセッションの記録を Operon から整理します。ピン留め中・作業中・要対応・未読・サーバー稼働中のセッションは停止せず、CLI 本体の会話履歴は残ります。",
                ))
                .small()
                .color(palette.text_muted),
            );
            ui.add_space(SPACE_XS);
            let mut next_idle_hours = self.auto_cleanup.idle_stop_hours;
            title_row(
                ui,
                |ui| {
                    setting_choice(
                        ui,
                        "auto-stop-idle-hours",
                        CLEANUP_CHOICE_W,
                        &auto_cleanup::auto_stop_duration_label(next_idle_hours),
                        |ui| {
                            for &hours in AUTO_STOP_IDLE_HOUR_OPTIONS {
                                ui.selectable_value(
                                    &mut next_idle_hours,
                                    hours,
                                    auto_cleanup::auto_stop_duration_label(hours),
                                );
                            }
                        },
                    );
                },
                |ui| {
                    ui.label(RichText::new(tr("使っていないセッションを自動停止")).size(13.5));
                },
            );
            let mut next_prune_days = self.auto_cleanup.prune_ended_days;
            title_row(
                ui,
                |ui| {
                    setting_choice(
                        ui,
                        "auto-prune-ended-days",
                        CLEANUP_CHOICE_W,
                        &auto_cleanup::auto_prune_duration_label(next_prune_days),
                        |ui| {
                            for &days in AUTO_PRUNE_ENDED_DAY_OPTIONS {
                                ui.selectable_value(
                                    &mut next_prune_days,
                                    days,
                                    auto_cleanup::auto_prune_duration_label(days),
                                );
                            }
                        },
                    );
                },
                |ui| {
                    ui.label(RichText::new(tr("終了済みセッションの記録を自動削除")).size(13.5));
                },
            );
            if next_idle_hours != self.auto_cleanup.idle_stop_hours
                || next_prune_days != self.auto_cleanup.prune_ended_days
            {
                self.set_auto_cleanup_policy(next_idle_hours, next_prune_days);
            }
        });
        ui.add_space(SPACE_MD);
        wide_card(ui, palette, |ui| self.ui_model_block(ui));
        ui.add_space(SPACE_MD);
        wide_card(ui, palette, |ui| {
            let scan = title_row(
                ui,
                |ui| {
                    icon_text_button(ui, ICON_SEARCH, tr("tmux をスキャン"))
                        .on_hover_text(tr("記録が失われた tmux セッションを探す"))
                        .clicked()
                },
                |ui| section_title(ui, palette, tr("ターミナル復旧")),
            );
            if scan {
                self.scan_orphaned_tmux_sessions();
            }
            let orphaned = self.orphaned_tmux_sessions.clone();
            let has_project = registered_projects(&self.store.projects).next().is_some();
            if !orphaned.is_empty() && !has_project {
                ui.label(
                    RichText::new(tr("引き継ぐ前に、このプロジェクトを登録してください。"))
                        .small()
                        .color(palette.text_muted),
                );
            }
            for orphan in orphaned {
                let checking = self
                    .background_tasks
                    .contains(&BackgroundKey::RecoveryAdopt(orphan.name.clone()));
                let folder = orphan.cwd.display().to_string();
                let adopt = setting_row(ui, palette, &orphan.name, &folder, |ui| {
                    let adopt = has_project
                        && ui
                            .add_enabled(!checking, egui::Button::new(tr("セッションを引き継ぐ")))
                            .clicked();
                    if checking {
                        ui.label(
                            RichText::new(tr("プロジェクトを確認しています…"))
                                .small()
                                .color(palette.text_muted),
                        );
                    }
                    adopt
                });
                if adopt {
                    self.adopt_orphaned_tmux_session(&orphan);
                }
            }
        });
    }

    /// Every chord the window answers to, in the face the palette draws them
    /// in. The file is how they change; the page's header opens it.
    fn ui_settings_keys(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        wide_card(ui, palette, |ui| {
            egui::Grid::new("settings-keys")
                .num_columns(2)
                .spacing(egui::vec2(SPACE_XL, SPACE_SM))
                .show(ui, |ui| {
                    for action in KEYMAP_ACTIONS {
                        ui.label(tr(action.label));
                        let chord = self.keymap.label_for(action.id);
                        if chord.is_empty() {
                            ui.label(RichText::new(tr("なし")).color(palette.text_faint));
                        } else {
                            ui.label(RichText::new(chord).color(palette.text_strong));
                        }
                        ui.end_row();
                    }
                });
        });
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
            ui.spacing_mut().item_spacing.x = SPACE_XS;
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
        let area = egui::ScrollArea::vertical().id_salt("history-column");
        area.show(ui, |ui| {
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
                shown += self.ui_pinned_sessions(ui, &matching_indices);
            }
            let mut column = self.column_rows_by_project(&matching_indices, pinning);
            // A copy, because the row menus outlive borrows of `self` that
            // the rows take mutably. At most one entry per destination.
            let handoff_launches = self.recent_agent_settings.handoff.clone();
            let mut project_targets = ColumnTargets::default();
            for (project_id, proj_idx) in project_indices {
                // `pinned_here` are drawn in the section above: still the
                // project's, so they count in its header and keep it from
                // claiming it has none.
                let ColumnRows { rows, pinned: pinned_here } =
                    column.remove(&project_id).unwrap_or_default();
                shown += rows.len();
                // A project with nothing to show contributes nothing: not its
                // name, not its path, not its empty line. Four lines each, and
                // the whole point of the filter is the length of this column.
                if filtering && rows.is_empty() && pinned_here == 0 {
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
                            RichText::new(tf!("{p0} 件", p0 = rows.len() + pinned_here))
                                .small()
                                .weak(),
                        );
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let project = &self.store.projects[proj_idx];
                            self.ui_project_mark(ui, palette, project);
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
                                    ui.label(project.path_summary());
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
                if rows.is_empty() {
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
                for (index, (at, id)) in rows.into_iter().enumerate() {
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
                    if let Some(rect) = self.skip_unseen_session_row(ui, id) {
                        if dragging_here {
                            session_targets.push(id, rect);
                        }
                        continue;
                    }
                    // Only a row in sight is copied: its actions take `self`
                    // mutably and may move the store under the list.
                    let Some(candidate) = self.session_at(at, id).cloned() else {
                        continue;
                    };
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
                    let activity = self.session_activity_for(candidate.id);
                    let title = self.shown_title(&candidate);
                    let renaming = self.renaming_session == Some(candidate.id);
                    let mut rename_requested = false;
                    let mut title_clicked = false;
                    let mut rename_finished = None;
                    let render_restore_options = |ui: &mut egui::Ui, handoff_target: &mut Option<String>, icons: bool| {
                        // The restore refuses every other source.
                        if matches!(
                            cli_provider_for_agent(&candidate.agent),
                            Some(CliProvider::Claude | CliProvider::Codex | CliProvider::Gemini)
                        ) {
                            ui.separator();
                            for agent in FULL_HISTORY_RESTORE_TARGETS.iter().copied() {
                                if agent != candidate.agent.as_str() {
                                    let label = handoff_menu_label(agent, handoff_launches.get(agent));
                                    if ui
                                        .add_enabled_ui(!is_importing, |ui| {
                                            if icons {
                                                menu_item(ui, palette, ICON_RESTORE, &label, false)
                                            } else {
                                                ui.button(label)
                                            }
                                        })
                                        .inner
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
                                    handoff_target: &mut Option<String>,
                                    icons: bool| {
                        if let Some(chosen) = session_row_menu(
                            ui,
                            palette,
                            &candidate,
                            cancellation_pending,
                            activity,
                            icons,
                        ) {
                            *choice = Some(chosen);
                        }
                        render_restore_options(ui, handoff_target, icons);
                    };
                    let mut menu_used = false;
                    // The row's delete button stands where its time does while the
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
                                        // the two buttons back into the time, and a
                                        // button that moved would carry its menu
                                        // with it.
                                        let dots = RichText::new(ICON_MORE).size(14.0).color(
                                            if is_selected {
                                                palette.selected_secondary_ink()
                                            } else {
                                                palette.text_muted
                                            },
                                        );
                                        let dots =
                                            egui::Button::new(dots).stroke(egui::Stroke::NONE);
                                        let side = CONTROL_HEIGHT_SMALL;
                                        let menu_res = icon_square(ui, side, dots, |ui, dots| {
                                            menu_custom_button(ui, dots, |ui| {
                                                row_menu(ui, &mut row_choice, &mut requested_handoff, false)
                                            })
                                        })
                                        .on_hover_text(tr("その他の操作"));
                                        paint_button_focus(ui, &menu_res, palette);
                                        if row_active {
                                            let delete = tr("セッションを削除");
                                            if small_icon_button(ui, palette, ICON_DELETE, delete)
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
                                                let loud = verb_is_loud(&stop, &candidate.status, cancellation_pending, activity);
                                                if small_verb_icon(ui, palette, ICON_STOP, &stop.hint, loud).clicked() {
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
                                        // when hovering swaps the time for them:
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
                                ui.spacing_mut().item_spacing.x = SESSION_MARK_GAP;
                                // The state's mark in its own colour. The word
                                // is on the line below; the mark is what a
                                // glance down the column reads. On the selected
                                // row it takes the selected ink: a tone can
                                // measure under the non-text ratio against the
                                // selection colour (change 246).
                                let (mark, _) = ui.allocate_exact_size(
                                    egui::Vec2::splat(TAB_STATUS_MARK_SIZE),
                                    egui::Sense::hover(),
                                );
                                let ink = if is_selected {
                                    palette.selected_ink()
                                } else {
                                    palette.status(status.tone)
                                };
                                status.kind.status_mark().paint(ui.painter(), mark, ink);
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
                                    if let Some(save) = rename_decision(ui, &editor) {
                                        rename_finished = Some(save);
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
                                        row_menu(ui, &mut row_choice, &mut requested_handoff, true);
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
                            // carried by the word and the mark above
                            // (change 246).
                            let second_ink = if is_selected {
                                palette.selected_secondary_ink()
                            } else {
                                palette.text_muted
                            };
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_XS;
                                // Under the title, past the mark.
                                ui.add_space(TAB_STATUS_MARK_SIZE + SESSION_MARK_GAP);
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
                                    if is_selected {
                                        ui.label(RichText::new("·").size(12.0).color(second_ink));
                                    } else {
                                        meta_separator(ui, palette);
                                    }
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
                    remember_session_row_height(ui, id, session_card.response.rect.height());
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
                        row_menu(ui, &mut row_choice, &mut requested_handoff, true);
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
                let inside = pointer.and_then(|pointer| column_drag_pos(pointer, view));
                let slot = project_targets.slot(drag.moved(), inside);
                self.ui_column_drop(ui, drag, &project_targets, slot, view.x_range(), SPACE_SM, false);
            }
            if !needle.is_empty() && matching_indices.is_empty() {
                ui.label(RichText::new(tr("検索条件に一致するセッションはありません。")).weak());
            } else if self.store.sessions.is_empty() {
                // A person with no sessions is not being filtered, so this
                // wins over anything the filter would have said.
                let words = tr("セッションはまだありません。プロジェクトから起動してください。");
                empty_state(ui, palette, ICON_SHOW, words);
            } else if filtering {
                // A list that hides things says so, and says how to stop.
                // Anything less is a list that has silently lost sessions.
                if shown == 0 {
                    ui.label(
                        RichText::new(tr("絞り込みに一致するセッションはありません。"))
                            .small()
                            .color(palette.text_muted),
                    );
                    if quiet_button(ui, palette, tr("フィルタを解除")).clicked() {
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

    /// Settled before the header is drawn, because the row runs under the
    /// buttons on its right instead of stopping at them (change 430). The state
    /// is always there, as its mark alone in a pane narrower than its word, and
    /// says how long it has lasted while the title keeps `HEADING_LEAST`. The
    /// branch is cut short before it goes; the ports and the meter are there
    /// while the title keeps `HEADING_COMFORT`; and the title takes what they
    /// leave. Without a title (a split) there are neither ports nor a meter.
    fn header_room(
        &self,
        ui: &egui::Ui,
        session: &Session,
        title: Option<&str>,
        status: &SessionStatusView,
        timed: &str,
        width: f32,
    ) -> HeaderRoom {
        const HEADING_COMFORT: f32 = 160.0;
        const BRANCH_LEAST: f32 = 72.0;
        let palette = self.store.theme.palette();
        let gap = ui.spacing().item_spacing.x;
        let dot = text_width(ui, "·", 12.0) + 2.0 * gap;
        let state = |label: &str| text_width(ui, &format!("{} {label}", status.icon), 12.5);
        let wanted = title.map_or(0.0, |title| text_width(ui, title, 15.0) + gap);
        let plain = state(&status.label);
        let mut spare = width - plain - wanted.min(Self::HEADING_LEAST);
        let longer = state(timed) - plain;
        let time = longer <= spare;
        if time {
            spare -= longer;
        }
        let heading = wanted.min(HEADING_COMFORT);
        spare -= heading - wanted.min(Self::HEADING_LEAST);
        let mut take = |wanted: f32, least: f32| {
            let width = wanted.min(spare - dot);
            (width >= wanted.min(least)).then(|| {
                spare -= dot + width;
                width
            })
        };
        let branch = session.branch.as_ref().and_then(|branch| {
            let wanted = text_width(ui, &format!("{ICON_BRANCH} {branch}"), 12.0);
            take(wanted, BRANCH_LEAST)
        });
        let mut whole = |width: Option<f32>| {
            title.is_some() && width.is_some_and(|width| take(width, width).is_some())
        };
        let ports = whole(self.session_ports_width(ui, palette, session));
        let meter = whole(self.session_meter_width(ui, palette, session));
        HeaderRoom {
            heading: (heading + spare - gap).max(0.0),
            word: plain <= width,
            time,
            branch,
            ports,
            meter,
        }
    }

    /// The least a title keeps on the line it shares with the buttons.
    const HEADING_LEAST: f32 = 120.0;

    /// The least that a header's title and state take on a line (change 430).
    /// The state counts at least `STATE_LEAST`, which holds every state a
    /// running agent goes through: the terminal under the header would lose
    /// and gain a line each time a turn began or ended.
    fn header_least(ui: &egui::Ui, title: Option<&str>, status: &SessionStatusView) -> f32 {
        const STATE_LEAST: f32 = 88.0;
        let title = title.map_or(0.0, |title| {
            text_width(ui, title, 15.0).min(Self::HEADING_LEAST) + SPACE_SM
        });
        let state = text_width(ui, &format!("{} {}", status.icon, status.label), 12.5);
        title + state.max(STATE_LEAST)
    }

    /// How wide the header's buttons are, each with the gap before it.
    fn header_buttons_width(&self, ui: &egui::Ui, session: &Session, split: bool) -> f32 {
        let verb = session_verb(session, self.cancellation_pending(session.id));
        let verb = verb.map_or(0.0, |verb| verb_width(ui, verb.icon, verb.label) + SPACE_SM);
        verb + self.header_icons_width(split)
    }

    /// The same without the verb.
    fn header_icons_width(&self, split: bool) -> f32 {
        let mut width = CONTROL_HEIGHT + SPACE_SM;
        if split {
            width += CONTROL_HEIGHT_SMALL + SPACE_SM;
        }
        if !self.show_session_inspector {
            width += CONTROL_HEIGHT + SPACE_SM;
        }
        width
    }

    /// What can be done to a terminal, at the right end of its header. The
    /// buttons never move as the status changes, because a control that walks
    /// along the row as a session runs is a control that has to be found again
    /// each time.
    fn ui_terminal_header_buttons(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        session: &Session,
        project: Option<&Project>,
        split: bool,
    ) {
        let session_id = session.id;
        let cancellation_pending = self.cancellation_pending(session_id);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(SPACE_SM);
            ui.spacing_mut().item_spacing.x = SPACE_SM;
            // The state verb owns the corner. Its word is visible outright
            // wherever it fits, and the slot does not move as the status
            // changes — the verb that lives there is what changes.
            if let Some(verb) = session_verb(session, cancellation_pending) {
                let activity = self.session_activity_for(session_id);
                let loud = verb_is_loud(&verb, &session.status, cancellation_pending, activity);
                let room = ui.available_width() - self.header_icons_width(split);
                let response = verb_button_in(ui, palette, room, verb.icon, verb.label, loud)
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
            let _ = more_menu(ui, |ui| {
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
                if ui.button(tr("直近のエラーをエージェントに送る")).clicked() {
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
                    (project, &session.worktree_path, &session.branch)
                {
                    // The project's own folder has no worktree to merge.
                    let linked = wt != &project.path;
                    if linked || self.tools.gh {
                        ui.separator();
                    }
                    if linked && ui.button(tr("worktree をメインラインにマージ…")).clicked()
                    {
                        self.pending_land_worktree = Some((project.id, wt.clone(), branch.clone()));
                        ui.close();
                    }
                    if self.tools.gh && ui.button(tr("PR を作成…")).clicked() {
                        self.open_pull_request_sheet(project.id, wt.clone(), Some(branch));
                        ui.close();
                    }
                }
                if let Some(project) = project.filter(|project| project.has_folder()) {
                    let wt_to_check = session.worktree_path.as_deref().unwrap_or(&project.path);
                    if let Some(running) = self.running_run_session(wt_to_check) {
                        ui.separator();
                        let stop = tr("実行スクリプトを停止");
                        if ui
                            .button(RichText::new(stop).color(palette.danger))
                            .clicked()
                        {
                            self.stop_session(running);
                            ui.close();
                        }
                    } else if let Some(script) = self.cached_run_script_for(wt_to_check) {
                        ui.separator();
                        if ui
                            .button(tr("実行スクリプト（.operon/run.sh）を起動…"))
                            .clicked()
                        {
                            let script = script.clone();
                            self.pending_run_script = Some(PendingRunScript {
                                project: project.id,
                                worktree: wt_to_check.to_path_buf(),
                                script,
                                changed: false,
                            });
                            ui.close();
                        }
                    }
                }
                if !session_runs_at_home(session, &self.store.projects)
                    && session.worktree_path.is_some()
                {
                    if !self.session_checkpoints.contains_key(&session_id) {
                        self.refresh_checkpoints(session_id);
                    }
                    ui.separator();
                    ui.label(RichText::new(tr("チェックポイント")).small().weak());
                    if ui.button(tr("手動チェックポイントを作成")).clicked() {
                        self.capture_manual_checkpoint(session_id);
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
                        ui.menu_button(tr("チェックポイントへロールバック"), |ui| {
                            for cp in checkpoints.iter().rev().take(5) {
                                let label = tf!(
                                    "{summary}（ターン {turn}）",
                                    summary = cp.summary,
                                    turn = cp.turn_index
                                );
                                ui.horizontal(|ui| {
                                    if ui.button(&label).clicked() {
                                        restore_commit = Some(cp.commit.clone());
                                        ui.close();
                                    }
                                    if ui.button(tr("差分をコピー")).clicked() {
                                        copy_diff_commit = Some(cp.commit.clone());
                                        ui.close();
                                    }
                                });
                            }
                        });
                        if let Some(commit) = restore_commit {
                            self.restore_checkpoint(session_id, &commit);
                        }
                        if let Some(commit) = copy_diff_commit {
                            self.copy_checkpoint_diff(session_id, commit);
                        }
                    }
                }
            });
            // A folded side panel is reopened from here; an open one is folded
            // from its own tab row, next to what it hides.
            if !self.show_session_inspector
                && icon_button(ui, palette, ICON_PANEL_SHOW, tr("サイドパネルを表示")).clicked()
            {
                self.show_session_inspector = true;
            }
        });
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
        let timed = self.with_working_time(&status.label, session_id, Instant::now());
        let title = self.shown_title(session);
        // The place, once, small: the header below names the session, so the
        // project is said here and nowhere else in the pane. Each step opens
        // the column down to it and scrolls there. It and the header start and
        // end where the terminal's own text does, `SPACE_SM` inside its frame.
        ui.horizontal(|ui| {
            ui.add_space(SPACE_SM);
            self.ui_session_crumb(ui, palette, session, &project_name, &title);
        });
        // The pane's own header: what you are looking at on the left, what you
        // can do to it pinned to the right. On one line while both fit; in a
        // pane too narrow for that, the buttons take a line of their own (change
        // 430). The agent and project used to be said twice, in the title and
        // again on a line of their own; the title is the conversation now, so
        // the rest follows it once.
        let mut one_line = true;
        ui.horizontal(|ui| {
            ui.add_space(SPACE_SM);
            ui.spacing_mut().item_spacing.x = SPACE_SM;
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
            // In a split the tab already names the session, so a narrow
            // group's row does not repeat it.
            let named = (!split).then_some(title.as_str());
            let account = self
                .accounts
                .account_of_session(session_id)
                .and_then(|id| self.accounts.get(id));
            let mark = account.map_or(0.0, |account| {
                AccountChip::Mark.width(ui, account) + SPACE_SM
            });
            let least = Self::header_least(ui, named, &status);
            let buttons = self.header_buttons_width(ui, session, split);
            let mut width = ui.available_width() - SPACE_SM;
            one_line = mark + least + buttons <= width;
            if one_line {
                width -= buttons;
            }
            if let Some(account) = account {
                // Its name goes before the buttons need a line of their own.
                let most = if split {
                    AccountChip::Name
                } else {
                    AccountChip::NameAndMode
                };
                let shown = most.within(ui, account, width - SPACE_SM - least);
                account_chip(ui, palette, account, shown);
                width -= shown.width(ui, account) + SPACE_SM;
            }
            let room = self.header_room(ui, session, named, &status, &timed, width);
            if let Some(title) = named {
                let text = RichText::new(title)
                    .size(15.0)
                    .strong()
                    .color(palette.text_strong);
                let heading = capped_label(ui, room.heading, text);
                // Truncated, the label shows the title itself.
                let goal = session_display_goal(&session.goal);
                if !goal.trim().is_empty() && goal != title {
                    heading.on_hover_text(goal);
                }
            }
            if room.time {
                status.label = timed;
            }
            if room.word {
                status_chip(ui, &status, 12.5, palette);
            } else {
                session_status_mark(ui, palette, &status);
            }
            if let (Some(branch), Some(width)) = (&session.branch, room.branch) {
                meta_separator(ui, palette);
                let text = RichText::new(format!("{ICON_BRANCH} {branch}"))
                    .size(12.0)
                    .color(palette.branch);
                capped_label(ui, width, text).on_hover_text(format!("{project_name} / {branch}"));
            }
            if room.ports {
                self.ui_session_ports(ui, palette, session);
            }
            if room.meter {
                self.ui_session_meter(ui, palette, session);
            }
            if one_line {
                self.ui_terminal_header_buttons(ui, palette, session, project.as_ref(), split);
            }
        });
        if !one_line {
            ui.horizontal(|ui| {
                self.ui_terminal_header_buttons(ui, palette, session, project.as_ref(), split);
            });
        }
        // One rule and nothing either side of it: the terminal is what the
        // header is about, so it starts right under it (change 139).
        self.ui_usage_limit_banner(ui, session_id);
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
                    // No floor: one put the last rows, where the prompt is,
                    // under the edge of the smallest window (change 430).
                    let terminal_height = ui.available_height();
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
                    let find_bar = self.terminal_find_bar_height(ui, session_id);
                    let shown_height = terminal_height - find_bar;
                    let pane = egui::vec2(terminal_w, shown_height);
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
                                    (shown_height - 18.0).max(1.0),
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
                    if lines.is_some() {
                        if let Some(search) = self.terminal_search.get_mut(&session_id) {
                            search.scroll_to = None;
                        }
                    }
                    self.ui_terminal_search(ui, palette, session_id);
                    // A size still settling is sent from a later frame; wake
                    // for it, or a window left still would keep the old grid
                    // until something else repaints.
                    let whole = terminal_rect.size() + egui::vec2(0.0, find_bar);
                    if let Some(wait) =
                        self.request_terminal_resize(session_id, terminal_grid_size(whole, cell))
                    {
                        ui.ctx().request_repaint_after(wait);
                    }
                    if focused {
                        self.unresolved_paths.extend(unresolved.iter().cloned());
                    }
                    for path in unresolved {
                        self.unresolved_pane_paths.push((session_id, path));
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
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        if self.terminal_path_menu.is_none()
                            && matches!(kind, TerminalTargetKind::Path { .. })
                        {
                            terminal_response
                                .clone()
                                .on_hover_text(tr("クリックでメニュー / ⌘クリックで開く"));
                        }
                        if terminal_response.clicked() {
                            if has_open_modifier {
                                self.open_clicked_terminal_target_for(
                                    session_id,
                                    &modifiers,
                                    kind.clone(),
                                );
                            } else if !modifiers.shift
                                && !modifiers.ctrl
                                && !terminal_response.double_clicked()
                                && !terminal_response.triple_clicked()
                                && matches!(kind, TerminalTargetKind::Path { .. })
                            {
                                let pointer = ui.input(|input| input.pointer.interact_pos());
                                self.open_terminal_path_menu(session_id, &kind, pointer);
                            }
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
                    self.honour_terminal_focus_request(session, &terminal_response);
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
                    let was_preediting = sync_terminal_preedit(
                        ui.ctx(),
                        terminal_id,
                        &mut self.terminal_preedits,
                        session_id,
                    );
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
                            draw_terminal_preedit(ui, padded, anchor, &preedit, palette);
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
                        crate::text_input::claim_pane(terminal_id, session_id);
                        let anchor =
                            terminal_preedit_anchor(ui.ctx(), padded, anchor, cell, &preedit);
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
                        let (inputs, _) = terminal_input_events(ui.ctx(), was_preediting);
                        if !inputs.is_empty() {
                            self.show_newest_terminal_line(session_id);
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
                        self.show_newest_terminal_line(session_id);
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
        // The terminals ask the columns beside them for their own least width;
        // a page in their place asks for nothing.
        let wanted = if project_detail || self.session_library_open {
            egui::Vec2::ZERO
        } else {
            self.workspace.layout.min_size()
        };
        let rects = self.dock.rects_beside(area, views, wanted);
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
            let mut body = page_column(&mut body, "history-page");
            if back_button(&mut body, palette, tr("ターミナルに戻る")).clicked() {
                self.session_library_open = false;
            }
            page_header(&mut body, palette, tr("履歴"), None, |_| {});
            self.ui_history_cli_section(&mut body);
            self.ui_sessions(&mut body);
            self.ui_dock_drop(ui, area, palette);
            return;
        }
        // ⌘W and ⌃Tab are `handle_app_shortcuts`'s, through the keymap
        // (change 272); ⌘S stays with the editor it saves, and does nothing
        // under a dialog.
        if !self.dialog_is_open()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S))
        {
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
                // What each tab's title may take while the tabs still share the
                // strip: the rest of a tab is its mark, its × and the gaps.
                let title_cap = (width / tabs.tabs.len().max(1) as f32 - 66.0).clamp(132.0, 240.0);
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
                                    let tab_response = tab_frame(ui, palette, active, |ui| {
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
                                                        let view = self.status_view(session);
                                                        ui.label(&view.label);
                                                        ui.label(&view.hint);
                                                    },
                                                );
                                                if let Some(acc) = session_account {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(acc.badge_icon())
                                                                .size(11.5)
                                                                .color(acc.ink(palette)),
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
                                        let title_width = raw_width.min(title_cap);
                                        let title_widget: egui::WidgetText =
                                            if raw_width <= title_cap {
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
                                        // A short name starts where a long one
                                        // does; the room that keeps its tab
                                        // easy to hit comes after it.
                                        ui.add_space((40.0 - raw_width).max(0.0));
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
                                                close_from_menu = menu_close_item(ui, palette, pinned);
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
                                    tab_rects.push(tab_response.rect);
                                    if active
                                        && self.workspace_scrolled_active_tabs.get(group)
                                            != Some(tab)
                                    {
                                        tab_response.scroll_to_me(None);
                                        self.workspace_scrolled_active_tabs
                                            .insert(*group, tab.clone());
                                    }
                                }
                            });
                        });
                });
                let add = icon_button(ui, palette, ICON_ADD, tr("ターミナルや AI を起動"));
                add.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tr("ターミナルや AI を起動")));
                self.ui_workspace_launch_menu(&add, Some(*group));
            });
            tab_strips.push((*group, strip.response.rect, tab_rects));
            if let Some(tab) = chosen {
                self.workspace.select(*group, &tab);
                self.go_to_workspace_tab(&tab);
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
                        self.go_to_workspace_tab(&tab);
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
                    // The room a split has once the columns beside it shrink.
                    let room = self
                        .dock
                        .rects_beside(area, views, egui::Vec2::INFINITY)
                        .center;
                    let fits = self.workspace.can_move_tab(&tab, id, drop, room);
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
                    if released && fits && self.workspace.move_tab(&tab, id, drop, room) {
                        self.go_to_workspace_tab(&tab);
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
        let mut edit_appearance = None;
        let mut link_folder = None;
        let mut project_rename_finished = None;
        let mut move_to: Option<(Uuid, Uuid)> = None;
        let mut regroup = None;
        if !view_cache.has_any_projects {
            ui.label(RichText::new(tr("プロジェクトがありません。")).weak());
            if secondary_button(ui, ColumnAdd::Project.label()).clicked() {
                column_add = Some(ColumnAdd::Project);
            }
            if quiet_button(ui, palette, ColumnAdd::PathlessProject.label()).clicked() {
                column_add = Some(ColumnAdd::PathlessProject);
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
                                ui.spacing_mut().item_spacing.x = SPACE_XS;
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
                                if self.ui_project_heading_icon(ui, palette, project_id, project.unsorted) { edit_appearance = Some((project_id, project.name.clone())); }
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
                                                            ui.label(if project.has_folder() {
                                                                project.path.display().to_string()
                                                            } else {
                                                                tr("フォルダ未設定 · ホームフォルダ（~）で実行").to_owned()
                                                            });
                                                            ui.label(tr(
                                                                "ダブルクリックで名前を変更 · ドラッグで並べ替え",
                                                            ));
                                                        });
                                                    let mut rename_this = response.double_clicked();
                                                    let has_folder = project.has_folder();
                                                    let custom_named = has_folder
                                                        && project.name
                                                            != project_default_name(&project.path);
                                                    response.context_menu(|ui| {
                                                        match ui_project_heading_menu(
                                                            ui,
                                                            palette,
                                                            has_folder,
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
                                                            Some(ProjectHeadingMenuAction::LinkFolder) => {
                                                                link_folder = Some(project_id);
                                                            }
                                                            Some(ProjectHeadingMenuAction::Appearance) => edit_appearance = Some((project_id, project.name.clone())),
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
                            if !project.unsorted { paint_heading_color_bar(ui, heading, self.item_appearance(project_id).color, palette); }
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
                                let renaming = self.renaming_session == Some(id)
                                    && !self.rename_in_workspace_tab;
                                // The name's field is taller than the mark: the
                                // padding gives way, not the row (change 399).
                                let line = if renaming {
                                    CONTROL_HEIGHT_SMALL
                                } else {
                                    COLUMN_SESSION_MARK_SIZE
                                };
                                let pad_y =
                                    SIDEBAR_ROW_PAD_Y - (line - COLUMN_SESSION_MARK_SIZE) / 2.0;
                                // What the row's marks and × sit on.
                                let row_surface = if self.selected_session == Some(id) {
                                    palette.row_selected
                                } else {
                                    palette.panel
                                };
                                let row = egui::Frame::new()
                                    .fill(if self.selected_session == Some(id) {
                                        row_surface
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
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
                                        top: pad_y as i8,
                                        bottom: pad_y as i8,
                                    })
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.spacing_mut().interact_size.y = line;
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
                                                let surface = row_surface;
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
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(acc.badge_icon())
                                                                .size(11.5)
                                                                .color(acc.ink(palette)),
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
                                            if renaming {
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
                                    paint_row_mark(ui, row.rect, palette);
                                }
                                let row = ui
                                    .interact(
                                        row.rect,
                                        egui::Id::unique(("workspace-project-session", id)),
                                        if renaming {
                                            egui::Sense::hover()
                                        } else {
                                            egui::Sense::click_and_drag()
                                        },
                                    )
                                    .on_hover_ui(|ui| {
                                        if let Some(session) =
                                            self.store.sessions.iter().find(|s| s.id == id)
                                        {
                                            let view = self.status_view(session);
                                            ui.label(&title);
                                            ui.label(&view.label);
                                            ui.label(&view.hint);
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
                                // The tab's × on the row under the pointer,
                                // drawn over the title's end (not on a pinned
                                // or renamed row, nor during a drag).
                                let mut close_row = !pinned
                                    && self.renaming_session != Some(id)
                                    && drag.is_none()
                                    && session_row_close_button(
                                        ui,
                                        palette,
                                        row.rect,
                                        id,
                                        row_surface,
                                    );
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
                                    if menu_close_item(ui, palette, pinned) {
                                        close_row = true;
                                    }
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
                                    RichText::new(tr("開いているセッションはありません。"))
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
                // does (change 319); the rows keep their own menus. A full
                // column keeps some too, to drop below its last row.
                let mut rest = ui.available_rect_before_wrap();
                rest.max.y = rest.max.y.max(rest.min.y + COLUMN_TAIL_H);
                ui.allocate_rect(rest, egui::Sense::click())
                    .context_menu(|ui| {
                        if let Some(choice) = Self::ui_column_add_items(ui, palette) {
                            column_add = Some(choice);
                        }
                    });
                // Over another project the drop is a move, not a reorder.
                if let Some(drag) = drag.filter(|_| !over_other) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    let pos = pointer.and_then(|pos| column_drag_pos(pos, view));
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
        if let Some(project) = link_folder {
            self.open_folder_picker(FolderPickerTarget::LinkProject(project));
        }
        if let Some((id, name)) = edit_appearance {
            self.open_appearance_picker(id, AppearanceTargetKind::Project, name);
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
            self.open_session_in_terminal(id);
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
            self.notice_failed(tf!("並び順を保存できませんでした: {error}", error = error));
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
                    .map(|session| self.shown_title(session))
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
            let words = tf!("コミット失敗: {summary}", summary = summary);
            banner_frame(ui, palette, palette.danger, |ui| {
                let close = Some(tr("この通知を閉じる"));
                if notice_row(
                    ui,
                    palette,
                    ICON_ATTENTION,
                    palette.danger,
                    &words,
                    true,
                    close,
                ) {
                    self.last_commit_failure.remove(&project.id);
                }
                banner_actions(ui, |ui| {
                    if secondary_button(ui, tr("AI で修正")).clicked() {
                        self.fix_commit_failure_with_ai(project, ui.ctx());
                    }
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
        let drafting = self
            .background_tasks
            .contains(&BackgroundKey::CommitMessage(project.id));
        // Both buttons write the same index, so both go dark while either is
        // working. The word on the button still says which one it is.
        let busy = OperonApp::git_worktree_busy(&self.background_tasks, project.id);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    selected > 0 && !busy,
                    egui::Button::new(tf!("{p0} ファイルをコミット", p0 = selected)),
                )
                .clicked()
            {
                self.record_staged_change(project);
            }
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
                    .on_hover_text(tf!(
                        "{p0} が、選んだファイルの差分を読んで書きます",
                        p0 = agent_short_label(agent)
                    ))
                    .clicked()
                {
                    self.draft_commit_message(project);
                }
            }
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
        // A line of its own: beside the buttons it had a hundred pixels.
        ui.label(RichText::new(sentence).size(12.0).color(palette.text_muted));
        ui.horizontal_wrapped(|ui| {
            let running = OperonApp::git_worktree_busy(&self.background_tasks, project.id);
            let pushable = state.behind == 0 && (state.upstream.is_none() || state.ahead > 0);
            if ui
                .add_enabled(pushable && !running, egui::Button::new(tr("push")))
                .clicked()
            {
                self.push_project(project);
            }
            if self.tools.gh && ui.button(tr("PR を作成…")).clicked() {
                self.open_pull_request_sheet(
                    project.id,
                    project.path.clone(),
                    state.branch.as_deref(),
                );
            }
        });
    }

    pub(crate) fn request_upstream_state(&mut self, project: &Project) {
        if !project.has_folder() {
            return;
        }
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
        self.sync_prompt_turns_from_sources(session_id);
        let turns = self
            .session_prompt_turns
            .get(&session_id)
            .cloned()
            .unwrap_or_default();
        let turns_count = turns.len();
        let active_turn = self.active_prompt_turn.get(&session_id).copied();
        let status = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .map(|session| self.status_view(session));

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
                let mut chosen = None;
                for (index, turn) in turns.iter().enumerate().rev() {
                    let is_latest = turn.turn == turns_count;
                    let is_selected = active_turn == Some(turn.turn);
                    // The last request stands where its session does, so the
                    // card and the pane's header never disagree (change 430).
                    let open = status
                        .as_ref()
                        .filter(|view| is_latest && turn_is_open(view.kind, turn.completed));
                    let (mark, word, tone) = open.map_or(
                        (ICON_STATUS_DONE, tr("完了"), StatusTone::Neutral),
                        |view| (view.icon, view.label.as_ref(), view.tone),
                    );
                    let (fill, edge) = if is_selected {
                        (palette.row_selected, palette.selection_border)
                    } else {
                        (palette.panel, palette.border_subtle)
                    };
                    // Muted and tone inks are too faint on the selection
                    // colour, here as on every selected row.
                    let (number_ink, detail_ink, state_ink) = if is_selected {
                        let second = palette.selected_secondary_ink();
                        (palette.selected_ink(), second, second)
                    } else if is_latest {
                        (
                            palette.accent_text,
                            palette.text_faint,
                            palette.status(tone),
                        )
                    } else {
                        (palette.text_muted, palette.text_faint, palette.status(tone))
                    };

                    let card_response = egui::Frame::default()
                        .fill(fill)
                        .stroke(egui::Stroke::new(1.0_f32, edge))
                        .inner_margin(egui::Margin::symmetric(10, 8))
                        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            title_row(
                                ui,
                                |ui| {
                                    let state = ui.label(
                                        RichText::new(format!("{mark} {word}"))
                                            .size(11.5)
                                            .color(state_ink),
                                    );
                                    if let Some(view) = open {
                                        state.on_hover_text(&view.hint);
                                    }
                                },
                                |ui| {
                                    let badge_text = tf!("#{p0} ターン", p0 = turn.turn);
                                    ui.label(
                                        RichText::new(badge_text)
                                            .strong()
                                            .size(12.0)
                                            .color(number_ink),
                                    );
                                    let sent =
                                        now().saturating_sub(turn.timestamp.elapsed().as_secs());
                                    let sent = RichText::new(relative_time(sent))
                                        .size(11.5)
                                        .color(detail_ink);
                                    ui.add(egui::Label::new(sent).truncate());
                                },
                            );

                            ui.add_space(2.0);
                            let first_line = turn.prompt.lines().next().unwrap_or(&turn.prompt);
                            let excerpt: String = first_line.chars().take(80).collect();
                            ui.add(
                                egui::Label::new(
                                    RichText::new(excerpt).size(12.0).color(palette.text_strong),
                                )
                                .truncate(),
                            );
                            let reply = turn.reply.as_deref().map(reply_excerpt);
                            reply
                                .filter(|reply| !reply.is_empty())
                                .map(|reply| prompt_reply_row(ui, palette, reply, is_selected))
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
                        chosen = Some((index, false));
                    }
                    // After the card, so that a click on the reply is the reply's.
                    if let Some((row, behind)) = card_response.inner {
                        let id = ui.make_persistent_id(("turn-reply", session_id, turn.turn));
                        let reply = ui.interact(row, id, egui::Sense::click());
                        if reply.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            let radius = egui::CornerRadius::same(RADIUS_CONTROL);
                            let hover =
                                egui::Shape::rect_filled(row, radius, palette.control_hovered);
                            ui.painter().set(behind, hover);
                        }
                        if reply.clicked() {
                            chosen = Some((index, true));
                        }
                    }
                }
                if let Some((index, is_reply)) = chosen {
                    if is_reply {
                        self.show_prompt_reply(session_id, index);
                    } else {
                        self.show_prompt_turn(session_id, index);
                    }
                    ui.ctx().request_repaint();
                }
            });
    }
}

/// Whether a session's last request is still open: its agent works on it, waits
/// for an answer about it or has yet to start. No agent is left to work on it
/// in a terminal back at its shell or on a command (change 433). Of a session
/// that is over, only `completed` tells whether the request was.
fn turn_is_open(kind: SessionStatusKind, completed: bool) -> bool {
    match kind {
        SessionStatusKind::Idle
        | SessionStatusKind::NotStarted
        | SessionStatusKind::AtPrompt
        | SessionStatusKind::RunningCommand
        | SessionStatusKind::Done => false,
        SessionStatusKind::Stopping
        | SessionStatusKind::Stopped
        | SessionStatusKind::Failed
        | SessionStatusKind::Lost
        | SessionStatusKind::Checking => !completed,
        _ => true,
    }
}

/// The agent's reply in a card of the 会話 panel: where it is, and the shape
/// behind it to fill while the pointer is over it.
fn prompt_reply_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    reply: String,
    is_selected: bool,
) -> (egui::Rect, egui::layers::ShapeIdx) {
    let name_ink = if is_selected {
        palette.selected_secondary_ink()
    } else {
        palette.text_muted
    };
    ui.add_space(SPACE_XS);
    let behind = ui.painter().add(egui::Shape::Noop);
    let row = egui::Frame::default()
        .inner_margin(egui::Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new("AI").size(11.5).color(name_ink));
            let mut job = egui::text::LayoutJob::simple(
                reply,
                egui::FontId::proportional(12.0),
                palette.text,
                ui.available_width(),
            );
            job.wrap.max_rows = 3;
            ui.add(egui::Label::new(job));
        });
    (row.response.rect, behind)
}

/// The terminal line where a prompt turn's text shows, the one closest to
/// `recorded` when the same prompt was sent more than once. Only the start of
/// the prompt's first line is matched, with runs of whitespace collapsed, so a
/// prompt the agent wraps or indents is still found. `None` when it is not on
/// screen any more, and the caller falls back to `recorded`.
#[cfg(test)]
pub(crate) fn prompt_turn_line(lines: &[String], prompt: &str, recorded: usize) -> Option<usize> {
    fn collapse(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }
    let first_line = prompt.lines().find(|line| !line.trim().is_empty())?;
    let needle: String = collapse(first_line).chars().take(24).collect();
    let needle = needle.trim_end();
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| collapse(line).contains(needle))
        .map(|(index, _)| index)
        .min_by_key(|index| index.abs_diff(recorded))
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
pub(crate) enum SessionRowChoice {
    Rename,
    Worktree,
    MarkUnread,
    Stop,
    Remove,
}

/// The one list behind a session row's `···` and its right click, so the two
/// cannot drift apart. `icons` on the right click, as every right-click menu
/// has them and no `···` does. 停止 is there only while the session's state
/// verb is a stop — running, or a stop still landing — the same verb the
/// terminal header shows, and as loud.
pub(crate) fn session_row_menu(
    ui: &mut egui::Ui,
    palette: &Palette,
    session: &Session,
    cancellation_pending: bool,
    activity: Option<AgentActivity>,
    icons: bool,
) -> Option<SessionRowChoice> {
    let stop = session_verb(session, cancellation_pending)
        .filter(|verb| verb.action == SessionVerbAction::Stop);
    let entries = [
        Some((ICON_EDIT, tr("名前を変更"), SessionRowChoice::Rename, false)),
        Some((
            ICON_BRANCH,
            tr("worktree"),
            SessionRowChoice::Worktree,
            false,
        )),
        Some((
            ICON_MARK_UNREAD,
            tr("未読にする"),
            SessionRowChoice::MarkUnread,
            false,
        )),
        stop.as_ref().map(|stop| {
            let loud = verb_is_loud(stop, &session.status, cancellation_pending, activity);
            (ICON_STOP, stop.label, SessionRowChoice::Stop, loud)
        }),
        Some((
            ICON_DELETE,
            tr("セッションを削除"),
            SessionRowChoice::Remove,
            true,
        )),
    ];
    let mut chosen = None;
    for (icon, label, choice, danger) in entries.into_iter().flatten() {
        let pressed = if icons {
            menu_item(ui, palette, icon, label, danger).clicked()
        } else if danger {
            ui.button(RichText::new(label).color(palette.danger))
                .clicked()
        } else {
            ui.button(label).clicked()
        };
        if pressed {
            chosen = Some(choice);
            ui.close();
        }
    }
    chosen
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
        if !project.has_folder() {
            return;
        }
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
                    self.notice_briefly(tr("ハンクをステージしました。"));
                } else {
                    self.notice_briefly(tr("ハンクの変更を破棄しました。"));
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
                self.notice_failed(tf!("ハンクを操作できませんでした: {error}", error = error))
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
        let recorded = target.clone();
        let label = ide.label();
        self.request_system_action_for_path(
            tf!("{label} で開く", label = label),
            Some(recorded),
            move || open_in_external_ide(&target, ide, line),
        );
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
            let tid = target.id;
            if let Some(refusal) = self.agent_send_refusal(tid) {
                self.notice = Some(refusal.into());
                return;
            }
            self.send_to_agent(tid, AgentSend::CodeContext, move || msg);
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
}

/// The page of System Settings that holds the notification switch of this
/// install. The pane's name is the one from before macOS 13, which later
/// versions still answer to.
pub(crate) fn notification_settings_url(channel: Channel) -> String {
    let bundle = match channel {
        Channel::Stable => "local.operon",
        Channel::Dev => "local.operon.dev",
    };
    format!("x-apple.systempreferences:com.apple.preference.notifications?id={bundle}")
}
