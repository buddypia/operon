//! The tab strip's + menu (change 273): what it offers, and starting a plain
//! terminal or an agent CLI in the pane whose + was pressed. An agent starts
//! with its CLI's pinned or last-used options; options that need the danger
//! acknowledgement open the launch sheet instead. The launch sheet's own
//! terminal choice, which starts the same plain terminal, lives here too.
//!
//! A child of `src/app.rs`, like `screens.rs`, so that neither of them grows
//! past the module-size band and `src/main.rs` keeps its module list.

use crate::*;

/// What a tab strip's + offers, top to bottom (change 273): the session agent
/// value of a plain terminal, then the agent CLIs in the order the person
/// named them. Each is also what the row's mark is looked up by.
pub(crate) const WORKSPACE_LAUNCH_CHOICES: [&str; 6] =
    ["terminal", "claude", "codex", "gemini", "opencode", "grok"];

/// Where a + menu starts what is chosen in it: a pane of the shown
/// workspace (`None` for the empty workspace's +), or the 「未分類」 project
/// at the home folder, whose heading in the session column has a + of its
/// own (change 330).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LaunchPlace {
    Pane(Option<Uuid>),
    Unsorted,
    /// A project's own folder, as a remote client names it (change 358).
    Project(Uuid),
}

impl LaunchPlace {
    /// The pane a started session is focused in, if any.
    fn group(self) -> Option<Uuid> {
        match self {
            Self::Pane(group) => group,
            Self::Unsorted | Self::Project(_) => None,
        }
    }
}

impl From<Option<Uuid>> for LaunchPlace {
    fn from(group: Option<Uuid>) -> Self {
        Self::Pane(group)
    }
}

/// The popup the + of `place` opens.
fn workspace_launch_menu_id(place: LaunchPlace) -> egui::Id {
    egui::Id::unique(("workspace-launch-menu", place))
}

/// The + menu's width: the longest name, 「Antigravity」, with its mark and the
/// button padding, so the four rows line up as one column.
const LAUNCH_MENU_WIDTH: f32 = 168.0;
/// The column of names in it, beside which each agent's model is named.
const LAUNCH_MENU_NAME_WIDTH: f32 = 132.0;
/// How much of a model's name the menu shows: 「Claude Sonnet 5.5」 whole.
const LAUNCH_MENU_MODEL_CHARS: usize = 18;

/// Ends the sheet's agent row before a chip that would not fit on it. A chip
/// is a child `Ui`, which a wrapping row draws at its cursor and never moves
/// to the next line, so a row of all the + menu's choices pushed the sheet
/// wider than itself. `dot` is the availability mark an agent chip ends with.
pub(crate) fn wrap_before_choice_chip(ui: &mut egui::Ui, title: &str, dot: Option<&str>) {
    let width = |text: RichText| {
        egui::WidgetText::from(text)
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            )
            .size()
            .x
    };
    let dot = dot.map_or(0.0, |dot| 6.0 + width(RichText::new(dot).size(12.0)));
    // The frame's margin and stroke on both sides, the 16 px mark, its gap.
    let chip = 2.0 * (10.0 + 1.5) + 16.0 + 6.0 + width(RichText::new(title).strong()) + dot;
    if ui.available_size_before_wrap().x < chip {
        ui.end_row();
    }
}

/// What choosing an agent under a pane's + does (change 273), decided before
/// anything is written so that the decision can be checked without starting a
/// CLI.
pub(crate) enum PaneAgentLaunch {
    /// Every check passed: record the session and start it.
    Start(PaneAgentStart),
    /// The remembered options need the danger acknowledgement and nothing
    /// carries it, so the launch sheet asks: opened on `project_id`, in the
    /// pane's folder `path_input`.
    Confirm {
        project_id: Uuid,
        path_input: String,
    },
}

/// A checked launch of one agent CLI into a pane: where, what command, and
/// under which login.
pub(crate) struct PaneAgentStart {
    pub(crate) project: Project,
    pub(crate) worktree_path: PathBuf,
    pub(crate) agent: &'static str,
    pub(crate) command: String,
    pub(crate) account: Option<Uuid>,
}

impl OperonApp {
    /// The clicked pane determines the project. An empty path starts at its
    /// registered root, independently of any launch-sheet draft.
    pub(crate) fn launch_place(&self, place: LaunchPlace) -> Option<(Project, String)> {
        match place {
            LaunchPlace::Pane(group) => self.workspace_pane_place(group),
            LaunchPlace::Unsorted => self
                .store
                .projects
                .iter()
                .find(|project| project.is_unsorted())
                .map(|project| (project.clone(), String::new())),
            LaunchPlace::Project(id) => self
                .store
                .projects
                .iter()
                .find(|project| project.id == id)
                .map(|project| (project.clone(), String::new())),
        }
    }

    pub(crate) fn workspace_pane_place(&self, group: Option<Uuid>) -> Option<(Project, String)> {
        let tab = group
            .and_then(|id| self.workspace.groups.iter().find(|g| g.id == id))
            .and_then(|g| g.tabs.get(g.active))
            .or_else(|| self.workspace.active());
        let project_id = tab
            .and_then(|tab| self.workspace_tab_project(tab))
            .or(self.workspace_project)
            .or(self.selected_project);
        let project = self
            .store
            .projects
            .iter()
            .find(|p| Some(p.id) == project_id)
            .cloned()?;
        if !self.hook_settings.inherit_tab_folder || !project.has_folder() {
            return Some((project, String::new()));
        }
        let path = match tab {
            Some(WorkspaceTab::Session(id)) => self
                .store
                .sessions
                .iter()
                .find(|s| s.id == *id)
                .and_then(|s| s.worktree_path.as_ref())
                .filter(|path| !same_folder(path, &project.path))
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            _ => String::new(),
        };
        Some((project, path))
    }

    /// The options a plain press on `agent` under a + starts with: the pin
    /// when it is for this CLI, else what the sheet last used for it.
    pub(crate) fn remembered_launch_settings(&self, agent: &str) -> Option<&AgentLaunchSettings> {
        self.recent_agent_settings
            .pinned
            .as_ref()
            .filter(|pin| pin.agent == agent)
            .map(|pin| &pin.settings)
            .or_else(|| self.recent_agent_settings.agents.get(agent))
    }

    /// What choosing `agent` under a pane's + would do (change 273), with no
    /// side effect. The options are the ones the launch sheet would open with
    /// for that CLI — the pin when it is for this CLI, else what the sheet last
    /// used — and every refusal is the sentence `launch_session` gives for it.
    ///
    /// The danger acknowledgement is decided before tmux is asked about: the
    /// sheet that asks for it does not need tmux to open, and a combination
    /// that skips permissions must never be one check away from starting.
    #[cfg(test)]
    pub(crate) fn workspace_agent_launch(
        &self,
        place: impl Into<LaunchPlace>,
        agent: &str,
    ) -> UiResult<PaneAgentLaunch> {
        self.workspace_agent_launch_with_model(place, agent, None)
    }

    /// Like `workspace_agent_launch`, with an optional explicit `model_override`
    /// (`Some("")` forces the CLI default; `Some("opus")` uses that model;
    /// `None` keeps the pinned or last-used model).
    pub(crate) fn workspace_agent_launch_with_model(
        &self,
        place: impl Into<LaunchPlace>,
        agent: &str,
        model_override: Option<&str>,
    ) -> UiResult<PaneAgentLaunch> {
        let Some(agent) = AGENTS.iter().copied().find(|known| *known == agent) else {
            return Err(tr("エージェントの起動オプションが不正です。").into());
        };
        let Some((project, path_input)) = self.launch_place(place.into()) else {
            return Err(tr("先にプロジェクトを選んでください。").into());
        };
        if !self.tools.agent_available(agent) {
            return Err(tf!("{selected_agent} が PATH 上に見つかりません。インストールしてから、「設定」で「ツールを再確認」を押してください。", selected_agent = agent));
        }
        let pinned = self
            .recent_agent_settings
            .pinned
            .as_ref()
            .filter(|pin| pin.agent == agent);
        let mut settings = self
            .remembered_launch_settings(agent)
            .cloned()
            .unwrap_or_default();
        if let Some(model) = model_override {
            let trimmed = model.trim();
            if !trimmed.is_empty() {
                if !agent_accepts_model(agent) {
                    return Err(tr("エージェントの起動オプションが不正です。").into());
                }
                if trimmed.chars().count() > MAX_FIELD_STRING_LEN || !is_safe_agent_option(trimmed)
                {
                    return Err(tr("モデル名に使用できない文字が含まれています。").into());
                }
            }
            settings.model = trimmed.to_owned();
        }
        let binding = self.resolve_project_account_binding(project.id, agent);
        let account = if let Some(binding) = binding {
            binding.account
        } else {
            pinned
                .and_then(|pin| pin.account)
                .filter(|id| self.accounts.get(*id).is_some())
                .filter(|_| agent_supports_accounts(agent))
        };
        let group_id = self.project_group(project.id).map(|g| g.id);
        self.accounts
            .validate_launch_account(project.id, group_id, agent, account)?;
        // The pin's own consent, or a tick the sheet remembers for this exact
        // combination (change 437): the pin is for one CLI, and a paired phone
        // has no sheet to be asked on.
        let acknowledged = pinned.is_some_and(|pin| pin.acknowledged)
            || self.recent_agent_settings.acknowledged.iter().any(|ack| {
                ack.covers(
                    agent,
                    &settings.mode,
                    &settings.flags,
                    "",
                    &settings.extra_args,
                )
            });
        if !acknowledged
            && launch_needs_acknowledgement(
                agent,
                &settings.mode,
                &settings.flags,
                "",
                &settings.extra_args,
            )
        {
            return Ok(PaneAgentLaunch::Confirm {
                project_id: project.id,
                path_input,
            });
        }
        if self.worktree_mutation_running(project.id) {
            return Err(tr("worktree 操作の完了を待ってください。").into());
        }
        if !self.tools.tmux {
            return Err(tr("tmux が必要です。「設定」を開いてください。").into());
        }
        account_ready_to_launch(&self.accounts, account)?;
        let command = build_agent_launch_command(
            agent,
            "",
            &settings.model,
            &settings.mode,
            &settings.effort,
            &settings.flags,
            &settings.extra_args,
        )?;
        let base_dir = project
            .launch_directory()
            .ok_or_else(|| tr("ホームフォルダが見つかりません").to_owned())?;
        let worktree_path =
            resolve_selected_session_path(project.id, &base_dir, Some(project.id), &path_input)?;
        Ok(PaneAgentLaunch::Start(PaneAgentStart {
            project,
            worktree_path,
            agent,
            command,
            account,
        }))
    }

    /// Records a checked pane launch as a new session in that pane and
    /// returns its ID; the caller starts it. The launch sheet's draft and the
    /// remembered options are not read or written here.
    pub(crate) fn open_workspace_agent_session(
        &mut self,
        group: Option<Uuid>,
        start: &PaneAgentStart,
    ) -> Option<Uuid> {
        let id = Uuid::new_v4();
        let (agent_command, native_session_id) =
            command_with_managed_native_session_id(start.agent, start.command.clone(), id);
        let goal = String::new();
        let name = self.next_session_name(start.project.id);
        let previous_store = self.store.clone();
        self.store.sessions.push(Session {
            id,
            project_id: start.project.id,
            name,
            goal,
            agent: start.agent.to_owned(),
            tmux_name: managed_tmux_name(id),
            created_at: now(),
            launched_at: None,
            status: SessionStatus::Starting,
            worktree_path: Some(start.worktree_path.clone()),
            branch: None,
            agent_command: agent_command.clone(),
            native_session_id,
            native_session_path: None,
            native_session_cwd: cli_provider_for_agent(start.agent)
                .map(|_| start.worktree_path.clone()),
            origin: None,
            depends_on: Vec::new(),
            auto_named: false,
        });
        if !self.persist() {
            self.store = previous_store;
            return None;
        }
        self.remember_session_account(id, start.account);
        if let Some(group) = group {
            self.workspace.focused = Some(group);
        }
        self.launch_progress = Some(LaunchProgress {
            session_id: id,
            project_name: start.project.name.clone(),
            worktree_path: start.worktree_path.clone(),
            agent: start.agent.to_owned(),
            agent_command,
            goal: String::new(),
            started_at: Instant::now(),
            failure: None,
            dismissed: true,
        });
        self.select_session(id);
        self.page = Page::Sessions;
        self.session_library_open = false;
        Some(id)
    }

    /// The agent rows of a pane's + menu (change 273): start the CLI in that
    /// pane, or, when its options need the danger acknowledgement, open the
    /// launch sheet on it in the pane's folder.
    #[cfg(test)]
    pub(crate) fn launch_workspace_agent(&mut self, place: LaunchPlace, agent: &str) {
        self.launch_workspace_agent_with_model(place, agent, None);
    }

    pub(crate) fn launch_workspace_agent_with_model(
        &mut self,
        place: LaunchPlace,
        agent: &str,
        model_override: Option<&str>,
    ) {
        match self.workspace_agent_launch_with_model(place, agent, model_override) {
            Err(reason) => self.notice = Some(reason),
            Ok(PaneAgentLaunch::Start(start)) => {
                self.record_pane_launch(start.agent, model_override);
                if let Some(id) = self.open_workspace_agent_session(place.group(), &start) {
                    self.start_session(id);
                }
            }
            Ok(PaneAgentLaunch::Confirm {
                project_id,
                path_input,
            }) => {
                self.open_project_session_setup(project_id);
                // Switched by hand, not through `select_agent`: that records
                // the form into the remembered options and writes the file,
                // and this path only reads them.
                self.follow_launched_agent(agent);
                if let Some(model) = model_override {
                    self.agent_model_input = model.trim().to_owned();
                }
                if path_input.trim().is_empty() {
                    self.session_path_project = None;
                    self.session_path_input.clear();
                } else {
                    self.session_path_project = Some(project_id);
                    self.session_path_input = path_input;
                }
            }
        }
    }

    /// What a checked + launch of `agent` leaves behind before it starts: the
    /// model chosen in its row, and `agent` as the AI last chosen, on disk and
    /// on the sheet's form, so the next 新しいセッション opens on it (change
    /// 375).
    pub(crate) fn record_pane_launch(&mut self, agent: &str, model_override: Option<&str>) {
        let prev = self.recent_agent_settings.clone();
        if let Some(model) = model_override {
            record_recent_model(&mut self.recent_agent_settings, agent, model);
        }
        self.recent_agent_settings.last_selected_agent = Some(agent.to_owned());
        if prev != self.recent_agent_settings {
            let _ = save_recent_agent_settings(&self.data_file, &self.recent_agent_settings);
        }
        self.follow_launched_agent(agent);
    }

    /// Puts `agent` on the launch sheet's form with its remembered options,
    /// by hand rather than through `select_agent`, which would record the
    /// form as it stands into the remembered options of the AI it held.
    fn follow_launched_agent(&mut self, agent: &str) {
        if self.selected_agent != agent {
            self.selected_agent = agent.to_owned();
            self.apply_agent_launch_settings(agent);
            self.acknowledged_launch = None;
            self.resume_conversation_input.clear();
            self.agent_account_input = None;
        }
    }

    /// The menu under a tab strip's + (change 273): a plain terminal or one
    /// of the agent CLIs, started in `group`'s pane. Pressing the + opens and
    /// closes it; a choice, a click elsewhere or Escape closes it. The choice
    /// is acted on after the popup is drawn, so the launch sees a closed menu.
    pub(crate) fn ui_workspace_launch_menu(
        &mut self,
        add: &egui::Response,
        place: impl Into<LaunchPlace>,
    ) {
        let place = place.into();
        let popup = workspace_launch_menu_id(place);
        let tools = &self.tools;
        // The 「未分類」 + starts at the home folder; read only while its menu
        // is open, never on a frame that draws the + alone.
        let menu_open = egui::Popup::is_id_open(&add.ctx, popup);
        let homeless = place == LaunchPlace::Unsorted && menu_open && home_directory().is_none();
        // Per agent that takes a model: its list, and the model a plain press
        // on its row starts with, which the row names (change 373).
        let per_agent_models: Vec<(&'static str, Vec<AgentModelOption>, String)> = if menu_open {
            WORKSPACE_LAUNCH_CHOICES
                .into_iter()
                .filter(|choice| *choice != "terminal" && agent_accepts_model(choice))
                .map(|choice| {
                    let remembered = self
                        .remembered_launch_settings(choice)
                        .map_or("", |settings| settings.model.trim());
                    (
                        choice,
                        self.model_options_for_agent(choice, remembered),
                        remembered.to_owned(),
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        let palette = self.store.theme.palette();
        let recent_models = &self.recent_agent_settings.recent_models;
        let chosen: Option<(&'static str, Option<String>)> = egui::Popup::from_response(add)
            .id(popup)
            .open_memory(add.clicked().then_some(egui::SetOpenCommand::Toggle))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .align(egui::RectAlign::BOTTOM_START)
            .show(|ui| {
                ui.set_min_width(LAUNCH_MENU_WIDTH);
                ui.spacing_mut().item_spacing.y = SPACE_XS;
                let mut chosen: Option<(&'static str, Option<String>)> = None;
                for choice in WORKSPACE_LAUNCH_CHOICES {
                    let (label, enabled) = if choice == "terminal" {
                        (agent_short_label(choice), !homeless)
                    } else {
                        (
                            agent_choice_copy(choice).0,
                            !homeless && tools.agent_available(choice),
                        )
                    };
                    let why = if homeless {
                        tr("ホームフォルダが見つかりません")
                    } else {
                        tr("未準備（設定で確認）")
                    };
                    let mark = session_mark_texture(ui.ctx(), choice);
                    let models = per_agent_models
                        .iter()
                        .find(|(agent, _, _)| *agent == choice);
                    if let Some((_, models, remembered)) = models.filter(|_| enabled) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            // The names keep one column's width, so the models
                            // beside them start at one x and never lie over a
                            // name: a press on the name must reach the name.
                            let name = ui
                                .allocate_ui_with_layout(
                                    egui::vec2(LAUNCH_MENU_NAME_WIDTH, CONTROL_HEIGHT),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_min_width(LAUNCH_MENU_NAME_WIDTH);
                                        launch_choice_button(ui, mark, label, enabled, why)
                                    },
                                )
                                .inner;
                            if name.clicked() {
                                chosen = Some((choice, None));
                                ui.close();
                            }
                            // The model that press starts with; pressing it
                            // instead opens the list to start with another.
                            let caption = truncate_chars(
                                model_menu_caption(remembered, models),
                                LAUNCH_MENU_MODEL_CHARS,
                            );
                            let title = (
                                RichText::new(caption).size(12.0).color(palette.text_muted),
                                RichText::new(ICON_DISCLOSURE_CLOSED)
                                    .size(11.5)
                                    .color(palette.text_muted),
                            );
                            ui.menu_button(title, |ui| {
                                let list = model_picker::ModelList {
                                    options: models,
                                    recent: recent_models.get(choice).map_or(&[], Vec::as_slice),
                                    refreshing: None,
                                };
                                let outcome = model_picker::ui_model_list(
                                    ui,
                                    palette,
                                    popup.with(choice),
                                    &list,
                                    Some(remembered.as_str()),
                                    false,
                                );
                                if let Some(model) = outcome.chosen {
                                    chosen = Some((choice, Some(model)));
                                }
                            })
                            .response
                            .on_hover_text(tr("モデルを選んで起動"));
                        });
                    } else {
                        let response = launch_choice_button(ui, mark, label, enabled, why);
                        if response.clicked() {
                            chosen = Some((choice, None));
                            ui.close();
                        } else if !enabled
                            && ui.input(|i| {
                                i.pointer.primary_clicked()
                                    && i.pointer
                                        .interact_pos()
                                        .is_some_and(|pos| response.rect.contains(pos))
                            })
                        {
                            ui.close();
                        }
                    }
                }
                chosen
            })
            .and_then(|response| response.inner);
        match (chosen, place) {
            (None, _) => {}
            (Some((choice, model)), LaunchPlace::Unsorted) => {
                self.launch_unsorted_with_model(choice, model.as_deref());
            }
            (Some(("terminal", _)), LaunchPlace::Pane(group)) => {
                self.launch_workspace_terminal(group);
            }
            (Some((agent, model)), place) => {
                self.launch_workspace_agent_with_model(place, agent, model.as_deref());
            }
        }
    }

    /// A choice under the 「未分類」 +: a terminal or a CLI started at the
    /// home folder with no project chosen (change 330). The project is
    /// created on this first start; an agent whose options need the danger
    /// acknowledgement opens the launch sheet, as a pane's + does.
    #[cfg(test)]
    pub(crate) fn launch_unsorted(&mut self, choice: &str) {
        self.launch_unsorted_with_model(choice, None);
    }

    pub(crate) fn launch_unsorted_with_model(&mut self, choice: &str, model: Option<&str>) {
        let Some(project_id) = self.ensure_unsorted_project() else {
            return;
        };
        if choice == "terminal" {
            let Some((project, path)) = self.launch_place(LaunchPlace::Unsorted) else {
                return;
            };
            self.launch_empty_session_at(project, Some(project_id), &path);
        } else {
            self.launch_workspace_agent_with_model(LaunchPlace::Unsorted, choice, model);
        }
    }

    /// An Escape that closes a + menu belongs to the menu. Called before any
    /// pane is drawn, so no terminal — this pane's or another's — sends it on
    /// and interrupts its agent's turn. Other popups, such as the launch
    /// sheet's lists, keep their Escape: only the + menus' ids are asked about.
    pub(crate) fn take_launch_menu_escape(&self, ui: &mut egui::Ui) {
        let launch_menu_open = [LaunchPlace::Pane(None), LaunchPlace::Unsorted]
            .into_iter()
            .chain(self.workspace.groups.iter().map(|g| LaunchPlace::Pane(Some(g.id))))
            .any(|place| egui::Popup::is_id_open(ui, workspace_launch_menu_id(place)))
            // The session column's + (change 319) holds its Escape too.
            || egui::Popup::is_id_open(ui, column_add_menu_id());
        if launch_menu_open
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            egui::Popup::close_all(ui);
        }
    }

    pub(crate) fn refresh_agent_models(&mut self) {
        self.agent_models.start_refresh(&self.tools);
    }

    pub(crate) fn model_options_for_agent(
        &self,
        agent: &str,
        current: &str,
    ) -> Vec<AgentModelOption> {
        if !agent_accepts_model(agent) {
            return Vec::new();
        }
        let discovered = self.agent_models.options_for(agent);
        let recent = self
            .recent_agent_settings
            .recent_models
            .get(agent)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        merge_model_options(discovered, recent, current)
    }

    pub(crate) fn handoff_model_options(&self, target: &str) -> Vec<AgentModelOption> {
        if !agent_accepts_model(target) {
            return Vec::new();
        }
        let current = self
            .recent_agent_settings
            .handoff
            .get(target)
            .map(|launch| launch.model.as_str())
            .unwrap_or_default();
        self.model_options_for_agent(target, current)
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
        let (mut changed, mut refresh) = (false, false);
        let model_options = self.handoff_model_options(target);
        let recent = self.recent_models_for_agent(target);
        let models = model_picker::ModelList {
            options: &model_options,
            recent: &recent,
            refreshing: Some(self.agent_models.is_refreshing()),
        };
        let Some(launch) = self.recent_agent_settings.handoff.get_mut(target) else {
            return;
        };
        ui.horizontal(|ui| {
            if agent_accepts_model(target) {
                let outcome = ui_handoff_model_picker(
                    ui,
                    palette,
                    card_id,
                    target,
                    &mut launch.model,
                    &models,
                );
                changed |= outcome.chosen.is_some();
                refresh |= outcome.refresh;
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
        if refresh {
            self.refresh_agent_models();
        }
    }

    /// The agent's recently used model IDs, newest first.
    pub(crate) fn recent_models_for_agent(&self, agent: &str) -> Vec<String> {
        self.recent_agent_settings
            .recent_models
            .get(agent)
            .cloned()
            .unwrap_or_default()
    }

    /// The launch sheet's model: beside the agent, as the account is, since
    /// which model runs is part of the same question (change 373). Not drawn
    /// for a CLI that takes no model.
    pub(crate) fn ui_launch_model_row(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        if !agent_accepts_model(&self.selected_agent) {
            return;
        }
        let options = self.model_options_for_agent(&self.selected_agent, &self.agent_model_input);
        let recent = self.recent_models_for_agent(&self.selected_agent);
        let list = model_picker::ModelList {
            options: &options,
            recent: &recent,
            refreshing: Some(self.agent_models.is_refreshing()),
        };
        let outcome = ui
            .horizontal(|ui| {
                ui.label(tr("モデル"));
                model_picker::ui_model_picker(
                    ui,
                    palette,
                    "launch",
                    &mut self.agent_model_input,
                    &list,
                    LAUNCH_MODEL_PICKER_WIDTH,
                )
            })
            .inner;
        if outcome.chosen.is_some() {
            self.persist_recent_agent_settings();
        }
        if outcome.refresh {
            self.refresh_agent_models();
        }
    }

    /// The plain terminal on the sheet's agent row: its mark and its name,
    /// framed like an agent. Pressing it starts a terminal with no AI right
    /// away rather than choosing it, since a terminal has no options to set.
    pub(crate) fn ui_terminal_choice(&self, ui: &mut egui::Ui, project: &Project) -> bool {
        let palette = self.store.theme.palette();
        let enabled = self.tools.tmux && !self.worktree_mutation_running(project.id);
        wrap_before_choice_chip(ui, agent_short_label("terminal"), None);
        let response = ui
            .add_enabled_ui(enabled, |ui| {
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("terminal-choice")
                        .sense(egui::Sense::click()),
                    |ui| {
                        ui.style_mut().interaction.selectable_labels = false;
                        egui::Frame::new()
                            .fill(palette.card)
                            .stroke(egui::Stroke::new(1.0_f32, palette.border))
                            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                            .inner_margin(egui::Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if let Some(texture) =
                                        session_mark_texture(ui.ctx(), "terminal")
                                    {
                                        ui.add(egui::Image::new((
                                            texture.id(),
                                            egui::vec2(16.0, 16.0),
                                        )));
                                    }
                                    ui.label(RichText::new(agent_short_label("terminal")).strong());
                                });
                            });
                    },
                )
                .response
            })
            .inner;
        let hint = if self.tools.tmux {
            tr("AI を起動せずにターミナルだけ開きます")
        } else {
            tr("tmux が必要です")
        };
        response
            .on_hover_text(hint)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
            && enabled
    }
}

/// The launch sheet's model button: a model's name with its ID beside it.
const LAUNCH_MODEL_PICKER_WIDTH: f32 = 300.0;
/// A Handoff card's, which shares its row with the reasoning depth.
const HANDOFF_MODEL_PICKER_WIDTH: f32 = 240.0;

/// What an agent's row under a + says its plain press starts with: the
/// remembered model's name, or 「既定」 when the CLI is left to choose.
pub(crate) fn model_menu_caption<'a>(
    remembered: &'a str,
    options: &'a [AgentModelOption],
) -> &'a str {
    if remembered.is_empty() {
        tr("既定")
    } else {
        model_picker_selected_label(remembered, options)
    }
}

/// A Handoff card's model, labelled as the launch sheet's reasoning depth
/// beside it is. Returns what the picker did; a choice is already in `model`.
pub(crate) fn ui_handoff_model_picker(
    ui: &mut egui::Ui,
    palette: &Palette,
    card_id: impl std::hash::Hash + std::fmt::Debug,
    target: &str,
    model: &mut String,
    list: &model_picker::ModelList<'_>,
) -> model_picker::ModelListOutcome {
    let name = agent_choice_copy(target).0;
    ui.label(
        RichText::new(tr("モデル（任意）"))
            .size(12.0)
            .color(palette.text_muted),
    )
    .on_hover_text(tf!(
        "{p0} への Handoff で使うモデル。空欄なら {p0} の既定のモデルです。",
        p0 = name
    ));
    model_picker::ui_model_picker(
        ui,
        palette,
        ("handoff", card_id),
        model,
        list,
        HANDOFF_MODEL_PICKER_WIDTH,
    )
}
