use crate::launch_menu::{LaunchPlace, PaneAgentLaunch, WORKSPACE_LAUNCH_CHOICES};
use crate::prelude::*;
use crate::remote::bridge::*;
use crate::remote::config::*;
use crate::remote::protocol::{
    RemoteAppearance, RemoteGroupEntry, RemoteLayout, RemoteWorkspaceAction,
};
use crate::*;

use qrcode::QrCode;

/// The most often the remote client is brought up to date: building the
/// snapshot and layout costs every session, and frames can come at 125 Hz.
pub(crate) const REMOTE_PUBLISH_INTERVAL: Duration = Duration::from_millis(250);

/// The toolbar's words about remote access, chosen before they are drawn
/// (change 430).
pub(crate) struct RemotePill {
    text: String,
    /// What the marks stand for, on hover.
    hint: Option<String>,
    tone: Color32,
    /// 「全切断」 beside it: somebody is connected and there is room to say so.
    cut_off: bool,
}

impl RemotePill {
    /// How much of the toolbar it takes, with the gap before each part.
    pub(crate) fn width(&self, ui: &egui::Ui) -> f32 {
        let around = ui.spacing().item_spacing.x + 2.0 * ui.spacing().button_padding.x;
        let cut_off = if self.cut_off {
            around + text_width(ui, &format!("{ICON_STOP}  {}", tr("全切断")), 13.5)
        } else {
            0.0
        };
        cut_off + around + text_width(ui, &self.text, 12.0)
    }
}

/// What the remote client was last told, and when it was last looked at.
#[derive(Default)]
pub(crate) struct RemotePublished {
    pub(crate) at: Option<Instant>,
    /// The snapshot without its time, so only a change is sent.
    pub(crate) snapshot: Option<String>,
    /// The layout last handed to the bridge (change 358).
    pub(crate) layout: Option<RemoteLayout>,
    // Uploads have unique names. Keep only the small, re-encoded previews of
    // the ones still loaded, so a terminal update never resizes them again.
    pub(crate) thumbnails: HashMap<String, Option<String>>,
    /// The sessions that waited for the person at the last look, and since when.
    pub(crate) waiting: HashMap<Uuid, Instant>,
    /// Tracks `AgentModelCatalog::revision` so newly discovered models flush immediately.
    pub(crate) model_revision: u64,
}

/// A radio button or a checkbox with what it means under it, in line with its
/// words. Beside them the explanation ran out of the card, and each began
/// somewhere else (change 430). Returns whether the choice changed.
fn choice_with_note(
    ui: &mut egui::Ui,
    palette: &Palette,
    note: &str,
    mark: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> bool {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let changed = choice_mark(ui, palette, mark).changed();
        ui.horizontal_top(|ui| {
            ui.add_space(ui.spacing().icon_width + ui.spacing().icon_spacing);
            let words = RichText::new(note).small().color(palette.text_muted);
            ui.add(egui::Label::new(words).wrap());
        });
        changed
    })
    .inner
}

impl OperonApp {
    pub(crate) fn sync_remote_bridge(&mut self) {
        if self.remote_settings.enabled
            && self.remote_bridge.is_none()
            && validate_relay_url(&self.remote_settings.relay_url).is_ok()
        {
            if self.remote_identity.is_none() {
                match load_or_create_host_identity(&self.data_file) {
                    Ok(id) => self.remote_identity = Some(id),
                    Err(err) => {
                        self.remote_error = Some(err.to_string());
                        return;
                    }
                }
            }
            if let Some(identity) = self.remote_identity.clone() {
                let snapshot = self.agent_snapshot(crate::now());
                self.remote_published = RemotePublished {
                    snapshot: serde_json::to_string(&snapshot).ok(),
                    model_revision: self.agent_models.revision(),
                    // A new connection is no news about who waits.
                    waiting: std::mem::take(&mut self.remote_published.waiting),
                    ..Default::default()
                };
                self.remote_bridge = Some(RemoteBridgeHandle::start(
                    self.data_file.clone(),
                    identity,
                    self.remote_settings.clone(),
                    snapshot,
                ));
            }
        }

        let events = self
            .remote_bridge
            .as_ref()
            .map(RemoteBridgeHandle::drain_events)
            .unwrap_or_default();

        for event in events {
            match event {
                BridgeEvent::Status(status) => {
                    self.remote_status = status;
                }
                BridgeEvent::DevicePaired(device) => {
                    if let Some(existing) = self
                        .remote_settings
                        .paired_devices
                        .iter_mut()
                        .find(|d| d.client_id == device.client_id)
                    {
                        *existing = device;
                    } else {
                        self.remote_settings.paired_devices.push(device);
                    }
                    if let Err(error) = save_remote_settings(&self.data_file, &self.remote_settings)
                    {
                        self.notice_failed(tf!(
                            "ペアリングした端末を保存できませんでした。再起動すると再度ペアリングが必要になる場合があります: {error}",
                            error = error
                        ));
                    }
                }
                BridgeEvent::DeviceSeen { client_id, seen_at } => {
                    if let Some(existing) = self
                        .remote_settings
                        .paired_devices
                        .iter_mut()
                        .find(|d| d.client_id == client_id)
                    {
                        existing.last_seen_at = Some(seen_at);
                        // Only the time it was last seen: not worth a notice.
                        let _ = save_remote_settings(&self.data_file, &self.remote_settings);
                    }
                }
                BridgeEvent::AuditLogged(entry) => {
                    self.remote_audit_entries.insert(0, entry);
                    if self.remote_audit_entries.len() > 20 {
                        self.remote_audit_entries.truncate(20);
                    }
                }
                BridgeEvent::Error(err) => {
                    self.remote_error = Some(err);
                }
                BridgeEvent::WorkspaceRequest(request) => {
                    let result = self.apply_remote_workspace_action(&request.action);
                    if let Some(bridge) = &self.remote_bridge {
                        bridge.send(BridgeControl::WorkspaceReply { request, result });
                    }
                    // The client is waiting to see what its request did.
                    self.remote_published.at = None;
                }
                BridgeEvent::PromptSent { session_id, prompt } => {
                    self.record_remote_prompt_turn(session_id, prompt);
                }
            }
        }

        let model_revision = self.agent_models.revision();
        if self.remote_published.model_revision != model_revision {
            self.remote_published.model_revision = model_revision;
            self.remote_published.at = None;
        }
        self.publish_remote_state(Instant::now());
    }

    /// Sends the client what changed. A look that comes too soon after the last
    /// one asks for a frame when it is due, so the final change always arrives.
    pub(crate) fn publish_remote_state(&mut self, now: Instant) {
        if self.remote_bridge.is_none() {
            return;
        }
        let too_soon = self.remote_published.at.and_then(|at| {
            REMOTE_PUBLISH_INTERVAL
                .checked_sub(now.saturating_duration_since(at))
                .filter(|wait| !wait.is_zero())
        });
        if let Some(wait) = too_soon {
            if let Some(repaint) = &self.repaint {
                repaint.request_repaint_after(wait);
            }
            return;
        }
        self.remote_published.at = Some(now);
        let layout = self.remote_layout();
        let wakeup = self.remote_wakeup();
        let Some(bridge) = &self.remote_bridge else {
            return;
        };
        let mut snapshot = self.agent_snapshot(0);
        if let Ok(serialized) = serde_json::to_string(&snapshot) {
            if self.remote_published.snapshot.as_deref() != Some(serialized.as_str()) {
                snapshot.written_at = crate::now();
                bridge.send(BridgeControl::UpdateSnapshot(snapshot));
                self.remote_published.snapshot = Some(serialized);
            }
        }
        if self.remote_published.layout.as_ref() != Some(&layout) {
            bridge.send(BridgeControl::UpdateLayout(layout.clone()));
            self.remote_published.layout = Some(layout);
        }
        if let Some(waiting) = wakeup {
            bridge.send(BridgeControl::NotifyWaiting(waiting));
        }
    }

    /// How many sessions wait, when one of them began to since the last look.
    /// The number alone does not say so: it stays where it was when another was
    /// answered in between, or when the same one was and asks again.
    pub(crate) fn remote_wakeup(&mut self) -> Option<usize> {
        let (told, waiting) = (&mut self.remote_published.waiting, &self.attention_since);
        let begun = waiting
            .iter()
            .any(|(id, since)| told.get(id) != Some(since));
        if begun || told.len() != waiting.len() {
            told.clone_from(waiting);
        }
        begun.then_some(waiting.len())
    }

    /// The column as a remote client draws it (change 358): groups with their
    /// members, every project in column order, and what can be started now.
    pub(crate) fn remote_layout(&mut self) -> RemoteLayout {
        let tree = self.project_column_tree();
        let mut layout = RemoteLayout::default();
        for (position, item) in tree.iter().enumerate() {
            match item {
                ColumnItem::Project(id) => layout.project_order.push(*id),
                ColumnItem::Group { id, members } => {
                    layout.project_order.extend(members.iter().copied());
                    let name = self
                        .session_arrangement
                        .groups
                        .iter()
                        .find(|group| group.id == *id)
                        .map(|group| group.name.clone())
                        .unwrap_or_default();
                    layout.groups.push(RemoteGroupEntry {
                        id: *id,
                        name,
                        projects: members.clone(),
                        position: Some(position),
                        appearance: None,
                    });
                }
            }
        }
        self.remote_published
            .thumbnails
            .retain(|name, _| self.appearance.custom_icon_bytes.contains_key(name));
        for id in layout
            .project_order
            .iter()
            .copied()
            .chain(layout.groups.iter().map(|g| g.id))
        {
            let Some(item) = self.appearance.store.items.get(&id) else {
                continue;
            };
            let mut appearance = RemoteAppearance {
                rgb: item
                    .color
                    .accent_bar(AppTheme::Dark.palette())
                    .map(|color| [color.r(), color.g(), color.b()]),
                ..Default::default()
            };
            match &item.icon {
                Some(ItemIcon::Art(key)) => {
                    appearance.art = find_art_icon(key).map(|icon| icon.id.to_owned());
                }
                Some(ItemIcon::Glyph(key)) => {
                    appearance.glyph =
                        find_glyph_icon(key).and_then(|icon| icon.glyph.chars().next());
                }
                Some(ItemIcon::Custom(name)) => {
                    if let Some(bytes) = self.appearance.custom_icon_bytes.get(name) {
                        appearance.thumbnail = self
                            .remote_published
                            .thumbnails
                            .entry(name.clone())
                            .or_insert_with(|| {
                                remote_icon_thumbnail(bytes)
                                    .map(|png| crate::remote::crypto::encode_b64url(&png))
                            })
                            .clone();
                    }
                }
                None => {}
            }
            if appearance != RemoteAppearance::default() {
                layout.appearances.insert(id, appearance);
            }
        }
        layout.launch_choices = WORKSPACE_LAUNCH_CHOICES
            .into_iter()
            .filter(|choice| {
                self.tools.tmux && (*choice == "terminal" || self.tools.agent_available(choice))
            })
            .map(str::to_owned)
            .collect();
        for choice in &layout.launch_choices {
            if choice != "terminal" && agent_accepts_model(choice) {
                let options = self.model_options_for_agent(choice, "");
                if !options.is_empty() {
                    layout.launch_models.insert(choice.clone(), options);
                }
            }
        }
        let mut open_tabs: HashSet<Uuid> = self.workspace.session_ids().collect();
        for (tabs, _) in self.project_workspaces.values() {
            open_tabs.extend(tabs.session_ids());
        }
        layout.archived_sessions = self
            .store
            .sessions
            .iter()
            .filter(|session| {
                agent_state_token(self.session_status_kind_for(session)).is_some()
                    && self.workspace_seen_sessions.contains(&session.id)
                    && !open_tabs.contains(&session.id)
            })
            .map(|session| session.id)
            .collect();
        layout.archived_sessions.sort_unstable();
        let mut tabs: Vec<_> = self
            .store
            .sessions
            .iter()
            .filter(|session| open_tabs.contains(&session.id))
            .collect();
        sort_workspace_sessions(&mut tabs, &self.session_arrangement);
        for (rank, session) in tabs.into_iter().enumerate() {
            layout.session_order.insert(session.id, rank);
            if self.is_session_pinned(session.id) {
                layout.pinned.insert(session.id);
            }
            if self.is_session_unread(session.id) {
                layout.unread.insert(session.id);
            }
        }
        layout.account_usage = self.remote_account_usage();
        layout
    }

    /// Carries out a remote client's workspace action (change 358) as the
    /// window's own controls would, and says what it created or why not.
    pub(crate) fn apply_remote_workspace_action(
        &mut self,
        action: &RemoteWorkspaceAction,
    ) -> std::result::Result<Option<Uuid>, String> {
        self.notice = None;
        let refused = |app: &mut Self, fallback: &str| {
            Err(app.notice.take().unwrap_or_else(|| fallback.to_owned()))
        };
        match action {
            RemoteWorkspaceAction::CreateSession {
                project_id,
                agent,
                model,
            } => {
                let project_id = if *project_id == UNSORTED_PROJECT_ID {
                    match self.ensure_unsorted_project() {
                        Some(id) => id,
                        None => return refused(self, tr("ホームフォルダが見つかりません。")),
                    }
                } else {
                    *project_id
                };
                let Some(project) = self
                    .store
                    .projects
                    .iter()
                    .find(|project| project.id == project_id)
                    .cloned()
                else {
                    return Err(tr("プロジェクトが見つかりません。").to_owned());
                };
                let before: HashSet<Uuid> = self.store.sessions.iter().map(|s| s.id).collect();
                if agent == "terminal" {
                    self.launch_empty_session_at(project, Some(project_id), "");
                } else {
                    match self.workspace_agent_launch_with_model(
                        LaunchPlace::Project(project_id),
                        agent,
                        model.as_deref(),
                    )? {
                        PaneAgentLaunch::Start(start) => {
                            if let Some(model) = model.as_deref() {
                                let prev = self.recent_agent_settings.clone();
                                record_recent_model(&mut self.recent_agent_settings, agent, model);
                                if prev != self.recent_agent_settings {
                                    let _ = save_recent_agent_settings(
                                        &self.data_file,
                                        &self.recent_agent_settings,
                                    );
                                }
                            }
                            if let Some(id) = self.open_workspace_agent_session(None, &start) {
                                self.start_session(id);
                            }
                        }
                        PaneAgentLaunch::Confirm { .. } => {
                            return Err(
                                tr("この起動オプションは Mac 側での確認が必要です。").to_owned()
                            );
                        }
                    }
                }
                match self
                    .store
                    .sessions
                    .iter()
                    .find(|session| !before.contains(&session.id))
                {
                    Some(session) => Ok(Some(session.id)),
                    None => refused(self, tr("セッションを開始できませんでした。")),
                }
            }
            RemoteWorkspaceAction::CreateGroup { name } => {
                let name = name.trim();
                if name.is_empty() {
                    return Err(tr("グループ名を入力してください。").to_owned());
                }
                let name: String = name.chars().take(80).collect();
                Ok(Some(self.create_named_project_group(name)))
            }
            RemoteWorkspaceAction::AddProject { path, group_id } => {
                let trimmed = path.trim();
                let path = match trimmed.strip_prefix('~') {
                    Some(rest) if rest.is_empty() || rest.starts_with('/') => {
                        match home_directory() {
                            Some(home) => home.join(rest.trim_start_matches('/')),
                            None => return Err(tr("ホームフォルダが見つかりません。").to_owned()),
                        }
                    }
                    _ => PathBuf::from(trimmed),
                };
                if !path.is_absolute() {
                    return Err(
                        tr("フォルダは絶対パスか ~/ で始まるパスで指定してください。").to_owned(),
                    );
                }
                if is_blocked_remote_project_path(&path) {
                    return Err(tr(
                        "セキュリティ上の理由により、このシステムまたは認証情報フォルダはリモートから登録できません。",
                    )
                    .to_owned());
                }
                let project_id = match self.register_project_folder_from_remote(path) {
                    Ok(RegisteredProject::New(id) | RegisteredProject::Existing(id)) => id,
                    Err(_) => return refused(self, tr("既存のフォルダを選んでください。")),
                };
                if let Some(group) = group_id {
                    if self
                        .session_arrangement
                        .groups
                        .iter()
                        .any(|existing| existing.id == *group)
                    {
                        self.apply_column_drop(
                            project_id,
                            ColumnDrop::Group {
                                group: *group,
                                before: None,
                            },
                        );
                    }
                }
                Ok(Some(project_id))
            }
            RemoteWorkspaceAction::SetSessionArchived {
                session_id,
                archived,
            } => {
                let Some(project_id) = self
                    .store
                    .sessions
                    .iter()
                    .find(|session| session.id == *session_id)
                    .map(|session| session.project_id)
                else {
                    return Err(tr("セッションが見つかりません。").to_owned());
                };
                self.sync_workspace_live_sessions();
                if *archived {
                    if self.is_session_pinned(*session_id) {
                        return Err(tr(
                            "ピン留め中のセッションは閉じられません。ピン留めを外してから閉じてください。",
                        )
                        .to_owned());
                    }
                    self.close_session_tab(*session_id);
                    self.workspace_seen_sessions.insert(*session_id);
                } else {
                    let tab = WorkspaceTab::Session(*session_id);
                    self.closed_tabs.retain(|closed| closed != &tab);
                    self.workspace_seen_sessions.insert(*session_id);
                    if self.workspace_project == Some(project_id) {
                        if !self.workspace.groups.iter().any(|g| g.tabs.contains(&tab)) {
                            let front =
                                self.workspace.focused.zip(self.workspace.active().cloned());
                            self.workspace.open(tab);
                            if let Some((group, active_tab)) = front {
                                self.workspace.select(group, &active_tab);
                            }
                        }
                    } else {
                        let (tabs, _) = self.project_workspaces.entry(project_id).or_default();
                        if !tabs.groups.iter().any(|g| g.tabs.contains(&tab)) {
                            let front = tabs.focused.zip(tabs.active().cloned());
                            tabs.open(tab);
                            if let Some((group, active_tab)) = front {
                                tabs.select(group, &active_tab);
                            }
                        }
                    }
                    self.workspace_sync_fingerprint = None;
                    self.sync_workspace_live_sessions();
                }
                self.save_workspace_layout_if_changed();
                Ok(None)
            }
            RemoteWorkspaceAction::StopSession { session_id } => {
                let Some(status) = self
                    .store
                    .sessions
                    .iter()
                    .find(|session| session.id == *session_id)
                    .map(|session| session.status.clone())
                else {
                    return Err(tr("セッションが見つかりません。").to_owned());
                };
                if status != SessionStatus::Active {
                    return Err(
                        tr("停止できるのは、実行中または停止保留中のセッションだけです。")
                            .to_owned(),
                    );
                }
                self.stop_session(*session_id);
                Ok(None)
            }
            RemoteWorkspaceAction::RestartSession { session_id } => {
                let Some(status) = self
                    .store
                    .sessions
                    .iter()
                    .find(|session| session.id == *session_id)
                    .map(|session| session.status.clone())
                else {
                    return Err(tr("セッションが見つかりません。").to_owned());
                };
                if status == SessionStatus::Active {
                    return Err(
                        tr("実行中のセッションは先に停止してから再起動してください。").to_owned(),
                    );
                }
                match self.launch_session_record_attempt(*session_id, LaunchFocus::Keep) {
                    RelaunchAttempt::Launched => Ok(Some(*session_id)),
                    RelaunchAttempt::ConversationUnavailable
                    | RelaunchAttempt::LaunchRefused
                    | RelaunchAttempt::PersistFailed => {
                        refused(self, tr("セッションを再起動できませんでした。"))
                    }
                }
            }
            RemoteWorkspaceAction::RenameSession { session_id, name } => {
                // One line, as the Mac's own field gives it. An inline rename
                // open on the Mac is left alone: only the record changes here.
                let line: String = name
                    .chars()
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect();
                let name: String = line.trim().chars().take(80).collect();
                if name.is_empty() {
                    return Err(
                        tr("セッション名は空にできません。前の名前のままにしました。").to_owned(),
                    );
                }
                let previous_store = self.store.clone();
                let Some(session) = self
                    .store
                    .sessions
                    .iter_mut()
                    .find(|session| session.id == *session_id)
                else {
                    return Err(tr("セッションが見つかりません。").to_owned());
                };
                session.name = name;
                session.auto_named = false;
                if !self.persist() {
                    self.store = previous_store;
                    return refused(self, "");
                }
                Ok(None)
            }
            RemoteWorkspaceAction::RefreshUsage => {
                self.trigger_usage_refresh();
                let missing_models = WORKSPACE_LAUNCH_CHOICES.into_iter().any(|choice| {
                    choice != "terminal"
                        && self.tools.agent_available(choice)
                        && agent_accepts_model(choice)
                        && self.agent_models.options_for(choice).is_empty()
                });
                if missing_models {
                    self.refresh_agent_models();
                }
                Ok(None)
            }
            RemoteWorkspaceAction::RefreshModels => {
                self.refresh_agent_models();
                Ok(None)
            }
        }
    }

    pub(crate) fn shutdown_remote_bridge(&mut self) {
        if let Some(mut bridge) = self.remote_bridge.take() {
            bridge.shutdown();
        }
    }

    /// Keeps what a control on the settings page just changed and hands it to
    /// the bridge. When it cannot be kept, `before` comes back and the reason is
    /// said, as for every other setting (`save_auto_cleanup_settings`).
    fn keep_remote_settings(&mut self, before: RemoteSettings) {
        if let Err(error) = save_remote_settings(&self.data_file, &self.remote_settings) {
            self.remote_settings = before;
            self.notice_failed(tf!(
                "データを保存できませんでした。直前の変更は適用されていません: {error}",
                error = error
            ));
        } else if let Some(bridge) = &self.remote_bridge {
            bridge.send(BridgeControl::UpdateConfig(self.remote_settings.clone()));
        }
    }

    /// Keeps a disconnection. That one stands whether it could be written or
    /// not, so a failure says what the next start may bring back.
    fn keep_remote_disconnection(&mut self) {
        if let Err(error) = save_remote_settings(&self.data_file, &self.remote_settings) {
            self.notice_failed(tf!(
                "切断しましたが、設定を保存できませんでした。再起動すると元に戻る可能性があります: {error}",
                error = error
            ));
        }
    }

    pub(crate) fn trigger_remote_kill_switch(&mut self) {
        self.remote_settings.enabled = false;
        self.keep_remote_disconnection();
        if let Some(bridge) = &self.remote_bridge {
            bridge.send(BridgeControl::KillSwitch);
        }
        self.remote_status.active_clients = 0;
        self.remote_status.active_client_names.clear();
        self.remote_status.pairing_active = false;
        self.remote_status.pairing_uri = None;
        self.remote_status.pairing_expires_at = None;
    }

    /// What the toolbar says about remote access. With `marks` it is the phone
    /// and how many are connected; 「全切断」 is then on the page it opens.
    pub(crate) fn remote_pill(&self, palette: &Palette, marks: bool) -> Option<RemotePill> {
        if !self.remote_settings.enabled {
            return None;
        }
        let connected = self.remote_status.active_clients;
        let (label, tone) = if connected > 0 {
            (
                tf!("リモート接続中: {p0} 台", p0 = connected),
                palette.success,
            )
        } else if self.remote_status.connected_to_relay {
            (tr("リモート待機中").to_owned(), palette.calm)
        } else {
            (tr("リモート未接続").to_owned(), palette.text_muted)
        };
        let text = match (marks, connected) {
            (false, _) => format!("{ICON_REMOTE} {label}"),
            (true, 0) => ICON_REMOTE.to_owned(),
            (true, _) => format!("{ICON_REMOTE} {connected}"),
        };
        Some(RemotePill {
            text,
            hint: marks.then_some(label),
            tone,
            cut_off: !marks && connected > 0,
        })
    }

    pub(crate) fn ui_remote_status_pill(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        pill: RemotePill,
    ) -> egui::Rect {
        let mut rect = egui::Rect::NOTHING;
        if pill.cut_off {
            let kill_res = verb_button(ui, palette, ICON_STOP, tr("全切断"), true)
                .on_hover_text(tr("リモート接続をすべて即座に切断します"));
            rect = kill_res.rect;
            if kill_res.clicked() {
                self.trigger_remote_kill_switch();
            }
        }
        let mut pill_res = ui.add(
            egui::Button::new(RichText::new(pill.text).size(12.0).color(pill.tone))
                .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
        );
        if let Some(hint) = pill.hint {
            pill_res = pill_res.on_hover_text(hint);
        }
        let pill_res = pill_res.on_hover_text(tr("リモート接続の設定を開きます"));
        if pill_res.clicked() {
            self.open_settings(SettingsSection::Remote);
        }
        rect.union(pill_res.rect)
    }

    pub(crate) fn ui_settings_remote(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        self.ui_settings_remote_connection_card(ui, palette);
        ui.add_space(SPACE_MD);
        self.ui_settings_remote_permissions_card(ui, palette);
        ui.add_space(SPACE_MD);
        self.ui_settings_remote_pairing_card(ui, palette);
        ui.add_space(SPACE_MD);
        self.ui_settings_remote_devices_card(ui, palette);
        ui.add_space(SPACE_MD);
        self.ui_settings_remote_audit_card(ui, palette);
    }

    fn ui_settings_remote_connection_card(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        wide_card(ui, palette, |ui| {
            let mut enabled = self.remote_settings.enabled;
            let mut switched = false;
            title_row(
                ui,
                |ui| {
                    if (self.remote_settings.enabled || self.remote_status.active_clients > 0)
                        && verb_button(ui, palette, ICON_STOP, tr("今すぐ全切断"), true).clicked()
                    {
                        self.trigger_remote_kill_switch();
                    }
                    let (badge_text, badge_color) = if self.remote_status.active_clients > 0 {
                        (
                            tf!("接続中: {p0} 台", p0 = self.remote_status.active_clients),
                            palette.success,
                        )
                    } else if self.remote_status.connected_to_relay {
                        (tr("リレー待機中").to_owned(), palette.calm)
                    } else if self.remote_settings.enabled {
                        (tr("再接続中…").to_owned(), palette.warning)
                    } else {
                        (tr("停止中").to_owned(), palette.text_faint)
                    };
                    ui.label(
                        RichText::new(badge_text)
                            .size(12.5)
                            .strong()
                            .color(badge_color),
                    );
                },
                |ui| {
                    // In a narrow window the words break; the state and the
                    // button beside them stay whole.
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    let words = tr("モバイルからのリモート接続を有効にする");
                    switched =
                        choice_mark(ui, palette, |ui| ui.checkbox(&mut enabled, words)).changed();
                },
            );
            if switched && !enabled {
                self.trigger_remote_kill_switch();
            } else if switched {
                match validate_relay_url(&self.remote_relay_url_draft) {
                    Ok(clean_url) => {
                        let before = self.remote_settings.clone();
                        self.remote_error = None;
                        self.remote_relay_url_draft = clean_url.clone();
                        self.remote_settings.relay_url = clean_url;
                        self.remote_settings.relay_deploy_token =
                            self.remote_deploy_token_draft.trim().to_owned();
                        self.remote_settings.enabled = true;
                        self.keep_remote_settings(before);
                    }
                    Err(err) => self.remote_error = Some(err.to_string()),
                }
            }

            ui.add_space(SPACE_XS);
            ui.label(
                RichText::new(tr(
                    "Mac は外部ポートを開かず、Cloudflare Workers リレーへアウトバウンド接続のみ行います。通信内容は P-256 + AES-256-GCM で端末間暗号化（E2EE）されます。",
                ))
                .small()
                .color(palette.text_muted),
            );

            if let Some(err) = self
                .remote_error
                .as_deref()
                .or(self.remote_status.last_error.as_deref())
            {
                ui.add_space(SPACE_SM);
                banner(ui, palette, ICON_ATTENTION, palette.danger, err);
            }

            ui.add_space(SPACE_SM);
            egui::Grid::new("remote-relay-grid")
                .num_columns(2)
                .spacing(egui::vec2(SPACE_MD, SPACE_SM))
                .show(ui, |ui| {
                    ui.label(tr("リレー URL"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.remote_relay_url_draft)
                            .desired_width(480.0)
                            .hint_text("https://operon-remote-relay.<subdomain>.workers.dev"),
                    );
                    ui.end_row();

                    ui.label(tr("デプロイトークン（任意）"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.remote_deploy_token_draft)
                            .desired_width(480.0)
                            .password(true)
                            .hint_text(tr("リレー側に RELAY_DEPLOY_TOKEN を設定した場合のみ")),
                    );
                    ui.end_row();
                });

            ui.add_space(SPACE_SM);
            ui.horizontal(|ui| {
                if icon_text_button(ui, ICON_SAVE, tr("設定を保存")).clicked() {
                    match validate_relay_url(&self.remote_relay_url_draft) {
                        Ok(clean_url) => {
                            let before = self.remote_settings.clone();
                            self.remote_error = None;
                            self.remote_relay_url_draft = clean_url.clone();
                            self.remote_settings.relay_url = clean_url;
                            self.remote_settings.relay_deploy_token =
                                self.remote_deploy_token_draft.trim().to_owned();
                            self.keep_remote_settings(before);
                        }
                        Err(err) => {
                            self.remote_error = Some(err.to_string());
                        }
                    }
                }
            });
        });
    }

    fn ui_settings_remote_permissions_card(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        wide_card(ui, palette, |ui| {
            section_title(ui, palette, tr("操作権限"));
            ui.add_space(SPACE_XS);
            let before = self.remote_settings.clone();
            let mut changed = false;
            for mode in RemotePermissionMode::all() {
                changed |= choice_with_note(ui, palette, mode.summary(), |ui| {
                    ui.radio_value(
                        &mut self.remote_settings.permission_mode,
                        mode,
                        mode.label(),
                    )
                });
            }
            ui.add_space(SPACE_SM);
            let masked = tr(
                "API キー・トークン・秘密鍵パターンを Mac 側で [REDACTED] に置換してから送信します。",
            );
            changed |= choice_with_note(ui, palette, masked, |ui| {
                ui.checkbox(
                    &mut self.remote_settings.redact_secrets,
                    tr("送信前にシークレットを自動マスク"),
                )
            });
            if changed {
                self.keep_remote_settings(before);
            }
        });
    }

    fn ui_settings_remote_pairing_card(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        wide_card(ui, palette, |ui| {
            let pairing = self.remote_status.pairing_active;
            let (label, control) = if pairing {
                (tr("キャンセル"), BridgeControl::CancelPairing)
            } else {
                (tr("ペアリング QR を表示"), BridgeControl::StartPairing)
            };
            let ready = pairing
                || (self.remote_settings.enabled
                    && validate_relay_url(&self.remote_settings.relay_url).is_ok());
            let pressed = heading_row(
                ui,
                palette,
                tr("端末のペアリング"),
                &[label],
                |_| {},
                |ui| ui.add_enabled(ready, egui::Button::new(label)).clicked(),
            );
            if pressed {
                if let Some(bridge) = &self.remote_bridge {
                    bridge.send(control);
                }
            }

            if !self.remote_settings.enabled {
                ui.label(
                    RichText::new(tr(
                        "まず上のチェックボックスでリモート接続を有効にし、リレー URL を保存してください。",
                    ))
                    .small()
                    .color(palette.text_muted),
                );
                return;
            }

            if self.remote_status.pairing_active {
                if let Some(uri) = self.remote_status.pairing_uri.clone() {
                    let remaining = self
                        .remote_status
                        .pairing_expires_at
                        .map(|exp| exp.saturating_sub(crate::now()))
                        .unwrap_or(0);
                    ui.add_space(SPACE_SM);
                    ui.horizontal_top(|ui| {
                        paint_qr_code(ui, palette, &uri);
                        ui.add_space(SPACE_MD);
                        ui.vertical(|ui| {
                            ui.label(tr(
                                "スマートフォンのカメラで QR コードを読み取るか、リンクを開いてペアリングしてください。",
                            ));
                            ui.add_space(SPACE_XS);
                            ui.label(
                                RichText::new(tf!(
                                    "有効期限: 残り {seconds} 秒（1 回限り有効）",
                                    seconds = remaining
                                ))
                                .small()
                                .color(palette.text_muted),
                            );
                            ui.add_space(SPACE_SM);
                            if icon_text_button(ui, ICON_COPY, tr("ペアリングリンクをコピー"))
                                .clicked()
                            {
                                ui.ctx().copy_text(uri);
                            }
                        });
                    });
                }
            }
        });
    }

    fn ui_settings_remote_devices_card(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        wide_card(ui, palette, |ui| {
            section_title(ui, palette, tr("ペアリング済み端末"));
            ui.add_space(SPACE_XS);
            let active_devices: Vec<PairedDevice> = self
                .remote_settings
                .paired_devices
                .iter()
                .filter(|d| !d.revoked)
                .cloned()
                .collect();
            if active_devices.is_empty() {
                ui.label(
                    RichText::new(tr("まだペアリングされた端末はありません。"))
                        .small()
                        .color(palette.text_muted),
                );
                return;
            }
            for device in active_devices {
                let revoke = title_row(
                    ui,
                    |ui| verb_button(ui, palette, ICON_DELETE, tr("取り消し"), true).clicked(),
                    |ui| {
                        // The name a person gave it goes before the ID does.
                        let width = ui.available_width() * 0.6;
                        capped_label(ui, width, RichText::new(&device.name).strong());
                        meta_separator(ui, palette);
                        ui.add(
                            egui::Label::new(
                                RichText::new(device.client_id.to_string())
                                    .small()
                                    .monospace()
                                    .color(palette.text_faint),
                            )
                            .truncate(),
                        );
                    },
                );
                if revoke {
                    if let Some(existing) = self
                        .remote_settings
                        .paired_devices
                        .iter_mut()
                        .find(|d| d.client_id == device.client_id)
                    {
                        existing.revoked = true;
                    }
                    self.keep_remote_disconnection();
                    if let Some(bridge) = &self.remote_bridge {
                        bridge.send(BridgeControl::RevokeDevice(device.client_id));
                    }
                }
            }
        });
    }

    pub(crate) fn ui_settings_remote_audit_card(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        wide_card(ui, palette, |ui| {
            let show = tr("リモート設定フォルダを表示");
            let pressed = heading_row(
                ui,
                palette,
                tr("リモート監査ログ"),
                &[&format!("{ICON_FOLDER_OPEN}  {show}")],
                |_| {},
                |ui| {
                    icon_text_button(ui, ICON_FOLDER_OPEN, show)
                        .on_hover_text(tr("Finder で表示"))
                        .clicked()
                },
            );
            if pressed {
                let dir = remote_dir(&self.data_file);
                self.request_system_action(tr("Finder で表示"), move || {
                    let _ = ensure_private_dir(&dir);
                    reveal_path(&dir)
                });
            }
            ui.add_space(SPACE_XS);
            if self.remote_audit_entries.is_empty() {
                ui.label(
                    RichText::new(tr("まだリモート操作の記録はありません。"))
                        .small()
                        .color(palette.text_muted),
                );
                return;
            }
            for entry in self.remote_audit_entries.iter().take(10) {
                ui.horizontal(|ui| {
                    let (mark, tone) = if entry.allowed {
                        (ICON_AVAILABLE, palette.success)
                    } else {
                        (ICON_UNAVAILABLE, palette.danger)
                    };
                    ui.label(RichText::new(mark).color(tone));
                    ui.label(RichText::new(&entry.action).monospace().size(12.0));
                    meta_separator(ui, palette);
                    let width = ui.available_width() * 0.4;
                    capped_label(
                        ui,
                        width,
                        RichText::new(&entry.device_name)
                            .small()
                            .color(palette.text_muted),
                    );
                    meta_separator(ui, palette);
                    ui.label(
                        RichText::new(relative_time(entry.timestamp))
                            .small()
                            .color(palette.text_muted),
                    );
                    meta_separator(ui, palette);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&entry.detail)
                                .small()
                                .color(palette.text_faint),
                        )
                        .truncate(),
                    );
                });
            }
        });
    }
}

pub(crate) fn paint_qr_code(ui: &mut egui::Ui, palette: &Palette, data: &str) {
    let Ok(code) = QrCode::new(data.as_bytes()) else {
        ui.label(
            RichText::new(tr(
                "QR コードを生成できませんでした。リンクをコピーしてください。",
            ))
            .small()
            .color(palette.danger),
        );
        return;
    };
    let width = code.width();
    let quiet = 3usize;
    let total = width + quiet * 2;
    let module_px = 4.0_f32;
    let size = (total as f32) * module_px;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, egui::CornerRadius::same(4), Color32::WHITE);
    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == qrcode::Color::Dark {
                let min = egui::pos2(
                    rect.min.x + ((x + quiet) as f32) * module_px,
                    rect.min.y + ((y + quiet) as f32) * module_px,
                );
                let cell = egui::Rect::from_min_size(min, egui::vec2(module_px, module_px));
                painter.rect_filled(cell, 0.0, Color32::BLACK);
            }
        }
    }
}

pub(crate) fn is_blocked_remote_project_path(path: &Path) -> bool {
    let home = home_directory();
    is_blocked_remote_project_path_with_home(path, home.as_deref())
}

pub(crate) fn is_blocked_remote_project_path_with_home(path: &Path, home: Option<&Path>) -> bool {
    fn fold_path(path: &Path) -> String {
        let mut s = path.to_string_lossy().to_ascii_lowercase();
        while s.len() > 1 && s.ends_with('/') {
            s.pop();
        }
        s
    }

    fn starts_with_folded(candidate: &str, prefix: &str) -> bool {
        if prefix == "/" {
            return candidate == "/";
        }
        let clean = prefix.trim_end_matches('/');
        candidate == clean
            || (candidate.starts_with(clean)
                && candidate.as_bytes().get(clean.len()) == Some(&b'/'))
    }

    fn is_single_candidate_blocked(
        candidate: &Path,
        homes: &[String],
        app_dirs: &[String],
    ) -> bool {
        let folded = fold_path(candidate);
        if folded == "/" {
            return true;
        }
        const BLOCKED_SYSTEM_PREFIXES: &[&str] = &[
            "/etc",
            "/private/etc",
            "/system",
            "/library",
            "/dev",
            "/bin",
            "/sbin",
            "/usr",
            "/cores",
        ];
        if BLOCKED_SYSTEM_PREFIXES
            .iter()
            .any(|prefix| starts_with_folded(&folded, prefix))
        {
            return true;
        }
        // Block /var and /private/var except macOS DARWIN_USER_TEMP_DIR (/var/folders).
        if (starts_with_folded(&folded, "/var") || starts_with_folded(&folded, "/private/var"))
            && !(starts_with_folded(&folded, "/var/folders")
                || starts_with_folded(&folded, "/private/var/folders"))
        {
            return true;
        }
        if app_dirs.iter().any(|dir| starts_with_folded(&folded, dir)) {
            return true;
        }
        const BLOCKED_HOME_SUBDIRS: &[&str] = &[
            ".ssh",
            ".gnupg",
            ".aws",
            ".kube",
            ".docker",
            ".config",
            ".local/share/keyrings",
            "library",
        ];
        for home_dir in homes {
            if folded == *home_dir {
                return true;
            }
            if BLOCKED_HOME_SUBDIRS.iter().any(|sub| {
                let target = format!("{home_dir}/{sub}");
                starts_with_folded(&folded, &target)
            }) {
                return true;
            }
        }
        false
    }

    let mut homes = Vec::new();
    if let Some(home_dir) = home {
        let f = fold_path(home_dir);
        if !f.is_empty() && f != "/" {
            homes.push(f);
        }
        if let Ok(canon_home) = fs::canonicalize(home_dir) {
            let fc = fold_path(&canon_home);
            if !fc.is_empty() && fc != "/" && !homes.contains(&fc) {
                homes.push(fc);
            }
        }
    }

    let mut app_dirs = Vec::new();
    for dir in [app_data_directory(), legacy_brand_data_directory()] {
        let fd = fold_path(&dir);
        if !fd.is_empty() && fd != "/" && !app_dirs.contains(&fd) {
            app_dirs.push(fd);
        }
        if let Ok(canon_dir) = fs::canonicalize(&dir) {
            let fcd = fold_path(&canon_dir);
            if !fcd.is_empty() && fcd != "/" && !app_dirs.contains(&fcd) {
                app_dirs.push(fcd);
            }
        }
    }

    if is_single_candidate_blocked(path, &homes, &app_dirs) {
        return true;
    }
    if let Ok(canon) = fs::canonicalize(path) {
        if is_single_candidate_blocked(&canon, &homes, &app_dirs) {
            return true;
        }
    }
    false
}
