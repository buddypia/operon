//! The launch sheet's project (change 294): the list it is picked from —
//! recent first, narrowed by name — and adding a folder as a project from
//! inside the sheet, by the folder picker or a drop, without leaving the page.
//! With no project at all the sheet asks for a folder instead of closing.
//!
//! A child of `src/app.rs`, like `screens.rs`, so that neither of them grows
//! past the module-size band.

use crate::*;

/// From this many projects the sheet's list shows a filter field.
pub(crate) const LAUNCH_PROJECT_FILTER_MIN: usize = 8;

/// A folder that is a project after `register_project_folder`.
pub(crate) enum RegisteredProject {
    New(Uuid),
    Existing(Uuid),
}

impl RegisteredProject {
    fn id(&self) -> Uuid {
        match self {
            RegisteredProject::New(id) | RegisteredProject::Existing(id) => *id,
        }
    }
}

/// What the person did in the sheet's project list this frame, acted on by
/// `apply_launch_project_pick` once the sheet has drawn.
pub(crate) enum LaunchProjectPick {
    Switch(Uuid),
    NewPathless,
    NewFolder,
}

/// The sheet's list, in the order it is shown: projects whose latest session
/// started most recently first, then the never-used ones by when they were
/// added, newest first. `filter` keeps names containing it, ignoring case.
pub(crate) fn launch_project_choices(
    projects: &[Project],
    sessions: &[Session],
    filter: &str,
) -> Vec<(Uuid, String)> {
    let mut last_used: HashMap<Uuid, u64> = HashMap::new();
    for session in sessions {
        let started = session.launched_at.unwrap_or(session.created_at);
        let entry = last_used.entry(session.project_id).or_insert(started);
        *entry = (*entry).max(started);
    }
    let needle = filter.trim().to_lowercase();
    let mut choices: Vec<(Option<u64>, u64, Uuid, String)> = registered_projects(projects)
        .filter(|project| needle.is_empty() || project.name.to_lowercase().contains(&needle))
        .map(|project| {
            (
                last_used.get(&project.id).copied(),
                project.added_at,
                project.id,
                project.name.clone(),
            )
        })
        .collect();
    // `Some` sorts above `None`, so used projects lead; a stable sort keeps
    // the store's order between equals.
    choices.sort_by_key(|choice| std::cmp::Reverse((choice.0, choice.1)));
    choices
        .into_iter()
        .map(|(_, _, id, name)| (id, name))
        .collect()
}

impl OperonApp {
    /// Makes `path` a project, or finds the project it already is. Navigates
    /// nowhere: its callers and the launch sheet each decide that.
    pub(crate) fn register_project_folder(
        &mut self,
        path: PathBuf,
    ) -> Result<RegisteredProject, ProjectAddition> {
        self.register_project_folder_from(path, false)
    }

    /// `register_project_folder`, for a folder a paired phone named. A new
    /// project is recorded in `Store::remote_added_projects` in the same write
    /// that adds it, so there is no moment it exists without the mark. A
    /// folder that was already a project keeps whatever it had.
    pub(crate) fn register_project_folder_from_remote(
        &mut self,
        path: PathBuf,
    ) -> Result<RegisteredProject, ProjectAddition> {
        self.register_project_folder_from(path, true)
    }

    fn register_project_folder_from(
        &mut self,
        path: PathBuf,
        from_remote: bool,
    ) -> Result<RegisteredProject, ProjectAddition> {
        if !path.is_dir() {
            self.notice = Some(tr("既存のフォルダを選んでください。").into());
            return Err(ProjectAddition::Declined);
        }
        let path = path.canonicalize().unwrap_or(path);
        // The home folder added by hand is a project of its own, not 「未分類」.
        if let Some(existing) =
            folder_projects(&self.store.projects).find(|project| project.path == path)
        {
            return Ok(RegisteredProject::Existing(existing.id));
        }
        let name = project_default_name(&path);
        let project = Project {
            id: Uuid::new_v4(),
            path,
            name,
            added_at: now(),
        };
        let previous_store = self.store.clone();
        let project_id = project.id;
        self.store.projects.push(project);
        if from_remote {
            self.store.remote_added_projects.push(project_id);
        }
        if !self.persist() {
            self.store = previous_store;
            return Err(ProjectAddition::NotSaved);
        }
        self.ensure_item_appearance(project_id);
        Ok(RegisteredProject::New(project_id))
    }

    /// Links a physical folder on disk to an existing pathless project (change 410).
    pub(crate) fn link_project_folder(&mut self, project_id: Uuid, path: PathBuf) -> bool {
        let Some(is_pathless) = self
            .store
            .projects
            .iter()
            .find(|project| project.id == project_id)
            .map(Project::is_pathless)
        else {
            return false;
        };
        if !is_pathless {
            return false;
        }
        if !path.is_dir() {
            self.notice = Some(tr("既存のフォルダを選んでください。").into());
            return false;
        }
        let path = path.canonicalize().unwrap_or(path);
        if folder_projects(&self.store.projects)
            .any(|project| project.id != project_id && project.path == path)
        {
            self.notice =
                Some(tr("そのフォルダは別のプロジェクトとして既に登録されています。").into());
            return false;
        }
        let previous_store = self.store.clone();
        let Some(project) = self
            .store
            .projects
            .iter_mut()
            .find(|project| project.id == project_id)
        else {
            return false;
        };
        project.path = path.clone();
        let linked_project = project.clone();
        if !self.persist() {
            self.store = previous_store;
            return false;
        }
        self.git_changes_cache.remove(&project_id);
        self.git_status_badge_cache.remove(&project_id);
        self.git_diff_cache.retain(|(id, _), _| *id != project_id);
        self.git_diff_generations
            .retain(|(id, _), _| *id != project_id);
        self.git_history_cache.remove(&project_id);
        self.worktree_cache.remove(&project_id);
        self.pull_request_cache.remove(&project_id);
        self.file_cache.remove(&project_id);
        self.skill_cache.remove(&project_id);
        self.rule_cache.remove(&project_id);
        self.upstream_cache.remove(&project_id);
        self.cli_sessions.remove(&project_id);
        self.cached_github_issues.remove(&project_id);
        self.blame_cache.retain(|(id, _), _| *id != project_id);
        self.file_history_cache
            .retain(|(id, _), _| *id != project_id);
        self.revision_diff_cache
            .retain(|(id, _, _), _| *id != project_id);
        self.git_staged_files.remove(&project_id);
        self.hunk_staged_files.remove(&project_id);
        if self
            .cached_land_base
            .as_ref()
            .is_some_and(|(id, _)| *id == project_id)
        {
            self.cached_land_base = None;
        }
        if self
            .file_tree_cache
            .as_ref()
            .is_some_and(|(id, _, _)| *id == project_id)
        {
            self.file_tree_cache = None;
            self.file_tree_cache_fp = None;
        }
        if self.selected_project == Some(project_id) {
            self.launch_sheet_is_git = has_git_metadata(&path);
            if self.launch_sheet_open {
                self.request_files(&linked_project);
            }
        }
        self.notice_briefly(tr("フォルダを関連付けました。"));
        true
    }

    pub(crate) fn import_workspace(&mut self) {
        let workspace = PathBuf::from(self.workspace_scan_input.trim());
        if !workspace.is_dir() {
            self.notice = Some(tr("ワークスペースフォルダを選んでください。").into());
            return;
        }
        let workspace = workspace.canonicalize().unwrap_or(workspace);
        if self
            .background_tasks
            .contains(&BackgroundKey::WorkspaceScan)
        {
            self.notice = Some(tr("ワークスペースのスキャンは実行中です。").into());
            return;
        }
        let scan_root = workspace.clone();
        self.spawn_background(BackgroundKey::WorkspaceScan, move || {
            let (repositories, truncated) = scan_git_repositories(&scan_root, 3);
            BackgroundResult::WorkspaceScan {
                workspace: scan_root.clone(),
                repositories,
                truncated,
            }
        });
        self.notice = Some(tr("ワークスペースをスキャンしています…").into());
    }

    pub(crate) fn finish_workspace_import(
        &mut self,
        workspace: PathBuf,
        repositories: Vec<PathBuf>,
        truncated: bool,
    ) {
        let previous_store = self.store.clone();
        let was_empty = registered_projects(&previous_store.projects)
            .next()
            .is_none();
        let (mut imported, mut first) = (0, None);
        for path in repositories {
            let path = path.canonicalize().unwrap_or(path);
            if folder_projects(&self.store.projects).any(|project| project.path == path) {
                continue;
            }
            let name = path
                .strip_prefix(&workspace)
                .ok()
                .filter(|relative| !relative.as_os_str().is_empty())
                .map(|relative| relative.display().to_string())
                .or_else(|| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .map(ToOwned::to_owned)
                })
                .unwrap_or_else(|| "Project".into());
            let id = Uuid::new_v4();
            self.store.projects.push(Project {
                id,
                path,
                name,
                added_at: now(),
            });
            first.get_or_insert(id);
            imported += 1;
        }
        if imported > 0 && !self.persist() {
            self.store = previous_store;
            return;
        }
        if imported > 0 {
            self.sync_project_appearances();
        }
        if let Some(first) = first {
            self.show_added_project(first);
        }
        self.workspace_scan_input.clear();
        if was_empty {
            // The column lists what was found (change 329).
            self.page = Page::Sessions;
            self.select_project(None);
        }
        if imported > 0 && !truncated {
            self.notice_briefly(tf!(
                "ワークスペースから {imported} 件の Git プロジェクトを取り込みました。",
                imported = imported
            ));
            return;
        }
        self.notice = Some(if truncated && imported == 0 {
            tr("ワークスペースのスキャン上限に達しましたが、新しい Git リポジトリは見つかりませんでした。対象フォルダを絞って再試行してください。")
                .into()
        } else if imported == 0 {
            tr("3 階層以内に新しい Git リポジトリは見つかりませんでした。").into()
        } else {
            tf!("{imported} 件の Git プロジェクトを取り込みました。スキャンの上限に達したため、一部のフォルダは省略されている可能性があります。", imported = imported)
        });
    }

    /// The sheet's 「プロジェクトを追加…」 and 「フォルダを選択…」: the in-app
    /// folder picker (change 317), which takes the sheet's place while it shows.
    pub(crate) fn choose_launch_project_folder(&mut self) {
        self.open_folder_picker(FolderPickerTarget::LaunchSheet);
    }

    /// A cancelled picker changes nothing and says nothing.
    pub(crate) fn apply_launch_project_folder(&mut self, selection: Option<PathBuf>) {
        let Some(path) = selection else {
            return;
        };
        let Ok(registered) = self.register_project_folder(path) else {
            return;
        };
        self.point_launch_sheet_at(registered.id());
        self.show_added_project(registered.id());
        self.notice_briefly(match registered {
            RegisteredProject::New(_) => tr("プロジェクトを追加しました。"),
            RegisteredProject::Existing(_) => tr("登録済みのプロジェクトに切り替えました。"),
        });
    }

    /// Whether the sheet is on screen: open, and not waiting under another
    /// dialog, which owns the window — its Esc, its ⌘↩ and its drops — while
    /// it shows.
    pub(crate) fn launch_sheet_shows(&self) -> bool {
        self.launch_sheet_open
            && self.folder_picker.is_none()
            && self.pathless_project_sheet.is_none()
            && !self.launch_failed()
            && self.restore_progress.is_none()
    }

    /// The session a drop is pasted into: the live pane the keyboard is on,
    /// unless a sheet that takes folders is in front of it.
    pub(crate) fn dropped_files_paste_into(&self, terminal: Option<Uuid>) -> Option<Uuid> {
        if self.folder_picker.is_some()
            || self.pathless_project_sheet.is_some()
            || self.launch_sheet_shows()
        {
            return None;
        }
        terminal
    }

    /// Dropped files: their paths pasted into the terminal in front, as a
    /// terminal does, so an agent CLI attaches them; folders for the sheet
    /// or the project list when no terminal is.
    pub(crate) fn route_dropped_files(
        &mut self,
        dropped: Vec<egui::DroppedFileHandle>,
        terminal: Option<Uuid>,
    ) {
        let Some(session_id) = self.dropped_files_paste_into(terminal) else {
            self.route_dropped_folders(dropped);
            return;
        };
        if let Some(text) = terminal_drop_text(dropped.iter().map(|file| file.path())) {
            self.paste_into_terminal(session_id, &text);
        }
    }

    /// Dropped folders: the sheet's while it shows, added as projects
    /// otherwise.
    pub(crate) fn route_dropped_folders(&mut self, dropped: Vec<egui::DroppedFileHandle>) {
        if self.pathless_project_sheet.is_some() {
            return;
        }
        if self.folder_picker.is_some() {
            self.fill_folder_picker_from_drop(&dropped);
            return;
        }
        if !self.launch_sheet_shows() {
            self.add_dropped_folders(dropped);
            return;
        }
        let (folders, _) = dropped_project_folders(&dropped);
        if folders.is_empty() {
            self.notice = Some(tr("Finder からフォルダをドロップすると追加できます。").into());
            return;
        }
        if folders.len() == 1 {
            self.apply_launch_project_folder(folders.into_iter().next());
            return;
        }
        let (mut first, mut added, mut failed) = (None, 0, false);
        for path in folders {
            match self.register_project_folder(path) {
                Ok(registered) => {
                    added += usize::from(matches!(registered, RegisteredProject::New(_)));
                    first.get_or_insert(registered.id());
                }
                Err(_) => failed = true,
            }
        }
        let Some(first) = first else {
            return;
        };
        self.point_launch_sheet_at(first);
        self.show_added_project(first);
        if failed {
            // The failure's notice stays: it is the one to read.
            return;
        }
        if added == 0 {
            self.notice_briefly(tr("登録済みのプロジェクトに切り替えました。"));
            return;
        }
        let name = self
            .selected_project()
            .map(|project| project.name.clone())
            .unwrap_or_default();
        self.notice_briefly(tf!(
            "{count} 件のフォルダを追加し、{name} を選びました。",
            count = added,
            name = name
        ));
    }

    /// The sheet takes `project_id`: switched to when it already shows a
    /// project, opened on it when it was asking for a folder.
    /// Pointing it at the project it shows keeps the form as it is.
    pub(crate) fn point_launch_sheet_at(&mut self, project_id: Uuid) {
        if self.selected_project == Some(project_id) {
            return;
        }
        if self.selected_project().is_some() {
            self.switch_launch_project(project_id);
        } else {
            self.open_project_session_setup(project_id);
        }
    }

    /// The sheet's project picker. The request and the name were typed for
    /// this launch, not for the old project, and the session behind the sheet
    /// is not the sheet's to close: both survive the switch. Everything tied
    /// to the old project's folder — the 作業場所, the dependency, the danger
    /// acknowledgement — `select_project` still clears.
    pub(crate) fn switch_launch_project(&mut self, project_id: Uuid) {
        let restore_pinned_ack = self
            .recent_agent_settings
            .pinned
            .as_ref()
            .is_some_and(|pinned| pinned.acknowledged)
            && self.launch_matches_pin();
        let goal = std::mem::take(&mut self.goal_input);
        let name = std::mem::take(&mut self.session_name_input);
        let session = self.selected_session;
        let library_open = self.session_library_open;
        self.select_project(Some(project_id));
        self.goal_input = goal;
        self.session_name_input = name;
        self.selected_session = session;
        self.session_library_open = library_open;
        if restore_pinned_ack {
            self.acknowledged_launch = Some(self.pending_launch());
        }
        self.launch_project_filter.clear();
        self.launch_sheet_is_git = self
            .selected_project()
            .is_some_and(|project| project.has_folder() && has_git_metadata(&project.path));
        if let Some(project) = self.selected_project().cloned() {
            if project.has_folder() && !self.file_cache.contains_key(&project.id) {
                self.request_files(&project);
            }
        }
    }

    /// The combo in the sheet's title row, and what was picked in it.
    pub(crate) fn ui_launch_sheet_project_picker(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
    ) -> Option<LaunchProjectPick> {
        let mut pick = None;
        let mut list_open = false;
        choice_box("launch-sheet-project")
            .selected_text(&project.name)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                list_open = true;
                if registered_projects(&self.store.projects).count() >= LAUNCH_PROJECT_FILTER_MIN {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut self.launch_project_filter)
                            .hint_text(tr("プロジェクトを絞り込み"))
                            .desired_width(f32::INFINITY),
                    );
                    if ui.memory(|memory| memory.focused().is_none()) {
                        field.request_focus();
                    }
                }
                // Built only while the list is open.
                let choices = launch_project_choices(
                    &self.store.projects,
                    &self.store.sessions,
                    &self.launch_project_filter,
                );
                if choices.is_empty() {
                    ui.label(RichText::new(tr("一致するプロジェクトはありません。")).weak());
                }
                for (id, name) in &choices {
                    if ui.selectable_label(*id == project.id, name).clicked() {
                        pick = Some(LaunchProjectPick::Switch(*id));
                    }
                }
                ui.separator();
                let new_pathless =
                    format!("{ICON_ADD_PATHLESS_PROJECT}  {}", tr("フォルダなしで作成…"));
                if ui.selectable_label(false, new_pathless).clicked() {
                    pick = Some(LaunchProjectPick::NewPathless);
                }
                let new_project = format!("{ICON_ADD_PROJECT}  {}", tr("プロジェクトを追加…"));
                if ui.selectable_label(false, new_project).clicked() {
                    pick = Some(LaunchProjectPick::NewFolder);
                }
                if pick.is_some() {
                    egui::Popup::close_all(ui);
                }
            });
        // A list closed without a choice does not reopen narrowed.
        if !list_open && !self.launch_project_filter.is_empty() {
            self.launch_project_filter.clear();
        }
        pick
    }

    pub(crate) fn apply_launch_project_pick(&mut self, pick: LaunchProjectPick) {
        match pick {
            LaunchProjectPick::Switch(id) => self.switch_launch_project(id),
            LaunchProjectPick::NewPathless => {
                self.open_pathless_project_sheet(PathlessProjectTarget::LaunchSheet)
            }
            LaunchProjectPick::NewFolder => self.choose_launch_project_folder(),
        }
    }

    /// The sheet when there is no project yet: what was picked, and whether it
    /// was left with 「キャンセル」.
    pub(crate) fn ui_launch_sheet_without_project(
        &self,
        ui: &mut egui::Ui,
        palette: &Palette,
    ) -> (Option<LaunchProjectPick>, bool) {
        ui.add_space(SPACE_SM);
        ui.label(RichText::new(tr("まだプロジェクトがありません。")).color(palette.text_strong));
        ui.label(tr("セッションを始めるフォルダを選んでください。"));
        ui.add_space(SPACE_XS);
        ui.label(
            RichText::new(tr(
                "Finder からフォルダをこのウィンドウにドロップしても追加できます。",
            ))
            .small()
            .color(palette.text_muted),
        );
        dialog_rule(ui, palette);
        let (pathless, (folder, cancelled)) = dialog_buttons(
            ui,
            |ui| quiet_button(ui, palette, tr("フォルダなしで作成…")).clicked(),
            |ui| {
                let choose = tr("フォルダを選択…");
                (
                    primary_button(ui, palette, ICON_FOLDER_OPEN, choose).clicked(),
                    secondary_button(ui, tr("キャンセル")).clicked(),
                )
            },
        );
        let pick = if folder {
            Some(LaunchProjectPick::NewFolder)
        } else if pathless {
            Some(LaunchProjectPick::NewPathless)
        } else {
            None
        };
        (pick, cancelled)
    }

    /// The tick that starts several agents on one request, and the agents.
    pub(crate) fn ui_launch_arena_row(&mut self, ui: &mut egui::Ui) {
        let palette = self.store.theme.palette();
        let label = tr("複数エージェントで並走（別 worktree で比較）");
        if choice_mark(ui, palette, |ui| {
            ui.checkbox(&mut self.arena_mode_enabled, label)
        })
        .changed()
            && self.arena_mode_enabled
            && self.arena_agents.len() < 2
        {
            self.arena_agents = arena_candidates()
                .filter(|provider| self.tools.agent_available(provider.agent()))
                .collect();
        }
        if !self.arena_mode_enabled {
            return;
        }
        // Set in from the tick they belong to, on every row they wrap onto.
        let under_the_tick = egui::Margin {
            left: SPACE_LG as i8,
            ..egui::Margin::ZERO
        };
        egui::Frame::new()
            .inner_margin(under_the_tick)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_LG;
                    for provider in arena_candidates() {
                        let available = self.tools.agent_available(provider.agent());
                        let mut ticked = available && self.arena_agents.contains(&provider);
                        let tick = choice_mark(ui, palette, |ui| {
                            let tick = egui::Checkbox::new(&mut ticked, provider.label());
                            ui.add_enabled(available, tick)
                        });
                        if tick.changed() {
                            self.arena_agents.retain(|other| *other != provider);
                            if ticked {
                                self.arena_agents.push(provider);
                            }
                        }
                    }
                });
                let note = if self.arena_launch_agents().is_empty() {
                    let (alone, _) = agent_choice_copy(&self.selected_agent);
                    tf!("2 つ以上選ぶと並走します。今は {p0} だけを起動します。", p0 = alone)
                } else {
                    tr("それぞれ新しい worktree で、そのエージェントに前回使った設定で起動します。").to_owned()
                };
                ui.label(RichText::new(note).small().weak());
            });
    }

    /// The agents the sheet's button starts side by side, empty when it starts
    /// the chosen one alone. The tick is drawn for a Git project only, so one
    /// left from another project counts for nothing.
    pub(crate) fn arena_launch_agents(&self) -> Vec<CliProvider> {
        if self.arena_mode_enabled && self.launch_sheet_is_git {
            parallel_arena_agents(&self.arena_agents)
        } else {
            Vec::new()
        }
    }

    /// The first agent of a parallel launch whose remembered options skip a
    /// safeguard nobody has accepted yet. The form asks about the chosen
    /// agent's options only, and the others start with theirs unseen.
    pub(crate) fn unaccepted_arena_agent(&self) -> Option<CliProvider> {
        let remembered = &self.recent_agent_settings;
        self.arena_launch_agents().into_iter().find(|provider| {
            let agent = provider.agent();
            let Some(options) = remembered.agents.get(agent) else {
                return false;
            };
            agent != self.selected_agent
                && launch_needs_acknowledgement(
                    agent,
                    &options.mode,
                    &options.flags,
                    "",
                    &options.extra_args,
                )
                && !remembered.acknowledged.iter().any(|accepted| {
                    accepted.covers(
                        agent,
                        &options.mode,
                        &options.flags,
                        "",
                        &options.extra_args,
                    )
                })
        })
    }

    pub(crate) fn launch_parallel_arena_sessions(&mut self, project: &Project) {
        if !project.has_folder() {
            self.launch_session();
            return;
        }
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
                    self.notice_failed(tf!(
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
