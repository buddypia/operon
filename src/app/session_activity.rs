//! What each session is doing, settled from what can say so: its CLI's hooks,
//! its screen, and the process its terminal has in front (change 433).

use crate::*;

impl OperonApp {
    /// The activity a row draws: what the hooks reported while that is fresh,
    /// otherwise what the screen settled on.
    pub(crate) fn session_activity_for(&self, session_id: Uuid) -> Option<AgentActivity> {
        self.fresh_hook_status(session_id)
            .map(|status| status.activity)
            .or_else(|| {
                self.session_activity
                    .get(&session_id)
                    .and_then(|tracker| tracker.settled)
            })
    }

    /// What a terminal has in front when that is not an agent. A script's
    /// terminal has the script, whatever the script is running just now.
    pub(crate) fn terminal_front_for(&self, session: &Session) -> Option<TerminalFront> {
        if session.agent == RUN_SCRIPT_AGENT || self.setup_sessions.contains(&session.id) {
            return Some(TerminalFront::Command);
        }
        self.pane_facts.get(&session.id)?.front
    }

    /// Where what is sent to a session's agent goes, as tmux takes it: the pane
    /// the agent is in, or that of a session with only one.
    pub(crate) fn agent_target(&self, session: &Session) -> String {
        match self.pane_facts.get(&session.id).map(|facts| &facts.pane) {
            Some(Some(pane)) => pane_target(&session.tmux_name, pane),
            _ => session.tmux_name.clone(),
        }
    }

    /// Drops everything known about what a session's CLI is doing, for that CLI
    /// is not there any more. What reopens its conversation stays.
    pub(crate) fn forget_cli_state(&mut self, session_id: Uuid) {
        self.hook_status.remove(&session_id);
        self.session_activity.remove(&session_id);
        self.awaiting_first_request.remove(&session_id);
        self.hang_trackers.remove(&session_id);
    }

    /// Takes in what each session's panes were running when a poll looked. A
    /// terminal with a shell or a command in front has no agent, whatever the
    /// one that was there last reported.
    pub(crate) fn apply_pane_readings(&mut self, panes: Vec<(Uuid, PaneReading)>) {
        for (id, reading) in panes {
            let facts = self.pane_facts.entry(id).or_default();
            if facts.launched.is_some_and(|launched| reading.at < launched) {
                continue;
            }
            facts.pids = reading.pids;
            facts.pane = reading.pane;
            // No answer about the processes is no news of them.
            let Some(front) = reading.front else {
                continue;
            };
            facts.cli = reading.cli;
            let heard_since = self
                .hook_status
                .get(&id)
                .is_some_and(|status| status.received_at > reading.at);
            if heard_since {
                continue;
            }
            if front == TerminalFront::Cli {
                facts.front = None;
                continue;
            }
            facts.front = Some(front);
            facts.owner = None;
            self.forget_cli_state(id);
        }
    }

    /// Keep the quote each session row draws in step with what its terminal is
    /// showing.
    ///
    /// A screen with nothing quotable on it leaves the previous quote alone.
    /// Mid-turn output routinely fills a pane edge to edge, and a row that
    /// blanked every time an agent ran `ls` would be flickering rather than
    /// reporting. The cost is bounded and visible: after a conversation is
    /// cleared, the row keeps quoting the exchange before it until the next one
    /// arrives. A session that stops being polled loses its quote outright.
    pub(crate) fn apply_session_previews(&mut self, previews: Vec<(Uuid, ConversationPreview)>) {
        self.session_previews
            .retain(|id, _| previews.iter().any(|(polled, _)| polled == id));
        for (id, preview) in previews {
            if !preview.is_empty() {
                self.session_previews.insert(id, preview);
            }
        }
    }

    /// Turn each polled screen into the notification its change deserves.
    ///
    /// Trackers live only in memory: after a restart the first reading is a
    /// baseline, so restarting Operon beside an idle session cannot claim
    /// that session just finished something.
    pub(crate) fn apply_session_activities(&mut self, activities: Vec<(Uuid, ScreenState)>) {
        self.settle_stray_turns(&activities, Instant::now());
        // Trackers are folded in either way — they are what the session list
        // reads — but only an enabled notification setting may leave the app.
        let notifications_enabled = self.store.notifications_enabled;
        for (session, body) in self.session_activity_notifications(activities) {
            if notifications_enabled {
                self.send_notification(session, body);
            }
        }
    }

    pub(crate) fn session_activity_notifications(
        &mut self,
        activities: Vec<(Uuid, ScreenState)>,
    ) -> Vec<(Uuid, String)> {
        self.session_activity
            .retain(|id, _| activities.iter().any(|(polled, _)| polled == id));
        // A report nothing has borne out for half an hour stops speaking for
        // the session. Dropping it here, rather than letting it age forward,
        // is what lets the screen take the question back. After a turn the
        // tracker goes with it, which makes the next screen a baseline, so the
        // handover cannot announce a turn that ended while nobody was looking.
        let now = Instant::now();
        let stale: Vec<(Uuid, AgentActivity)> = self
            .hook_status
            .iter()
            .filter(|(_, status)| !hook_status_is_fresh(status, now))
            .map(|(id, status)| (*id, status.activity))
            .collect();
        for (id, activity) in stale {
            self.hook_status.remove(&id);
            if activity == AgentActivity::Working {
                self.session_activity.remove(&id);
            }
        }
        let mut bodies = Vec::new();
        for (id, screen) in activities {
            let Some(session) = self.store.sessions.iter().find(|session| session.id == id) else {
                continue;
            };
            // While the CLI reports for itself, the screen only corrects what
            // the reports left wrong: on its own it would settle two polls
            // late and announce the same turn again.
            let (settled, notice) = if let Some(status) = self.hook_status.get_mut(&id) {
                let notice = correct_hook_status(status, &session.agent, screen, now);
                let settled = Some(status.activity);
                let tracker = ActivityTracker {
                    settled,
                    candidate: None,
                };
                self.session_activity.insert(id, tracker);
                (settled, notice)
            } else {
                let tracker = self.session_activity.entry(id).or_default();
                let notice = observe_screen(tracker, &session.agent, screen);
                (tracker.settled, notice)
            };
            if settled == Some(AgentActivity::Working) {
                self.awaiting_first_request.remove(&id);
            }
            let Some(notice) = notice else {
                continue;
            };
            let body =
                activity_notification_body(notice, &self.shown_title(session), &session.agent);
            self.note_session_activity_change(id);
            bodies.push((id, body));
        }
        bodies
    }

    /// The identity the next launch of this session carries into its pane:
    /// which session it is and which Operon started it, and only while the
    /// status hooks are on, the token and the address its events go to. `None`
    /// for a session that is not there.
    pub(crate) fn mint_hook_environment(&mut self, session_id: Uuid) -> Option<HookEnvironment> {
        // Every launch passes here, hooks on or off. A new process is a new
        // turn's worth of evidence: whatever the previous one last said, and
        // whatever it was running, is no longer about this one.
        self.forget_cli_state(session_id);
        self.pane_facts.insert(
            session_id,
            PaneFacts {
                launched: Some(Instant::now()),
                ..PaneFacts::default()
            },
        );
        let session = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)?;
        let mut launch_token = String::new();
        if self.hooks_enabled {
            launch_token = Uuid::new_v4().simple().to_string();
            self.hook_launch_tokens
                .insert(session_id, launch_token.clone());
        }
        Some(HookEnvironment {
            session: session.tmux_name.clone(),
            reports: self.hooks_enabled,
            launch_token,
            endpoint: hook_endpoint_path(&self.data_file),
            socket: hook_socket_path(&self.data_file),
            // Launch time, not the draw path: the SessionStart hook asks this
            // executable for the project's knowledge brief (change 258).
            executable: std::env::current_exe().ok(),
        })
    }

    pub(crate) fn drain_hook_events(&mut self) {
        let events: Vec<HookEvent> = match &self.hook_events {
            Some(receiver) => receiver.try_iter().collect(),
            None => return,
        };
        for event in events {
            self.apply_hook_event(event);
        }
    }

    pub(crate) fn apply_hook_event(&mut self, event: HookEvent) {
        // A usage reading is about the account, not about a pane: it is not an
        // agent state and never reaches the state machine. It also arrives from
        // a script whose only job is to forward what the CLI already said, so
        // it is not gated on a launch token — a pane that outlived this process
        // still knows the true numbers.
        if event.event == STATUSLINE_EVENT {
            self.record_statusline_limits(&event);
            let session_id = self
                .store
                .sessions
                .iter()
                .find(|session| session.tmux_name == event.session)
                .map(|session| session.id);
            if let Some(session_id) = session_id {
                if let Some(cwd) = payload_string(&event.payload, &["cwd"])
                    .or_else(|| event.cwd.clone())
                    .filter(|cwd| !cwd.is_empty())
                {
                    self.update_pane_cwd(session_id, PathBuf::from(cwd));
                }
                if let Some(hint) = extract_hook_workspace_hint(&event) {
                    if let Some(cwd) = hint.cwd.clone() {
                        self.update_pane_cwd(session_id, cwd);
                    }
                    self.request_session_workspace_sync(session_id, hint);
                }
            }
            return;
        }
        if from_cli_server(&event) {
            self.route_server_event(event);
            return;
        }
        let Some(session) = self
            .store
            .sessions
            .iter()
            .find(|session| session.tmux_name == event.session)
        else {
            return;
        };
        let session_id = session.id;
        // A token this process minted and does not recognise belongs to a
        // process that has since been replaced. No token recorded at all means
        // the pane outlived the Operon that launched it, and its word is the
        // best evidence there is.
        if self
            .hook_launch_tokens
            .get(&session_id)
            .is_some_and(|token| *token != event.launch_token)
        {
            return;
        }
        // The token says which launch, and a CLI started by that launch's CLI
        // carries it too.
        let facts = self.pane_facts.entry(session_id).or_default();
        if !self.setup_sessions.contains(&session_id) && speaks_for_pane(&event, session, facts) {
            self.take_hook_event(session_id, event);
        }
    }

    /// Gives an event of a CLI's server to the session that shows the
    /// conversation it is about, whichever pane the server was started from. A
    /// conversation nobody is known to show waits for a screen to show it.
    fn route_server_event(&mut self, event: HookEvent) {
        let Some(conversation) = hook_conversation(&event.payload) else {
            return;
        };
        let sessions = self.server_sessions_for(&event);
        let heard = |id: &&Uuid| {
            let facts = self.pane_facts.get(*id);
            let owner = facts.and_then(|facts| facts.owner.as_ref());
            owner.is_some_and(|owner| owner.conversation.as_ref() == Some(&conversation))
        };
        let known: Vec<Uuid> = sessions.iter().filter(heard).copied().collect();
        // What was written down for a session is taken at its word only where no
        // other could be meant: an earlier version wrote every pane's
        // conversation down for the one that had started the server.
        let may_show = |id: &Uuid| {
            let session = self.store.sessions.iter().find(|session| session.id == *id);
            let recorded = session.and_then(|session| session.native_session_id.as_ref());
            recorded.is_none_or(|recorded| *recorded == conversation)
        };
        // A server started outside Operon names no session, and tells of the
        // conversations the person has outside it as well.
        let outside = event.session.is_empty();
        let shows = match (&known[..], &sessions[..]) {
            ([id], _) => Some(*id),
            ([], [id]) if !outside && may_show(id) => Some(*id),
            _ => None,
        };
        if let Some(id) = shows {
            self.stray_turns.remove(&conversation);
            self.take_hook_event(id, event);
            return;
        }
        if is_child_event(&event.payload) {
            return;
        }
        let heard_at = Instant::now();
        if event.event == "Stop" {
            self.stray_turns.remove(&conversation);
        } else if let Some(turn) = self.stray_turns.get_mut(&conversation) {
            turn.latest = Some(event);
            turn.heard_at = heard_at;
        } else if event.event == "UserPromptSubmit" {
            let busy = sessions
                .into_iter()
                .filter(|id| self.session_activity_for(*id) == Some(AgentActivity::Working))
                .collect();
            let turn = StrayTurn {
                prompt: event,
                latest: None,
                heard_at,
                busy,
                shown_by: None,
            };
            self.stray_turns.insert(conversation, turn);
        }
    }

    /// The sessions with that CLI on screen that could be showing the
    /// conversation an event is about: the ones it was written down for, and the
    /// ones in its folder.
    fn server_sessions_for(&self, event: &HookEvent) -> Vec<Uuid> {
        type CanonCache = HashMap<PathBuf, (Instant, Option<PathBuf>)>;
        static CANON_CACHE: std::sync::LazyLock<std::sync::Mutex<CanonCache>> =
            std::sync::LazyLock::new(|| std::sync::Mutex::new(HashMap::new()));
        let canonical_cached = |path: &Path| -> Option<PathBuf> {
            let now = Instant::now();
            if let Ok(guard) = CANON_CACHE.lock() {
                if let Some((at, cached)) = guard.get(path) {
                    if now.duration_since(*at) < Duration::from_secs(10) {
                        return cached.clone();
                    }
                }
            }
            let resolved = fs::canonicalize(path).ok();
            if let Ok(mut guard) = CANON_CACHE.lock() {
                if guard.len() >= 256 && !guard.contains_key(path) {
                    guard.clear();
                }
                guard.insert(path.to_path_buf(), (now, resolved.clone()));
            }
            resolved
        };
        let conversation = hook_conversation(&event.payload);
        let folder = payload_string(&event.payload, &["cwd"])
            .or_else(|| event.cwd.clone())
            .and_then(|folder| canonical_cached(Path::new(&folder)));
        // One with a folder of its own does not run in its project's.
        let runs_there = |session: &Session| {
            let own = [&session.native_session_cwd, &session.worktree_path];
            let mut folders: Vec<PathBuf> = own.into_iter().flatten().cloned().collect();
            if folders.is_empty() {
                folders = self.session_recovery_workspaces(session);
            }
            let is_there = |path: &PathBuf| canonical_cached(path) == folder;
            folder.is_some() && folders.iter().any(is_there)
        };
        let is_meant = |session: &&Session| {
            session.status == SessionStatus::Active
                && session.agent == event.source.agent()
                && self.terminal_front_for(session).is_none()
                && (session.native_session_id == conversation || runs_there(session))
        };
        let sessions = self.store.sessions.iter().filter(is_meant);
        sessions.map(|session| session.id).collect()
    }

    /// Whether the last request on a session's screen is the prompt an event
    /// tells of. A screen breaks a line where its column runs out, and only the
    /// first paragraph of a long one is read off it.
    fn shows_prompt(&self, id: Uuid, event: &HookEvent) -> bool {
        let letters = |text: &str| text.split_whitespace().collect::<String>();
        let preview = self.session_previews.get(&id);
        let shown = preview.and_then(|preview| preview.request.as_deref());
        let (Some(shown), Some(prompt)) = (shown, hook_prompt(&event.payload)) else {
            return false;
        };
        let in_part = shown.ends_with('…') || prompt.trim().contains('\n');
        let shown = letters(shown.trim_end_matches('…'));
        let prompt = letters(prompt);
        !shown.is_empty() && (shown == prompt || in_part && prompt.starts_with(&shown))
    }

    /// Gives each stray turn to the session whose screen went to work after it
    /// began: at once where the screen shows its prompt and no other's does, or
    /// when it has been the only one for `ACTIVITY_CONFIRMATIONS` polls. Two that
    /// begin together in one folder with one prompt cannot be told apart, and
    /// are left to their screens.
    pub(crate) fn settle_stray_turns(&mut self, screens: &[(Uuid, ScreenState)], now: Instant) {
        if self.stray_turns.is_empty() {
            return;
        }
        let kept = Duration::from_secs(STRAY_TURN_SECONDS);
        self.stray_turns
            .retain(|_, turn| now.saturating_duration_since(turn.heard_at) < kept);
        // At work on something that no hook has spoken of.
        let at_work = |id: &Uuid| {
            let shown = screens.iter().any(|(polled, screen)| {
                polled == id && matches!(screen, ScreenState::Working | ScreenState::Asking)
            });
            let told = self.hook_status.get(id).is_some_and(|status| {
                status.activity != AgentActivity::Idle && status.end == TurnEnd::Stop
            });
            shown && !told
        };
        let mut found: Vec<(String, Option<Uuid>, bool)> = Vec::new();
        for (conversation, turn) in &self.stray_turns {
            let mut working = self.server_sessions_for(&turn.prompt);
            working.retain(|id| !turn.busy.contains(id) && at_work(id));
            let mut asked = working.clone();
            asked.retain(|id| self.shows_prompt(*id, &turn.prompt));
            let outside = turn.prompt.session.is_empty();
            let only = match (&asked[..], &working[..]) {
                ([id], _) => Some(*id),
                ([], [id]) if !outside => Some(*id),
                _ => None,
            };
            found.push((conversation.clone(), only, asked.len() == 1));
        }
        for (conversation, only, asked) in &found {
            // A turn that is only the last one left does not stand in the way of
            // the one whose prompt is there to read.
            let rival = |(_, id, by_prompt): &&(String, Option<Uuid>, bool)| {
                id == only && by_prompt >= asked
            };
            let rivals = found.iter().filter(rival).count();
            let Some(turn) = self.stray_turns.get_mut(conversation) else {
                continue;
            };
            let Some(id) = only.filter(|_| rivals == 1) else {
                turn.shown_by = None;
                continue;
            };
            let polls = match turn.shown_by {
                Some((shown, polls)) if shown == id => polls.saturating_add(1),
                _ => 1,
            };
            turn.shown_by = Some((id, polls));
            if polls < ACTIVITY_CONFIRMATIONS && !asked {
                continue;
            }
            if let Some(turn) = self.stray_turns.remove(conversation) {
                self.take_hook_event(id, turn.prompt);
                if let Some(latest) = turn.latest {
                    self.take_hook_event(id, latest);
                }
            }
        }
    }

    /// Update the live working directory recorded for `session_id` and
    /// invalidate cached negative path misses whenever it moves.
    pub(crate) fn update_pane_cwd(&mut self, session_id: Uuid, cwd: PathBuf) {
        if cwd.as_os_str().is_empty() {
            return;
        }
        let facts = self.pane_facts.entry(session_id).or_default();
        if facts.cwd.as_deref() == Some(cwd.as_path()) {
            return;
        }
        facts.cwd = Some(cwd);
        self.invalidate_terminal_path_misses_for(session_id);
    }

    /// Folds one event of a session's own CLI into what is known of it.
    fn take_hook_event(&mut self, session_id: Uuid, event: HookEvent) {
        let child = is_child_event(&event.payload);
        let facts = self.pane_facts.entry(session_id).or_default();
        if !child && facts.heard(&event) {
            self.forget_cli_state(session_id);
        }
        if !child {
            if let Some(cwd) = payload_string(&event.payload, &["cwd"])
                .or_else(|| event.cwd.clone())
                .filter(|cwd| !cwd.is_empty())
            {
                self.update_pane_cwd(session_id, PathBuf::from(cwd));
            }
        }
        let repeated = is_repeated_event(&event);
        if repeated {
            let said = normalise_hook_event(&event).map(|reading| reading.activity);
            let standing = self.hook_status.get_mut(&session_id);
            if let Some(status) = standing.filter(|status| Some(status.activity) == said) {
                status.received_at = Instant::now();
                return;
            }
        }
        if !child {
            let workspace_hint = extract_hook_workspace_hint(&event);
            if event.event == "CwdChanged" {
                if let Some(hint) = workspace_hint {
                    self.request_session_workspace_sync(session_id, hint);
                }
                return;
            }
            if let Some(hint) = workspace_hint {
                if event.event == "Stop" {
                    self.meter_jobs.recheck_workspace(session_id);
                    self.last_plan_poll = None;
                }
                self.request_session_workspace_sync(session_id, hint);
            } else if event.event == "Stop" {
                self.last_plan_poll = None;
            }
        }
        let Some(reading) = normalise_hook_event(&event) else {
            return;
        };
        if !child {
            self.adopt_native_identity(session_id, &reading);
        }

        // Record user prompt turns for session timeline navigation
        if reading.turn_started {
            if let Some(prompt) = hook_prompt(&event.payload) {
                self.record_prompt_turn(session_id, prompt.to_string());
            }
        } else if reading.activity == AgentActivity::Idle {
            self.mark_prompt_turn_completed(session_id);
        }
        let now = Instant::now();
        // The first event after a restart, or after the hooks went quiet,
        // follows on from what the screen had settled.
        let previous = self.hook_status.get(&session_id).cloned().or_else(|| {
            let settled = self.session_activity.get(&session_id)?.settled?;
            Some(HookStatus::of(settled, now))
        });
        // What a subagent does says nothing of a turn never heard of, unless it
        // is a question.
        if child && previous.is_none() && reading.activity != AgentActivity::AwaitingInput {
            return;
        }
        let mark_activity = !child
            && (reading.turn_started
                || reading.activity == AgentActivity::Working
                || event.event == "Stop");
        let (status, notice) = apply_hook_reading(previous.as_ref(), reading, now);
        if mark_activity {
            self.record_session_activity(session_id, crate::now());
        }
        // Read off the state the reading left, not the reading: a late tool
        // post from the turn before a `/clear` is turned away (change 301) and
        // must not end the wait for a first request either.
        if status.new_conversation {
            self.awaiting_first_request.insert(session_id);
        } else {
            self.awaiting_first_request.remove(&session_id);
        }
        self.session_activity.insert(
            session_id,
            ActivityTracker {
                settled: Some(status.activity),
                candidate: None,
            },
        );
        self.hook_status.insert(session_id, status);
        // Heard late, after a restart: the person has been told, or was there.
        let Some(notice) = notice.filter(|_| !repeated) else {
            return;
        };
        // The mark is not the notification: it is what is left when the
        // notification was missed, so it does not ask whether notifications
        // are on.
        self.note_session_activity_change(session_id);
        if !self.store.notifications_enabled {
            return;
        }
        let Some(session) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
        else {
            return;
        };
        let body = activity_notification_body(notice, &self.shown_title(session), &session.agent);
        self.send_notification(session_id, body);
    }

    /// The conversation the CLI says this terminal is on.
    ///
    /// Worth writing down the moment it arrives: the alternative this replaces
    /// matches a transcript's timestamp against the launch and refuses a tie,
    /// and Claude rotates the id on `/clear` without the file names saying so.
    pub(crate) fn adopt_native_identity(&mut self, session_id: Uuid, reading: &HookReading) {
        let Some(native_id) = reading.session_id.clone() else {
            return;
        };
        if !is_safe_cli_session_id(&native_id) {
            return;
        }
        let path = reading.transcript_path.as_ref().map(PathBuf::from);
        let hook_cwd = reading
            .cwd
            .clone()
            .filter(|cwd| !cwd.as_os_str().is_empty());
        if let Some(cwd) = hook_cwd.as_ref() {
            self.update_pane_cwd(session_id, cwd.clone());
        }
        // Asked before the store is cloned: every hook event repeats the reading.
        let Some(index) = self.store.sessions.iter().position(|session| {
            // The kind changes even when the reported ID is the one already
            // recorded (change 270).
            let kind_changed =
                session.agent != reading.source.agent() && terminal_provenance(session).is_some();
            let id_changed = session.native_session_id.as_deref() != Some(native_id.as_str());
            let path_changed = path.is_some() && session.native_session_path != path;
            let cwd_changed = hook_cwd.is_some()
                && (session.native_session_cwd.is_none() || id_changed || kind_changed)
                && session.native_session_cwd != hook_cwd;
            session.id == session_id && (kind_changed || id_changed || path_changed || cwd_changed)
        }) else {
            return;
        };
        let previous_store = self.store.clone();
        let session = &mut self.store.sessions[index];
        let kind_changed =
            session.agent != reading.source.agent() && terminal_provenance(session).is_some();
        let id_changed = session.native_session_id.as_deref() != Some(native_id.as_str());
        take_cli_kind(session, reading.source);
        if kind_changed && session.launched_at.is_none() {
            session.launched_at = Some(now());
        }
        session.native_session_id = Some(native_id);
        if path.is_some() {
            session.native_session_path = path;
        }
        if hook_cwd.is_some()
            && (session.native_session_cwd.is_none() || id_changed || kind_changed)
        {
            session.native_session_cwd = hook_cwd;
        }
        if !self.persist() {
            self.store = previous_store;
        } else {
            self.sync_prompt_turns_from_sources(session_id);
        }
    }
}
