//! Built-in browser orchestration (both workspace browser tabs beside sessions
//! and the dedicated Browser Hub with session outputs aggregation and 2-pane
//! comparison), local HTML/Markdown preview, and native overlay lifecycle.

use crate::terminal_paths::open_path_or_reveal;
use crate::*;
use std::collections::BTreeMap;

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

/// Runtime-only Browser Hub state kept beside `OperonApp` so `src/app.rs` stays
/// concise and persistence tracks only serializable state.
#[derive(Default)]
pub(crate) struct BrowserHubRuntime {
    pub(crate) url_needs_focus: bool,
    pub(crate) find_needs_focus: bool,
    pub(crate) split_dragging: bool,
    pub(crate) markdown_cache: MarkdownPreviewCache,
    pub(crate) scanned_outputs: HashMap<PathBuf, Vec<ScannedOutputFile>>,
    pub(crate) outputs_scanned_at: Option<Instant>,
    pub(crate) saved_state: Option<SavedBrowserState>,
    pub(crate) state_save_failed: bool,
}

impl BrowserHubRuntime {
    pub(crate) fn from_hub(hub: &BrowserHubState) -> Self {
        Self {
            saved_state: Some(hub.to_saved()),
            ..Self::default()
        }
    }
}

fn decode_file_url_path(url: &str) -> Option<PathBuf> {
    let rest = url.trim().strip_prefix("file://").or_else(|| {
        url.trim()
            .get(..7)
            .filter(|p| p.eq_ignore_ascii_case("file://"))
            .map(|_| &url.trim()[7..])
    })?;
    let path_part = rest.strip_prefix("localhost").unwrap_or(rest);
    let path_part = path_part.split(['?', '#']).next().unwrap_or(path_part);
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

fn is_html_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case("html")
                || ext.eq_ignore_ascii_case("htm")
                || ext.eq_ignore_ascii_case("xhtml")
        })
}

fn display_relative_to_root(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|rel| rel.display().to_string())
        .unwrap_or_else(|_| path.display().to_string())
}

fn file_display_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| path.display().to_string())
}

fn short_url_title(url: &str) -> String {
    let stripped = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let trimmed = stripped.trim_end_matches('/');
    if trimmed.is_empty() {
        url.to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn join_root_relative(root: &Path, relative: &str) -> PathBuf {
    let candidate = Path::new(relative);
    if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root.join(candidate)
    }
}

impl OperonApp {
    /// Whose tab row a page opens in when nothing else says: the one
    /// 「空のターミナルを開く」 uses, else the first project there is.
    pub(crate) fn browser_project(&self) -> Option<Uuid> {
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

    /// Opens a blank browser tab beside the active workspace project's sessions.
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
        crate::viewer::browser_inspector::clear_snapshot_writes(tab_id);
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

    /// Opens the dedicated Browser Hub page (`Page::Browser`).
    pub(crate) fn open_browser_hub(&mut self) {
        self.page = Page::Browser;
        self.browser_hub.ensure_non_empty();
        if self
            .browser_hub
            .focused_tab()
            .is_some_and(BrowserTab::is_blank)
        {
            self.browser_hub_rt.url_needs_focus = true;
        }
        self.ensure_visible_hub_markdown_loaded();
        self.request_browser_session_outputs_scan(false);
        self.notice = None;
    }

    /// Opens a URL inside Browser Hub (reusing an existing tab or untouched
    /// blank tab unless `force_new_tab` or `in_split` is requested).
    pub(crate) fn open_url_in_browser_hub(
        &mut self,
        raw_url: &str,
        title: Option<&str>,
        project: Option<Uuid>,
        source_session: Option<Uuid>,
        in_split: bool,
        force_new_tab: bool,
    ) {
        match self.browser_hub.open_url(
            raw_url,
            title,
            project,
            source_session,
            in_split,
            force_new_tab,
        ) {
            Ok(_) => {
                self.page = Page::Browser;
                self.request_browser_session_outputs_scan(false);
            }
            Err(err) => self.notice_failed(err),
        }
    }

    /// Opens a local file (HTML, Markdown, SVG, image, PDF) inside Browser Hub.
    pub(crate) fn open_local_file_in_browser_hub(
        &mut self,
        path: &Path,
        title: Option<&str>,
        project: Option<Uuid>,
        source_session: Option<Uuid>,
        in_split: bool,
        force_new_tab: bool,
    ) {
        let id = self.browser_hub.open_local_file(
            path,
            title,
            project,
            source_session,
            in_split,
            force_new_tab,
        );
        if is_markdown_output_path(path) {
            self.ensure_browser_hub_markdown_loaded(id, path);
        }
        self.page = Page::Browser;
        self.request_browser_session_outputs_scan(false);
    }

    /// Moves a workspace `WorkspaceTab::Browser` into Browser Hub.
    pub(crate) fn handoff_workspace_browser_tab_to_hub(&mut self, id: BrowserTabId) {
        let Some(tab) = self.browser.tabs.iter().find(|t| t.id == id).cloned() else {
            self.open_browser_hub();
            return;
        };
        let project = (!tab.project.is_nil()).then_some(tab.project);
        let title = (!tab.title.trim().is_empty()).then_some(tab.title.as_str());
        if let Some(path) = tab.local_html_path.as_deref() {
            self.open_local_file_in_browser_hub(
                path,
                title,
                project,
                tab.source_session,
                false,
                false,
            );
        } else if !tab.is_blank() {
            self.open_url_in_browser_hub(
                &tab.current_url,
                title,
                project,
                tab.source_session,
                false,
                false,
            );
        } else {
            self.open_browser_hub();
        }
    }

    /// Opens a Browser Hub tab beside the active/owning project's sessions.
    pub(crate) fn open_browser_hub_tab_beside_session(&mut self, id: BrowserTabId) {
        let Some(tab) = self.browser_hub.tab(id).cloned() else {
            return;
        };
        if tab.is_blank() {
            self.open_blank_browser_tab();
            return;
        }
        let project = (!tab.project.is_nil()).then_some(tab.project);
        if let Some(path) = tab.local_html_path.as_deref() {
            if is_markdown_output_path(path) {
                self.open_browser_hub_file_in_editor(project, path);
            } else {
                self.open_local_html_in_operon_browser(project, path);
            }
        } else {
            self.open_url_in_operon_browser(project, &tab.current_url);
        }
    }

    fn open_browser_hub_file_in_editor(&mut self, project_id: Option<Uuid>, path: &Path) {
        // Prefer an owning session worktree so edits land in the worktree copy.
        let mut matched: Option<(Project, PathBuf, PathBuf)> = None;
        for session in &self.store.sessions {
            let Some(wt) = session.worktree_path.as_ref() else {
                continue;
            };
            if let Ok(rel) = path.strip_prefix(wt) {
                if let Some(project) = self
                    .store
                    .projects
                    .iter()
                    .find(|p| p.id == session.project_id)
                    .cloned()
                {
                    matched = Some((project, wt.clone(), rel.to_path_buf()));
                    break;
                }
            }
        }
        if matched.is_none() {
            let project = project_id
                .and_then(|pid| self.store.projects.iter().find(|p| p.id == pid).cloned())
                .or_else(|| {
                    self.store
                        .projects
                        .iter()
                        .find(|p| p.has_folder() && path.starts_with(&p.path))
                        .cloned()
                });
            if let Some(project) = project {
                if project.has_folder() {
                    if let Ok(rel) = path.strip_prefix(&project.path) {
                        matched = Some((project.clone(), project.path.clone(), rel.to_path_buf()));
                    }
                }
            }
        }
        if let Some((project, root, rel)) = matched {
            self.page = Page::Sessions;
            self.session_library_open = false;
            self.open_document_at(&project, root, rel);
        } else {
            let owned = path.to_path_buf();
            self.request_system_action(tr("既定のアプリで開く"), move || {
                open_path_or_reveal(&owned)
            });
        }
    }

    pub(crate) fn close_browser_hub_tab(&mut self, id: BrowserTabId) {
        let closed = self.browser_hub.close_tab(id);
        for cid in closed {
            self.forget_webview(cid);
        }
        if self.browser_hub.tabs.len() == 1
            && self.browser_hub.active().is_some_and(BrowserTab::is_blank)
        {
            self.browser_hub_rt.url_needs_focus = true;
        }
        self.ensure_visible_hub_markdown_loaded();
    }

    pub(crate) fn close_other_browser_hub_tabs(&mut self, keep_id: BrowserTabId) {
        let closed = self.browser_hub.close_other_tabs(keep_id);
        for cid in closed {
            self.forget_webview(cid);
        }
        self.ensure_visible_hub_markdown_loaded();
    }

    pub(crate) fn close_browser_hub_tabs_to_right(&mut self, anchor_id: BrowserTabId) {
        let closed = self.browser_hub.close_tabs_to_right(anchor_id);
        for cid in closed {
            self.forget_webview(cid);
        }
        self.ensure_visible_hub_markdown_loaded();
    }

    pub(crate) fn reopen_closed_browser_hub_tab(&mut self) {
        if let Some((id, replaced)) = self.browser_hub.reopen_last_closed() {
            if let Some(old_id) = replaced {
                self.forget_webview(old_id);
            }
            if let Some(path) = self
                .browser_hub
                .tab(id)
                .and_then(|t| t.local_html_path.clone())
                .filter(|p| is_markdown_output_path(p))
            {
                self.ensure_browser_hub_markdown_loaded(id, &path);
            }
        } else {
            self.notice_briefly(tr("開き直せるタブはありません。"));
        }
    }

    pub(crate) fn save_browser_state_if_changed(&mut self) {
        let snapshot = self.browser_hub.to_saved();
        if self.browser_hub_rt.saved_state.as_ref() == Some(&snapshot) {
            return;
        }
        match save_browser_state(&self.data_file, &snapshot) {
            Ok(()) => {
                self.browser_hub_rt.saved_state = Some(snapshot);
                self.browser_hub_rt.state_save_failed = false;
            }
            Err(error) => {
                if !self.browser_hub_rt.state_save_failed {
                    self.browser_hub_rt.state_save_failed = true;
                    self.notice_failed(tf!(
                        "ブラウザの状態を保存できませんでした: {error}",
                        error = error
                    ));
                }
            }
        }
    }

    fn ensure_visible_hub_markdown_loaded(&mut self) {
        let visible: Vec<(BrowserTabId, PathBuf)> =
            [self.browser_hub.active_id(), self.browser_hub.split_tab]
                .into_iter()
                .flatten()
                .filter_map(|id| {
                    let tab = self.browser_hub.tab(id)?;
                    if tab.is_local_markdown()
                        && tab.local_markdown_source.is_none()
                        && tab.error.is_none()
                    {
                        tab.local_html_path.clone().map(|p| (id, p))
                    } else {
                        None
                    }
                })
                .collect();
        for (id, path) in visible {
            self.ensure_browser_hub_markdown_loaded(id, &path);
        }
    }

    fn ensure_browser_hub_markdown_loaded(&mut self, tab_id: BrowserTabId, path: &Path) {
        if let Some(doc) = self.open_documents.iter().find(|d| d.absolute() == path) {
            let text = if doc.viewer.is_none() && !doc.buffer.is_empty() {
                doc.buffer.clone()
            } else {
                doc.disk.clone()
            };
            if let Some(tab) = self.browser_hub.tab_mut(tab_id) {
                tab.local_markdown_source = Some(text);
                tab.is_loading = false;
                tab.error = None;
            }
            return;
        }
        self.request_browser_hub_markdown(tab_id, path.to_path_buf());
    }

    fn request_browser_hub_markdown(&mut self, tab_id: BrowserTabId, path: PathBuf) {
        let key = BackgroundKey::BrowserHubMarkdown(tab_id, path.clone());
        if self.background_tasks.contains(&key) {
            return;
        }
        self.spawn_background(key, move || {
            let result = read_markdown_for_browser_hub(&path);
            BackgroundResult::BrowserHubMarkdownLoaded(tab_id, path, result)
        });
    }

    pub(crate) fn finish_browser_hub_markdown_loaded(
        &mut self,
        tab_id: Uuid,
        path: PathBuf,
        result: UiResult<String>,
    ) {
        self.background_tasks
            .remove(&BackgroundKey::BrowserHubMarkdown(tab_id, path.clone()));
        let Some(tab) = self.browser_hub.tab_mut(tab_id) else {
            return;
        };
        if tab.local_html_path.as_deref() != Some(path.as_path()) {
            return;
        }
        tab.is_loading = false;
        match result {
            Ok(source) => {
                tab.local_markdown_source = Some(source);
                tab.error = None;
            }
            Err(err) => {
                tab.error = Some(err);
            }
        }
    }

    pub(crate) fn request_browser_session_outputs_scan(&mut self, force: bool) {
        if !force
            && self.browser_hub_rt.outputs_scanned_at.is_some_and(|t| {
                t.elapsed() < Duration::from_secs(BROWSER_OUTPUT_SCAN_INTERVAL_SECONDS)
            })
        {
            return;
        }
        if self
            .background_tasks
            .contains(&BackgroundKey::BrowserSessionOutputs)
        {
            return;
        }
        let mut roots: Vec<PathBuf> = Vec::new();
        let mut seen: HashSet<PathBuf> = HashSet::new();
        for project in registered_projects(&self.store.projects) {
            if project.has_folder() && seen.insert(project.path.clone()) {
                roots.push(project.path.clone());
            }
        }
        for session in &self.store.sessions {
            if let Some(wt) = session.worktree_path.as_ref() {
                if seen.insert(wt.clone()) {
                    roots.push(wt.clone());
                }
            }
            if let Some(cwd) = self
                .pane_facts
                .get(&session.id)
                .and_then(|facts| facts.cwd.as_ref())
            {
                if seen.insert(cwd.clone()) {
                    roots.push(cwd.clone());
                }
            }
        }
        self.browser_hub_rt.outputs_scanned_at = Some(Instant::now());
        if roots.is_empty() {
            return;
        }
        self.spawn_background(BackgroundKey::BrowserSessionOutputs, move || {
            let mut scanned = HashMap::with_capacity(roots.len());
            for root in roots {
                let files = scan_previewable_output_files(&root);
                if !files.is_empty() {
                    scanned.insert(root, files);
                }
            }
            BackgroundResult::BrowserSessionOutputs(scanned)
        });
    }

    pub(crate) fn finish_browser_session_outputs_scanned(
        &mut self,
        scanned: HashMap<PathBuf, Vec<ScannedOutputFile>>,
    ) {
        self.background_tasks
            .remove(&BackgroundKey::BrowserSessionOutputs);
        self.browser_hub_rt.scanned_outputs = scanned;
        self.browser_hub_rt.outputs_scanned_at = Some(Instant::now());
    }

    fn browser_port_choices(&self) -> Vec<BrowserPortChoice> {
        let mut choices: Vec<(u16, BrowserPortChoice)> = Vec::new();
        let mut seen = HashSet::new();
        for attributed in &self.listening_ports {
            let host = if attributed.port.host.is_empty() {
                "localhost"
            } else {
                attributed.port.host.as_str()
            };
            let url = format!("http://{host}:{}", attributed.port.port);
            if !seen.insert(url.clone()) {
                continue;
            }
            let subtitle = match self.port_origin(attributed) {
                PortOrigin::Session { name, .. } => session_display_name(&name),
                _ => attributed
                    .root
                    .as_ref()
                    .and_then(|root| {
                        self.store
                            .projects
                            .iter()
                            .find(|p| p.id == root.project_id)
                            .map(|p| p.name.clone())
                    })
                    .unwrap_or_default(),
            };
            let label = if attributed.port.process.is_empty() {
                format!(":{}", attributed.port.port)
            } else {
                format!(":{} ({})", attributed.port.port, attributed.port.process)
            };
            choices.push((
                attributed.port.port,
                BrowserPortChoice {
                    url,
                    label,
                    subtitle,
                },
            ));
        }
        choices.sort_by_key(|(port, _)| *port);
        choices.into_iter().map(|(_, choice)| choice).collect()
    }

    fn session_for_port(&self, attributed: &AttributedPort) -> Option<&Session> {
        if let Some(process) = attributed.process.as_deref() {
            if let SessionTag::Found(tmux_name) = &process.session_tag {
                if let Some(session) = self
                    .store
                    .sessions
                    .iter()
                    .find(|s| s.tmux_name == *tmux_name)
                {
                    return Some(session);
                }
            }
        }
        if let Some(root) = attributed.root.as_ref() {
            if let Some(session) = self.store.sessions.iter().find(|s| {
                s.project_id == root.project_id
                    && s.worktree_path
                        .as_ref()
                        .is_some_and(|wt| root.spellings.contains(wt))
            }) {
                return Some(session);
            }
        }
        None
    }

    /// Aggregates previewable outputs produced across every project and session:
    /// running localhost ports, git-changed/untracked previewable files,
    /// terminal-captured URLs and paths, and background-scanned artifacts.
    pub(crate) fn collect_session_outputs(
        &self,
    ) -> (
        Vec<SessionOutputsSidebarGroup>,
        Vec<BrowserStartLink>,
        usize,
    ) {
        let mut all_items: Vec<SessionOutputItem> = Vec::new();
        let mut seen_session_url: HashSet<(Option<Uuid>, String)> = HashSet::new();
        let mut seen_session_path: HashSet<PathBuf> = HashSet::new();

        // 1. Running localhost ports attributed to sessions or projects.
        for attributed in &self.listening_ports {
            let host = if attributed.port.host.is_empty() {
                "localhost"
            } else {
                attributed.port.host.as_str()
            };
            let url = format!("http://{host}:{}", attributed.port.port);
            let session = self.session_for_port(attributed);
            let session_id = session.map(|s| s.id);
            let project_id = session
                .map(|s| s.project_id)
                .or_else(|| attributed.root.as_ref().map(|r| r.project_id));
            if !seen_session_url.insert((session_id, url.clone())) {
                continue;
            }
            let title = if attributed.port.process.is_empty() {
                format!("localhost:{}", attributed.port.port)
            } else {
                format!(":{} · {}", attributed.port.port, attributed.port.process)
            };
            let subtitle = attributed
                .root
                .as_ref()
                .filter(|r| !r.label.is_empty())
                .map(|r| r.label.clone())
                .unwrap_or_else(|| url.clone());
            all_items.push(SessionOutputItem {
                id: format!("port:{}:{}", attributed.port.port, attributed.port.pid),
                kind: SessionOutputKind::LocalServer,
                title,
                subtitle,
                url,
                path: None,
                project_id,
                session_id,
                modified_epoch: u64::MAX - u64::from(attributed.port.port),
            });
        }

        // 2. Session-scoped artifacts: worktree git changes, terminal URLs/paths,
        //    and background-scanned files inside the session's worktree.
        for session in &self.store.sessions {
            let root = session
                .worktree_path
                .clone()
                .or_else(|| {
                    self.pane_facts
                        .get(&session.id)
                        .and_then(|facts| facts.cwd.clone())
                })
                .or_else(|| {
                    self.store
                        .projects
                        .iter()
                        .find(|p| p.id == session.project_id && p.has_folder())
                        .map(|p| p.path.clone())
                });

            if let Some(wt) = session.worktree_path.as_ref() {
                if let Some((_, Ok(snapshot))) = self.worktree_changes_cache.get(wt) {
                    for changed in &snapshot.files {
                        if changed.status.trim_start().starts_with('D') {
                            continue;
                        }
                        let abs = join_root_relative(wt, &changed.path);
                        let Some(kind) = classify_previewable_output_path(&abs) else {
                            continue;
                        };
                        let url = file_url_from_path(&abs);
                        if !seen_session_url.insert((Some(session.id), url.clone())) {
                            continue;
                        }
                        seen_session_path.insert(abs.clone());
                        all_items.push(SessionOutputItem {
                            id: format!("wt:{}:{}", session.id, abs.display()),
                            kind,
                            title: file_display_name(&abs),
                            subtitle: changed.path.clone(),
                            url,
                            path: Some(abs),
                            project_id: Some(session.project_id),
                            session_id: Some(session.id),
                            modified_epoch: session.created_at,
                        });
                    }
                }
            }

            if let Some(cache) = self.terminal_path_caches.get(&session.id) {
                for resolved in cache.values().flatten() {
                    let Some(kind) = classify_previewable_output_path(resolved) else {
                        continue;
                    };
                    let url = file_url_from_path(resolved);
                    if !seen_session_url.insert((Some(session.id), url.clone())) {
                        continue;
                    }
                    seen_session_path.insert(resolved.clone());
                    let subtitle = root
                        .as_deref()
                        .map(|r| display_relative_to_root(r, resolved))
                        .unwrap_or_else(|| resolved.display().to_string());
                    all_items.push(SessionOutputItem {
                        id: format!("tpath:{}:{}", session.id, resolved.display()),
                        kind,
                        title: file_display_name(resolved),
                        subtitle,
                        url,
                        path: Some(resolved.clone()),
                        project_id: Some(session.project_id),
                        session_id: Some(session.id),
                        modified_epoch: session.created_at,
                    });
                }
            }

            if let Some(output) = self.session_output.get(&session.id) {
                for url in extract_urls_from_terminal_output(output, 16) {
                    if !seen_session_url.insert((Some(session.id), url.clone())) {
                        continue;
                    }
                    all_items.push(SessionOutputItem {
                        id: format!("turl:{}:{}", session.id, url),
                        kind: SessionOutputKind::Url,
                        title: short_url_title(&url),
                        subtitle: url.clone(),
                        url,
                        path: None,
                        project_id: Some(session.project_id),
                        session_id: Some(session.id),
                        modified_epoch: session.created_at,
                    });
                }
            }

            // Session-owned worktree scan (skip project root here; that is
            // attributed at project scope below so one file does not repeat
            // under every session sharing main).
            let project_root = self
                .store
                .projects
                .iter()
                .find(|p| p.id == session.project_id && p.has_folder())
                .map(|p| p.path.as_path());
            if let Some(wt) = session.worktree_path.as_deref() {
                if project_root != Some(wt) {
                    if let Some(scanned) = self.browser_hub_rt.scanned_outputs.get(wt) {
                        for file in scanned {
                            let url = file_url_from_path(&file.path);
                            if !seen_session_url.insert((Some(session.id), url.clone())) {
                                continue;
                            }
                            seen_session_path.insert(file.path.clone());
                            all_items.push(SessionOutputItem {
                                id: format!("scan-s:{}:{}", session.id, file.path.display()),
                                kind: file.kind,
                                title: file_display_name(&file.path),
                                subtitle: display_relative_to_root(wt, &file.path),
                                url,
                                path: Some(file.path.clone()),
                                project_id: Some(session.project_id),
                                session_id: Some(session.id),
                                modified_epoch: file.modified_epoch,
                            });
                        }
                    }
                }
            }
        }

        // 3. Project-level git changes & background-scanned files (excluding
        //    paths already attributed to a specific session).
        for project in registered_projects(&self.store.projects) {
            if !project.has_folder() {
                continue;
            }
            let root = project.path.as_path();
            if let Some(Ok(snapshot)) = self.git_changes_cache.get(&project.id) {
                for changed in &snapshot.files {
                    if changed.status.trim_start().starts_with('D') {
                        continue;
                    }
                    let abs = join_root_relative(root, &changed.path);
                    if seen_session_path.contains(&abs) {
                        continue;
                    }
                    let Some(kind) = classify_previewable_output_path(&abs) else {
                        continue;
                    };
                    let url = file_url_from_path(&abs);
                    if !seen_session_url.insert((None, url.clone())) {
                        continue;
                    }
                    seen_session_path.insert(abs.clone());
                    all_items.push(SessionOutputItem {
                        id: format!("git:{}:{}", project.id, abs.display()),
                        kind,
                        title: file_display_name(&abs),
                        subtitle: changed.path.clone(),
                        url,
                        path: Some(abs),
                        project_id: Some(project.id),
                        session_id: None,
                        modified_epoch: 1,
                    });
                }
            }
            if let Some(scanned) = self.browser_hub_rt.scanned_outputs.get(root) {
                for file in scanned {
                    if seen_session_path.contains(&file.path) {
                        continue;
                    }
                    let url = file_url_from_path(&file.path);
                    if !seen_session_url.insert((None, url.clone())) {
                        continue;
                    }
                    all_items.push(SessionOutputItem {
                        id: format!("scan-p:{}:{}", project.id, file.path.display()),
                        kind: file.kind,
                        title: file_display_name(&file.path),
                        subtitle: display_relative_to_root(root, &file.path),
                        url,
                        path: Some(file.path.clone()),
                        project_id: Some(project.id),
                        session_id: None,
                        modified_epoch: file.modified_epoch,
                    });
                }
            }
        }

        all_items.sort_by(|a, b| {
            a.kind
                .sort_rank()
                .cmp(&b.kind.sort_rank())
                .then_with(|| b.modified_epoch.cmp(&a.modified_epoch))
                .then_with(|| a.title.cmp(&b.title))
        });

        let total_unfiltered = all_items.len();

        let recent_outputs: Vec<BrowserStartLink> = all_items
            .iter()
            .take(6)
            .map(|item| {
                let owner_hint = item
                    .session_id
                    .and_then(|sid| self.store.sessions.iter().find(|s| s.id == sid))
                    .map(|s| session_display_name(&s.name))
                    .or_else(|| {
                        item.project_id
                            .and_then(|pid| self.store.projects.iter().find(|p| p.id == pid))
                            .map(|p| p.name.clone())
                    })
                    .unwrap_or_default();
                let subtitle = if owner_hint.is_empty() {
                    item.subtitle.clone()
                } else if item.subtitle.is_empty() {
                    owner_hint
                } else {
                    format!("{owner_hint} · {}", item.subtitle)
                };
                BrowserStartLink {
                    title: item.title.clone(),
                    subtitle,
                    url: item.url.clone(),
                    path: item.path.clone(),
                    icon: session_output_kind_icon(item.kind),
                    project_id: item.project_id,
                    session_id: item.session_id,
                }
            })
            .collect();

        let query = self.browser_hub.outputs_filter.trim().to_ascii_lowercase();
        let kind_filter = self.browser_hub.outputs_kind_filter;
        let project_filter = self.browser_hub.outputs_project_filter;

        // Group filtered items by project -> session.
        type SessionGroupMap = BTreeMap<(bool, String, Option<Uuid>), Vec<SessionOutputItem>>;
        let mut by_project: BTreeMap<(String, Option<Uuid>), SessionGroupMap> = BTreeMap::new();
        for item in all_items {
            if !kind_filter.matches(item.kind) {
                continue;
            }
            if let Some(pid) = project_filter {
                if item.project_id != Some(pid) {
                    continue;
                }
            }
            let project_name = item
                .project_id
                .and_then(|pid| self.store.projects.iter().find(|p| p.id == pid))
                .map(|p| p.name.clone())
                .unwrap_or_else(|| tr("その他のローカルサーバー").to_owned());
            let session = item
                .session_id
                .and_then(|sid| self.store.sessions.iter().find(|s| s.id == sid));
            let session_label = session
                .map(|s| session_display_name(&s.name))
                .unwrap_or_else(|| tr("プロジェクト全体").to_owned());
            let branch = session.and_then(|s| s.branch.as_deref()).unwrap_or("");
            let agent = session.map(|s| s.agent.as_str()).unwrap_or("");

            if !query.is_empty() {
                let matches = item.title.to_ascii_lowercase().contains(&query)
                    || item.subtitle.to_ascii_lowercase().contains(&query)
                    || item.url.to_ascii_lowercase().contains(&query)
                    || project_name.to_ascii_lowercase().contains(&query)
                    || session_label.to_ascii_lowercase().contains(&query)
                    || branch.to_ascii_lowercase().contains(&query)
                    || agent.to_ascii_lowercase().contains(&query);
                if !matches {
                    continue;
                }
            }

            let session_sort_key = (session.is_none(), session_label, item.session_id);
            by_project
                .entry((project_name, item.project_id))
                .or_default()
                .entry(session_sort_key)
                .or_default()
                .push(item);
        }

        let groups = by_project
            .into_iter()
            .map(|((project_name, _project_id), sessions_map)| {
                let sessions = sessions_map
                    .into_iter()
                    .map(|((_, label, session_id), items)| {
                        let session = session_id
                            .and_then(|sid| self.store.sessions.iter().find(|s| s.id == sid));
                        let status_tone = session.map(|s| self.session_status_kind_for(s).tone());
                        SessionOutputsSessionGroup {
                            session_id,
                            label,
                            agent: session.map(|s| s.agent.clone()),
                            branch: session.and_then(|s| s.branch.clone()),
                            status_tone,
                            items,
                        }
                    })
                    .collect();
                SessionOutputsSidebarGroup {
                    project_name,
                    sessions,
                }
            })
            .collect();

        (groups, recent_outputs, total_unfiltered)
    }

    /// Draws the dedicated Browser Hub page (`Page::Browser`).
    pub(crate) fn ui_browser_page(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        self.browser_hub.ensure_non_empty();
        self.request_browser_session_outputs_scan(false);
        self.ensure_visible_hub_markdown_loaded();

        // Poll native WebView snapshots for visible hub panes and sync keyboard
        // focus between left and right split panes.
        let active_id_initial = self.browser_hub.active_id();
        let split_id_initial = self.browser_hub.split_tab;
        for id in [active_id_initial, split_id_initial].into_iter().flatten() {
            if let Some(snap) = sys::webview_poll_snapshot(id) {
                let prev_url = self
                    .browser_hub
                    .tab(id)
                    .map(|t| t.current_url.clone())
                    .unwrap_or_default();
                self.browser_hub.sync_from_native(id, &snap);
                if let Some(tab) = self.browser_hub.tab(id) {
                    if !snap.current_url.is_empty() && tab.current_url != prev_url {
                        let sig = if let Some(path) = &tab.local_html_path {
                            webview_target_signature(&WebViewTarget::File(path.clone()))
                        } else {
                            webview_target_signature(&WebViewTarget::Url(tab.current_url.clone()))
                        };
                        self.webview_loaded_targets.insert(id, sig);
                    }
                }
                if snap.has_keyboard && split_id_initial.is_some() {
                    self.browser_hub.split_focused = Some(id) == split_id_initial;
                }
            }
        }

        let projects: Vec<(Uuid, String)> = registered_projects(&self.store.projects)
            .map(|p| (p.id, p.name.clone()))
            .collect();
        if let Some(pid) = self.browser_hub.outputs_project_filter {
            if !projects.iter().any(|(id, _)| *id == pid) {
                self.browser_hub.outputs_project_filter = None;
            }
        }
        let (groups, recent_outputs, total_unfiltered) = self.collect_session_outputs();
        let ports = self.browser_port_choices();
        let can_open_beside_session = self.browser_project().is_some();

        let full_rect = ui.available_rect_before_wrap();
        let (_, _) = ui.allocate_exact_size(full_rect.size(), egui::Sense::hover());

        let main_rect = if self.browser_hub.sidebar_open {
            let max_sidebar = if full_rect.width() < 760.0 {
                180.0
            } else {
                SIDEBAR_DEFAULT_W
            };
            let sidebar_w = (full_rect.width() * 0.28).clamp(160.0, max_sidebar);
            let sidebar_rect = egui::Rect::from_min_max(
                full_rect.min,
                egui::pos2(
                    (full_rect.left() + sidebar_w).min(full_rect.right()),
                    full_rect.bottom(),
                ),
            );
            let mut sidebar_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("browser-hub-sidebar-area")
                    .max_rect(sidebar_rect)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            sidebar_ui.shrink_clip_rect(sidebar_rect);
            let sidebar_actions = ui_session_outputs_sidebar(
                &mut sidebar_ui,
                &mut self.browser_hub,
                &projects,
                &groups,
                total_unfiltered,
                palette,
            );
            self.apply_session_outputs_sidebar_actions(ui.ctx(), sidebar_actions);
            ui.painter().line_segment(
                [
                    egui::pos2(sidebar_rect.right(), full_rect.top()),
                    egui::pos2(sidebar_rect.right(), full_rect.bottom()),
                ],
                egui::Stroke::new(1.0, palette.border_subtle),
            );
            egui::Rect::from_min_max(
                egui::pos2(
                    (sidebar_rect.right() + 1.0).min(full_rect.right()),
                    full_rect.top(),
                ),
                full_rect.max,
            )
        } else {
            full_rect
        };

        let mut main_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("browser-hub-main-area")
                .max_rect(main_rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        main_ui.shrink_clip_rect(main_rect);
        main_ui.spacing_mut().item_spacing.y = 0.0;

        // 1. Tab strip — actions apply immediately BEFORE viewports draw so a
        //    closed tab can never register a FrameWebViewRequest in this frame.
        let tab_actions = ui_browser_hub_tab_strip(
            &mut main_ui,
            &self.browser_hub,
            palette,
            can_open_beside_session,
        );
        self.apply_browser_hub_tab_actions(main_ui.ctx(), tab_actions);

        hairline(&mut main_ui, palette);

        // 2. Bookmarks bar (shown when at least one bookmark exists).
        if !self.browser_hub.bookmarks.is_empty() {
            let bm_actions =
                ui_browser_bookmarks_bar(&mut main_ui, &self.browser_hub.bookmarks, palette);
            self.apply_browser_bookmark_actions(main_ui.ctx(), bm_actions);
            hairline(&mut main_ui, palette);
        }

        // 3. Content area: single pane or draggable 2-pane comparison split.
        let content_rect = main_ui.available_rect_before_wrap();
        if content_rect.width() < 20.0 || content_rect.height() < 20.0 {
            return;
        }
        let (_, _) = main_ui.allocate_exact_size(content_rect.size(), egui::Sense::hover());

        self.browser_hub.ensure_non_empty();
        let left_id = self.browser_hub.active_id();
        let right_id = self
            .browser_hub
            .split_tab
            .filter(|rid| Some(*rid) != left_id);

        if let (Some(lid), Some(rid)) = (left_id, right_id) {
            let divider_w = 6.0_f32;
            let usable_w = (content_rect.width() - divider_w).max(80.0);
            let left_w = (usable_w * self.browser_hub.split_ratio.clamp(0.25, 0.75))
                .clamp(40.0, (usable_w - 40.0).max(40.0));
            let left_rect = egui::Rect::from_min_max(
                content_rect.min,
                egui::pos2(content_rect.left() + left_w, content_rect.bottom()),
            );
            let divider_rect = egui::Rect::from_min_max(
                egui::pos2(left_rect.right(), content_rect.top()),
                egui::pos2(left_rect.right() + divider_w, content_rect.bottom()),
            );
            let right_rect = egui::Rect::from_min_max(
                egui::pos2(divider_rect.right(), content_rect.top()),
                content_rect.max,
            );

            let drag_resp = main_ui
                .interact(
                    divider_rect,
                    main_ui.scope_id().with("browser-hub-split-divider"),
                    egui::Sense::click_and_drag(),
                )
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            self.browser_hub_rt.split_dragging = drag_resp.dragged();
            if drag_resp.dragged() {
                if let Some(pointer) = main_ui.ctx().pointer_latest_pos() {
                    let ratio = ((pointer.x - content_rect.left()) / usable_w).clamp(0.25, 0.75);
                    self.browser_hub.split_ratio = ratio;
                }
            }
            if drag_resp.double_clicked() {
                self.browser_hub.split_ratio = 0.5;
            }
            paint_splitter_v(
                &main_ui,
                divider_rect,
                palette,
                drag_resp.hovered() || drag_resp.dragged(),
            );

            self.ui_browser_hub_pane(
                &mut main_ui,
                left_rect,
                lid,
                false,
                true,
                can_open_beside_session,
                &ports,
                &recent_outputs,
                palette,
            );
            self.ui_browser_hub_pane(
                &mut main_ui,
                right_rect,
                rid,
                true,
                true,
                can_open_beside_session,
                &ports,
                &recent_outputs,
                palette,
            );
        } else if let Some(lid) = left_id {
            self.browser_hub_rt.split_dragging = false;
            self.ui_browser_hub_pane(
                &mut main_ui,
                content_rect,
                lid,
                false,
                false,
                can_open_beside_session,
                &ports,
                &recent_outputs,
                palette,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ui_browser_hub_pane(
        &mut self,
        parent: &mut egui::Ui,
        pane_rect: egui::Rect,
        tab_id: BrowserTabId,
        is_split_pane: bool,
        split_open: bool,
        can_open_beside_session: bool,
        ports: &[BrowserPortChoice],
        recent_outputs: &[BrowserStartLink],
        palette: &Palette,
    ) {
        let pane_focused = !split_open || (self.browser_hub.split_focused == is_split_pane);
        let mut url_focus =
            pane_focused && std::mem::take(&mut self.browser_hub_rt.url_needs_focus);
        let mut find_focus =
            pane_focused && std::mem::take(&mut self.browser_hub_rt.find_needs_focus);
        let native_visible = self.visible_webviews.contains(&tab_id);
        let bookmarks_snapshot = self.browser_hub.bookmarks.clone();
        let is_bookmarked = self
            .browser_hub
            .tab(tab_id)
            .is_some_and(|t| self.browser_hub.is_bookmarked(&t.current_url));
        let view_ctx = BrowserTabViewContext {
            is_hub: true,
            is_split_pane,
            split_open,
            pane_focused,
            is_bookmarked,
            can_open_beside_session,
            can_open_in_editor: !self.store.projects.is_empty(),
            ports,
            bookmarks: &bookmarks_snapshot,
            recent_outputs,
            ..BrowserTabViewContext::default()
        };

        let mut pane_ui = parent.new_child(
            egui::UiBuilder::new()
                .id_salt(("browser-hub-pane", is_split_pane, tab_id))
                .max_rect(pane_rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        pane_ui.shrink_clip_rect(pane_rect);
        pane_ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, SPACE_XS);

        let output = {
            let Some(tab) = self.browser_hub.tab_mut(tab_id) else {
                return;
            };
            ui_browser_tab_view(
                &mut pane_ui,
                tab,
                palette,
                native_visible,
                &mut url_focus,
                &mut find_focus,
                &view_ctx,
                Some(&mut self.browser_hub_rt.markdown_cache),
            )
        };
        if pane_focused {
            self.browser_hub_rt.url_needs_focus |= url_focus;
            self.browser_hub_rt.find_needs_focus |= find_focus;
        }
        if output.interacted && split_open {
            self.browser_hub.split_focused = is_split_pane;
        }
        self.apply_browser_hub_view_actions(pane_ui.ctx(), tab_id, output.actions);

        // Register a native WebView request only if the tab is still alive and
        // still assigned to this pane after actions ran.
        let still_here = if is_split_pane {
            self.browser_hub.split_tab == Some(tab_id)
        } else {
            self.browser_hub.active_id() == Some(tab_id)
        };
        if self.page == Page::Browser && still_here {
            if let (Some(tab), Some(rect)) = (self.browser_hub.tab(tab_id), output.viewport_rect) {
                if !tab.is_blank() && !tab.is_local_markdown() {
                    let clipped = rect.intersect(pane_rect);
                    let target = if let Some(path) = &tab.local_html_path {
                        WebViewTarget::File(path.clone())
                    } else {
                        WebViewTarget::Url(tab.current_url.clone())
                    };
                    self.frame_webview_requests.push(FrameWebViewRequest {
                        tab_id,
                        rect: clipped,
                        target,
                        zoom: f64::from(tab.zoom),
                        local_preview: false,
                        find_open: tab.find_open,
                    });
                }
            }
        }
    }

    fn apply_browser_hub_tab_actions(
        &mut self,
        ctx: &egui::Context,
        actions: Vec<BrowserHubTabAction>,
    ) {
        let mut changed = false;
        for action in actions {
            match action {
                BrowserHubTabAction::Select(id) => {
                    self.browser_hub.select_tab(id);
                    changed = true;
                }
                BrowserHubTabAction::Close(id) => {
                    self.close_browser_hub_tab(id);
                }
                BrowserHubTabAction::NewTab => {
                    self.browser_hub.new_blank_tab();
                    self.browser_hub_rt.url_needs_focus = true;
                    changed = true;
                }
                BrowserHubTabAction::Duplicate(id) => {
                    if let Some(new_id) = self.browser_hub.duplicate_tab(id) {
                        if let Some(path) = self
                            .browser_hub
                            .tab(new_id)
                            .and_then(|t| t.local_html_path.clone())
                            .filter(|p| is_markdown_output_path(p))
                        {
                            self.ensure_browser_hub_markdown_loaded(new_id, &path);
                        }
                        changed = true;
                    }
                }
                BrowserHubTabAction::TogglePin(id) => {
                    self.browser_hub.toggle_pin(id);
                    changed = true;
                }
                BrowserHubTabAction::Reload(id) => {
                    self.browser_hub_reload(ctx, id);
                }
                BrowserHubTabAction::CopyUrl(url) => {
                    ctx.copy_text(url);
                    self.notice_briefly(tr("URL をコピーしました。"));
                }
                BrowserHubTabAction::SplitWith(id) => {
                    self.browser_hub.open_tab_in_split(id);
                    changed = true;
                }
                BrowserHubTabAction::CloseSplit => {
                    self.browser_hub.close_split();
                    changed = true;
                }
                BrowserHubTabAction::OpenBesideSession(id) => {
                    self.open_browser_hub_tab_beside_session(id);
                }
                BrowserHubTabAction::CloseOthers(id) => {
                    self.close_other_browser_hub_tabs(id);
                }
                BrowserHubTabAction::CloseToRight(id) => {
                    self.close_browser_hub_tabs_to_right(id);
                }
                BrowserHubTabAction::ToggleSidebar => {
                    self.browser_hub.sidebar_open = !self.browser_hub.sidebar_open;
                    changed = true;
                }
                BrowserHubTabAction::ToggleSplit => {
                    self.browser_hub.toggle_split();
                    changed = true;
                }
            }
        }
        if changed {
            self.ensure_visible_hub_markdown_loaded();
        }
    }

    fn apply_browser_bookmark_actions(
        &mut self,
        ctx: &egui::Context,
        actions: Vec<BrowserBookmarkAction>,
    ) {
        for action in actions {
            match action {
                BrowserBookmarkAction::Open(url) => {
                    if let Some(id) = self.browser_hub.focused_tab_id() {
                        self.browser_hub_navigate_to(ctx, id, &url);
                    }
                }
                BrowserBookmarkAction::OpenNewTab(url) => {
                    self.open_url_in_browser_hub(&url, None, None, None, false, true);
                }
                BrowserBookmarkAction::OpenSplit(url) => {
                    self.open_url_in_browser_hub(&url, None, None, None, true, false);
                }
                BrowserBookmarkAction::CopyUrl(url) => {
                    ctx.copy_text(url);
                    self.notice_briefly(tr("URL をコピーしました。"));
                }
                BrowserBookmarkAction::Remove(url) => {
                    self.browser_hub.remove_bookmark(&url);
                }
            }
        }
    }

    fn apply_session_outputs_sidebar_actions(
        &mut self,
        ctx: &egui::Context,
        actions: Vec<SessionOutputsSidebarAction>,
    ) {
        for action in actions {
            match action {
                SessionOutputsSidebarAction::Refresh => {
                    self.request_browser_session_outputs_scan(true);
                    self.request_port_scan();
                }
                SessionOutputsSidebarAction::Collapse => {
                    self.browser_hub.sidebar_open = false;
                }
                SessionOutputsSidebarAction::OpenItem {
                    item,
                    new_tab,
                    in_split,
                } => {
                    if let Some(path) = item.path.as_deref() {
                        self.open_local_file_in_browser_hub(
                            path,
                            Some(&item.title),
                            item.project_id,
                            item.session_id,
                            in_split,
                            new_tab,
                        );
                    } else {
                        self.open_url_in_browser_hub(
                            &item.url,
                            Some(&item.title),
                            item.project_id,
                            item.session_id,
                            in_split,
                            new_tab,
                        );
                    }
                }
                SessionOutputsSidebarAction::OpenItemBesideSession(item) => {
                    if let Some(path) = item.path.as_deref() {
                        if is_markdown_output_path(path) {
                            self.open_browser_hub_file_in_editor(item.project_id, path);
                        } else {
                            self.open_local_html_in_operon_browser(item.project_id, path);
                        }
                    } else {
                        self.open_url_in_operon_browser(item.project_id, &item.url);
                    }
                }
                SessionOutputsSidebarAction::OpenItemInEditor(item) => {
                    if let Some(path) = item.path.as_deref() {
                        self.open_browser_hub_file_in_editor(item.project_id, path);
                    }
                }
                SessionOutputsSidebarAction::JumpToSession(session_id) => {
                    self.go_to_session(session_id);
                }
                SessionOutputsSidebarAction::CopyText { value, is_url } => {
                    ctx.copy_text(value);
                    self.notice_briefly(if is_url {
                        tr("URL をコピーしました。")
                    } else {
                        tr("パスをコピーしました。")
                    });
                }
                SessionOutputsSidebarAction::OpenExternal(item) => {
                    if let Some(path) = item.path {
                        if is_html_path(&path) {
                            self.request_system_action(tr("ブラウザで開く"), move || {
                                open_html_in_browser(&path)
                            });
                        } else {
                            self.request_system_action(
                                tr("既定のアプリで開く"),
                                move || open_path_or_reveal(&path),
                            );
                        }
                    } else {
                        let url = item.url;
                        self.request_system_action(tr("ブラウザで開く"), move || {
                            open_url(&url)
                        });
                    }
                }
            }
        }
    }

    fn apply_browser_hub_view_actions(
        &mut self,
        ctx: &egui::Context,
        tab_id: BrowserTabId,
        actions: Vec<BrowserViewAction>,
    ) {
        for action in actions {
            match action {
                BrowserViewAction::Navigate(raw) => {
                    self.browser_hub_navigate_to(ctx, tab_id, &raw);
                }
                BrowserViewAction::GoBack => {
                    self.browser_hub_go_back(ctx, tab_id);
                }
                BrowserViewAction::GoForward => {
                    self.browser_hub_go_forward(ctx, tab_id);
                }
                BrowserViewAction::Reload => {
                    self.browser_hub_reload(ctx, tab_id);
                }
                BrowserViewAction::Stop => {
                    if let Some(id) = self.browser_hub.stop_tab(tab_id) {
                        let _ =
                            sys::webview_ensure_and_sync(id, ctx, sys::WebViewCommand::StopLoading);
                    }
                }
                BrowserViewAction::FindQueryChanged(query) => {
                    self.browser_hub.set_find_query_tab(tab_id, &query);
                    if let Some(tab) = self.browser_hub.tab(tab_id) {
                        if !tab.is_local_markdown() {
                            let cmd = if tab.find_query.trim().is_empty() {
                                sys::WebViewCommand::ClearFind
                            } else {
                                sys::WebViewCommand::Find {
                                    query: &tab.find_query,
                                    forward: true,
                                }
                            };
                            let _ = sys::webview_ensure_and_sync(tab_id, ctx, cmd);
                        }
                    }
                }
                BrowserViewAction::FindNext => {
                    self.browser_hub.find_next_tab(tab_id);
                    if let Some(tab) = self.browser_hub.tab(tab_id) {
                        if !tab.is_local_markdown() && !tab.find_query.trim().is_empty() {
                            let _ = sys::webview_ensure_and_sync(
                                tab_id,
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
                    self.browser_hub.find_prev_tab(tab_id);
                    if let Some(tab) = self.browser_hub.tab(tab_id) {
                        if !tab.is_local_markdown() && !tab.find_query.trim().is_empty() {
                            let _ = sys::webview_ensure_and_sync(
                                tab_id,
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
                    self.browser_hub_close_find(ctx, tab_id);
                }
                BrowserViewAction::ZoomIn => {
                    self.browser_hub_zoom_in(ctx, tab_id);
                }
                BrowserViewAction::ZoomOut => {
                    self.browser_hub_zoom_out(ctx, tab_id);
                }
                BrowserViewAction::ZoomReset => {
                    self.browser_hub_zoom_reset(ctx, tab_id);
                }
                BrowserViewAction::OpenExternal(url) => {
                    self.open_browser_external_url(url);
                }
                BrowserViewAction::CopyUrl(url) => {
                    ctx.copy_text(url);
                    self.notice_briefly(tr("URL をコピーしました。"));
                }
                BrowserViewAction::ToggleBookmark { url, title } => {
                    let added = self.browser_hub.toggle_bookmark(&url, &title);
                    self.notice_briefly(if added {
                        tr("ブックマークに追加しました。")
                    } else {
                        tr("ブックマークから削除しました。")
                    });
                }
                BrowserViewAction::ToggleSplit => {
                    self.browser_hub.toggle_split();
                }
                BrowserViewAction::CloseSplit => {
                    self.browser_hub.close_split();
                }
                BrowserViewAction::OpenInBrowserHub => {}
                BrowserViewAction::OpenBesideSession => {
                    self.open_browser_hub_tab_beside_session(tab_id);
                }
                BrowserViewAction::OpenLocalInEditor(path) => {
                    let project = self
                        .browser_hub
                        .tab(tab_id)
                        .and_then(|t| (!t.project.is_nil()).then_some(t.project));
                    self.open_browser_hub_file_in_editor(project, &path);
                }
                BrowserViewAction::OpenStartOutput(link) => {
                    if let Some(path) = link.path.as_deref() {
                        if let Some(tab) = self.browser_hub.tab_mut(tab_id) {
                            let file_url = file_url_from_path(path);
                            tab.project = link.project_id.unwrap_or(Uuid::nil());
                            tab.source_session = link.session_id;
                            tab.local_html_path = Some(path.to_path_buf());
                            tab.local_markdown_source = None;
                            tab.navigate_to_normalized(file_url);
                            tab.title = link.title.clone();
                        }
                        if is_markdown_output_path(path) {
                            self.ensure_browser_hub_markdown_loaded(tab_id, path);
                        }
                    } else {
                        self.browser_hub_navigate_to(ctx, tab_id, &link.url);
                        if let Some(tab) = self.browser_hub.tab_mut(tab_id) {
                            if let Some(pid) = link.project_id {
                                tab.project = pid;
                            }
                            tab.source_session = link.session_id;
                            tab.title = link.title;
                        }
                    }
                }
                BrowserViewAction::SetVisualMode(_)
                | BrowserViewAction::ToggleMotionFreeze
                | BrowserViewAction::ToggleAttachScreenshot
                | BrowserViewAction::RemoveVisualItem(_)
                | BrowserViewAction::ClearVisualQueue
                | BrowserViewAction::UpdateVisualInstruction(_)
                | BrowserViewAction::SelectVisualTargetAgent(_)
                | BrowserViewAction::CopyVisualPrompt
                | BrowserViewAction::SendVisualPrompt => {}
            }
        }
    }

    pub(crate) fn browser_hub_navigate_to(
        &mut self,
        ctx: &egui::Context,
        tab_id: BrowserTabId,
        raw: &str,
    ) {
        match self.browser_hub.navigate_tab(tab_id, raw) {
            Ok(normalized) => {
                if let Some(decoded_path) = decode_file_url_path(&normalized) {
                    if let Some(tab) = self.browser_hub.tab_mut(tab_id) {
                        tab.local_html_path = Some(decoded_path.clone());
                    }
                    if is_markdown_output_path(&decoded_path) {
                        self.ensure_browser_hub_markdown_loaded(tab_id, &decoded_path);
                        return;
                    }
                }
                if let Some(tab) = self.browser_hub.tab(tab_id) {
                    if let Some(path) = &tab.local_html_path {
                        let sig = webview_target_signature(&WebViewTarget::File(path.clone()));
                        self.webview_loaded_targets.insert(tab_id, sig);
                        let _ = sys::webview_ensure_and_sync(
                            tab_id,
                            ctx,
                            sys::WebViewCommand::LoadFile(path),
                        );
                    } else if !tab.is_blank() {
                        let sig = webview_target_signature(&WebViewTarget::Url(normalized.clone()));
                        self.webview_loaded_targets.insert(tab_id, sig);
                        let _ = sys::webview_ensure_and_sync(
                            tab_id,
                            ctx,
                            sys::WebViewCommand::LoadUrl(&normalized),
                        );
                    }
                }
            }
            Err(err) => {
                if let Some(tab) = self.browser_hub.tab_mut(tab_id) {
                    tab.error = Some(err);
                }
            }
        }
    }

    pub(crate) fn browser_hub_go_back(&mut self, ctx: &egui::Context, tab_id: BrowserTabId) {
        if let Some(tab) = self.browser_hub.tab(tab_id) {
            if !tab.can_go_back() {
                return;
            }
            if !tab.is_local_markdown() && tab.native_can_go_back {
                let _ = sys::webview_ensure_and_sync(tab_id, ctx, sys::WebViewCommand::GoBack);
                return;
            }
        }
        if let Some(prev) = self.browser_hub.go_back_tab(tab_id) {
            if let Some(tab) = self.browser_hub.tab(tab_id) {
                if let Some(path) = tab.local_html_path.clone() {
                    if is_markdown_output_path(&path) {
                        self.ensure_browser_hub_markdown_loaded(tab_id, &path);
                        return;
                    }
                    let sig = webview_target_signature(&WebViewTarget::File(path.clone()));
                    self.webview_loaded_targets.insert(tab_id, sig);
                    let _ = sys::webview_ensure_and_sync(
                        tab_id,
                        ctx,
                        sys::WebViewCommand::LoadFile(&path),
                    );
                } else {
                    let sig = webview_target_signature(&WebViewTarget::Url(prev.clone()));
                    self.webview_loaded_targets.insert(tab_id, sig);
                    let _ = sys::webview_ensure_and_sync(
                        tab_id,
                        ctx,
                        sys::WebViewCommand::LoadUrl(&prev),
                    );
                }
            }
        }
    }

    pub(crate) fn browser_hub_go_forward(&mut self, ctx: &egui::Context, tab_id: BrowserTabId) {
        if let Some(tab) = self.browser_hub.tab(tab_id) {
            if !tab.can_go_forward() {
                return;
            }
            if !tab.is_local_markdown() && tab.native_can_go_forward {
                let _ = sys::webview_ensure_and_sync(tab_id, ctx, sys::WebViewCommand::GoForward);
                return;
            }
        }
        if let Some(next) = self.browser_hub.go_forward_tab(tab_id) {
            if let Some(tab) = self.browser_hub.tab(tab_id) {
                if let Some(path) = tab.local_html_path.clone() {
                    if is_markdown_output_path(&path) {
                        self.ensure_browser_hub_markdown_loaded(tab_id, &path);
                        return;
                    }
                    let sig = webview_target_signature(&WebViewTarget::File(path.clone()));
                    self.webview_loaded_targets.insert(tab_id, sig);
                    let _ = sys::webview_ensure_and_sync(
                        tab_id,
                        ctx,
                        sys::WebViewCommand::LoadFile(&path),
                    );
                } else {
                    let sig = webview_target_signature(&WebViewTarget::Url(next.clone()));
                    self.webview_loaded_targets.insert(tab_id, sig);
                    let _ = sys::webview_ensure_and_sync(
                        tab_id,
                        ctx,
                        sys::WebViewCommand::LoadUrl(&next),
                    );
                }
            }
        }
    }

    pub(crate) fn browser_hub_reload(&mut self, ctx: &egui::Context, tab_id: BrowserTabId) {
        if let Some(id) = self.browser_hub.reload_tab(tab_id) {
            if let Some(path) = self
                .browser_hub
                .tab(id)
                .and_then(|t| t.local_html_path.clone())
                .filter(|p| is_markdown_output_path(p))
            {
                self.request_browser_hub_markdown(id, path);
                return;
            }
            let _ = sys::webview_ensure_and_sync(id, ctx, sys::WebViewCommand::Reload);
        }
    }

    pub(crate) fn browser_hub_open_find(&mut self, ctx: &egui::Context, tab_id: BrowserTabId) {
        self.browser_hub.open_find_tab(tab_id);
        self.browser_hub_rt.find_needs_focus = true;
        let _ = sys::webview_ensure_and_sync(tab_id, ctx, sys::WebViewCommand::SetFindOpen(true));
        let _ = sys::webview_ensure_and_sync(tab_id, ctx, sys::WebViewCommand::FocusHost);
    }

    pub(crate) fn browser_hub_close_find(&mut self, ctx: &egui::Context, tab_id: BrowserTabId) {
        self.browser_hub.close_find_tab(tab_id);
        let _ = sys::webview_ensure_and_sync(tab_id, ctx, sys::WebViewCommand::SetFindOpen(false));
        let _ = sys::webview_ensure_and_sync(tab_id, ctx, sys::WebViewCommand::ClearFind);
    }

    pub(crate) fn browser_hub_zoom_in(&mut self, ctx: &egui::Context, tab_id: BrowserTabId) {
        self.browser_hub.zoom_in_tab(tab_id);
        if let Some(tab) = self.browser_hub.tab(tab_id) {
            let _ = sys::webview_ensure_and_sync(
                tab_id,
                ctx,
                sys::WebViewCommand::SetZoom(f64::from(tab.zoom)),
            );
        }
    }

    pub(crate) fn browser_hub_zoom_out(&mut self, ctx: &egui::Context, tab_id: BrowserTabId) {
        self.browser_hub.zoom_out_tab(tab_id);
        if let Some(tab) = self.browser_hub.tab(tab_id) {
            let _ = sys::webview_ensure_and_sync(
                tab_id,
                ctx,
                sys::WebViewCommand::SetZoom(f64::from(tab.zoom)),
            );
        }
    }

    pub(crate) fn browser_hub_zoom_reset(&mut self, ctx: &egui::Context, tab_id: BrowserTabId) {
        self.browser_hub.zoom_reset_tab(tab_id);
        let _ = sys::webview_ensure_and_sync(tab_id, ctx, sys::WebViewCommand::SetZoom(1.0));
    }

    fn open_browser_external_url(&mut self, url: String) {
        if let Some(path) = decode_file_url_path(&url) {
            if is_html_path(&path) {
                self.request_system_action(tr("ブラウザで開く"), move || {
                    open_html_in_browser(&path)
                });
            } else {
                self.request_system_action(tr("Finder で表示"), move || reveal_path(&path));
            }
        } else {
            self.request_system_action(tr("ブラウザで開く"), move || open_url(&url));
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
        self.poll_browser_visual_events(ui.ctx(), id, front);
        let agent_options: Vec<(Uuid, String)> = self
            .browser
            .active()
            .map(|tab| tab.project)
            .map(|pid| {
                self.store
                    .sessions
                    .iter()
                    .filter(|s| s.project_id == pid && self.has_an_agent(s))
                    .map(|s| (s.id, session_title(s)))
                    .collect()
            })
            .unwrap_or_default();
        let mut url_focus = front && std::mem::take(&mut self.browser_url_needs_focus);
        let mut find_focus = front && std::mem::take(&mut self.browser_find_needs_focus);
        let native_visible = self.visible_webviews.contains(&id);
        let ports = self.browser_port_choices();
        let view_ctx = BrowserTabViewContext {
            is_hub: false,
            ports: &ports,
            agent_options: &agent_options,
            ..BrowserTabViewContext::default()
        };
        let output = {
            let Some(tab) = self.browser.active_mut() else {
                return;
            };
            ui_browser_tab_view(
                ui,
                tab,
                palette,
                native_visible,
                &mut url_focus,
                &mut find_focus,
                &view_ctx,
                None,
            )
        };
        self.browser_url_needs_focus |= url_focus;
        self.browser_find_needs_focus |= find_focus;
        self.apply_browser_view_actions(ui.ctx(), output.actions);
        if self.page == Page::Sessions {
            if let (Some(tab), Some(rect)) = (
                self.browser.tabs.iter().find(|t| t.id == id),
                output.viewport_rect,
            ) {
                if !tab.is_blank() && !tab.is_local_markdown() {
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
                    self.browser_zoom_in(ctx);
                }
                BrowserViewAction::ZoomOut => {
                    self.browser_zoom_out(ctx);
                }
                BrowserViewAction::ZoomReset => {
                    self.browser_zoom_reset(ctx);
                }
                BrowserViewAction::OpenExternal(url) => {
                    self.open_browser_external_url(url);
                }
                BrowserViewAction::CopyUrl(url) => {
                    ctx.copy_text(url);
                    self.notice_briefly(tr("URL をコピーしました。"));
                }
                BrowserViewAction::OpenInBrowserHub => {
                    if let Some(id) = self.browser.active().map(|t| t.id) {
                        self.handoff_workspace_browser_tab_to_hub(id);
                    } else {
                        self.open_browser_hub();
                    }
                }
                BrowserViewAction::ToggleBookmark { .. }
                | BrowserViewAction::ToggleSplit
                | BrowserViewAction::CloseSplit
                | BrowserViewAction::OpenBesideSession
                | BrowserViewAction::OpenLocalInEditor(_)
                | BrowserViewAction::OpenStartOutput(_) => {}
                BrowserViewAction::SetVisualMode(mode) => {
                    if let Some(tab) = self.browser.active_mut() {
                        let id = tab.id;
                        tab.visual.mode = mode;
                        if mode == crate::viewer::browser_inspector::VisualSelectionMode::Off {
                            tab.visual.hovered = None;
                        }
                        self.sync_browser_visual_js(ctx, id);
                    }
                }
                BrowserViewAction::ToggleMotionFreeze => {
                    if let Some(tab) = self.browser.active_mut() {
                        let id = tab.id;
                        tab.visual.motion_frozen = !tab.visual.motion_frozen;
                        self.sync_browser_visual_js(ctx, id);
                    }
                }
                BrowserViewAction::ToggleAttachScreenshot => {
                    if let Some(tab) = self.browser.active_mut() {
                        tab.visual.attach_screenshot = !tab.visual.attach_screenshot;
                    }
                }
                BrowserViewAction::RemoveVisualItem(idx) => {
                    if let Some(tab) = self.browser.active_mut() {
                        if idx < tab.visual.queue.len() {
                            let removed = tab.visual.queue.remove(idx);
                            tab.visual.pending_snapshots.remove(&removed.item_id);
                            if tab.visual.queue.is_empty() {
                                tab.visual.pending_send_after_snapshot = false;
                            }
                        }
                    }
                }
                BrowserViewAction::ClearVisualQueue => {
                    if let Some(tab) = self.browser.active_mut() {
                        tab.visual.clear_queue();
                        tab.visual.instruction.clear();
                    }
                }
                BrowserViewAction::UpdateVisualInstruction(text) => {
                    if let Some(tab) = self.browser.active_mut() {
                        tab.visual.instruction = text;
                    }
                }
                BrowserViewAction::SelectVisualTargetAgent(session_id) => {
                    if let Some(tab) = self.browser.active_mut() {
                        tab.visual.target_session = session_id;
                    }
                }
                BrowserViewAction::CopyVisualPrompt => {
                    if let Some(tab) = self.browser.active() {
                        let prompt = self.browser_visual_prompt_text(tab);
                        ctx.copy_text(prompt);
                        self.notice_briefly(tr("UI コンテキストをコピーしました。"));
                    }
                }
                BrowserViewAction::SendVisualPrompt => {
                    if let Some(tab) = self.browser.active_mut() {
                        let id = tab.id;
                        if tab.visual.queue.is_empty() || tab.visual.instruction.trim().is_empty() {
                            continue;
                        }
                        if tab.visual.attach_screenshot && !tab.visual.pending_snapshots.is_empty()
                        {
                            tab.visual.pending_send_after_snapshot = true;
                        } else {
                            self.dispatch_browser_visual_prompt(id);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn browser_zoom_in(&mut self, ctx: &egui::Context) {
        self.browser.zoom_in();
        if let Some(tab) = self.browser.active() {
            let _ = sys::webview_ensure_and_sync(
                tab.id,
                ctx,
                sys::WebViewCommand::SetZoom(f64::from(tab.zoom)),
            );
        }
    }

    pub(crate) fn browser_zoom_out(&mut self, ctx: &egui::Context) {
        self.browser.zoom_out();
        if let Some(tab) = self.browser.active() {
            let _ = sys::webview_ensure_and_sync(
                tab.id,
                ctx,
                sys::WebViewCommand::SetZoom(f64::from(tab.zoom)),
            );
        }
    }

    pub(crate) fn browser_zoom_reset(&mut self, ctx: &egui::Context) {
        self.browser.zoom_reset();
        if let Some(tab) = self.browser.active() {
            let _ = sys::webview_ensure_and_sync(tab.id, ctx, sys::WebViewCommand::SetZoom(1.0));
        }
    }

    fn sync_browser_visual_js(&mut self, ctx: &egui::Context, id: BrowserTabId) {
        let Some((current_url, mode, motion_frozen)) = self
            .browser
            .tabs
            .iter()
            .find(|t| t.id == id)
            .map(|t| (t.current_url.clone(), t.visual.mode, t.visual.motion_frozen))
        else {
            return;
        };
        if current_url == "about:blank" {
            return;
        }
        let mode_str = match mode {
            crate::viewer::browser_inspector::VisualSelectionMode::Off => "off",
            crate::viewer::browser_inspector::VisualSelectionMode::Element => "element",
            crate::viewer::browser_inspector::VisualSelectionMode::Region => "region",
        };
        let freeze_str = if motion_frozen { "true" } else { "false" };
        let script = format!(
            "{}\nwindow.__operonVisualSetMode && window.__operonVisualSetMode(\"{mode_str}\");\nwindow.__operonVisualSetFreeze && window.__operonVisualSetFreeze({freeze_str});",
            crate::viewer::browser_inspector::BROWSER_INSPECTOR_JS
        );
        if sys::webview_ensure_and_sync(id, ctx, sys::WebViewCommand::EvaluateJs(&script)).is_some()
        {
            if let Some(tab) = self.browser.tabs.iter_mut().find(|t| t.id == id) {
                tab.visual.last_injected_url = Some(current_url);
            }
        }
    }

    pub(crate) fn poll_browser_visual_events(
        &mut self,
        ctx: &egui::Context,
        id: BrowserTabId,
        front: bool,
    ) {
        let reinject_needed = self
            .browser
            .tabs
            .iter_mut()
            .find(|t| t.id == id)
            .is_some_and(|tab| {
                let load_finished = tab.visual.was_loading && !tab.is_loading;
                tab.visual.was_loading = tab.is_loading;
                let active_visual = tab.visual.mode
                    != crate::viewer::browser_inspector::VisualSelectionMode::Off
                    || tab.visual.motion_frozen;
                let url_changed = tab.current_url != "about:blank"
                    && tab.visual.last_injected_url.as_deref() != Some(tab.current_url.as_str());
                active_visual
                    && tab.current_url != "about:blank"
                    && !tab.is_loading
                    && (load_finished || url_changed)
            });
        if reinject_needed {
            self.sync_browser_visual_js(ctx, id);
        }

        let mut needs_js_sync = false;
        for raw in sys::webview_take_visual_messages(id) {
            let Some(event) = crate::viewer::browser_inspector::parse_browser_inspector_event(&raw)
            else {
                continue;
            };
            match event {
                crate::viewer::browser_inspector::BrowserInspectorEvent::Ready => {
                    needs_js_sync = true;
                }
                crate::viewer::browser_inspector::BrowserInspectorEvent::Hover(payload) => {
                    if let Some(tab) = self.browser.tabs.iter_mut().find(|t| t.id == id) {
                        tab.visual.hovered = Some(payload);
                    }
                }
                crate::viewer::browser_inspector::BrowserInspectorEvent::Select(payload)
                | crate::viewer::browser_inspector::BrowserInspectorEvent::Region(payload) => {
                    let pushed = self
                        .browser
                        .tabs
                        .iter_mut()
                        .find(|t| t.id == id)
                        .map(|tab| {
                            let item_id = tab.visual.push_payload(payload.clone());
                            (item_id, tab.visual.attach_screenshot, tab.zoom)
                        });
                    match pushed {
                        Some((Some(item_id), true, zoom)) => {
                            let z = zoom.max(0.1);
                            let min_x = payload.rect.x * z;
                            let min_y = payload.rect.y * z;
                            let max_x = (payload.rect.x + payload.rect.width) * z;
                            let max_y = (payload.rect.y + payload.rect.height) * z;
                            let x0 = min_x.max(0.0);
                            let y0 = min_y.max(0.0);
                            let w = (max_x - x0).max(1.0);
                            let h = (max_y - y0).max(1.0);
                            let snap_rect =
                                egui::Rect::from_min_size(egui::pos2(x0, y0), egui::vec2(w, h));
                            if sys::webview_ensure_and_sync(
                                id,
                                ctx,
                                sys::WebViewCommand::CaptureSnapshot {
                                    request_id: item_id,
                                    rect: Some(snap_rect),
                                },
                            )
                            .is_some()
                            {
                                if let Some(tab) = self.browser.tabs.iter_mut().find(|t| t.id == id)
                                {
                                    tab.visual.pending_snapshots.insert(item_id, Instant::now());
                                }
                            }
                        }
                        Some((None, _, _)) => {
                            self.notice_briefly(tf!(
                                "選択できる項目は最大 {max} 件までです。",
                                max = crate::viewer::browser_inspector::MAX_VISUAL_QUEUE_ITEMS
                            ));
                        }
                        _ => {}
                    }
                }
                crate::viewer::browser_inspector::BrowserInspectorEvent::Escape => {
                    if let Some(tab) = self.browser.tabs.iter_mut().find(|t| t.id == id) {
                        tab.visual.mode =
                            crate::viewer::browser_inspector::VisualSelectionMode::Off;
                        tab.visual.hovered = None;
                    }
                    needs_js_sync = true;
                }
            }
        }
        if needs_js_sync {
            self.sync_browser_visual_js(ctx, id);
        }

        let visual_active = self
            .browser
            .tabs
            .iter()
            .find(|t| t.id == id)
            .is_some_and(|t| {
                !t.find_open
                    && t.visual.mode != crate::viewer::browser_inspector::VisualSelectionMode::Off
            });
        if front
            && visual_active
            && !self.dialog_is_open()
            && !self.command_palette_open
            && !self.usage_popover_open
            && take_escape(ctx)
        {
            if let Some(tab) = self.browser.tabs.iter_mut().find(|t| t.id == id) {
                tab.visual.mode = crate::viewer::browser_inspector::VisualSelectionMode::Off;
                tab.visual.hovered = None;
            }
            self.sync_browser_visual_js(ctx, id);
        }

        for (item_id, res) in sys::webview_take_snapshot_results(id) {
            match res {
                Ok(png_bytes) => {
                    crate::viewer::browser_inspector::queue_snapshot_write(
                        id,
                        item_id,
                        png_bytes,
                        Some(ctx),
                    );
                }
                Err(_) => {
                    if let Some(tab) = self.browser.tabs.iter_mut().find(|t| t.id == id) {
                        tab.visual.attach_snapshot_path(item_id, None);
                    }
                }
            }
        }
        for (item_id, res) in crate::viewer::browser_inspector::poll_snapshot_writes(id) {
            if let Some(tab) = self.browser.tabs.iter_mut().find(|t| t.id == id) {
                tab.visual.attach_snapshot_path(item_id, res.ok());
            }
        }

        let ready_to_send = self
            .browser
            .tabs
            .iter_mut()
            .find(|t| t.id == id)
            .is_some_and(|tab| {
                tab.visual.prune_timed_out_snapshots(Instant::now());
                if tab.visual.pending_send_after_snapshot
                    && !tab.visual.pending_snapshots.is_empty()
                {
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
                if tab.visual.pending_send_after_snapshot && tab.visual.pending_snapshots.is_empty()
                {
                    tab.visual.pending_send_after_snapshot = false;
                    true
                } else {
                    false
                }
            });
        if ready_to_send {
            self.dispatch_browser_visual_prompt(id);
        }
    }

    fn browser_visual_prompt_text(&self, tab: &crate::viewer::browser::BrowserTab) -> String {
        let target_title = if tab.current_url.is_empty() || tab.current_url == "about:blank" {
            if tab.title.is_empty() {
                "Browser"
            } else {
                tab.title.as_str()
            }
        } else {
            tab.current_url.as_str()
        };
        crate::viewer::browser_inspector::format_visual_context_for_agent(
            target_title,
            &tab.visual.queue,
            &tab.visual.instruction,
        )
    }

    pub(crate) fn dispatch_browser_visual_prompt(&mut self, id: BrowserTabId) {
        let Some(tab) = self.browser.tabs.iter().find(|t| t.id == id) else {
            return;
        };
        if tab.visual.queue.is_empty() || tab.visual.instruction.trim().is_empty() {
            return;
        }
        let project_id = tab.project;
        let selected_session = tab.visual.target_session;
        let count = tab.visual.queue.len();
        let msg = self.browser_visual_prompt_text(tab);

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
            if let Some(tab) = self.browser.tabs.iter_mut().find(|t| t.id == id) {
                tab.visual.clear_queue();
                tab.visual.instruction.clear();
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
        // Only hide overlays during an actual pointer drag (e.g. pane/split
        // resize or scrollbar drag), not on a simple click — hiding a child
        // NSWindow on mouse-down disrupts macOS click completion on tab ×
        // buttons and toolbar controls.
        let pointer_dragging =
            ctx.input(|i| i.pointer.is_decidedly_dragging()) || self.browser_hub_rt.split_dragging;
        let globally_occluded = self.dialog_is_open()
            || self.command_palette_open
            || self.usage_popover_open
            || self.is_any_drag_active()
            || self.terminal_link_menu_open()
            || self.terminal_context_menu.is_some()
            || egui::Popup::is_any_open(ctx)
            || pointer_dragging
            || hovering_files
            || minimized;

        let toast_visible = notice_is_brief(&self.notice, &self.brief_notice)
            || (self.page.is_full_width()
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
        let needs_host_focus = self.browser_url_needs_focus
            || self.browser_find_needs_focus
            || self.browser_hub_rt.url_needs_focus
            || self.browser_hub_rt.find_needs_focus;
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
                if needs_host_focus {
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
