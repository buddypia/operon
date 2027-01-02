//! The session page's one list (change 285): the column's rows are a
//! project's session tabs, both in one order, and a pinned session stays
//! first and open. The order and the pins live in `session-order.json`.

use crate::launch_menu::WORKSPACE_LAUNCH_CHOICES;
use crate::*;
use std::hash::{Hash, Hasher};

#[derive(Clone, Debug)]
pub(crate) struct SidebarGroupCount {
    pub(crate) group: SessionStatusGroup,
    pub(crate) count: usize,
    /// The group's sessions in the column's order; the chip steps through
    /// them one click at a time.
    pub(crate) sessions: Vec<Uuid>,
}

/// Where a project's status chip left off: the session it opened and that
/// session's place in the group then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StatusChipCycle {
    pub(crate) project: Uuid,
    pub(crate) group: SessionStatusGroup,
    pub(crate) session: Uuid,
    pub(crate) index: usize,
}

/// Which of a status group's sessions a chip click opens: the first, or the
/// one after the session the same chip opened last while that is still the
/// one shown, wrapping to the first. A session that has left the group since
/// leaves the next one in its place, so that one is opened.
pub(crate) fn next_status_chip_session(
    sessions: &[Uuid],
    previous: Option<(Uuid, usize)>,
) -> Option<(Uuid, usize)> {
    if sessions.is_empty() {
        return None;
    }
    let index = match previous {
        Some((session, index)) => match sessions.iter().position(|id| *id == session) {
            Some(at) => (at + 1) % sessions.len(),
            None if index < sessions.len() => index,
            None => 0,
        },
        None => 0,
    };
    Some((sessions[index], index))
}

#[derive(Clone, Debug)]
pub(crate) struct SidebarRowData {
    pub(crate) id: Uuid,
    pub(crate) title: String,
    pub(crate) agent: String,
    pub(crate) kind: SessionStatusKind,
    pub(crate) pinned: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct SidebarProjectData {
    pub(crate) id: Uuid,
    /// The 「未分類」 group (change 330): first, not a drag handle, its +
    /// starts at the home folder, and its name opens no detail.
    pub(crate) unsorted: bool,
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    pub(crate) unfolded: bool,
    pub(crate) group_counts: Vec<SidebarGroupCount>,
    pub(crate) rows: Vec<SidebarRowData>,
}

impl SidebarProjectData {
    #[allow(dead_code)]
    pub(crate) fn has_folder(&self) -> bool {
        !self.unsorted && !self.path.as_os_str().is_empty()
    }
}

/// One line of the column, top to bottom (change 353): a group's heading,
/// or a project, by its index in `SidebarViewData::projects`, with the group
/// it is drawn in.
#[derive(Clone, Debug)]
pub(crate) enum SidebarLine {
    Group {
        id: Uuid,
        name: String,
        folded: bool,
        members: usize,
    },
    Project {
        index: usize,
        group: Option<Uuid>,
    },
}

#[derive(Default, Debug)]
pub(crate) struct SidebarViewData {
    pub(crate) filtering: bool,
    pub(crate) has_any_projects: bool,
    pub(crate) has_matches: bool,
    pub(crate) projects: Vec<SidebarProjectData>,
    pub(crate) lines: Vec<SidebarLine>,
    /// Every group, in the column's order, for 「グループへ移動」.
    pub(crate) groups: Vec<(Uuid, String)>,
}

#[derive(Default)]
pub(crate) struct SidebarViewCache {
    fingerprint: Option<u64>,
    data: Arc<SidebarViewData>,
    pub(crate) builds: usize,
    pub(crate) hits: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct TerminalTabRowData {
    pub(crate) session: Session,
    pub(crate) shown_title: String,
    pub(crate) static_status: Option<SessionStatusView>,
}

#[derive(Clone, Debug)]
pub(crate) struct TerminalTabProjectData {
    pub(crate) project_id: Uuid,
    pub(crate) proj_idx: usize,
    pub(crate) rows: Vec<TerminalTabRowData>,
    pub(crate) pinned_here: usize,
}

#[derive(Default, Debug)]
pub(crate) struct TerminalTabsData {
    pub(crate) matching_indices: Vec<usize>,
    pub(crate) group_counts: [usize; 3],
    pub(crate) pinning: bool,
    pub(crate) filtering: bool,
    pub(crate) project_columns: Vec<TerminalTabProjectData>,
}

#[derive(Default)]
pub(crate) struct TerminalTabsCache {
    fingerprint: Option<u64>,
    data: Arc<TerminalTabsData>,
}

#[derive(Clone, Debug)]
pub(crate) struct SessionGridEntry {
    pub(crate) session: Session,
    pub(crate) shown_title: String,
    pub(crate) static_status: Option<SessionStatusView>,
    pub(crate) failed_dependency: Option<String>,
    pub(crate) depends_labels: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct SessionGridProjectData {
    pub(crate) project: Project,
    pub(crate) path_summary: String,
    pub(crate) sessions: Vec<SessionGridEntry>,
}

#[derive(Default, Debug)]
pub(crate) struct SessionGridData {
    pub(crate) has_any_projects: bool,
    pub(crate) has_any_filter_matches: bool,
    pub(crate) filtering: bool,
    pub(crate) search_empty: bool,
    pub(crate) projects: Vec<SessionGridProjectData>,
}

#[derive(Default)]
pub(crate) struct SessionGridCache {
    fingerprint: Option<u64>,
    data: Arc<SessionGridData>,
}

fn hash_workspace_tabs(tabs: &WorkspaceTabs, h: &mut impl Hasher) {
    tabs.focused.hash(h);
    tabs.groups.len().hash(h);
    for g in &tabs.groups {
        g.id.hash(h);
        g.active.hash(h);
        g.tabs.len().hash(h);
        for tab in &g.tabs {
            match tab {
                WorkspaceTab::Session(id) => {
                    0u8.hash(h);
                    id.hash(h);
                }
                WorkspaceTab::Document(doc) => {
                    1u8.hash(h);
                    doc.hash(h);
                }
                WorkspaceTab::Browser(id) => {
                    2u8.hash(h);
                    id.hash(h);
                }
                WorkspaceTab::VisualInspector(id) => {
                    3u8.hash(h);
                    id.hash(h);
                }
            }
        }
    }
}

pub(crate) fn hash_session_origin(origin: Option<SessionOrigin>, h: &mut impl Hasher) {
    match origin {
        None => 0u8.hash(h),
        Some(SessionOrigin::Restored { from }) => {
            1u8.hash(h);
            std::mem::discriminant(&from).hash(h);
        }
        Some(SessionOrigin::Resumed { from }) => {
            2u8.hash(h);
            std::mem::discriminant(&from).hash(h);
        }
        Some(SessionOrigin::Adopted) => 3u8.hash(h),
        Some(SessionOrigin::PlainTerminal) => 4u8.hash(h),
    }
}

fn hash_session_for_view(s: &Session, h: &mut impl Hasher) {
    s.id.hash(h);
    s.project_id.hash(h);
    s.name.hash(h);
    s.goal.hash(h);
    s.agent.hash(h);
    s.tmux_name.hash(h);
    s.created_at.hash(h);
    s.launched_at.hash(h);
    std::mem::discriminant(&s.status).hash(h);
    s.worktree_path.hash(h);
    s.branch.hash(h);
    s.agent_command.hash(h);
    s.native_session_id.hash(h);
    s.native_session_path.hash(h);
    s.native_session_cwd.hash(h);
    hash_session_origin(s.origin, h);
    s.depends_on.hash(h);
    s.auto_named.hash(h);
}

impl Project {
    /// Whether this is the 「未分類」 project of change 330, which holds the
    /// sessions started without choosing a project. It is never offered,
    /// counted or scanned as a project. Here rather than in `src/models.rs`:
    /// the store's shape does not change, only how the column reads a record.
    pub(crate) fn is_unsorted(&self) -> bool {
        self.id == UNSORTED_PROJECT_ID
    }

    /// Whether this project has a linked physical folder on disk (change 410).
    /// Pathless projects store an empty `path` and 「未分類」 uses the home folder.
    pub(crate) fn has_folder(&self) -> bool {
        !self.is_unsorted() && !self.path.as_os_str().is_empty()
    }

    /// Whether this is a user-created project with no folder linked yet (change 410).
    pub(crate) fn is_pathless(&self) -> bool {
        !self.is_unsorted() && self.path.as_os_str().is_empty()
    }

    /// The linked folder path, when this project has one.
    pub(crate) fn folder_path(&self) -> Option<&Path> {
        self.has_folder().then_some(self.path.as_path())
    }

    /// The directory sessions in this project start in: the linked folder, or
    /// the home folder for a pathless project (change 410).
    pub(crate) fn launch_directory(&self) -> Option<PathBuf> {
        if !self.path.as_os_str().is_empty() {
            Some(self.path.clone())
        } else if self.is_pathless() {
            home_directory()
        } else {
            None
        }
    }

    /// Display text for the project's location.
    pub(crate) fn path_summary(&self) -> String {
        if self.has_folder() {
            friendly_path(&self.path)
        } else {
            tr("フォルダ未設定 · ホームフォルダ（~）で実行").to_owned()
        }
    }
}

/// Every project the person registered: the store's, without the 「未分類」
/// one (change 330), which is never offered, counted or scanned as a project.
pub(crate) fn registered_projects(projects: &[Project]) -> impl Iterator<Item = &Project> + Clone {
    projects.iter().filter(|project| !project.is_unsorted())
}

/// Registered projects that have a physical folder linked (change 410).
pub(crate) fn folder_projects(projects: &[Project]) -> impl Iterator<Item = &Project> + Clone {
    registered_projects(projects).filter(|project| project.has_folder())
}

/// Whether `session` may change project (change 330): one running in a git
/// worktree may not, since landing and pull requests act on its branch in its
/// own project's repository. It runs at a project's folder when it has no
/// `worktree_path` or that path is some project's launch directory (or home).
pub(crate) fn session_can_move(session: &Session, projects: &[Project]) -> bool {
    let home = home_directory();
    session.branch.is_none()
        && session.worktree_path.as_ref().is_none_or(|path| {
            home.as_ref() == Some(path)
                || projects
                    .iter()
                    .any(|project| project.launch_directory().as_ref() == Some(path))
        })
}

/// Whether `session` runs at the home folder (「未分類」 of change 330 or a
/// pathless project of change 410): filed there, or moved out of it and still
/// running where it started. Its files and changes would be a scan of the
/// whole home folder.
pub(crate) fn session_runs_at_home(session: &Session, projects: &[Project]) -> bool {
    let home = projects
        .iter()
        .find(|project| project.is_unsorted())
        .map(|project| project.path.clone())
        .or_else(home_directory);
    let project = projects
        .iter()
        .find(|project| project.id == session.project_id);
    match session.worktree_path.as_ref() {
        None => project.is_some_and(|project| project.is_unsorted() || project.is_pathless()),
        Some(wt) => {
            if folder_projects(projects).any(|project| &project.path == wt) {
                false
            } else {
                project.is_some_and(Project::is_unsorted) || home.as_ref() == Some(wt)
            }
        }
    }
}

/// What a person reads for `project`: 「未分類」 in the running language for
/// the unsorted one, whatever language created its record.
pub(crate) fn project_display_name(project: &Project) -> String {
    if project.is_unsorted() {
        tr("未分類").to_owned()
    } else {
        project.name.clone()
    }
}

/// A project's rows in the session list: where each sits in the store, and how
/// many more of its sessions the 要対応 section draws instead.
#[derive(Default)]
pub(crate) struct ColumnRows {
    pub(crate) rows: Vec<(usize, Uuid)>,
    pub(crate) pinned: usize,
}

struct IndexedSession<'a>(usize, &'a Session);

impl std::borrow::Borrow<Session> for IndexedSession<'_> {
    fn borrow(&self) -> &Session {
        self.1
    }
}

/// How far past the view a row is still drawn, so keyboard focus can walk on
/// to it and the scroll that follows has it ready.
const SESSION_ROW_OVERSCAN: f32 = 200.0;

fn session_row_height_id(session_id: Uuid) -> egui::Id {
    egui::Id::unique(("session-row-height", session_id))
}

pub(crate) fn remember_session_row_height(ui: &egui::Ui, session_id: Uuid, height: f32) {
    ui.data_mut(|data| data.insert_temp(session_row_height_id(session_id), height));
}

impl OperonApp {
    /// What a session is called wherever it is named: as its row in the left
    /// column (change 430). Home, ⌘K, the grid and the notifications read the
    /// record themselves, and one session went by two names.
    pub(crate) fn shown_title(&self, session: &Session) -> String {
        session_list_title(
            session,
            self.session_prompt_turns
                .get(&session.id)
                .and_then(|turns| turns.first())
                .map(|turn| turn.prompt.as_str()),
        )
    }

    /// Every project's rows from one pass over the matching sessions, each
    /// project's in the column's order.
    pub(crate) fn column_rows_by_project(
        &self,
        matching: &[usize],
        pinning: bool,
    ) -> HashMap<Uuid, ColumnRows> {
        let mut grouped: HashMap<Uuid, (Vec<IndexedSession<'_>>, usize)> = HashMap::new();
        for &at in matching {
            let session = &self.store.sessions[at];
            if !self.session_matches_filters(session) {
                continue;
            }
            let (rows, pinned) = grouped.entry(session.project_id).or_default();
            if pinning && self.attention_since.contains_key(&session.id) {
                *pinned += 1;
            } else {
                rows.push(IndexedSession(at, session));
            }
        }
        grouped
            .into_iter()
            .map(|(project, (mut rows, pinned))| {
                sort_column_sessions(&mut rows, &self.session_arrangement);
                let rows = rows.into_iter().map(|row| (row.0, row.1.id)).collect();
                (project, ColumnRows { rows, pinned })
            })
            .collect()
    }

    /// The session `id`, looked for first where it was when the list was
    /// built: a row's own action may have moved the store since.
    pub(crate) fn session_at(&self, at: usize, id: Uuid) -> Option<&Session> {
        self.store
            .sessions
            .get(at)
            .filter(|session| session.id == id)
            .or_else(|| self.store.sessions.iter().find(|session| session.id == id))
    }

    /// Stands in for a row out of sight with the room it took when last drawn,
    /// so a long list costs what it shows. A row that is hovered, being
    /// renamed, or asking to be removed is always drawn.
    pub(crate) fn skip_unseen_session_row(
        &self,
        ui: &mut egui::Ui,
        id: Uuid,
    ) -> Option<egui::Rect> {
        if [
            self.hovered_session_row,
            self.renaming_session,
            self.pending_session_close,
        ]
        .contains(&Some(id))
        {
            return None;
        }
        let height = ui.data(|data| data.get_temp::<f32>(session_row_height_id(id)))?;
        let top = ui.cursor().top();
        let view = ui.clip_rect();
        if top <= view.bottom() + SESSION_ROW_OVERSCAN
            && top + height >= view.top() - SESSION_ROW_OVERSCAN
        {
            return None;
        }
        // One auto id, as the row's own scope takes, so later ids do not move.
        Some(
            ui.allocate_space(egui::vec2(ui.available_width(), height))
                .1,
        )
    }

    fn compute_workspace_sync_fingerprint(&self) -> u64 {
        let mut h = FastHasher::new();
        self.workspace_project.hash(&mut h);
        self.selected_session.hash(&mut h);
        let mut seen_hash = UnorderedHash::default();
        for id in &self.workspace_seen_sessions {
            seen_hash.insert(id);
        }
        seen_hash.finish(&mut h);
        self.store.projects.len().hash(&mut h);
        for p in &self.store.projects {
            p.id.hash(&mut h);
        }
        self.store.sessions.len().hash(&mut h);
        for s in &self.store.sessions {
            s.id.hash(&mut h);
            s.project_id.hash(&mut h);
            std::mem::discriminant(&s.status).hash(&mut h);
            s.launched_at.hash(&mut h);
            s.created_at.hash(&mut h);
        }
        self.session_arrangement.projects.hash(&mut h);
        self.session_arrangement.sessions.hash(&mut h);
        self.session_arrangement.pinned.hash(&mut h);
        hash_workspace_tabs(&self.workspace, &mut h);
        self.project_workspaces.len().hash(&mut h);
        let mut pw_hash = UnorderedHash::default();
        for (key, (tabs, _)) in &self.project_workspaces {
            let mut eh = FastHasher::new();
            key.hash(&mut eh);
            hash_workspace_tabs(tabs, &mut eh);
            pw_hash.insert_hash(eh.finish());
        }
        pw_hash.finish(&mut h);
        h.finish()
    }

    fn compute_sidebar_view_fingerprint(&self) -> u64 {
        let mut h = FastHasher::new();
        std::mem::discriminant(&crate::i18n::active_language()).hash(&mut h);
        std::mem::discriminant(&self.store.language).hash(&mut h);
        self.workspace_project.hash(&mut h);
        self.selected_project.hash(&mut h);
        self.selected_session.hash(&mut h);
        self.status_filter.hash(&mut h);
        self.agent_filter.hash(&mut h);
        self.search.hash(&mut h);
        self.session_arrangement.projects.hash(&mut h);
        self.session_arrangement.sessions.hash(&mut h);
        self.session_arrangement.pinned.hash(&mut h);
        self.session_arrangement.groups.hash(&mut h);
        self.appearance.hash_for_sidebar(&mut h);
        let mut unfolded_hash = UnorderedHash::default();
        for id in &self.session_arrangement.unfolded {
            unfolded_hash.insert(id);
        }
        unfolded_hash.finish(&mut h);
        self.store.projects.len().hash(&mut h);
        for p in &self.store.projects {
            p.id.hash(&mut h);
            p.name.hash(&mut h);
            p.path.hash(&mut h);
        }
        self.store.sessions.len().hash(&mut h);
        for s in &self.store.sessions {
            s.id.hash(&mut h);
            s.project_id.hash(&mut h);
            s.name.hash(&mut h);
            s.goal.hash(&mut h);
            s.agent.hash(&mut h);
            hash_session_origin(s.origin, &mut h);
            std::mem::discriminant(&s.status).hash(&mut h);
            s.worktree_path.hash(&mut h);
            s.created_at.hash(&mut h);
            s.launched_at.hash(&mut h);
            std::mem::discriminant(&self.session_status_kind_for(s)).hash(&mut h);
            self.is_session_unread(s.id).hash(&mut h);
            self.session_prompt_turns
                .get(&s.id)
                .and_then(|turns| turns.first())
                .map(|turn| turn.prompt.as_str())
                .hash(&mut h);
        }
        self.workspace.groups.len().hash(&mut h);
        for g in &self.workspace.groups {
            for tab in &g.tabs {
                if let WorkspaceTab::Session(id) = tab {
                    id.hash(&mut h);
                }
            }
        }
        let mut pw_hash = UnorderedHash::default();
        for (owner, (tabs, _)) in &self.project_workspaces {
            let mut eh = FastHasher::new();
            owner.hash(&mut eh);
            for id in tabs.session_ids() {
                id.hash(&mut eh);
            }
            pw_hash.insert_hash(eh.finish());
        }
        pw_hash.finish(&mut h);
        h.finish()
    }

    pub(crate) fn ensure_sidebar_view_cache(&mut self) -> Arc<SidebarViewData> {
        let fp = self.compute_sidebar_view_fingerprint();
        if self.sidebar_view_cache.fingerprint == Some(fp) {
            self.sidebar_view_cache.hits += 1;
            return Arc::clone(&self.sidebar_view_cache.data);
        }
        let mut refs: Vec<&Project> = self.store.projects.iter().collect();
        sort_column_projects(&mut refs, &self.session_arrangement);
        let filtering = self.has_session_filters();
        let mut pinned_set: HashSet<Uuid> =
            self.session_arrangement.pinned.iter().copied().collect();
        let _ = &pinned_set;
        let has_any_projects = refs.iter().any(|project| !project.is_unsorted());
        let mut has_matches = false;
        let mut projects = Vec::with_capacity(refs.len());
        for project in refs {
            let tab_sessions = self.project_tab_sessions(project.id);
            let mut rows = Vec::new();
            let mut group_buckets: [Option<Vec<Uuid>>; 3] = Default::default();
            for session in tab_sessions {
                if !self.session_matches_filters(session) {
                    continue;
                }
                has_matches = true;
                let kind = self.session_status_kind_for(session);
                for group in SessionStatusGroup::GROUPS {
                    if self.kind_in_status_group(kind, session, group) {
                        let entry = &mut group_buckets[group.index()];
                        entry.get_or_insert_with(Vec::new).push(session.id);
                    }
                }
                let title = self.shown_title(session);
                rows.push(SidebarRowData {
                    id: session.id,
                    title,
                    agent: session.agent.clone(),
                    kind,
                    pinned: self.is_session_pinned(session.id),
                });
            }
            if filtering && rows.is_empty() {
                continue;
            }
            let mut group_counts = Vec::new();
            for group in [
                SessionStatusGroup::Free,
                SessionStatusGroup::Busy,
                SessionStatusGroup::NeedsYou,
            ] {
                if let Some(sessions) = group_buckets[group.index()].take() {
                    group_counts.push(SidebarGroupCount {
                        group,
                        count: sessions.len(),
                        sessions,
                    });
                }
            }
            let unfolded = filtering || self.session_arrangement.unfolded.contains(&project.id);
            projects.push(SidebarProjectData {
                id: project.id,
                unsorted: project.is_unsorted(),
                name: project_display_name(project),
                path: project.path.clone(),
                unfolded,
                group_counts,
                rows,
            });
        }
        pinned_set.clear();
        // The group heads the column before its first session too, so its +
        // is there to start one (change 330); a filter lists only matches.
        if !filtering && !self.store.projects.iter().any(Project::is_unsorted) {
            projects.insert(
                0,
                SidebarProjectData {
                    id: UNSORTED_PROJECT_ID,
                    unsorted: true,
                    name: tr("未分類").to_owned(),
                    path: PathBuf::new(),
                    unfolded: false,
                    group_counts: Vec::new(),
                    rows: Vec::new(),
                },
            );
        }
        let (lines, groups) = self.sidebar_lines(&projects, filtering);
        let data = Arc::new(SidebarViewData {
            filtering,
            has_any_projects,
            has_matches,
            projects,
            lines,
            groups,
        });
        self.sidebar_view_cache.fingerprint = Some(fp);
        self.sidebar_view_cache.data = Arc::clone(&data);
        self.sidebar_view_cache.builds += 1;
        data
    }

    /// The column's lines (change 353): 「未分類」 first, then the top-level
    /// items, each group's heading followed by its members unless folded.
    /// A filter unfolds every group and leaves out one with no match.
    fn sidebar_lines(
        &self,
        projects: &[SidebarProjectData],
        filtering: bool,
    ) -> (Vec<SidebarLine>, Vec<(Uuid, String)>) {
        let index_of = |id: Uuid| projects.iter().position(|project| project.id == id);
        let mut lines = projects
            .iter()
            .enumerate()
            .filter(|(_, project)| project.unsorted)
            .map(|(index, _)| SidebarLine::Project { index, group: None })
            .collect::<Vec<_>>();
        let mut groups = Vec::new();
        for item in self.project_column_tree() {
            match item {
                ColumnItem::Project(id) => {
                    if let Some(index) = index_of(id) {
                        lines.push(SidebarLine::Project { index, group: None });
                    }
                }
                ColumnItem::Group { id, members } => {
                    let Some(group) = self.session_arrangement.groups.iter().find(|g| g.id == id)
                    else {
                        continue;
                    };
                    groups.push((id, group.name.clone()));
                    let shown = members
                        .iter()
                        .filter_map(|member| index_of(*member))
                        .collect::<Vec<_>>();
                    if filtering && shown.is_empty() {
                        continue;
                    }
                    let folded = group.folded && !filtering;
                    lines.push(SidebarLine::Group {
                        id,
                        name: group.name.clone(),
                        folded,
                        members: members.len(),
                    });
                    if !folded {
                        lines.extend(shown.into_iter().map(|index| SidebarLine::Project {
                            index,
                            group: Some(id),
                        }));
                    }
                }
            }
        }
        (lines, groups)
    }

    /// Add newly available live sessions once — every project's, each into
    /// its own workspace, so the column, which lists the tabs, shows them
    /// at once (change 285). Preserve every group's active tab, focused file,
    /// and intentional closes across project switches; then put every
    /// workspace's session tabs in the one order the column draws.
    pub(crate) fn sync_workspace_live_sessions(&mut self) {
        let Some(project) = self.workspace_project else {
            return;
        };
        let fp = self.compute_workspace_sync_fingerprint();
        if self.workspace_sync_fingerprint == Some(fp) {
            return;
        }
        let (projects, sessions) = (&self.store.projects, &self.store.sessions);
        let project_ids: HashSet<Uuid> = projects.iter().map(|p| p.id).collect();
        let session_ids: HashSet<Uuid> = sessions.iter().map(|s| s.id).collect();
        self.project_workspaces
            .retain(|id, _| project_ids.contains(id));
        // The shown workspace drops a deleted session's tab after this sync;
        // the others have no frame of their own to do it in.
        for (tabs, _) in self.project_workspaces.values_mut() {
            tabs.retain(|tab| match tab {
                WorkspaceTab::Session(id) => session_ids.contains(id),
                WorkspaceTab::Document(_)
                | WorkspaceTab::Browser(_)
                | WorkspaceTab::VisualInspector(_) => true,
            });
        }
        self.session_arrangement
            .pinned
            .retain(|id| session_ids.contains(id));
        self.workspace_seen_sessions
            .retain(|id| session_ids.contains(id));
        for id in self.workspace.session_ids() {
            self.workspace_seen_sessions.insert(id);
        }
        for (tabs, _) in self.project_workspaces.values() {
            for id in tabs.session_ids() {
                self.workspace_seen_sessions.insert(id);
            }
        }
        let focus = self.workspace.focused.zip(self.workspace.active().cloned());
        let mut live = sessions
            .iter()
            .filter(|session| {
                matches!(
                    session.status,
                    SessionStatus::Queued
                        | SessionStatus::Starting
                        | SessionStatus::Active
                        | SessionStatus::Unknown
                )
            })
            .collect::<Vec<_>>();
        sort_workspace_sessions(&mut live, &self.session_arrangement);
        let preferred = self
            .selected_session
            .filter(|id| live.iter().any(|s| s.id == *id && s.project_id == project))
            .or_else(|| {
                live.iter()
                    .find(|s| s.project_id == project)
                    .map(|session| session.id)
            });
        let new = live
            .iter()
            .filter_map(|session| {
                self.workspace_seen_sessions
                    .insert(session.id)
                    .then_some((session.project_id, session.id))
            })
            .collect::<Vec<_>>();
        for (owner, id) in new {
            if owner == project {
                self.workspace.open(WorkspaceTab::Session(id));
            } else {
                // A project not shown keeps its front tab; the new one waits
                // beside it.
                let (tabs, _) = self.project_workspaces.entry(owner).or_default();
                let front = tabs.focused.zip(tabs.active().cloned());
                tabs.open(WorkspaceTab::Session(id));
                if let Some((group, tab)) = front {
                    tabs.select(group, &tab);
                }
            }
        }
        let arrangement = &self.session_arrangement;
        let ranks: HashMap<Uuid, _> = sessions
            .iter()
            .map(|s| (s.id, workspace_session_rank(s, arrangement)))
            .collect();
        let rank = |id: Uuid| ranks.get(&id).copied();
        self.workspace.arrange(rank);
        for (tabs, _) in self.project_workspaces.values_mut() {
            tabs.arrange(rank);
        }
        if let Some((group, tab)) = focus {
            self.workspace.select(group, &tab);
        } else if let Some(id) = preferred {
            // Select only a present tab: a closed live session is not reopened.
            if let Some(group) = self
                .workspace
                .groups
                .iter()
                .find(|g| g.tabs.contains(&WorkspaceTab::Session(id)))
                .map(|g| g.id)
            {
                self.workspace.select(group, &WorkspaceTab::Session(id));
            }
        }
        self.workspace_sync_generation += 1;
        self.workspace_sync_fingerprint = Some(self.compute_workspace_sync_fingerprint());
    }

    /// 「閉じる」 on a row or a tab (change 286): closes the session's tab
    /// wherever it is. A tab of a project not shown closes in that project's
    /// workspace, and the shown project stays; a pinned one stays open.
    pub(crate) fn close_session_tab(&mut self, id: Uuid) {
        let tab = WorkspaceTab::Session(id);
        if self
            .workspace
            .groups
            .iter()
            .any(|group| group.tabs.contains(&tab))
        {
            self.close_workspace_tab(&tab);
            return;
        }
        if self.is_session_pinned(id) {
            return;
        }
        let mut closed = false;
        let mut group_id = None;
        for (tabs, selected) in self.project_workspaces.values_mut() {
            let found = tabs
                .groups
                .iter()
                .find(|group| group.tabs.contains(&tab))
                .map(|group| group.id);
            if tabs.close(&tab) {
                closed = true;
                group_id = group_id.or(found);
                if *selected == Some(id) {
                    *selected = match tabs.active() {
                        Some(WorkspaceTab::Session(next_id)) => Some(*next_id),
                        _ => None,
                    };
                }
            }
        }
        if closed {
            self.remember_closed_tab_in_group(&tab, group_id);
            self.end_closed_terminal_if_idle(id);
        }
    }

    /// Closes an unpinned session tab automatically when the session finishes
    /// cleanly or is explicitly stopped, moving it to History without flashing
    /// a refusal banner on pinned tabs or clearing unseen neighbour unread
    /// marks while off-screen (change 291).
    pub(crate) fn close_finished_session_tab(&mut self, id: Uuid) {
        if self.is_session_pinned(id) {
            return;
        }
        let tab = WorkspaceTab::Session(id);
        if let Some(group_id) = self
            .workspace
            .groups
            .iter()
            .find(|group| group.tabs.contains(&tab))
            .map(|group| group.id)
        {
            if self.workspace.close(&tab) {
                self.remember_closed_tab_in_group(&tab, Some(group_id));
            }
            if self.page == Page::Sessions && !self.session_library_open {
                if let Some(next) = self.workspace.active().cloned() {
                    self.activate_workspace_tab(&next);
                }
                if self.selected_session == Some(id) {
                    self.set_terminal_session_context(None);
                }
            } else {
                match self.workspace.active().cloned() {
                    Some(WorkspaceTab::Session(next_id)) => {
                        self.set_terminal_session_context(Some(next_id));
                    }
                    _ => {
                        if self.selected_session == Some(id) {
                            self.set_terminal_session_context(None);
                        }
                    }
                }
            }
            return;
        }
        let mut closed = false;
        let mut group_id = None;
        for (tabs, selected) in self.project_workspaces.values_mut() {
            let found = tabs
                .groups
                .iter()
                .find(|group| group.tabs.contains(&tab))
                .map(|group| group.id);
            if tabs.close(&tab) {
                closed = true;
                group_id = group_id.or(found);
                if *selected == Some(id) {
                    *selected = match tabs.active() {
                        Some(WorkspaceTab::Session(next_id)) => Some(*next_id),
                        _ => None,
                    };
                }
            }
        }
        if closed {
            self.remember_closed_tab_in_group(&tab, group_id);
            if self.selected_session == Some(id) {
                self.set_terminal_session_context(None);
            }
        }
    }

    /// Explicit cancellation clears unread marks before closing the unpinned
    /// tab so a session stopped by the person does not linger under 要対応
    /// (change 291).
    pub(crate) fn clear_cancelled_unread_and_close_tab(&mut self, id: Uuid) {
        self.unread_sessions.remove(&id);
        if self.unread_hold == Some(id) {
            self.unread_hold = None;
        }
        self.close_finished_session_tab(id);
    }

    /// The session page column's rows for `project` (change 285): exactly
    /// its session tabs, every group's, in the order the tabs are put in.
    pub(crate) fn project_tab_sessions(&self, project: Uuid) -> Vec<&Session> {
        let tabs = if self.workspace_project == Some(project) {
            Some(&self.workspace)
        } else {
            self.project_workspaces.get(&project).map(|(tabs, _)| tabs)
        };
        let Some(tabs) = tabs else {
            return Vec::new();
        };
        let mut rows = tabs
            .session_ids()
            .filter_map(|id| {
                self.store
                    .sessions
                    .iter()
                    .find(|s| s.id == id && s.project_id == project)
            })
            .collect::<Vec<_>>();
        sort_workspace_sessions(&mut rows, &self.session_arrangement);
        rows
    }

    pub(crate) fn is_session_pinned(&self, session_id: Uuid) -> bool {
        self.session_arrangement.pinned.contains(&session_id)
    }

    /// Pins or unpins a session from its row or its tab, and saves it with
    /// the column's order. A failed write leaves it in effect for this run
    /// and says so.
    pub(crate) fn toggle_session_pin(&mut self, session_id: Uuid) {
        let mut arrangement = self.session_arrangement.clone();
        if let Some(at) = arrangement.pinned.iter().position(|id| *id == session_id) {
            arrangement.pinned.remove(at);
        } else {
            arrangement.pinned.push(session_id);
        }
        self.commit_session_arrangement(arrangement);
    }

    /// After a tab was dropped among `group`'s tabs: the order that group now
    /// shows becomes the column's order, so the rows follow (change 285).
    /// The whole level is written, as a row drag writes it.
    pub(crate) fn follow_tab_drop(&mut self, group: Uuid) {
        let Some(project) = self.workspace_project else {
            return;
        };
        let Some(sequence) = self
            .workspace
            .groups
            .iter()
            .find(|candidate| candidate.id == group)
            .map(|group| {
                group
                    .tabs
                    .iter()
                    .filter_map(|tab| match tab {
                        WorkspaceTab::Session(id) => Some(*id),
                        WorkspaceTab::Document(_)
                        | WorkspaceTab::Browser(_)
                        | WorkspaceTab::VisualInspector(_) => None,
                    })
                    .collect::<Vec<_>>()
            })
        else {
            return;
        };
        let mut level = self
            .store
            .sessions
            .iter()
            .filter(|session| session.project_id == project)
            .collect::<Vec<_>>();
        sort_workspace_sessions(&mut level, &self.session_arrangement);
        let mut order = level.iter().map(|session| session.id).collect::<Vec<_>>();
        follow(&mut order, &sequence);
        let mut arrangement = self.session_arrangement.clone();
        arrangement.sessions.retain(|id| !order.contains(id));
        arrangement.sessions.extend(order);
        self.commit_session_arrangement(arrangement);
    }

    /// Whether any project's workspace, shown or not, holds a tab for it.
    pub(crate) fn session_has_a_tab(&self, session_id: Uuid) -> bool {
        self.workspace.session_ids().any(|id| id == session_id)
            || self
                .project_workspaces
                .values()
                .any(|(tabs, _)| tabs.session_ids().any(|id| id == session_id))
    }

    /// Whether the session is on screen somewhere or has yet to be put there:
    /// it has a tab, or no workspace sync has placed it. What is left is a
    /// session whose tab was closed (change 365).
    pub(crate) fn session_is_open(&self, session_id: Uuid) -> bool {
        self.session_has_a_tab(session_id) || !self.workspace_seen_sessions.contains(&session_id)
    }

    /// Closing the tab of a plain terminal that is only a shell at its prompt
    /// ends the terminal with it (change 365). Nothing else could: the column
    /// lists tabs, so a closed terminal was a shell and a terminal device held
    /// where nobody would look for them. An agent, a terminal with anything
    /// running, one others are queued behind, and a terminal Operon did not
    /// start all keep running as before.
    pub(crate) fn end_closed_terminal_if_idle(&mut self, id: Uuid) {
        if !self.tools.tmux || self.setup_sessions.contains(&id) {
            return;
        }
        let Some(name) = self
            .store
            .sessions
            .iter()
            .find(|session| {
                session.id == id
                    && session.status == SessionStatus::Active
                    && session.agent == "terminal"
                    && terminal_provenance(session) == Some(SessionOrigin::PlainTerminal)
            })
            .map(|session| session.tmux_name.clone())
        else {
            return;
        };
        if queued_dependency_count(&self.store.sessions, id) != 0 {
            return;
        }
        self.spawn_background(BackgroundKey::ClosedTerminalProbe(id), move || {
            BackgroundResult::ClosedTerminalProbed {
                session_id: id,
                idle: tmux_terminal_is_idle(&name),
            }
        });
    }

    /// The probe's answer. The terminal ends only if it was idle and its tab
    /// is still closed: ⇧⌘T in between keeps it.
    pub(crate) fn finish_closed_terminal_probe(&mut self, session_id: Uuid, idle: bool) {
        self.background_tasks
            .remove(&BackgroundKey::ClosedTerminalProbe(session_id));
        let running = self
            .store
            .sessions
            .iter()
            .any(|session| session.id == session_id && session.status == SessionStatus::Active);
        if idle && running && !self.session_has_a_tab(session_id) {
            self.auto_stopped_closed_terminals.insert(session_id);
            self.stop_session(session_id);
        }
    }

    /// Settles a tab once `SessionStopped` lands. If an auto-stopped plain
    /// terminal was reopened via ⇧⌘T while its stop was in flight, keep the
    /// restored tab open and revive it as a live shell instead of closing it
    /// right back under the user (change 467).
    pub(crate) fn finish_stopped_session_tab(&mut self, session_id: Uuid, remove_requested: bool) {
        let reopen_requested = self.reopen_after_stop.remove(&session_id);
        if remove_requested {
            self.auto_stopped_closed_terminals.remove(&session_id);
            self.remove_session_record(session_id);
            return;
        }
        if reopen_requested && self.session_has_a_tab(session_id) {
            self.auto_stopped_closed_terminals.remove(&session_id);
            self.unread_sessions.remove(&session_id);
            if self.unread_hold == Some(session_id) {
                self.unread_hold = None;
            }
            if self.tools.tmux {
                let _ = self.reopen_exited_session_as_shell_attempt(session_id);
                if self.selected_session == Some(session_id) {
                    self.focus_shown_terminal();
                }
            }
            return;
        }
        self.clear_cancelled_unread_and_close_tab(session_id);
    }

    /// The 「未分類」 project (change 330), created at the home folder the
    /// first time a session is started there. `None`, with the notice said,
    /// when there is no home folder or the store cannot be written.
    pub(crate) fn ensure_unsorted_project(&mut self) -> Option<Uuid> {
        if self.store.projects.iter().any(Project::is_unsorted) {
            return Some(UNSORTED_PROJECT_ID);
        }
        let Some(home) = home_directory() else {
            self.notice_failed(tr("ホームフォルダが見つかりません。"));
            return None;
        };
        let previous = self.store.clone();
        self.store.projects.push(Project {
            id: UNSORTED_PROJECT_ID,
            path: home,
            name: tr("未分類").into(),
            added_at: now(),
        });
        if !self.persist() {
            self.store = previous;
            return None;
        }
        if !self
            .session_arrangement
            .unfolded
            .contains(&UNSORTED_PROJECT_ID)
        {
            // Its first session shows at once. Says so itself when the order
            // file cannot be written.
            self.toggle_project_fold(UNSORTED_PROJECT_ID);
        }
        Some(UNSORTED_PROJECT_ID)
    }

    /// Moves `session` to `target` (change 330). Only its project changes: it
    /// keeps running in the folder it started in, which is written into
    /// `worktree_path` when that was left to the project. Its tab leaves the
    /// old project's workspace, and the next sync opens it in the new one's.
    /// Returns whether it moved; a refusal says why in the notice.
    pub(crate) fn move_session_to_project(&mut self, session_id: Uuid, target: Uuid) -> bool {
        let Some(session) = self.store.sessions.iter().find(|s| s.id == session_id) else {
            return false;
        };
        let from = session.project_id;
        if from == target {
            return false;
        }
        if !session_can_move(session, &self.store.projects) {
            self.notice = Some(tr("worktree で動いているセッションは移せません。").into());
            return false;
        }
        // 「未分類」 heads the column before its record exists; a move there
        // creates it, as its first start does.
        if target == UNSORTED_PROJECT_ID && self.ensure_unsorted_project().is_none() {
            return false;
        }
        let Some(target_name) = self
            .store
            .projects
            .iter()
            .find(|project| project.id == target)
            .map(project_display_name)
        else {
            return false;
        };
        let Some((name, worktree_path)) = self
            .store
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .map(|s| (self.shown_title(s), s.worktree_path.clone()))
        else {
            return false;
        };
        let directory = worktree_path.or_else(|| {
            self.store
                .projects
                .iter()
                .find(|project| project.id == from)
                .and_then(Project::launch_directory)
        });
        let previous = self.store.clone();
        if let Some(stored) = self.store.sessions.iter_mut().find(|s| s.id == session_id) {
            stored.project_id = target;
            stored.worktree_path = directory;
        }
        if !self.persist() {
            self.store = previous;
            return false;
        }
        let tab = WorkspaceTab::Session(session_id);
        if self.workspace_project == Some(from) {
            self.workspace.close(&tab);
        } else if let Some((tabs, _)) = self.project_workspaces.get_mut(&from) {
            tabs.close(&tab);
        }
        self.workspace_seen_sessions.remove(&session_id);
        if !self.session_arrangement.unfolded.contains(&target) {
            // Says so itself when the order file cannot be written.
            self.toggle_project_fold(target);
        }
        self.notice_briefly(tf!(
            "{session} を {project} に移しました。",
            session = name,
            project = target_name
        ));
        true
    }

    /// Keeps `arrangement` and writes it: only what the store still holds,
    /// so the file is bounded by it. A failed write leaves it in effect for
    /// this run and says so.
    pub(crate) fn commit_session_arrangement(&mut self, mut arrangement: SessionArrangement) {
        let (projects, sessions) = (&self.store.projects, &self.store.sessions);
        let is_project = |id: &Uuid| projects.iter().any(|project| project.id == *id);
        for group in &mut arrangement.groups {
            group.projects.retain(is_project);
        }
        let groups = &arrangement.groups;
        arrangement
            .projects
            .retain(|id| is_project(id) || groups.iter().any(|group| group.id == *id));
        arrangement
            .sessions
            .retain(|id| sessions.iter().any(|session| session.id == *id));
        arrangement
            .unfolded
            .retain(|id| projects.iter().any(|project| project.id == *id));
        arrangement
            .pinned
            .retain(|id| sessions.iter().any(|session| session.id == *id));
        self.session_arrangement = arrangement;
        if let Err(error) = save_session_arrangement(&self.data_file, &self.session_arrangement) {
            self.notice_failed(tf!("並び順を保存できませんでした: {error}", error = error));
        }
    }

    /// How many sessions want the person: the ones stopped on a question, the
    /// ones stopped on a prerequisite that will never arrive, and the ones
    /// that said something while nobody was reading them.
    pub(crate) fn attention_count(&self) -> usize {
        self.store
            .sessions
            .iter()
            .filter(|session| self.session_in_status_group(session, SessionStatusGroup::NeedsYou))
            .count()
    }

    /// Which state a session is in, without the words.
    pub(crate) fn session_status_kind_for(&self, session: &Session) -> SessionStatusKind {
        let kind = session_status_kind(
            &self.store.sessions,
            session,
            self.cancellation_pending(session.id),
            self.session_activity_for(session.id),
            self.awaiting_first_request.contains(&session.id),
        );
        if kind != SessionStatusKind::Running {
            return kind;
        }
        match self.terminal_front_for(session) {
            Some(TerminalFront::Shell) => SessionStatusKind::AtPrompt,
            Some(TerminalFront::Command) => SessionStatusKind::RunningCommand,
            Some(TerminalFront::Cli) | None => kind,
        }
    }

    /// Whether a session belongs in a group: the one rule of the filter and of
    /// every count beside it. 要対応 lies over the other two, so an unread
    /// session whose agent is idle stands in both.
    pub(crate) fn session_in_status_group(
        &self,
        session: &Session,
        group: SessionStatusGroup,
    ) -> bool {
        self.kind_in_status_group(self.session_status_kind_for(session), session, group)
    }

    /// The same question asked of a kind already in hand.
    pub(crate) fn kind_in_status_group(
        &self,
        kind: SessionStatusKind,
        session: &Session,
        group: SessionStatusGroup,
    ) -> bool {
        if group == SessionStatusGroup::NeedsYou && self.is_session_unread(session.id) {
            return true;
        }
        if matches!(kind, SessionStatusKind::Failed | SessionStatusKind::Lost) {
            return group == SessionStatusGroup::NeedsYou && self.session_has_a_tab(session.id);
        }
        kind.group() == Some(group)
    }

    /// How many sessions are in each group right now, indexed by
    /// `SessionStatusGroup::index`. One pass, no allocation.
    pub(crate) fn status_group_counts(&self) -> [usize; 3] {
        self.status_group_counts_where(|_| true)
    }

    /// The sidebar's tile counts: what each group would show if it were chosen
    /// alone with the current CLI choice, so a number never promises rows the
    /// column will not draw — and the column draws only tabs (change 285).
    pub(crate) fn status_group_counts_for_chosen_agents(&self) -> [usize; 3] {
        let mut tab_ids: HashSet<Uuid> = self.workspace.session_ids().collect();
        for (tabs, _) in self.project_workspaces.values() {
            tab_ids.extend(tabs.session_ids());
        }
        self.status_group_counts_where(|session| {
            self.session_matches_agent_filter(session) && tab_ids.contains(&session.id)
        })
    }

    fn status_group_counts_where(&self, keep: impl Fn(&Session) -> bool) -> [usize; 3] {
        let mut counts = [0usize; 3];
        for session in self.store.sessions.iter().filter(|session| keep(session)) {
            let kind = self.session_status_kind_for(session);
            for group in SessionStatusGroup::GROUPS {
                if self.kind_in_status_group(kind, session, group) {
                    counts[group.index()] += 1;
                }
            }
        }
        counts
    }

    /// Keeps the 要対応 queue in step with the sessions, once per frame before
    /// anything draws, without allocating on steady frames.
    pub(crate) fn track_attention(&mut self, now: Instant) {
        let mut since = std::mem::take(&mut self.attention_since);
        let mut changed = false;
        let mut seen = 0usize;
        for session in &self.store.sessions {
            if self.session_in_status_group(session, SessionStatusGroup::NeedsYou) {
                seen += 1;
                since.entry(session.id).or_insert_with(|| {
                    changed = true;
                    now
                });
            } else if since.remove(&session.id).is_some() {
                changed = true;
            }
        }
        // Only a session removed from `store.sessions` can be left over.
        if since.len() != seen {
            let before = since.len();
            since.retain(|id, _| self.store.sessions.iter().any(|s| s.id == *id));
            if since.len() != before {
                changed = true;
            }
        }
        self.attention_since = since;
        if changed {
            let by_id: HashMap<Uuid, &Session> =
                self.store.sessions.iter().map(|s| (s.id, s)).collect();
            let mut order: Vec<(Instant, Reverse<u64>, Uuid)> = self
                .attention_since
                .iter()
                .map(|(id, entered)| {
                    let launched = by_id
                        .get(id)
                        .map(|session| session.launched_at.unwrap_or(session.created_at))
                        .unwrap_or_default();
                    (*entered, Reverse(launched), *id)
                })
                .collect();
            order.sort();
            self.attention_order = order.into_iter().map(|(_, _, id)| id).collect();
            self.waiting_reply_drafts
                .retain(|id, _| self.attention_since.contains_key(id));
        }
    }

    /// ⌘J: the queued session after the one on screen, wrapping, opened with
    /// the keyboard in its terminal when there is a live pane to type into.
    pub(crate) fn open_next_waiting_session(&mut self) {
        let Some(next) = next_in_attention_queue(&self.attention_order, self.selected_session)
        else {
            self.notice_briefly(tr("返事を待っているセッションはありません。"));
            return;
        };
        self.go_to_session(next);
    }

    /// A project's status chip was clicked: opens the group's next session.
    pub(crate) fn open_status_chip_session(
        &mut self,
        project: Uuid,
        group: SessionStatusGroup,
        sessions: &[Uuid],
    ) {
        let previous = self
            .status_chip_cycle
            .filter(|cycle| {
                cycle.project == project
                    && cycle.group == group
                    && self.selected_session == Some(cycle.session)
            })
            .map(|cycle| (cycle.session, cycle.index));
        let Some((session, index)) = next_status_chip_session(sessions, previous) else {
            return;
        };
        self.open_session_in_terminal(session);
        self.status_chip_cycle = Some(StatusChipCycle {
            project,
            group,
            session,
            index,
        });
    }

    /// Opens the session whose notification was clicked, the last one when
    /// several were. Behind a sheet that holds typed text the click waits for
    /// the sheet to close: changing project would throw the text away.
    pub(crate) fn open_clicked_notification(&mut self, ctx: &egui::Context) {
        if self.dialog_holds_answer() {
            return;
        }
        let notification = self
            .notification_clicks
            .as_ref()
            .and_then(|clicks| clicks.try_iter().last());
        let handoffs: Vec<Handoff> = self
            .handoffs
            .as_ref()
            .map(|handoffs| handoffs.try_iter().collect())
            .unwrap_or_default();
        if notification.is_none() && handoffs.is_empty() {
            return;
        }
        // macOS brings the application forward and leaves a window that was
        // minimised in the Dock.
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        let session_id = notification.or_else(|| {
            handoffs
                .into_iter()
                .rev()
                .find_map(|handoff| match handoff {
                    Handoff::Open(id) => Some(id),
                    Handoff::Show => None,
                })
        });
        if let Some(session_id) = session_id {
            self.close_command_palette();
            self.go_to_session(session_id);
        }
    }

    /// Where a macOS notification came from: `group › project` when the
    /// session's project belongs to a group, `project` otherwise, and
    /// `APP_NAME` when the session or project is missing or unnamed.
    pub(crate) fn notification_title(&self, session_id: Uuid) -> String {
        let Some(project_id) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .map(|session| session.project_id)
        else {
            return APP_NAME.to_owned();
        };
        let Some(project) = self
            .store
            .projects
            .iter()
            .find(|project| project.id == project_id)
        else {
            return APP_NAME.to_owned();
        };
        let project_name = project_display_name(project);
        let project_name = project_name.trim();
        if project_name.is_empty() {
            return APP_NAME.to_owned();
        }
        match self
            .project_group(project.id)
            .map(|group| group.name.trim())
            .filter(|name| !name.is_empty())
        {
            Some(group_name) => format!("{group_name} › {project_name}"),
            None => project_name.to_owned(),
        }
    }

    /// Synchronizes the left session column to `session_id`: clears sidebar
    /// filters that would hide the session, unfolds its project group and
    /// project, and asks the column to scroll the session row to its top.
    pub(crate) fn reveal_session_in_column(&mut self, session_id: Uuid) {
        let Some((project_id, hidden_by_filter)) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .map(|session| {
                (
                    session.project_id,
                    self.has_session_filters() && !self.session_matches_filters(session),
                )
            })
        else {
            return;
        };
        if hidden_by_filter {
            self.clear_session_filters();
        }
        self.reveal_in_column(session_crumb::CrumbStep::Session {
            project: project_id,
            session: session_id,
        });
    }

    /// Takes in what macOS answers about notifications. A refusal is said once,
    /// and again after a permission that was taken back; it waits for a notice
    /// that is already up.
    pub(crate) fn track_notification_permission(&mut self, answer: Option<bool>) {
        self.notification_permission = answer;
        if answer != Some(false) {
            self.notification_refusal_told = false;
        } else if self.store.notifications_enabled
            && !self.notification_refusal_told
            && self.notice.is_none()
        {
            self.notification_refusal_told = true;
            self.notice = Some(
                tr("macOS が Operon の通知を許可していないため、通知は表示されません。設定 › 通知 から許可できます。")
                    .to_owned(),
            );
        }
    }

    /// What a pinned row says under its project line: the words that ended the
    /// agent's turn, or that it is waiting on a permission or an answer.
    pub(crate) fn session_attention_line(&self, session_id: Uuid) -> Option<&str> {
        match self.session_activity_for(session_id)? {
            // A session that ended on a question waits for nothing any more.
            AgentActivity::AwaitingInput => self
                .store
                .sessions
                .iter()
                .any(|session| session.id == session_id && session.status == SessionStatus::Active)
                .then(|| tr("許可または回答を待っています")),
            AgentActivity::Idle => self
                .fresh_hook_status(session_id)?
                .last_message
                .as_deref()
                .map(str::trim)
                .filter(|words| !words.is_empty()),
            AgentActivity::Working => None,
        }
    }

    /// How long a queued session has wanted a person, or `None` when it does
    /// not.
    pub(crate) fn attention_wait(&self, session_id: Uuid, now: Instant) -> Option<Duration> {
        self.attention_since
            .get(&session_id)
            .map(|entered| now.saturating_duration_since(*entered))
    }

    /// Whether the session list should show this session.
    pub(crate) fn session_matches_status_filter(&self, session: &Session) -> bool {
        if !self.status_filter.iter().any(|selected| *selected) {
            return true;
        }
        let kind = self.session_status_kind_for(session);
        SessionStatusGroup::GROUPS.iter().any(|group| {
            self.status_filter[group.index()] && self.kind_in_status_group(kind, session, *group)
        })
    }

    pub(crate) fn session_matches_filters(&self, session: &Session) -> bool {
        self.session_matches_agent_filter(session) && self.session_matches_status_filter(session)
    }

    pub(crate) fn session_matches_agent_filter(&self, session: &Session) -> bool {
        !self.agent_filter.iter().any(|selected| *selected)
            || self.agent_filter[session_agent_filter_index(&session.agent)]
    }

    pub(crate) fn has_session_filters(&self) -> bool {
        self.status_filter.iter().any(|selected| *selected)
            || self.agent_filter.iter().any(|selected| *selected)
    }

    /// How many sessions the column shows while a filter is on.
    pub(crate) fn matching_session_count(&self) -> usize {
        self.store
            .sessions
            .iter()
            .filter(|session| self.session_matches_filters(session))
            .count()
    }

    /// How many of 要対応's sessions, under the current CLI choice, are
    /// waiting on a permission or an answer.
    pub(crate) fn waiting_session_count(&self) -> usize {
        self.store
            .sessions
            .iter()
            .filter(|session| {
                self.session_matches_agent_filter(session)
                    && self.session_status_kind_for(session) == SessionStatusKind::Waiting
            })
            .count()
    }

    pub(crate) fn toggle_agent_filter(&mut self, index: usize) {
        if let Some(selected) = self.agent_filter.get_mut(index) {
            *selected = !*selected;
            self.forget_pending_session_close();
        }
    }

    pub(crate) fn clear_agent_filter(&mut self) {
        self.agent_filter = [false; 6];
        self.forget_pending_session_close();
    }

    pub(crate) fn clear_session_filters(&mut self) {
        self.clear_agent_filter();
        self.clear_status_filter();
    }

    /// Turn one chip on or off.
    pub(crate) fn toggle_status_filter(&mut self, group: SessionStatusGroup) {
        let index = group.index();
        self.status_filter[index] = !self.status_filter[index];
        self.forget_pending_session_close();
    }

    pub(crate) fn clear_status_filter(&mut self) {
        self.status_filter = [false; 3];
        self.forget_pending_session_close();
    }

    /// The one move the home screen's attention banner offers: the session
    /// list, already narrowed to the sessions it was counting.
    pub(crate) fn show_sessions_needing_you(&mut self) {
        self.show_status_group(SessionStatusGroup::NeedsYou);
    }

    /// The session list narrowed to exactly one group — what a Home tile opens.
    pub(crate) fn show_status_group(&mut self, group: SessionStatusGroup) {
        self.show_history_list();
        self.status_filter[group.index()] = true;
    }

    /// The history list with nothing narrowing it: what Home's 「すべて表示」
    /// opens. `Page::Sessions` alone showed whatever was open there last.
    pub(crate) fn show_history_list(&mut self) {
        self.page = Page::Sessions;
        self.session_library_open = true;
        self.session_view = SessionView::List;
        self.search.clear();
        self.clear_session_filters();
        self.forget_pending_session_close();
    }

    pub(crate) fn forget_pending_session_close(&mut self) {
        self.pending_session_close = None;
        self.pending_history_open = None;
    }

    /// The state to show for a session, including the live agent activity the
    /// poller has settled on.
    pub(crate) fn status_view(&self, session: &Session) -> SessionStatusView {
        let kind = self.session_status_kind_for(session);
        let mut view = session_status_view(&self.store.sessions, session, kind);
        if let Some(tool) = self
            .fresh_hook_status(session.id)
            .filter(|_| kind == SessionStatusKind::Working)
            .and_then(|status| status.tool.as_deref())
        {
            view.hint = tf!("{p0} を実行中", p0 = tool);
        }
        view.hint = self.with_working_time(&view.hint, session.id, Instant::now());
        view
    }

    /// Goes to a session chosen outside the session column: opens it and
    /// brings its row to the column's top (change 461). The column's own rows
    /// and count chips only open it: a row that left the pointer would hand
    /// the second press of a double-click to another session.
    pub(crate) fn go_to_session(&mut self, session_id: Uuid) {
        self.open_session_in_terminal(session_id);
        self.reveal_session_in_column(session_id);
    }

    /// Opens a session a person chose, from wherever they chose it: the
    /// keyboard goes to its pane when there is a live one to type into.
    pub(crate) fn open_session_in_terminal(&mut self, session_id: Uuid) {
        if !self
            .store
            .sessions
            .iter()
            .any(|session| session.id == session_id)
        {
            return;
        }
        self.pending_history_open = None;
        self.terminal_capture_missing.remove(&session_id);
        self.select_session(session_id);
        self.page = Page::Sessions;
        self.session_library_open = false;
        // Fetch immediately instead of making the newly selected terminal wait
        // for the periodic two-second session poll.
        self.refresh_session_output(session_id);
        self.focus_shown_terminal();
    }

    /// Asks for the keyboard for the terminal a person has just gone to, so
    /// that what they type next arrives there (change 412). Only one that is
    /// on screen and running: a request nothing honours now would take the
    /// keyboard later, from whatever has it by then.
    fn focus_shown_terminal(&mut self) {
        let shown = match self.workspace.active() {
            Some(WorkspaceTab::Session(id)) => Some(*id),
            _ => None,
        };
        self.terminal_focus_request = shown.filter(|id| {
            self.is_session_on_screen(*id)
                && self
                    .store
                    .sessions
                    .iter()
                    .any(|session| session.id == *id && session.status == SessionStatus::Active)
        });
    }

    pub(crate) fn workspace_tab_project(&self, tab: &WorkspaceTab) -> Option<Uuid> {
        match tab {
            WorkspaceTab::Session(id) => self
                .store
                .sessions
                .iter()
                .find(|session| session.id == *id)
                .map(|session| session.project_id),
            WorkspaceTab::Document(id) => Some(id.project),
            WorkspaceTab::Browser(id) => self
                .browser
                .tabs
                .iter()
                .find(|page| page.id == *id)
                .map(|page| page.project),
            WorkspaceTab::VisualInspector(id) => self
                .visual_inspector
                .tabs
                .iter()
                .find(|tab| tab.id == *id)
                .map(|tab| tab.project),
        }
    }

    /// Swap only view state. Document buffers remain in open_documents, including
    /// unsaved edits; this does not write or change a session's lifetime.
    pub(crate) fn switch_workspace_project(&mut self, project: Uuid) {
        let previous_project = self.workspace_project.or_else(|| {
            self.workspace
                .active()
                .and_then(|tab| self.workspace_tab_project(tab))
        });
        if previous_project != Some(project) {
            let (next, context) = self.project_workspaces.remove(&project).unwrap_or_default();
            let context = context.or_else(|| {
                previous_project
                    .is_none()
                    .then_some(self.selected_session)
                    .flatten()
            });
            let previous = std::mem::replace(&mut self.workspace, next);
            if let Some(previous_project) = previous_project {
                self.project_workspaces
                    .insert(previous_project, (previous, self.selected_session));
            }
            let context = context.filter(|id| {
                self.store
                    .sessions
                    .iter()
                    .any(|session| session.id == *id && session.project_id == project)
            });
            self.set_terminal_session_context(context);
            self.workspace_drag = None;
            self.terminal_focus_request = None;
            self.active_document = match self.workspace.active() {
                Some(WorkspaceTab::Document(id)) => Some(id.clone()),
                _ => None,
            };
        }
        self.workspace_project = Some(project);
        self.selected_project = Some(project);
        self.workspace_initialized = true;
    }

    pub(crate) fn select_workspace_project(&mut self, project: Uuid) {
        self.pending_history_open = None;
        self.session_library_open = false;
        self.switch_workspace_project(project);
        self.sync_workspace_live_sessions();
        if let Some(tab) = self.workspace.active().cloned() {
            self.activate_workspace_tab(&tab);
        } else {
            self.set_terminal_session_context(None);
            self.active_document = None;
        }
    }

    /// The one place terminal context changes, also used when switching to an
    /// empty project. Merely restoring a file must not mark its session read.
    pub(crate) fn set_terminal_session_context(&mut self, session_id: Option<Uuid>) {
        if self
            .unread_hold
            .is_some_and(|held| Some(held) != session_id)
        {
            self.unread_hold = None;
        }
        if self
            .terminal_focus_request
            .is_some_and(|wanted| Some(wanted) != session_id)
        {
            self.terminal_focus_request = None;
        }
        if self.selected_session != session_id {
            if let Some(prev_session) = self.selected_session {
                if !self.resolved_paths.is_empty() {
                    self.terminal_path_caches
                        .insert(prev_session, std::mem::take(&mut self.resolved_paths));
                }
            } else {
                self.resolved_paths.clear();
            }

            if let Some(new_session) = session_id {
                if let Some(cached) = self.terminal_path_caches.get(&new_session) {
                    self.resolved_paths = cached.clone();
                } else {
                    self.resolved_paths = HashMap::new();
                }
            } else {
                self.resolved_paths = HashMap::new();
            }

            self.negative_path_probed_at.clear();
            self.resolved_paths_generation += 1;
            self.unresolved_paths.clear();
            self.resolved_paths_session = session_id;
        }
        self.selected_session = session_id;
    }

    /// Opening a session selects its project's workspace and marks that visible
    /// session read. History may explicitly open a finished record here.
    pub(crate) fn select_session(&mut self, session_id: Uuid) {
        let focus_requested = self.terminal_focus_request == Some(session_id);
        if let Some(project) = self
            .store
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .map(|s| s.project_id)
        {
            self.switch_workspace_project(project);
        }
        self.set_terminal_session_context(Some(session_id));
        if focus_requested {
            self.terminal_focus_request = Some(session_id);
        }
        self.workspace.open(WorkspaceTab::Session(session_id));
        self.workspace_seen_sessions.insert(session_id);
        self.workspace_initialized = true;
        if self.unread_hold != Some(session_id) {
            self.unread_sessions.remove(&session_id);
        }
    }

    /// Marks a session unread by hand, and holds it there until the person
    /// looks at something else.
    pub(crate) fn mark_session_unread(&mut self, session_id: Uuid) {
        self.unread_sessions.insert(session_id);
        self.unread_hold = Some(session_id);
    }

    pub(crate) fn is_session_unread(&self, session_id: Uuid) -> bool {
        self.unread_sessions.contains(&session_id)
    }

    /// Whether a session is the one a person is actually looking at.
    pub(crate) fn is_session_on_screen(&self, session_id: Uuid) -> bool {
        self.page == Page::Sessions
            && !self.session_library_open
            && self.terminals_on_screen().contains(&session_id)
    }

    /// The sessions the workspace draws a terminal for: every terminal of a
    /// split, else the selected one.
    pub(crate) fn terminals_on_screen(&self) -> Vec<Uuid> {
        if !self.workspace.groups.is_empty() || self.workspace_initialized {
            self.workspace
                .visible()
                .into_iter()
                .filter_map(|tab| match tab {
                    WorkspaceTab::Session(id) => Some(id),
                    WorkspaceTab::Document(_)
                    | WorkspaceTab::Browser(_)
                    | WorkspaceTab::VisualInspector(_) => None,
                })
                .collect()
        } else {
            self.selected_session.into_iter().collect()
        }
    }

    /// Takes a terminal off the screen. Its session keeps running, unless it
    /// is a plain terminal idle at its prompt (`end_closed_terminal_if_idle`).
    pub(crate) fn close_pane(&mut self, session_id: Uuid) {
        self.close_workspace_tab(&WorkspaceTab::Session(session_id));
    }

    /// Shows a tab a person went to, and gives its terminal the keyboard. A
    /// tab that comes to the front by itself, or by a press inside its pane,
    /// is only activated: the press says where the keyboard goes.
    pub(crate) fn go_to_workspace_tab(&mut self, tab: &WorkspaceTab) {
        if let WorkspaceTab::Session(id) = tab {
            self.record_session_activity(*id, now());
        }
        self.activate_workspace_tab(tab);
        self.focus_shown_terminal();
    }

    pub(crate) fn activate_workspace_tab(&mut self, tab: &WorkspaceTab) {
        match tab {
            WorkspaceTab::Session(id) => self.select_session(*id),
            WorkspaceTab::Document(id) => {
                self.switch_workspace_project(id.project);
                self.workspace.open(WorkspaceTab::Document(id.clone()));
                self.active_document = Some(id.clone());
                self.terminal_focus_request = None;
                self.touch_document_lru(id);
                self.evict_inactive_document_caches();
            }
            WorkspaceTab::Browser(_) | WorkspaceTab::VisualInspector(_) => {
                if let Some(project) = self.workspace_tab_project(tab) {
                    self.switch_workspace_project(project);
                    self.workspace.open(tab.clone());
                    self.terminal_focus_request = None;
                }
            }
        }
    }

    pub(crate) fn close_workspace_tab(&mut self, tab: &WorkspaceTab) {
        if let WorkspaceTab::Session(id) = tab {
            if self.is_session_pinned(*id) {
                self.notice_briefly(tr(
                    "ピン留め中のセッションは閉じられません。ピン留めを外してから閉じてください。",
                ));
                return;
            }
        }
        if let WorkspaceTab::Document(id) = tab {
            if self
                .document_index(id)
                .is_some_and(|i| self.open_documents[i].modified())
            {
                self.notice = Some(tr("未保存の変更があります。保存するか、ディスクから読み直してから閉じてください。").into());
                return;
            }
            self.close_document(id);
            self.workspace_editor_views.remove(id);
            self.workspace_editor_jumps.remove(id);
        }
        if let WorkspaceTab::Browser(id) = tab {
            self.close_browser_tab(*id);
        }
        if let WorkspaceTab::VisualInspector(id) = tab {
            self.close_visual_inspector_tab(*id);
        }
        let group_id = self
            .workspace
            .groups
            .iter()
            .find(|group| group.tabs.contains(tab))
            .map(|group| group.id);
        if self.workspace.close(tab) {
            self.remember_closed_tab_in_group(tab, group_id);
            if let WorkspaceTab::Session(id) = tab {
                self.end_closed_terminal_if_idle(*id);
            }
        }
        if let Some(next) = self.workspace.active().cloned() {
            self.go_to_workspace_tab(&next);
        }
    }

    /// Whether `tab` is currently open in the shown workspace or any stored
    /// project workspace (change 467).
    pub(crate) fn workspace_tab_is_open(&self, tab: &WorkspaceTab) -> bool {
        self.workspace
            .groups
            .iter()
            .any(|group| group.tabs.contains(tab))
            || self
                .project_workspaces
                .values()
                .any(|(tabs, _)| tabs.groups.iter().any(|group| group.tabs.contains(tab)))
    }

    /// Keeps a closed tab and the split group it was closed from, newest last,
    /// within `CLOSED_TAB_LIMIT` (change 467).
    pub(crate) fn remember_closed_tab_in_group(
        &mut self,
        tab: &WorkspaceTab,
        group_id: Option<Uuid>,
    ) {
        if let WorkspaceTab::Session(id) = tab {
            self.workspace_seen_sessions.insert(*id);
        }
        self.closed_tabs.retain(|closed| closed != tab);
        self.closed_tabs.push(tab.clone());
        let excess = self.closed_tabs.len().saturating_sub(CLOSED_TAB_LIMIT);
        for dropped in self.closed_tabs.drain(..excess) {
            self.closed_tab_groups.remove(&dropped);
        }
        if let Some(group_id) = group_id {
            self.closed_tab_groups.insert(tab.clone(), group_id);
        } else {
            self.closed_tab_groups.remove(tab);
        }
    }

    /// ⇧⌘T: the newest closed tab that can still be shown, shown again —
    /// skipping tabs already open in another project, restoring into its
    /// original split group when still present, and reviving idle plain
    /// terminals that were auto-stopped on close (change 467).
    pub(crate) fn reopen_closed_tab(&mut self) {
        while let Some(tab) = self.closed_tabs.pop() {
            let remembered_group = self.closed_tab_groups.remove(&tab);
            if self.workspace_tab_is_open(&tab) {
                continue;
            }
            match &tab {
                WorkspaceTab::Session(id) => {
                    let Some(project) = self
                        .store
                        .sessions
                        .iter()
                        .find(|session| session.id == *id)
                        .map(|session| session.project_id)
                    else {
                        continue;
                    };
                    self.page = Page::Sessions;
                    self.session_library_open = false;
                    self.switch_workspace_project(project);
                    if let Some(group_id) = remembered_group {
                        if self
                            .workspace
                            .groups
                            .iter()
                            .any(|group| group.id == group_id)
                        {
                            self.workspace.focused = Some(group_id);
                        }
                    }
                    self.select_session(*id);
                    if self.auto_stopped_closed_terminals.contains(id) {
                        let stopping = self
                            .background_tasks
                            .contains(&BackgroundKey::SessionStop(*id))
                            || self.cancellation_pending(*id);
                        if stopping {
                            self.reopen_after_stop.insert(*id);
                        } else {
                            self.auto_stopped_closed_terminals.remove(id);
                            let ended = self.store.sessions.iter().any(|session| {
                                session.id == *id
                                    && matches!(
                                        session.status,
                                        SessionStatus::Cancelled
                                            | SessionStatus::Exited
                                            | SessionStatus::Lost
                                            | SessionStatus::Failed
                                    )
                            });
                            if ended && self.tools.tmux {
                                let _ = self.reopen_exited_session_as_shell_attempt(*id);
                            }
                        }
                    }
                    self.focus_shown_terminal();
                    self.reveal_session_in_column(*id);
                }
                WorkspaceTab::Document(id) => {
                    let Some(project) = self
                        .store
                        .projects
                        .iter()
                        .find(|project| project.id == id.project)
                        .cloned()
                    else {
                        continue;
                    };
                    self.page = Page::Sessions;
                    self.session_library_open = false;
                    self.switch_workspace_project(project.id);
                    if let Some(group_id) = remembered_group {
                        if self
                            .workspace
                            .groups
                            .iter()
                            .any(|group| group.id == group_id)
                        {
                            self.workspace.focused = Some(group_id);
                        }
                    }
                    self.open_document_at(&project, id.root.clone(), id.path.clone());
                }
                WorkspaceTab::Browser(id) => {
                    if !self.browser.reopen_tab(*id) {
                        continue;
                    }
                    if let Some(project) = self.workspace_tab_project(&tab) {
                        self.switch_workspace_project(project);
                        if let Some(group_id) = remembered_group {
                            if self
                                .workspace
                                .groups
                                .iter()
                                .any(|group| group.id == group_id)
                            {
                                self.workspace.focused = Some(group_id);
                            }
                        }
                    }
                    self.show_browser_tab(*id);
                }
                WorkspaceTab::VisualInspector(id) => {
                    if !self.visual_inspector.reopen_tab(*id) {
                        continue;
                    }
                    if let Some(project) = self.workspace_tab_project(&tab) {
                        self.switch_workspace_project(project);
                        if let Some(group_id) = remembered_group {
                            if self
                                .workspace
                                .groups
                                .iter()
                                .any(|group| group.id == group_id)
                            {
                                self.workspace.focused = Some(group_id);
                            }
                        }
                    }
                    self.show_visual_inspector_tab(*id);
                }
            }
            return;
        }
        self.notice_briefly(tr("開き直せるタブはありません。"));
    }

    /// ⇧⌘] / ⇧⌘[ and ⌃Tab / ⌃⇧Tab: the focused pane's next or previous tab,
    /// wrapping round.
    pub(crate) fn step_workspace_tab(&mut self, forward: bool) {
        let Some(group) = self
            .workspace
            .groups
            .iter()
            .find(|group| Some(group.id) == self.workspace.focused)
        else {
            return;
        };
        let count = group.tabs.len();
        if count == 0 {
            return;
        }
        let index = if forward {
            (group.active + 1) % count
        } else {
            (group.active + count - 1) % count
        };
        let id = group.id;
        let tab = group.tabs[index].clone();
        self.workspace.select(id, &tab);
        self.go_to_workspace_tab(&tab);
        self.reveal_tab_in_column(&tab);
    }

    /// Brings a session tab's row to the column's top once a person went to
    /// the tab. The tab of a file or a web page has no row.
    pub(crate) fn reveal_tab_in_column(&mut self, tab: &WorkspaceTab) {
        if let WorkspaceTab::Session(id) = tab {
            self.reveal_session_in_column(*id);
        }
    }

    /// Both paths that decide a session changed state call this, at the point
    /// each already decided the change was worth a notification. A change a
    /// person watched happen is not unread.
    pub(crate) fn note_session_activity_change(&mut self, session_id: Uuid) {
        if !self.is_session_on_screen(session_id) {
            self.unread_sessions.insert(session_id);
        }
    }

    /// The sidebar's filters (change 252, updated in change 291).
    pub(crate) fn ui_sidebar_session_filters(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        let counts = self.status_group_counts_for_chosen_agents();
        let gap = SPACE_XS;
        let available = ui.available_width();
        let columns = if available >= 3.0 * STATUS_TILE_MIN_W + 2.0 * gap {
            3
        } else if available >= 2.0 * STATUS_TILE_MIN_W + gap {
            2
        } else {
            1
        };
        let mut toggled = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
            for row in SessionStatusGroup::GROUPS.chunks(columns) {
                let row_width = (available - gap * (row.len() - 1) as f32) / row.len() as f32;
                ui.horizontal(|ui| {
                    for &group in row {
                        let tile = status_filter_tile(
                            ui,
                            palette,
                            group,
                            counts[group.index()],
                            self.status_filter[group.index()],
                            row_width,
                        )
                        .on_hover_ui(|ui| {
                            ui.label(tr(group.hint_id()));
                            if group == SessionStatusGroup::NeedsYou {
                                ui.label(tf!(
                                    "承認・回答待ち {count} 件",
                                    count = self.waiting_session_count()
                                ));
                            }
                        });
                        if tile.clicked() {
                            toggled = Some(group);
                        }
                    }
                });
            }
        });
        if let Some(group) = toggled {
            self.toggle_status_filter(group);
        }
        let filtering = self.has_session_filters();
        let mut summarised = false;
        ui.horizontal(|ui| {
            self.ui_sidebar_agent_segment(ui, palette);
            if filtering && ui.available_width() >= STATUS_TILE_MIN_W {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.ui_sidebar_filter_summary(ui, palette);
                });
                summarised = true;
            }
        });
        if filtering && !summarised {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.ui_sidebar_filter_summary(ui, palette);
                });
            });
        }
        hairline(ui, palette);
    }

    /// Claude Code, Codex, Antigravity, OpenCode, Grok Build and every other CLI, as marks
    /// in one hairline segment; the marks not chosen fade while any is.
    pub(crate) fn ui_sidebar_agent_segment(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let narrowed = self.agent_filter.iter().any(|selected| *selected);
        let mut toggled = None;
        egui::Frame::NONE
            .stroke(egui::Stroke::new(1.0_f32, palette.border_subtle))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::same(1))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(2.0, 0.0);
                for agent in WORKSPACE_LAUNCH_CHOICES[1..]
                    .iter()
                    .copied()
                    .chain(["other"])
                {
                    let index = session_agent_filter_index(agent);
                    let (label, mark) = if index == 5 {
                        (tr("その他"), None)
                    } else {
                        (agent_choice_copy(agent).0, Some(agent))
                    };
                    let selected = self.agent_filter[index];
                    if agent_filter_toggle(ui, palette, label, mark, ICON_MORE, selected, narrowed)
                        .clicked()
                    {
                        toggled = Some(index);
                    }
                }
            });
        if let Some(index) = toggled {
            self.toggle_agent_filter(index);
        }
    }

    /// Right to left: 「クリア」, then how many sessions the column shows.
    pub(crate) fn ui_sidebar_filter_summary(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        if quiet_button(ui, palette, tr("クリア")).clicked() {
            self.clear_session_filters();
        }
        ui.label(
            RichText::new(tf!("{count} 件", count = self.matching_session_count()))
                .size(11.5)
                .color(palette.text_muted),
        );
    }

    /// One level of a move inside the session column, once its targets are
    /// drawn.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ui_column_drop(
        &mut self,
        ui: &egui::Ui,
        drag: ColumnDrag,
        targets: &ColumnTargets,
        slot: Option<usize>,
        span: egui::Rangef,
        gap: f32,
        workspace_order: bool,
    ) {
        let Some(slot) = slot else {
            return;
        };
        if let Some(y) = slot_line_y(&targets.rects, slot, gap) {
            let palette = self.store.theme.palette();
            ui.painter()
                .hline(span, y, egui::Stroke::new(2.0_f32, palette.accent));
        }
        if ui.input(|i| i.pointer.primary_released()) {
            self.finish_column_drag_ordered(drag, &targets.ids, slot, workspace_order);
        }
    }

    /// Ends a move inside the session column (test-only direct entry point).
    #[cfg(test)]
    pub(crate) fn finish_column_drag(&mut self, drag: ColumnDrag, visible: &[Uuid], slot: usize) {
        self.finish_column_drag_ordered(drag, visible, slot, false);
    }

    fn finish_column_drag_ordered(
        &mut self,
        drag: ColumnDrag,
        visible: &[Uuid],
        slot: usize,
        workspace_order: bool,
    ) {
        let mut arrangement = self.session_arrangement.clone();
        match drag {
            // The terminal page's flat list (change 353): the project joins
            // the group of the row it is dropped before, or the top level.
            ColumnDrag::Project(moved) | ColumnDrag::Group(moved) => {
                if !slot_moves(visible, moved, slot) {
                    return;
                }
                let before = visible.get(slot).copied();
                let group = before.and_then(|anchor| {
                    arrangement
                        .groups
                        .iter()
                        .find(|group| group.projects.contains(&anchor))
                        .map(|group| group.id)
                });
                let drop = match group {
                    Some(group) => ColumnDrop::Group { group, before },
                    None => ColumnDrop::Top { before },
                };
                self.apply_column_drop(moved, drop);
                return;
            }
            ColumnDrag::Session { project, session } => {
                let mut sessions = self
                    .store
                    .sessions
                    .iter()
                    .filter(|candidate| candidate.project_id == project)
                    .collect::<Vec<_>>();
                if workspace_order {
                    sort_workspace_sessions(&mut sessions, &arrangement);
                } else {
                    sort_column_sessions(&mut sessions, &arrangement);
                }
                let mut order = sessions
                    .iter()
                    .map(|candidate| candidate.id)
                    .collect::<Vec<_>>();
                if !place(&mut order, session, visible, slot) {
                    return;
                }
                arrangement.sessions.retain(|id| !order.contains(id));
                arrangement.sessions.extend(order);
            }
        }
        self.commit_session_arrangement(arrangement);
    }

    fn compute_tabs_and_grid_common_fingerprint(
        &self,
        include_arrangement_and_attention: bool,
    ) -> u64 {
        let mut h = FastHasher::new();
        std::mem::discriminant(&crate::i18n::active_language()).hash(&mut h);
        std::mem::discriminant(&self.store.language).hash(&mut h);
        self.search.hash(&mut h);
        self.agent_filter.hash(&mut h);
        self.status_filter.hash(&mut h);
        if include_arrangement_and_attention {
            self.session_arrangement.projects.hash(&mut h);
            self.session_arrangement.sessions.hash(&mut h);
            self.session_arrangement.pinned.hash(&mut h);
            let mut attn_hash = UnorderedHash::default();
            for id in self.attention_since.keys() {
                attn_hash.insert(id);
            }
            attn_hash.finish(&mut h);
        }
        self.store.projects.len().hash(&mut h);
        for p in &self.store.projects {
            p.id.hash(&mut h);
            p.name.hash(&mut h);
            p.path.hash(&mut h);
        }
        self.store.sessions.len().hash(&mut h);
        for s in &self.store.sessions {
            hash_session_for_view(s, &mut h);
            std::mem::discriminant(&self.session_status_kind_for(s)).hash(&mut h);
            self.is_session_unread(s.id).hash(&mut h);
            self.session_prompt_turns
                .get(&s.id)
                .and_then(|turns| turns.first())
                .map(|turn| turn.prompt.as_str())
                .hash(&mut h);
        }
        self.workspace.groups.len().hash(&mut h);
        for g in &self.workspace.groups {
            for tab in &g.tabs {
                if let WorkspaceTab::Session(id) = tab {
                    id.hash(&mut h);
                }
            }
        }
        let mut pw_hash = UnorderedHash::default();
        for (owner, (tabs, _)) in &self.project_workspaces {
            let mut eh = FastHasher::new();
            owner.hash(&mut eh);
            for id in tabs.session_ids() {
                id.hash(&mut eh);
            }
            pw_hash.insert_hash(eh.finish());
        }
        pw_hash.finish(&mut h);
        h.finish()
    }

    pub(crate) fn ensure_terminal_tabs_cache(&mut self) -> Arc<TerminalTabsData> {
        let fp = self.compute_tabs_and_grid_common_fingerprint(true);
        if self.terminal_tabs_cache.fingerprint == Some(fp) {
            return Arc::clone(&self.terminal_tabs_cache.data);
        }
        struct IndexedProj<'a>(usize, &'a Project);
        impl std::borrow::Borrow<Project> for IndexedProj<'_> {
            fn borrow(&self) -> &Project {
                self.1
            }
        }
        let mut indexed_projects: Vec<IndexedProj<'_>> = self
            .store
            .projects
            .iter()
            .enumerate()
            .map(|(idx, p)| IndexedProj(idx, p))
            .collect();
        sort_column_projects(&mut indexed_projects, &self.session_arrangement);
        let project_indices: Vec<(Uuid, usize)> = indexed_projects
            .into_iter()
            .map(|IndexedProj(idx, p)| (p.id, idx))
            .collect();
        let needle = self.search.trim().to_lowercase();
        let matching_indices: Vec<usize> = self
            .store
            .sessions
            .iter()
            .enumerate()
            .filter(|(_, session)| self.session_matches_agent_filter(session))
            .filter(|(_, session)| self.session_matches_search(session, &needle))
            .map(|(idx, _)| idx)
            .collect();
        let mut group_counts = [0usize; 3];
        for &idx in &matching_indices {
            let session = &self.store.sessions[idx];
            let kind = self.session_status_kind_for(session);
            for group in SessionStatusGroup::GROUPS {
                group_counts[group.index()] +=
                    usize::from(self.kind_in_status_group(kind, session, group));
            }
        }
        let filtering = self.has_session_filters();
        let pinning = !self.status_filter.iter().any(|selected| *selected)
            || self.status_filter[SessionStatusGroup::NeedsYou.index()];
        let mut column = self.column_rows_by_project(&matching_indices, pinning);
        let mut project_columns = Vec::with_capacity(project_indices.len());
        for (project_id, proj_idx) in project_indices {
            let ColumnRows {
                rows,
                pinned: pinned_here,
            } = column.remove(&project_id).unwrap_or_default();
            if filtering && rows.is_empty() && pinned_here == 0 {
                continue;
            }
            let row_entries = rows
                .into_iter()
                .filter_map(|(at, id)| {
                    let session = self.session_at(at, id)?.clone();
                    let kind = self.session_status_kind_for(&session);
                    let static_status = (kind != SessionStatusKind::Working)
                        .then(|| session_status_view(&self.store.sessions, &session, kind));
                    let shown_title = self.shown_title(&session);
                    Some(TerminalTabRowData {
                        session,
                        shown_title,
                        static_status,
                    })
                })
                .collect();
            project_columns.push(TerminalTabProjectData {
                project_id,
                proj_idx,
                rows: row_entries,
                pinned_here,
            });
        }
        let data = Arc::new(TerminalTabsData {
            matching_indices,
            group_counts,
            pinning,
            filtering,
            project_columns,
        });
        self.terminal_tabs_cache.fingerprint = Some(fp);
        self.terminal_tabs_cache.data = Arc::clone(&data);
        data
    }

    pub(crate) fn ensure_session_grid_cache(&mut self) -> Arc<SessionGridData> {
        let fp = self.compute_tabs_and_grid_common_fingerprint(false);
        if self.session_grid_cache.fingerprint == Some(fp) {
            return Arc::clone(&self.session_grid_cache.data);
        }
        let needle = self.search.trim().to_lowercase();
        let search_empty = needle.is_empty();
        let filtering = self.has_session_filters();
        let has_any_filter_matches = !filtering
            || self
                .store
                .sessions
                .iter()
                .any(|session| self.session_matches_filters(session));
        let session_names: HashMap<Uuid, String> = self
            .store
            .sessions
            .iter()
            .map(|session| (session.id, self.shown_title(session)))
            .collect();
        let mut grouped: HashMap<Uuid, Vec<&Session>> = HashMap::new();
        for session in &self.store.sessions {
            if self.session_matches_filters(session)
                && self.session_matches_search(session, &needle)
            {
                grouped.entry(session.project_id).or_default().push(session);
            }
        }
        let mut has_any_projects = false;
        let mut projects = Vec::new();
        for project in registered_projects(&self.store.projects) {
            has_any_projects = true;
            let mut project_sessions = grouped.remove(&project.id).unwrap_or_default();
            if filtering && project_sessions.is_empty() {
                continue;
            }
            project_sessions.sort_by_key(|session| session.created_at);
            let sessions = project_sessions
                .into_iter()
                .map(|session| {
                    let kind = self.session_status_kind_for(session);
                    let static_status = (kind != SessionStatusKind::Working)
                        .then(|| session_status_view(&self.store.sessions, session, kind));
                    let shown_title = session_names
                        .get(&session.id)
                        .cloned()
                        .unwrap_or_else(|| self.shown_title(session));
                    let failed_dependency =
                        blocking_dependency_label(&self.store.sessions, session);
                    let depends_labels = (!session.depends_on.is_empty()).then(|| {
                        let parents = session
                            .depends_on
                            .iter()
                            .filter_map(|id| session_names.get(id))
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ");
                        format!("{ICON_DEPENDS_ON} {parents}")
                    });
                    SessionGridEntry {
                        session: session.clone(),
                        shown_title,
                        static_status,
                        failed_dependency,
                        depends_labels,
                    }
                })
                .collect();
            projects.push(SessionGridProjectData {
                project: project.clone(),
                path_summary: project.path_summary(),
                sessions,
            });
        }
        let data = Arc::new(SessionGridData {
            has_any_projects,
            has_any_filter_matches,
            filtering,
            search_empty,
            projects,
        });
        self.session_grid_cache.fingerprint = Some(fp);
        self.session_grid_cache.data = Arc::clone(&data);
        data
    }

    pub(crate) fn skip_unseen_grid_project(
        &self,
        ui: &mut egui::Ui,
        proj_data: &SessionGridProjectData,
        avail_w: f32,
        search_empty: bool,
    ) -> bool {
        if let Some(pending) = self.pending_session_close {
            if proj_data.sessions.iter().any(|e| e.session.id == pending) {
                return false;
            }
        }
        let key = egui::Id::unique((
            "grid-project-height",
            proj_data.project.id,
            avail_w.round() as i32,
            proj_data.sessions.len(),
            search_empty,
        ));
        let Some(height) = ui.data(|data| data.get_temp::<f32>(key)) else {
            return false;
        };
        let top = ui.cursor().top();
        let view = ui.clip_rect();
        if top <= view.bottom() + SESSION_ROW_OVERSCAN
            && top + height >= view.top() - SESSION_ROW_OVERSCAN
        {
            return false;
        }
        ui.allocate_space(egui::vec2(avail_w, height));
        ui.add_space(SPACE_SM);
        true
    }
}

pub(crate) fn remember_grid_project_height(
    ui: &egui::Ui,
    project_id: Uuid,
    avail_w: f32,
    session_count: usize,
    search_empty: bool,
    height: f32,
) {
    let key = egui::Id::unique((
        "grid-project-height",
        project_id,
        avail_w.round() as i32,
        session_count,
        search_empty,
    ));
    ui.data_mut(|data| data.insert_temp(key, height));
}

pub(crate) fn remember_sidebar_row_height(ui: &egui::Ui, session_id: Uuid, height: f32) {
    ui.data_mut(|data| {
        data.insert_temp(egui::Id::unique(("sidebar-row-height", session_id)), height)
    });
}

pub(crate) fn skip_unseen_sidebar_row(
    ui: &mut egui::Ui,
    session_id: Uuid,
    renaming: bool,
    column_reveal: Option<Uuid>,
) -> Option<egui::Rect> {
    if renaming || column_reveal == Some(session_id) {
        return None;
    }
    let height =
        ui.data(|data| data.get_temp::<f32>(egui::Id::unique(("sidebar-row-height", session_id))))?;
    let top = ui.cursor().top();
    let view = ui.clip_rect();
    if top <= view.bottom() + SESSION_ROW_OVERSCAN
        && top + height >= view.top() - SESSION_ROW_OVERSCAN
    {
        return None;
    }
    Some(
        ui.allocate_space(egui::vec2(ui.available_width(), height))
            .1,
    )
}
