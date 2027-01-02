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
    OpenInOperonBrowser,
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
            Self::OpenInOperonBrowser => ICON_BROWSER,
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
            Self::OpenInOperonBrowser => tr("Operon ブラウザで開く"),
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

/// Actions offered for terminal URL links (`http://`, `https://`, etc.).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TerminalUrlAction {
    OpenInOperonBrowser,
    OpenInDefaultBrowser,
    CopyUrl,
}

pub(crate) const TERMINAL_URL_ACTIONS: [TerminalUrlAction; 3] = [
    TerminalUrlAction::OpenInOperonBrowser,
    TerminalUrlAction::OpenInDefaultBrowser,
    TerminalUrlAction::CopyUrl,
];

impl TerminalUrlAction {
    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::OpenInOperonBrowser => ICON_BROWSER,
            Self::OpenInDefaultBrowser => ICON_WEB,
            Self::CopyUrl => ICON_COPY,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::OpenInOperonBrowser => tr("Operon ブラウザで開く"),
            Self::OpenInDefaultBrowser => tr("既定のブラウザで開く"),
            Self::CopyUrl => tr("URL をコピー"),
        }
    }
}

/// Short host/authority heading for a terminal URL menu card.
fn terminal_url_title(url: &str) -> String {
    let stripped = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    stripped
        .split(['/', '?', '#'])
        .next()
        .filter(|part| !part.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| url.to_owned())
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
            let mut list = vec![TerminalPathAction::OpenInOperonBrowser];
            if in_project {
                list.push(TerminalPathAction::PreviewInOperon);
                list.push(TerminalPathAction::OpenInOperon);
            }
            list.push(TerminalPathAction::OpenInBrowser);
            list.push(TerminalPathAction::OpenWithDefaultApp);
            list
        }
        TerminalFileKind::Video => {
            let mut list = Vec::new();
            if in_project {
                list.push(TerminalPathAction::PreviewInOperon);
            }
            list.push(TerminalPathAction::PlayVideo);
            list
        }
        TerminalFileKind::Audio => {
            let mut list = Vec::new();
            if in_project {
                list.push(TerminalPathAction::PreviewInOperon);
            }
            list.push(TerminalPathAction::PlayAudio);
            list
        }
        TerminalFileKind::Image => {
            if is_image(path) && in_project {
                vec![
                    TerminalPathAction::PreviewInOperon,
                    TerminalPathAction::OpenWithDefaultApp,
                ]
            } else {
                let mut list = Vec::new();
                if in_project && ext == "svg" {
                    list.push(TerminalPathAction::PreviewInOperon);
                    list.push(TerminalPathAction::OpenInOperon);
                }
                list.push(TerminalPathAction::OpenWithDefaultApp);
                list
            }
        }
        TerminalFileKind::PdfOrDocument => {
            let mut list = Vec::new();
            if in_project && is_pdf(path) {
                list.push(TerminalPathAction::PreviewInOperon);
            }
            list.push(TerminalPathAction::OpenWithDefaultApp);
            list
        }
        TerminalFileKind::Other => {
            let mut list = Vec::new();
            if in_project && is_archive(path) {
                list.push(TerminalPathAction::PreviewInOperon);
            }
            list.push(TerminalPathAction::OpenWithDefaultApp);
            list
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

/// Resolve a terminal output path against `worktree`, live `cwd`, optional
/// `project_root`, and an optional unique-filename scan.
pub(crate) fn resolve_terminal_path_with_cwd_and_scan(
    worktree: Option<&Path>,
    cwd: Option<&Path>,
    project_root: Option<&Path>,
    scan: Option<&FileScanSnapshot>,
    path: &str,
) -> Option<PathBuf> {
    if let Some(resolved) =
        resolve_terminal_session_path_with_cwd(worktree, cwd, project_root, path)
    {
        return Some(resolved);
    }
    if path.contains('/') {
        return None;
    }
    let relative = unique_scanned_file(scan?, path)?;
    let root = worktree.or(project_root)?;
    let root = root.canonicalize().ok()?;
    root.join(relative)
        .canonicalize()
        .ok()
        .filter(|candidate| candidate.starts_with(&root) && candidate.is_file())
}

impl OperonApp {
    /// Live working directory known for `session_id`: `PaneFacts::cwd`,
    /// falling back to `native_session_cwd`, then `worktree_path`.
    pub(crate) fn session_cwd_for(&self, session_id: Uuid) -> Option<PathBuf> {
        let session = self.store.sessions.iter().find(|s| s.id == session_id);
        self.pane_facts
            .get(&session_id)
            .and_then(|facts| facts.cwd.clone())
            .or_else(|| session.and_then(|s| s.native_session_cwd.clone()))
            .or_else(|| session.and_then(|s| s.worktree_path.clone()))
    }

    /// Invalidate cached negative path misses for `session_id` (e.g. when `cwd` changes).
    pub(crate) fn invalidate_terminal_path_misses_for(&mut self, session_id: Uuid) {
        if let Some(cache) = self.terminal_path_caches.get_mut(&session_id) {
            cache.retain(|_, resolved| resolved.is_some());
        }
        self.pane_negative_path_probed_at
            .retain(|(sid, _), _| *sid != session_id);
        if self.resolved_paths_session == Some(session_id)
            || self.selected_session == Some(session_id)
        {
            self.resolved_paths.retain(|_, resolved| resolved.is_some());
            self.negative_path_probed_at.clear();
            self.resolved_paths_generation += 1;
        }
    }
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
        self.pane_negative_path_probed_at.clear();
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
        let pane_probed = &mut self.pane_negative_path_probed_at;
        let selected_sid = self.resolved_paths_session;
        let keep = |path: &String, resolved: &mut Option<PathBuf>| {
            let kept = resolved.is_some()
                || probed.get(path).is_some_and(|probed_at| {
                    now.saturating_duration_since(*probed_at) < TERMINAL_NEGATIVE_PATH_TTL
                });
            if !kept {
                if let Some(sid) = selected_sid {
                    pane_probed.remove(&(sid, path.clone()));
                }
            }
            kept
        };
        let before = self.resolved_paths.len();
        self.resolved_paths.retain(keep);
        if let Some(cache) = self
            .resolved_paths_session
            .and_then(|session| self.terminal_path_caches.get_mut(&session))
        {
            cache.retain(|path, resolved| {
                resolved.is_some()
                    || probed.get(path).is_some_and(|probed_at| {
                        now.saturating_duration_since(*probed_at) < TERMINAL_NEGATIVE_PATH_TTL
                    })
            });
        }
        if self.resolved_paths.len() != before {
            self.resolved_paths_generation += 1;
        }
        self.negative_path_probed_at.retain(|_, probed_at| {
            now.saturating_duration_since(*probed_at) < TERMINAL_NEGATIVE_PATH_TTL
        });
        for (&sid, cache) in self.terminal_path_caches.iter_mut() {
            if Some(sid) == selected_sid {
                continue;
            }
            cache.retain(|path, resolved| {
                resolved.is_some()
                    || self
                        .pane_negative_path_probed_at
                        .get(&(sid, path.clone()))
                        .is_some_and(|probed_at| {
                            now.saturating_duration_since(*probed_at) < TERMINAL_NEGATIVE_PATH_TTL
                        })
            });
        }
        self.pane_negative_path_probed_at.retain(|_, probed_at| {
            now.saturating_duration_since(*probed_at) < TERMINAL_NEGATIVE_PATH_TTL
        });
    }

    /// A primary click on an openable target. ⌘ and ⌥ both open it by file type
    /// (for `selected_session`); a plain click opens nothing, because the pane owns typing.
    #[cfg(test)]
    pub(crate) fn open_clicked_terminal_target(
        &mut self,
        modifiers: &egui::Modifiers,
        kind: TerminalTargetKind,
    ) {
        if let Some(session_id) = self.selected_session {
            self.open_clicked_terminal_target_for(session_id, modifiers, kind);
        } else if super::screens::is_terminal_open_modifier(modifiers) {
            self.open_terminal_target(kind);
        }
    }

    /// A primary click with open modifier (`⌘` / `⌥`) for a specific pane `session_id`,
    /// dispatching URLs to the browser and resolved paths by `TerminalFileKind`.
    pub(crate) fn open_clicked_terminal_target_for(
        &mut self,
        session_id: Uuid,
        modifiers: &egui::Modifiers,
        kind: TerminalTargetKind,
    ) {
        if !super::screens::is_terminal_open_modifier(modifiers) {
            return;
        }
        match kind {
            TerminalTargetKind::Url(url) => {
                self.request_system_action_for_path(tr("ブラウザで開く"), None, move || {
                    open_url(&url)
                });
            }
            TerminalTargetKind::Path { path, line } => {
                self.dispatch_terminal_path_by_type(session_id, &path, line);
            }
        }
    }

    /// Dispatch a clicked terminal path for `session_id` according to its `TerminalFileKind`.
    pub(crate) fn dispatch_terminal_path_by_type(
        &mut self,
        session_id: Uuid,
        path: &str,
        line: Option<usize>,
    ) {
        let Some(resolved) = self.resolve_session_terminal_file_for(session_id, path) else {
            return;
        };
        let kind = terminal_file_kind(&resolved);
        let in_project = self.resolve_file_in_session_project(session_id, &resolved);
        match kind {
            TerminalFileKind::Html => {
                let owned = resolved.clone();
                self.request_system_action_for_path(
                    tr("ブラウザで開く"),
                    Some(resolved),
                    move || open_html_in_browser(&owned),
                );
            }
            TerminalFileKind::Video => {
                let owned = resolved.clone();
                self.request_system_action_for_path(
                    tr("動画ソフトで再生"),
                    Some(resolved),
                    move || open_path_or_reveal(&owned),
                );
            }
            TerminalFileKind::Audio => {
                let owned = resolved.clone();
                self.request_system_action_for_path(
                    tr("オーディオプレーヤーで再生"),
                    Some(resolved),
                    move || open_path_or_reveal(&owned),
                );
            }
            TerminalFileKind::PdfOrDocument | TerminalFileKind::Other => {
                let owned = resolved.clone();
                self.request_system_action_for_path(
                    tr("既定のアプリで開く"),
                    Some(resolved),
                    move || open_path_or_reveal(&owned),
                );
            }
            TerminalFileKind::CodeOrText | TerminalFileKind::Markdown => {
                if let Some((project, root, relative)) = in_project {
                    self.navigate_to_file(&project, root, relative, line);
                } else {
                    let owned = resolved.clone();
                    self.request_system_action_for_path(
                        tr("既定のアプリで開く"),
                        Some(resolved),
                        move || open_path_or_reveal(&owned),
                    );
                }
            }
            TerminalFileKind::Image => {
                if let Some((project, root, relative)) = in_project.filter(|_| is_image(&resolved))
                {
                    self.navigate_to_file(&project, root, relative, line);
                } else {
                    let owned = resolved.clone();
                    self.request_system_action_for_path(
                        tr("既定のアプリで開く"),
                        Some(resolved),
                        move || open_path_or_reveal(&owned),
                    );
                }
            }
        }
    }

    pub(crate) fn terminal_link_menu_open(&self) -> bool {
        self.terminal_path_menu.is_some() || self.terminal_url_menu.is_some()
    }

    pub(crate) fn clear_terminal_path_menu(&mut self) {
        self.terminal_path_menu = None;
        self.terminal_url_menu = None;
        self.terminal_path_menu_at = None;
        self.terminal_path_menu_line = None;
        self.terminal_path_menu_just_opened = false;
    }

    /// A secondary or plain single click on a link target: a path that resolves
    /// opens the file action menu and an allowed `http://`/`https://` URL opens
    /// the URL action menu, both placed at `pointer`.
    pub(crate) fn open_terminal_path_menu(
        &mut self,
        session_id: Uuid,
        kind: &TerminalTargetKind,
        pointer: Option<egui::Pos2>,
    ) {
        match kind {
            TerminalTargetKind::Path { path, line } => {
                if let Some(resolved) = self.resolve_session_terminal_file_for(session_id, path) {
                    self.terminal_url_menu = None;
                    self.terminal_path_menu = Some((session_id, resolved));
                    self.terminal_path_menu_at = pointer;
                    self.terminal_path_menu_line = *line;
                    self.terminal_path_menu_just_opened = true;
                }
            }
            TerminalTargetKind::Url(url) => {
                let trimmed = url.trim();
                if !sys::is_allowed_external_url(trimmed) {
                    return;
                }
                self.terminal_path_menu = None;
                self.terminal_path_menu_line = None;
                self.terminal_url_menu = Some((session_id, trimmed.to_owned()));
                self.terminal_path_menu_at = pointer;
                self.terminal_path_menu_just_opened = true;
            }
        }
    }

    pub(crate) fn resolve_file_in_session_project(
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

    /// Execute an action from a terminal URL menu.
    pub(crate) fn apply_terminal_url_action(
        &mut self,
        ctx: &egui::Context,
        session_id: Uuid,
        url: &str,
        action: TerminalUrlAction,
    ) {
        match action {
            TerminalUrlAction::OpenInOperonBrowser => {
                let project = self
                    .workspace_tab_project(&WorkspaceTab::Session(session_id))
                    .filter(|id| !id.is_nil() && self.store.projects.iter().any(|p| p.id == *id));
                if project.or_else(|| self.browser_project()).is_some() {
                    self.open_url_in_operon_browser(project, url);
                } else {
                    self.open_url_in_browser_hub(url, None, None, Some(session_id), false, false);
                }
            }
            TerminalUrlAction::OpenInDefaultBrowser => {
                let owned = url.to_owned();
                self.request_system_action_for_path(tr("ブラウザで開く"), None, move || {
                    open_url(&owned)
                });
            }
            TerminalUrlAction::CopyUrl => {
                ctx.copy_text(url.to_owned());
                self.notice_briefly(tr("URL をコピーしました。"));
            }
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
            TerminalPathAction::OpenInOperonBrowser => {
                let project = self.workspace_tab_project(&WorkspaceTab::Session(session_id));
                self.open_local_html_in_operon_browser(project, path);
            }
            TerminalPathAction::OpenInBrowser => {
                let owned = path.to_path_buf();
                self.request_system_action_for_path(
                    tr("ブラウザで開く"),
                    Some(owned.clone()),
                    move || open_html_in_browser(&owned),
                );
            }
            TerminalPathAction::PlayVideo => {
                let owned = path.to_path_buf();
                self.request_system_action_for_path(
                    tr("動画ソフトで再生"),
                    Some(owned.clone()),
                    move || open_path_or_reveal(&owned),
                );
            }
            TerminalPathAction::PlayAudio => {
                let owned = path.to_path_buf();
                self.request_system_action_for_path(
                    tr("オーディオプレーヤーで再生"),
                    Some(owned.clone()),
                    move || open_path_or_reveal(&owned),
                );
            }
            TerminalPathAction::OpenWithDefaultApp => {
                let owned = path.to_path_buf();
                self.request_system_action_for_path(
                    tr("既定のアプリで開く"),
                    Some(owned.clone()),
                    move || open_path_or_reveal(&owned),
                );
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
                self.request_system_action_for_path(
                    tr("Finder で表示"),
                    Some(owned.clone()),
                    move || reveal_path(&owned),
                );
            }
            TerminalPathAction::CopyPath => {
                ctx.copy_text(path.display().to_string());
                self.notice_briefly(tr("パスをコピーしました。"));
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
                self.notice_briefly(tr("パスをコピーしました。"));
            }
        }
    }

    /// The menu a tap or right-click on a path or URL opens, at the pointer.
    pub(crate) fn ui_terminal_path_menu(&mut self, ui: &mut egui::Ui, session_id: Uuid) {
        let Some((owner, path)) = self.terminal_path_menu.clone() else {
            self.ui_terminal_url_menu(ui, session_id);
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
            .stroke(egui::Stroke::new(1.0_f32, palette.border))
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

    fn ui_terminal_url_menu(&mut self, ui: &mut egui::Ui, session_id: Uuid) {
        let Some((owner, url)) = self.terminal_url_menu.clone() else {
            return;
        };
        if owner != session_id {
            return;
        }
        let just_opened = std::mem::take(&mut self.terminal_path_menu_just_opened);
        let palette = self.store.theme.palette();
        let title = terminal_url_title(&url);

        let screen = ui.ctx().content_rect();
        let menu_width = 276.0_f32.min((screen.width() - 2.0 * SPACE_SM).max(160.0));
        let est_height = (68.0 + TERMINAL_URL_ACTIONS.len() as f32 * (CONTROL_HEIGHT + 2.0) + 18.0)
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
            .stroke(egui::Stroke::new(1.0_f32, palette.border))
            .corner_radius(egui::CornerRadius::same(RADIUS_CARD))
            .inner_margin(egui::Margin::same(SPACE_SM as i8));
        let mut window = egui::Window::new(tr("URL の操作"))
            .id(egui::Id::unique(("terminal-url-menu", session_id)))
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
                    RichText::new(ICON_WEB)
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
                                RichText::new("URL")
                                    .size(11.5)
                                    .strong()
                                    .color(palette.text_muted),
                            );
                        });
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&title)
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
                egui::Label::new(RichText::new(&url).size(11.5).color(palette.text_muted))
                    .truncate(),
            );
            ui.separator();

            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (idx, action) in TERMINAL_URL_ACTIONS.iter().copied().enumerate() {
                    if idx > 0 && action == TerminalUrlAction::CopyUrl {
                        ui.separator();
                    }
                    let is_primary = idx == 0;
                    let ink = if is_primary {
                        palette.accent_text
                    } else {
                        palette.link
                    };
                    let mut button =
                        egui::Button::new(menu_item_text(action.icon(), action.label(), ink))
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
            self.apply_terminal_url_action(ui.ctx(), session_id, &url, action);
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
                if let Some(cached) = self.terminal_path_caches.remove(&current) {
                    self.resolved_paths = cached;
                }
            }
            self.negative_path_probed_at.clear();
            self.resolved_paths_generation += 1;
        }
        self.resolved_paths_session = self.selected_session;
        let probed_at = Instant::now();
        self.expire_terminal_path_misses(probed_at);
        if self.unresolved_paths.is_empty() && self.unresolved_pane_paths.is_empty() {
            return;
        }
        let legacy_candidates = std::mem::take(&mut self.unresolved_paths);
        let pane_candidates = std::mem::take(&mut self.unresolved_pane_paths);
        let mut queue: Vec<(Uuid, String)> = Vec::new();
        let mut seen: HashSet<(Uuid, String)> = HashSet::new();
        if let Some(session_id) = self.selected_session {
            for candidate in legacy_candidates {
                let key = (session_id, candidate.clone());
                if seen.insert(key) {
                    queue.push((session_id, candidate));
                }
            }
        }
        for (session_id, candidate) in pane_candidates {
            let key = (session_id, candidate.clone());
            if seen.insert(key) {
                queue.push((session_id, candidate));
            }
        }
        if queue.is_empty() {
            return;
        }

        let mut scans_to_request: Vec<(Project, Option<PathBuf>)> = Vec::new();
        for (session_id, candidate) in queue {
            let session_info = self
                .store
                .sessions
                .iter()
                .find(|session| session.id == session_id)
                .map(|session| (session.project_id, session.worktree_path.clone()));
            let Some((project_id, worktree_path)) = session_info else {
                continue;
            };
            let project = self
                .store
                .projects
                .iter()
                .find(|candidate| candidate.id == project_id && candidate.has_folder())
                .cloned();
            let cwd = self.session_cwd_for(session_id);
            let scan = project.as_ref().and_then(|proj| {
                self.terminal_session_scan(proj.id, &proj.path, worktree_path.as_deref())
            });
            let scan_missing = project.is_some() && scan.is_none();
            let resolved = resolve_terminal_path_with_cwd_and_scan(
                worktree_path.as_deref(),
                cwd.as_deref(),
                project.as_ref().map(|proj| proj.path.as_path()),
                scan,
                &candidate,
            );
            if resolved.is_none() && scan_missing && !candidate.contains('/') {
                if let Some(proj) = project {
                    if !scans_to_request
                        .iter()
                        .any(|(existing, wt)| existing.id == proj.id && wt == &worktree_path)
                    {
                        scans_to_request.push((proj, worktree_path.clone()));
                    }
                }
            }
            if resolved.is_some() {
                self.pane_negative_path_probed_at
                    .remove(&(session_id, candidate.clone()));
                if self.selected_session == Some(session_id) {
                    self.negative_path_probed_at.remove(&candidate);
                }
            } else {
                if self.pane_negative_path_probed_at.len() >= MAX_CACHED_TERMINAL_ROW_GALLEYS * 4 {
                    self.pane_negative_path_probed_at.clear();
                }
                self.pane_negative_path_probed_at
                    .insert((session_id, candidate.clone()), probed_at);
                if self.selected_session == Some(session_id) {
                    if self.negative_path_probed_at.len() >= MAX_CACHED_TERMINAL_ROW_GALLEYS {
                        self.negative_path_probed_at.clear();
                    }
                    self.negative_path_probed_at
                        .insert(candidate.clone(), probed_at);
                }
            }
            let session_cache = self.terminal_path_caches.entry(session_id).or_default();
            const MAX_RESOLVED_PATHS_PER_SESSION: usize = 2_048;
            if session_cache.len() >= MAX_RESOLVED_PATHS_PER_SESSION
                && !session_cache.contains_key(&candidate)
            {
                if let Some(evict) = session_cache.keys().next().cloned() {
                    session_cache.remove(&evict);
                }
            }
            session_cache.insert(candidate.clone(), resolved.clone());
            if self.selected_session == Some(session_id) {
                if self.resolved_paths.len() >= MAX_RESOLVED_PATHS_PER_SESSION
                    && !self.resolved_paths.contains_key(&candidate)
                {
                    if let Some(evict) = self.resolved_paths.keys().next().cloned() {
                        self.resolved_paths.remove(&evict);
                    }
                }
                self.resolved_paths.insert(candidate, resolved);
                self.resolved_paths_generation += 1;
            }
        }
        // A bare name can only mean a file once the folder has been read; when
        // it lands, `forget_terminal_path_misses` lets the name be asked again.
        for (project, worktree_path) in scans_to_request {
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

    /// Resolve a path found in terminal output for `session_id` to an existing
    /// canonical file on disk, respecting session worktree, live `cwd`, project
    /// root, and home/tilde expansion while blocking `..` escapes outside the
    /// session boundary. Caches the resolution per session.
    pub(crate) fn resolve_session_terminal_file_for(
        &mut self,
        session_id: Uuid,
        path: &str,
    ) -> Option<PathBuf> {
        let Some(session) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .cloned()
        else {
            self.notice_failed(tr("このセッションのプロジェクトが見つかりません。"));
            return None;
        };

        let worktree = session.worktree_path.clone();
        let cwd = self.session_cwd_for(session_id);
        let project = self
            .store
            .projects
            .iter()
            .find(|candidate| candidate.id == session.project_id && candidate.has_folder())
            .cloned();
        let project_root = project.as_ref().map(|p| p.path.as_path());
        let clean = strip_file_url_prefix(path);
        let clean_str = clean.as_ref();
        let is_abs_or_tilde =
            clean_str.starts_with('/') || clean_str.starts_with("~/") || clean_str == "~";
        if project.is_none() && cwd.is_none() && !is_abs_or_tilde {
            self.notice_failed(tr("このセッションのプロジェクトが見つかりません。"));
            return None;
        }

        if self.selected_session == Some(session_id)
            && self.resolved_paths_session.is_some()
            && self.resolved_paths_session != self.selected_session
        {
            if let Some(prev) = self.resolved_paths_session {
                if !self.resolved_paths.is_empty() {
                    self.terminal_path_caches
                        .insert(prev, std::mem::take(&mut self.resolved_paths));
                }
            }
            if let Some(current) = self.selected_session {
                if let Some(cached) = self.terminal_path_caches.remove(&current) {
                    self.resolved_paths = cached;
                }
            }
            self.negative_path_probed_at.clear();
            self.resolved_paths_generation += 1;
        }
        if self.selected_session == Some(session_id) {
            self.resolved_paths_session = self.selected_session;
        }

        let is_dotdot = clean_str.starts_with("..") || clean_str.contains("/../");
        let boundary_roots: Vec<PathBuf> = if project_root.is_some() || worktree.is_some() {
            [worktree.as_deref(), project_root]
                .into_iter()
                .flatten()
                .map(|r| r.canonicalize().unwrap_or_else(|_| r.to_path_buf()))
                .collect()
        } else {
            cwd.as_deref()
                .into_iter()
                .map(|r| r.canonicalize().unwrap_or_else(|_| r.to_path_buf()))
                .collect()
        };

        let cached = if self.resolved_paths_session == Some(session_id) {
            self.resolved_paths.get(path).cloned().flatten()
        } else {
            self.terminal_path_caches
                .get(&session_id)
                .and_then(|cache| cache.get(path))
                .cloned()
                .flatten()
        };
        if let Some(ref hit) = cached {
            if is_dotdot && !boundary_roots.iter().any(|root| hit.starts_with(root)) {
                self.notice = Some(tf!("{p0} はこのプロジェクトの外にあります。", p0 = path));
                return None;
            }
        }

        let scan = project
            .as_ref()
            .and_then(|proj| self.terminal_session_scan(proj.id, &proj.path, worktree.as_deref()));
        let resolved = match cached {
            Some(r) if r.is_file() => Some(r),
            _ => {
                let fresh = resolve_terminal_path_with_cwd_and_scan(
                    worktree.as_deref(),
                    cwd.as_deref(),
                    project_root,
                    scan,
                    path,
                );
                if fresh.is_some() {
                    self.pane_negative_path_probed_at
                        .remove(&(session_id, path.to_owned()));
                    self.terminal_path_caches
                        .entry(session_id)
                        .or_default()
                        .insert(path.to_owned(), fresh.clone());
                    if self.selected_session == Some(session_id) {
                        self.negative_path_probed_at.remove(path);
                        self.resolved_paths.insert(path.to_owned(), fresh.clone());
                        self.resolved_paths_generation += 1;
                    }
                }
                fresh
            }
        };

        let Some(resolved) = resolved else {
            if is_dotdot {
                self.notice = Some(tf!("{p0} はこのプロジェクトの外にあります。", p0 = path));
            } else {
                self.notice_failed(tf!("ファイルが見つかりません: {p0}", p0 = path));
            }
            return None;
        };

        Some(resolved)
    }

    /// Resolve a path found in terminal output for `selected_session` to an existing
    /// canonical file on disk.
    #[cfg(test)]
    pub(crate) fn resolve_session_terminal_file(&mut self, path: &str) -> Option<PathBuf> {
        let Some(session_id) = self.selected_session else {
            self.notice_failed(tr("このセッションのプロジェクトが見つかりません。"));
            return None;
        };
        self.resolve_session_terminal_file_for(session_id, path)
    }

    /// Resolve a path found in terminal output against the active session's worktree or project root,
    /// ensuring it exists and is contained within the project or worktree boundary.
    #[cfg(test)]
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
                self.notice_failed(tr("このセッションのプロジェクトが見つかりません。"));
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
    /// URLs open as a browser tab (`WorkspaceTab::Browser`).
    #[cfg(test)]
    pub(crate) fn open_terminal_target(&mut self, kind: TerminalTargetKind) {
        match kind {
            TerminalTargetKind::Url(url) => {
                self.open_url_in_operon_browser(None, &url);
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
                self.request_system_action_for_path(tr("ブラウザで開く"), None, move || {
                    open_url(&url)
                });
            }
            TerminalTargetKind::Path { path, .. } => {
                if let Some(resolved) = self.resolve_session_terminal_file(&path) {
                    self.notice = None;
                    let owned = resolved.clone();
                    self.request_system_action_for_path(
                        tr("ファイルを開く"),
                        Some(resolved),
                        move || open_path(&owned),
                    );
                }
            }
        }
    }
}
