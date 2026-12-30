//! Opening a path named in terminal output (change 293): which file a bare name
//! means, and the right-click menu that offers where to open it.
//!
//! ⌘- and ⌥-click open a path inside Operon; everywhere else a file can go is
//! one item in this menu, so a gesture has one meaning and the rest are named.

use crate::*;

/// What a row of the terminal path menu does.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TerminalPathMenuChoice {
    OpenInOperon,
    OpenWithDefaultApp,
    RevealInFinder,
    CopyPath,
}

/// The menu's rows, in the order they are drawn. Drawing and tests read this
/// one list, so the two cannot disagree about what the menu offers.
#[cfg(test)]
pub(crate) const TERMINAL_PATH_MENU: [TerminalPathMenuChoice; 4] = [
    TerminalPathMenuChoice::OpenInOperon,
    TerminalPathMenuChoice::OpenWithDefaultApp,
    TerminalPathMenuChoice::RevealInFinder,
    TerminalPathMenuChoice::CopyPath,
];

#[cfg(test)]
impl TerminalPathMenuChoice {
    /// The row's words, in the active language.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::OpenInOperon => tr("Operon で開く"),
            Self::OpenWithDefaultApp => tr("既定のアプリで開く"),
            Self::RevealInFinder => tr("Finder で表示"),
            Self::CopyPath => tr("パスをコピー"),
        }
    }
}

/// File-type-specific actions offered when tapping or right-clicking a file link
/// in terminal output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TerminalPathAction {
    OpenInBrowser,
    PlayVideo,
    PlayAudio,
    PreviewInOperon,
    OpenInOperon,
    OpenWithDefaultApp,
    RevealInFinder,
    CopyPath,
}

impl TerminalPathAction {
    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::OpenInBrowser => ICON_WEB,
            Self::PlayVideo => ICON_VIDEO,
            Self::PlayAudio => ICON_AUDIO,
            Self::PreviewInOperon => ICON_PREVIEW,
            Self::OpenInOperon => ICON_EDIT,
            Self::OpenWithDefaultApp => ICON_OPEN_EXTERNAL,
            Self::RevealInFinder => ICON_FOLDER_OPEN,
            Self::CopyPath => ICON_COPY,
        }
    }

    pub(crate) fn label(self, kind: TerminalFileKind) -> &'static str {
        match self {
            Self::OpenInBrowser => tr("ブラウザで開く"),
            Self::PlayVideo => tr("動画ソフトで再生"),
            Self::PlayAudio => tr("オーディオプレーヤーで再生"),
            Self::PreviewInOperon => tr("Operon でプレビュー"),
            Self::OpenInOperon => {
                if matches!(kind, TerminalFileKind::Markdown | TerminalFileKind::Html) {
                    tr("Operon で編集")
                } else {
                    tr("Operon で開く")
                }
            }
            Self::OpenWithDefaultApp => tr("既定のアプリで開く"),
            Self::RevealInFinder => tr("Finder で表示"),
            Self::CopyPath => tr("パスをコピー"),
        }
    }
}

/// Ordered action menu items for `path`. When `!in_project`, Operon-internal
/// viewer/editor actions are omitted so the menu never offers a broken action.
pub(crate) fn terminal_path_actions_for(path: &Path, in_project: bool) -> Vec<TerminalPathAction> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let mut actions = match terminal_file_kind(path) {
        TerminalFileKind::Html => {
            let mut list = vec![TerminalPathAction::OpenInBrowser];
            if in_project {
                list.push(TerminalPathAction::OpenInOperon);
            }
            list.push(TerminalPathAction::OpenWithDefaultApp);
            list
        }
        TerminalFileKind::Video => vec![TerminalPathAction::PlayVideo],
        TerminalFileKind::Audio => vec![TerminalPathAction::PlayAudio],
        TerminalFileKind::Image => {
            if is_image(path) && in_project {
                vec![
                    TerminalPathAction::PreviewInOperon,
                    TerminalPathAction::OpenWithDefaultApp,
                ]
            } else {
                let mut list = vec![TerminalPathAction::OpenWithDefaultApp];
                if in_project && ext == "svg" {
                    list.push(TerminalPathAction::OpenInOperon);
                }
                list
            }
        }
        TerminalFileKind::PdfOrDocument | TerminalFileKind::Other => {
            vec![TerminalPathAction::OpenWithDefaultApp]
        }
        TerminalFileKind::Markdown => {
            let mut list = Vec::new();
            if in_project {
                list.push(TerminalPathAction::PreviewInOperon);
                list.push(TerminalPathAction::OpenInOperon);
            }
            list.push(TerminalPathAction::OpenWithDefaultApp);
            list
        }
        TerminalFileKind::CodeOrText => {
            let mut list = Vec::new();
            if in_project {
                list.push(TerminalPathAction::OpenInOperon);
            }
            list.push(TerminalPathAction::OpenWithDefaultApp);
            list
        }
    };
    actions.push(TerminalPathAction::RevealInFinder);
    actions.push(TerminalPathAction::CopyPath);
    actions
}

pub(crate) fn terminal_file_kind_badge(
    path: &Path,
    kind: TerminalFileKind,
) -> (&'static str, &'static str) {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match kind {
        TerminalFileKind::Html => (ICON_WEB, "HTML"),
        TerminalFileKind::Video => (ICON_VIDEO, tr("動画")),
        TerminalFileKind::Image => (ICON_IMAGE, tr("画像")),
        TerminalFileKind::Audio => (ICON_AUDIO, tr("音声")),
        TerminalFileKind::PdfOrDocument => {
            (ICON_FILE, if ext == "pdf" { "PDF" } else { tr("文書") })
        }
        TerminalFileKind::Markdown => (ICON_FILE_MARKDOWN, "Markdown"),
        TerminalFileKind::CodeOrText => (ICON_FILE_CODE, tr("コード")),
        TerminalFileKind::Other => (ICON_FILE, tr("ファイル")),
    }
}

/// Open `path` with its default macOS app, falling back to revealing it in
/// Finder when launching fails for an existing file (for example when no app is
/// registered for an unknown extension, dotfile, or extensionless file).
pub(crate) fn open_path_with_finder_fallback<O, R>(
    path: &Path,
    open_default: O,
    reveal_in_finder: R,
) -> Result<()>
where
    O: FnOnce(&Path) -> Result<()>,
    R: FnOnce(&Path) -> Result<()>,
{
    match open_default(path) {
        Ok(()) => Ok(()),
        Err(err) if path.exists() => reveal_in_finder(path).with_context(|| format!("{err:#}")),
        Err(err) => Err(err),
    }
}

pub(crate) fn open_path_or_reveal(path: &Path) -> Result<()> {
    open_path_with_finder_fallback(path, open_path, reveal_path)
}

/// Whether the menu goes away this frame: a row was chosen, Escape was
/// pressed, or the primary button went down somewhere other than the menu.
pub(crate) fn terminal_path_menu_closes(
    chosen: bool,
    escape_pressed: bool,
    pressed_outside: bool,
) -> bool {
    chosen || escape_pressed || pressed_outside
}

/// The file a name printed in a terminal means: the usual resolution against
/// the worktree and the project, and then — for a name with no folder in it,
/// which is how agents tend to report what they wrote — the one file of that
/// name in the scan of the session's folder. Several files of that name mean
/// nothing: underlining the wrong one is worse than underlining none.
pub(crate) fn resolve_terminal_path_with_scan(
    worktree: Option<&Path>,
    project_root: &Path,
    scan: Option<&FileScanSnapshot>,
    path: &str,
) -> Option<PathBuf> {
    if let Some(resolved) = resolve_terminal_session_path(worktree, project_root, path) {
        return Some(resolved);
    }
    if path.contains('/') {
        return None;
    }
    let relative = unique_scanned_file(scan?, path)?;
    let root = worktree.unwrap_or(project_root);
    // The scan may be older than the file system; only a file still there
    // counts. Canonical, like every other resolution, so one file is one tab,
    // and inside the root: a symlink out of it is not underlined, because the
    // click would refuse it.
    let root = root.canonicalize().ok()?;
    root.join(relative)
        .canonicalize()
        .ok()
        .filter(|candidate| candidate.starts_with(&root) && candidate.is_file())
}

impl OperonApp {
    /// The scan of the folder `session` works in, when one has been read: the
    /// worktree's for a worktree session, the project's otherwise — the same
    /// one the files tab beside the terminal shows.
    pub(crate) fn terminal_session_scan(
        &self,
        project_id: Uuid,
        project_root: &Path,
        worktree: Option<&Path>,
    ) -> Option<&FileScanSnapshot> {
        match worktree.filter(|worktree| *worktree != project_root) {
            Some(worktree) => self.session_file_cache.get(worktree),
            None => self.file_cache.get(&project_id),
        }
    }

    /// Ask for the scan a bare name needs, when it is not there yet. Called off
    /// the draw path, from the probe drain; `spawn_background` drops a second
    /// request for a scan already running.
    pub(crate) fn request_terminal_session_scan(
        &mut self,
        project: &Project,
        worktree: Option<&Path>,
    ) {
        if !project.has_folder() {
            return;
        }
        match worktree.filter(|worktree| *worktree != project.path.as_path()) {
            Some(worktree) => {
                if !self.session_file_cache.contains_key(worktree) {
                    self.request_session_files(worktree);
                }
            }
            None => {
                if !self.file_cache.contains_key(&project.id) {
                    self.request_files(project);
                }
            }
        }
    }

    /// A scan landed: every name that missed may now mean a file, so the
    /// misses are forgotten and the next hover asks again.
    pub(crate) fn forget_terminal_path_misses(&mut self) {
        let before = self.resolved_paths.len();
        self.resolved_paths.retain(|_, resolved| resolved.is_some());
        for cache in self.terminal_path_caches.values_mut() {
            cache.retain(|_, resolved| resolved.is_some());
        }
        self.negative_path_probed_at.clear();
        if self.resolved_paths.len() != before {
            self.resolved_paths_generation += 1;
        }
    }

    /// Forget every miss older than `TERMINAL_NEGATIVE_PATH_TTL`, and every
    /// miss with no time against it, so the next hover asks again.
    ///
    /// New output used to be the only thing that forgot a miss. An agent that
    /// names a file, writes it, and prints nothing more left the name dead on a
    /// screen that had stopped changing, beside names that opened (change 374).
    pub(crate) fn expire_terminal_path_misses(&mut self, now: Instant) {
        let probed = &self.negative_path_probed_at;
        let keep = |path: &String, resolved: &mut Option<PathBuf>| {
            resolved.is_some()
                || probed.get(path).is_some_and(|probed_at| {
                    now.saturating_duration_since(*probed_at) < TERMINAL_NEGATIVE_PATH_TTL
                })
        };
        let before = self.resolved_paths.len();
        self.resolved_paths.retain(keep);
        if let Some(cache) = self
            .resolved_paths_session
            .and_then(|session| self.terminal_path_caches.get_mut(&session))
        {
            cache.retain(keep);
        }
        if self.resolved_paths.len() != before {
            self.resolved_paths_generation += 1;
        }
        self.negative_path_probed_at.retain(|_, probed_at| {
            now.saturating_duration_since(*probed_at) < TERMINAL_NEGATIVE_PATH_TTL
        });
    }

    /// A primary click on an openable target. ⌘ and ⌥ both open it inside
    /// Operon; a plain click opens nothing, because the pane owns typing.
    pub(crate) fn open_clicked_terminal_target(
        &mut self,
        modifiers: &egui::Modifiers,
        kind: TerminalTargetKind,
    ) {
        if super::screens::is_terminal_open_modifier(modifiers) {
            self.open_terminal_target(kind);
        }
    }

    pub(crate) fn clear_terminal_path_menu(&mut self) {
        self.terminal_path_menu = None;
        self.terminal_path_menu_at = None;
        self.terminal_path_menu_line = None;
        self.terminal_path_menu_just_opened = false;
    }

    /// A secondary or plain click on a target: a path that resolves gets the menu,
    /// placed at `pointer`. A URL gets nothing new.
    pub(crate) fn open_terminal_path_menu(
        &mut self,
        session_id: Uuid,
        kind: &TerminalTargetKind,
        pointer: Option<egui::Pos2>,
    ) {
        let TerminalTargetKind::Path { path, line } = kind else {
            return;
        };
        if let Some(resolved) = self.resolve_session_terminal_file(path) {
            self.terminal_path_menu = Some((session_id, resolved));
            self.terminal_path_menu_at = pointer;
            self.terminal_path_menu_line = *line;
            self.terminal_path_menu_just_opened = true;
        }
    }

    fn resolve_file_in_session_project(
        &self,
        session_id: Uuid,
        resolved: &Path,
    ) -> Option<(Project, PathBuf, PathBuf)> {
        let session = self.store.sessions.iter().find(|s| s.id == session_id)?;
        let project = self
            .store
            .projects
            .iter()
            .find(|p| p.id == session.project_id && p.has_folder())
            .cloned()?;
        let (root, relative) =
            document_root_for(resolved, &project.path, session.worktree_path.as_deref())?;
        Some((project, root, relative))
    }

    fn terminal_path_subtitle(&self, session_id: Uuid, path: &Path, line: Option<usize>) -> String {
        let display_path = self
            .resolve_file_in_session_project(session_id, path)
            .map(|(_, _, relative)| relative.display().to_string())
            .unwrap_or_else(|| path.display().to_string());
        match line {
            Some(line) => format!("{display_path}:{line}"),
            None => display_path,
        }
    }

    /// Execute a file-type-specific path menu action for `path`.
    pub(crate) fn apply_terminal_path_action(
        &mut self,
        ctx: &egui::Context,
        session_id: Uuid,
        path: &Path,
        action: TerminalPathAction,
    ) {
        match action {
            TerminalPathAction::OpenInBrowser => {
                let owned = path.to_path_buf();
                self.request_system_action(tr("ブラウザで開く"), move || {
                    open_html_in_browser(&owned)
                });
                self.notice = Some(tr("ブラウザで開いています…").into());
            }
            TerminalPathAction::PlayVideo => {
                let owned = path.to_path_buf();
                self.request_system_action(tr("動画ソフトで再生"), move || {
                    open_path(&owned)
                });
                self.notice = Some(tr("動画ソフトで開いています…").into());
            }
            TerminalPathAction::PlayAudio => {
                let owned = path.to_path_buf();
                self.request_system_action(
                    tr("オーディオプレーヤーで再生"),
                    move || open_path(&owned),
                );
                self.notice = Some(tr("オーディオプレーヤーで開いています…").into());
            }
            TerminalPathAction::OpenWithDefaultApp => {
                let owned = path.to_path_buf();
                self.request_system_action(tr("既定のアプリで開く"), move || {
                    open_path_or_reveal(&owned)
                });
                self.notice = Some(tr("既定のアプリで開いています…").into());
            }
            TerminalPathAction::PreviewInOperon => {
                if let Some((project, root, relative)) =
                    self.resolve_file_in_session_project(session_id, path)
                {
                    self.navigate_to_file(&project, root, relative, None);
                    self.editor_view = EditorView::Preview;
                    if let Some(id) = &self.active_document {
                        self.workspace_editor_views
                            .insert(id.clone(), EditorView::Preview);
                    }
                } else {
                    self.notice = Some(tf!(
                        "{p0} はこのプロジェクトの外にあります。",
                        p0 = path.display()
                    ));
                }
            }
            TerminalPathAction::OpenInOperon => {
                let line = self.terminal_path_menu_line;
                if let Some((project, root, relative)) =
                    self.resolve_file_in_session_project(session_id, path)
                {
                    self.navigate_to_file(&project, root, relative, line);
                    self.editor_view = EditorView::Edit;
                    if let Some(id) = &self.active_document {
                        self.workspace_editor_views
                            .insert(id.clone(), EditorView::Edit);
                    }
                } else {
                    self.notice = Some(tf!(
                        "{p0} はこのプロジェクトの外にあります。",
                        p0 = path.display()
                    ));
                }
            }
            TerminalPathAction::RevealInFinder => {
                let owned = path.to_path_buf();
                self.request_system_action(tr("Finder で表示"), move || reveal_path(&owned));
            }
            TerminalPathAction::CopyPath => {
                ctx.copy_text(path.display().to_string());
                self.notice = Some(tr("パスをコピーしました。").into());
            }
        }
    }

    /// Do what a row of the path menu says with `path`.
    #[cfg(test)]
    pub(crate) fn apply_terminal_path_menu_choice(
        &mut self,
        ctx: &egui::Context,
        choice: TerminalPathMenuChoice,
        path: PathBuf,
    ) {
        match choice {
            TerminalPathMenuChoice::OpenInOperon => {
                self.open_terminal_target(TerminalTargetKind::Path {
                    path: path.display().to_string(),
                    line: None,
                });
            }
            TerminalPathMenuChoice::OpenWithDefaultApp => {
                self.open_terminal_target_external(TerminalTargetKind::Path {
                    path: path.display().to_string(),
                    line: None,
                });
            }
            TerminalPathMenuChoice::RevealInFinder => {
                self.request_system_action(tr("Finder で表示"), move || reveal_path(&path));
            }
            TerminalPathMenuChoice::CopyPath => {
                ctx.copy_text(path.display().to_string());
                self.notice = Some(tr("パスをコピーしました。").into());
            }
        }
    }

    /// The menu a tap or right-click on a path opens, at the pointer.
    pub(crate) fn ui_terminal_path_menu(&mut self, ui: &mut egui::Ui, session_id: Uuid) {
        let Some((owner, path)) = self.terminal_path_menu.clone() else {
            return;
        };
        if owner != session_id {
            return;
        }
        let just_opened = std::mem::take(&mut self.terminal_path_menu_just_opened);
        let palette = self.store.theme.palette();
        let kind = terminal_file_kind(&path);
        let in_project = self
            .resolve_file_in_session_project(session_id, &path)
            .is_some();
        let actions = terminal_path_actions_for(&path, in_project);
        let (type_icon, badge_label) = terminal_file_kind_badge(&path, kind);
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| path.display().to_string());
        let subtitle = self.terminal_path_subtitle(session_id, &path, self.terminal_path_menu_line);

        let screen = ui.ctx().content_rect();
        let menu_width = 276.0_f32.min((screen.width() - 2.0 * SPACE_SM).max(160.0));
        let est_height = (68.0 + actions.len() as f32 * (CONTROL_HEIGHT + 2.0) + 18.0)
            .min((screen.height() - 2.0 * SPACE_SM).max(80.0));
        let clamped_pos = self.terminal_path_menu_at.map(|at| {
            let max_x = (screen.right() - menu_width - SPACE_SM).max(screen.left() + SPACE_SM);
            let max_y = (screen.bottom() - est_height - SPACE_SM).max(screen.top() + SPACE_SM);
            egui::pos2(
                at.x.clamp(screen.left() + SPACE_SM, max_x),
                at.y.clamp(screen.top() + SPACE_SM, max_y),
            )
        });

        let mut chosen = None;
        let frame = egui::Frame::window(ui.style())
            .fill(palette.raised)
            .stroke(egui::Stroke::new(1.0_f32, palette.border_strong))
            .corner_radius(egui::CornerRadius::same(RADIUS_CARD))
            .inner_margin(egui::Margin::same(SPACE_SM as i8));
        let mut window = egui::Window::new(tr("パスの操作"))
            .id(egui::Id::unique(("terminal-path-menu", session_id)))
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .constrain_to(screen)
            .frame(frame);
        if let Some(at) = clamped_pos {
            window = window.fixed_pos(at);
        }
        let shown = window.show(ui.ctx(), |ui| {
            let inner_width = (menu_width - 2.0 * SPACE_SM).max(140.0);
            ui.set_min_width(inner_width);
            ui.set_max_width(inner_width);
            ui.spacing_mut().item_spacing.y = SPACE_XS;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_XS;
                ui.label(
                    RichText::new(type_icon)
                        .size(14.0)
                        .color(palette.accent_text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::Frame::new()
                        .fill(palette.card)
                        .stroke(egui::Stroke::new(1.0_f32, palette.border_subtle))
                        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(badge_label)
                                    .size(11.5)
                                    .strong()
                                    .color(palette.text_muted),
                            );
                        });
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&file_name)
                                    .size(13.5)
                                    .strong()
                                    .color(palette.text_strong),
                            )
                            .truncate(),
                        );
                    });
                });
            });
            ui.add(
                egui::Label::new(
                    RichText::new(&subtitle)
                        .size(11.5)
                        .color(palette.text_muted),
                )
                .truncate(),
            );
            ui.separator();

            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (idx, action) in actions.iter().copied().enumerate() {
                    if idx > 0 && action == TerminalPathAction::RevealInFinder {
                        ui.separator();
                    }
                    let is_primary = idx == 0;
                    let ink = if is_primary {
                        palette.accent_text
                    } else {
                        palette.link
                    };
                    let mut button =
                        egui::Button::new(menu_item_text(action.icon(), action.label(kind), ink))
                            .stroke(egui::Stroke::NONE)
                            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                            .min_size(egui::vec2(ui.available_width(), CONTROL_HEIGHT));
                    if is_primary {
                        button = button.fill(palette.selection.gamma_multiply(0.55));
                    }
                    let response = ui.add(button);
                    paint_button_focus(ui, &response, palette);
                    if response.clicked() {
                        chosen = Some(action);
                    }
                }
            });
        });
        let menu_rect = shown.map(|shown| shown.response.rect);
        let (escape_pressed, pressed_outside) = ui.input(|input| {
            let pressed_outside = !just_opened
                && input.pointer.primary_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|at| menu_rect.is_some_and(|rect| !rect.contains(at)));
            (input.key_pressed(egui::Key::Escape), pressed_outside)
        });
        if let Some(action) = chosen {
            self.apply_terminal_path_action(ui.ctx(), session_id, &path, action);
        }
        if terminal_path_menu_closes(chosen.is_some(), escape_pressed, pressed_outside) {
            self.clear_terminal_path_menu();
        }
    }
}

/// Opening what a session's output names.
impl OperonApp {
    /// Answer the questions the pane asked while it was drawing.
    ///
    /// Resolution is a filesystem call, so it happens here, once a frame,
    /// outside the borrow the pane holds and outside the draw path the Rust
    /// rule protects. The set is small: only the rows on screen are read, and
    /// only names the cache has never seen are asked about.
    pub(crate) fn resolve_terminal_paths(&mut self) {
        if self.resolved_paths_session.is_some()
            && self.resolved_paths_session != self.selected_session
        {
            if let Some(prev) = self.resolved_paths_session {
                if !self.resolved_paths.is_empty() {
                    self.terminal_path_caches
                        .insert(prev, std::mem::take(&mut self.resolved_paths));
                }
            }
            if let Some(current) = self.selected_session {
                if let Some(cached) = self.terminal_path_caches.get(&current) {
                    self.resolved_paths = cached.clone();
                }
            }
            self.negative_path_probed_at.clear();
            self.resolved_paths_generation += 1;
        }
        self.resolved_paths_session = self.selected_session;
        let probed_at = Instant::now();
        self.expire_terminal_path_misses(probed_at);
        if self.unresolved_paths.is_empty() {
            return;
        }
        let candidates = std::mem::take(&mut self.unresolved_paths);
        let Some((project, worktree_path)) = self
            .selected_session
            .and_then(|id| self.store.sessions.iter().find(|session| session.id == id))
            .and_then(|session| {
                let project = self.store.projects.iter().find(|candidate| {
                    candidate.id == session.project_id && candidate.has_folder()
                })?;
                Some((project.clone(), session.worktree_path.clone()))
            })
        else {
            // Nothing to resolve against. Recording the miss stops the pane
            // asking about the same names on every frame.
            for candidate in candidates {
                self.resolved_paths.insert(candidate.clone(), None);
                if self.negative_path_probed_at.len() >= MAX_CACHED_TERMINAL_ROW_GALLEYS {
                    self.negative_path_probed_at.clear();
                }
                self.negative_path_probed_at
                    .insert(candidate.clone(), probed_at);
                if let Some(session_id) = self.selected_session {
                    self.terminal_path_caches
                        .entry(session_id)
                        .or_default()
                        .insert(candidate, None);
                }
                self.resolved_paths_generation += 1;
            }
            return;
        };
        let mut scan_needed = false;
        for candidate in candidates {
            let scan =
                self.terminal_session_scan(project.id, &project.path, worktree_path.as_deref());
            let scan_missing = scan.is_none();
            let resolved = resolve_terminal_path_with_scan(
                worktree_path.as_deref(),
                &project.path,
                scan,
                &candidate,
            );
            scan_needed |= resolved.is_none() && scan_missing && !candidate.contains('/');
            if resolved.is_some() {
                self.negative_path_probed_at.remove(&candidate);
            } else {
                if self.negative_path_probed_at.len() >= MAX_CACHED_TERMINAL_ROW_GALLEYS {
                    self.negative_path_probed_at.clear();
                }
                self.negative_path_probed_at
                    .insert(candidate.clone(), probed_at);
            }
            self.resolved_paths
                .insert(candidate.clone(), resolved.clone());
            if let Some(session_id) = self.selected_session {
                self.terminal_path_caches
                    .entry(session_id)
                    .or_default()
                    .insert(candidate, resolved);
            }
            self.resolved_paths_generation += 1;
        }
        // A bare name can only mean a file once the folder has been read; when
        // it lands, `forget_terminal_path_misses` lets the name be asked again.
        if scan_needed {
            self.request_terminal_session_scan(&project, worktree_path.as_deref());
        }
    }

    /// Switch to the Files tab of a project and open a document, optionally jumping to a specific line.
    pub(crate) fn navigate_to_file(
        &mut self,
        project: &Project,
        root: PathBuf,
        path: PathBuf,
        line: Option<usize>,
    ) {
        self.editor_focus_line = line;
        self.editor_jump_line = if self.page == Page::Sessions {
            None
        } else {
            line
        };
        self.open_document_at(project, root, path);
        if line.is_some() {
            self.editor_view = EditorView::Edit;
            if let Some(id) = &self.active_document {
                self.workspace_editor_views
                    .insert(id.clone(), EditorView::Edit);
            }
        }
        if self.page == Page::Sessions {
            if let Some(id) = &self.active_document {
                self.workspace_editor_jumps.remove(id);
                if let Some(line) = line {
                    self.workspace_editor_jumps.insert(id.clone(), line);
                }
            }
        }
        if self.page != Page::Sessions {
            self.page = Page::Project;
        }
        self.selected_project = Some(project.id);
        self.project_tab = ProjectTab::Files;
    }

    /// Resolve a terminal path against the active session's worktree or project root,
    /// Resolve a path found in terminal output to an existing canonical file on disk,
    /// respecting session worktree, project root, and home/tilde expansion while
    /// preventing directory traversal attempts (`..`). Caches the resolution.
    pub(crate) fn resolve_session_terminal_file(&mut self, path: &str) -> Option<PathBuf> {
        // A path that climbs out of the root is refused before it is looked
        // up, and says so: a click that does nothing reads as a broken link,
        // not as a boundary.
        if path.starts_with("..") || path.contains("/../") {
            self.notice = Some(tf!("{p0} はこのプロジェクトの外にあります。", p0 = path));
            return None;
        }
        let (project, worktree) = match self
            .selected_session
            .and_then(|id| self.store.sessions.iter().find(|session| session.id == id))
            .and_then(|session| {
                let project = self
                    .store
                    .projects
                    .iter()
                    .find(|candidate| candidate.id == session.project_id && candidate.has_folder())
                    .cloned()?;
                Some((project, session.worktree_path.clone()))
            }) {
            Some(pair) => pair,
            None => {
                self.notice = Some(tr("このセッションのプロジェクトが見つかりません。").into());
                return None;
            }
        };

        if self.resolved_paths_session.is_some()
            && self.resolved_paths_session != self.selected_session
        {
            if let Some(prev) = self.resolved_paths_session {
                if !self.resolved_paths.is_empty() {
                    self.terminal_path_caches
                        .insert(prev, std::mem::take(&mut self.resolved_paths));
                }
            }
            if let Some(current) = self.selected_session {
                if let Some(cached) = self.terminal_path_caches.get(&current) {
                    self.resolved_paths = cached.clone();
                }
            }
            self.negative_path_probed_at.clear();
            self.resolved_paths_generation += 1;
        }
        self.resolved_paths_session = self.selected_session;

        let resolved = match self.resolved_paths.get(path).cloned().flatten() {
            Some(r) => {
                if r.is_file() {
                    Some(r)
                } else {
                    let fresh = resolve_terminal_path_with_scan(
                        worktree.as_deref(),
                        &project.path,
                        self.terminal_session_scan(project.id, &project.path, worktree.as_deref()),
                        path,
                    );
                    if fresh.is_some() {
                        self.negative_path_probed_at.remove(path);
                        self.resolved_paths.insert(path.to_owned(), fresh.clone());
                        if let Some(session_id) = self.selected_session {
                            self.terminal_path_caches
                                .entry(session_id)
                                .or_default()
                                .insert(path.to_owned(), fresh.clone());
                        }
                        self.resolved_paths_generation += 1;
                        fresh
                    } else {
                        Some(r)
                    }
                }
            }
            None => {
                let fresh = resolve_terminal_path_with_scan(
                    worktree.as_deref(),
                    &project.path,
                    self.terminal_session_scan(project.id, &project.path, worktree.as_deref()),
                    path,
                );
                if fresh.is_some() {
                    self.negative_path_probed_at.remove(path);
                    self.resolved_paths.insert(path.to_owned(), fresh.clone());
                    if let Some(session_id) = self.selected_session {
                        self.terminal_path_caches
                            .entry(session_id)
                            .or_default()
                            .insert(path.to_owned(), fresh.clone());
                    }
                    self.resolved_paths_generation += 1;
                }
                fresh
            }
        };

        let Some(resolved) = resolved else {
            self.notice = Some(tf!("ファイルが見つかりません: {p0}", p0 = path));
            return None;
        };

        Some(resolved)
    }

    /// Resolve a path found in terminal output against the active session's worktree or project root,
    /// ensuring it exists and is contained within the project or worktree boundary.
    pub(crate) fn resolve_session_terminal_path(
        &mut self,
        path: &str,
    ) -> Option<(Project, PathBuf, PathBuf, PathBuf)> {
        let (project, worktree) = match self
            .selected_session
            .and_then(|id| self.store.sessions.iter().find(|session| session.id == id))
            .and_then(|session| {
                let project = self
                    .store
                    .projects
                    .iter()
                    .find(|candidate| candidate.id == session.project_id && candidate.has_folder())
                    .cloned()?;
                Some((project, session.worktree_path.clone()))
            }) {
            Some(pair) => pair,
            None => {
                self.notice = Some(tr("このセッションのプロジェクトが見つかりません。").into());
                return None;
            }
        };

        let resolved = self.resolve_session_terminal_file(path)?;

        let Some((root, relative)) =
            document_root_for(&resolved, &project.path, worktree.as_deref())
        else {
            self.notice = Some(tf!(
                "{p0} はこのプロジェクトの外にあります。",
                p0 = resolved.display()
            ));
            return None;
        };

        Some((project, root, relative, resolved))
    }

    /// Open a target inside Operon: ⌘- or ⌥-click, or the path menu's 「Operon で開く」.
    /// A URL still goes to the browser.
    pub(crate) fn open_terminal_target(&mut self, kind: TerminalTargetKind) {
        match kind {
            TerminalTargetKind::Url(url) => {
                self.request_system_action(tr("ブラウザで開く"), move || open_url(&url));
            }
            TerminalTargetKind::Path { path, line } => {
                if let Some((project, root, relative, _resolved)) =
                    self.resolve_session_terminal_path(&path)
                {
                    self.navigate_to_file(&project, root, relative, line);
                }
            }
        }
    }

    /// Launch an openable terminal target externally (via macOS `open <path>` or default browser).
    #[cfg(test)]
    pub(crate) fn open_terminal_target_external(&mut self, kind: TerminalTargetKind) {
        match kind {
            TerminalTargetKind::Url(url) => {
                self.request_system_action(tr("ブラウザで開く"), move || open_url(&url));
            }
            TerminalTargetKind::Path { path, .. } => {
                if let Some(resolved) = self.resolve_session_terminal_file(&path) {
                    self.notice = None;
                    self.request_system_action(tr("ファイルを開く"), move || {
                        open_path(&resolved)
                    });
                }
            }
        }
    }
}
