//! Opening a path named in terminal output (change 293): which file a bare name
//! means, and the right-click menu that offers where to open it.
//!
//! ⌘- and ⌥-click open a path inside Operon; everywhere else a file can go is
//! one item in this menu, so a gesture has one meaning and the rest are named.

use crate::*;

/// What a row of the terminal path menu does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TerminalPathMenuChoice {
    OpenInOperon,
    OpenWithDefaultApp,
    RevealInFinder,
    CopyPath,
}

/// The menu's rows, in the order they are drawn. Drawing and tests read this
/// one list, so the two cannot disagree about what the menu offers.
pub(crate) const TERMINAL_PATH_MENU: [TerminalPathMenuChoice; 4] = [
    TerminalPathMenuChoice::OpenInOperon,
    TerminalPathMenuChoice::OpenWithDefaultApp,
    TerminalPathMenuChoice::RevealInFinder,
    TerminalPathMenuChoice::CopyPath,
];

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

    /// A secondary click on a target: a path that resolves gets the menu,
    /// placed at `pointer`. A URL gets nothing new.
    pub(crate) fn open_terminal_path_menu(
        &mut self,
        session_id: Uuid,
        kind: &TerminalTargetKind,
        pointer: Option<egui::Pos2>,
    ) {
        let TerminalTargetKind::Path { path, .. } = kind else {
            return;
        };
        if let Some(resolved) = self.resolve_session_terminal_file(path) {
            self.terminal_path_menu = Some((session_id, resolved));
            self.terminal_path_menu_at = pointer;
        }
    }

    /// Do what a row of the path menu says with `path`.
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

    /// The menu a right-click on a path opens, at the pointer.
    pub(crate) fn ui_terminal_path_menu(&mut self, ui: &mut egui::Ui, session_id: Uuid) {
        let Some((owner, path)) = self.terminal_path_menu.clone() else {
            return;
        };
        if owner != session_id {
            return;
        }
        let muted = self.store.theme.palette().text_muted;
        let mut chosen = None;
        let mut window = egui::Window::new(tr("パスの操作"))
            .collapsible(false)
            .resizable(false)
            .title_bar(false);
        if let Some(at) = self.terminal_path_menu_at {
            window = window.fixed_pos(at);
        }
        let shown = window.show(ui.ctx(), |ui| {
            ui.label(
                RichText::new(path.display().to_string())
                    .size(12.0)
                    .color(muted),
            );
            for choice in TERMINAL_PATH_MENU {
                if ui.button(choice.label()).clicked() {
                    chosen = Some(choice);
                }
            }
        });
        let menu_rect = shown.map(|shown| shown.response.rect);
        let (escape_pressed, pressed_outside) = ui.input(|input| {
            let pressed_outside = input.pointer.primary_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|at| menu_rect.is_some_and(|rect| !rect.contains(at)));
            (input.key_pressed(egui::Key::Escape), pressed_outside)
        });
        if let Some(choice) = chosen {
            self.apply_terminal_path_menu_choice(ui.ctx(), choice, path);
        }
        if terminal_path_menu_closes(chosen.is_some(), escape_pressed, pressed_outside) {
            self.terminal_path_menu = None;
            self.terminal_path_menu_at = None;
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
