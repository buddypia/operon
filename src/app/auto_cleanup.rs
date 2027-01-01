//! Automatic session cleanup (change 423, updated in 452 and 455): stopping and
//! removing unused archived sessions (and open sessions shown in the left
//! session list when `include_open_sessions` is enabled, `false` by default)
//! — idle or abandoned CLI agents, `NotStarted` sessions, closed-tab sessions,
//! and idle plain terminals — and pruning old ended session records (`Exited`,
//! `Cancelled`, `Failed`, `Lost`) while keeping open sessions (by default),
//! pinned, working, command-running, own-port-owning, dependent, and open
//! non-resumable custom sessions safe.

use crate::*;

fn default_idle_stop_hours() -> u64 {
    DEFAULT_AUTO_STOP_IDLE_HOURS
}

fn default_prune_ended_days() -> u64 {
    DEFAULT_AUTO_PRUNE_ENDED_DAYS
}

/// Persisted automatic cleanup policy, per-session end timestamps, and
/// per-session activity timestamps stored in `auto-cleanup.json` beside
/// `store-v2.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AutoCleanupState {
    #[serde(default = "default_idle_stop_hours")]
    pub(crate) idle_stop_hours: u64,
    #[serde(default = "default_prune_ended_days")]
    pub(crate) prune_ended_days: u64,
    #[serde(default)]
    pub(crate) policy_customized: bool,
    #[serde(default)]
    pub(crate) include_open_sessions: bool,
    #[serde(default)]
    pub(crate) ended_at: HashMap<Uuid, u64>,
    #[serde(default)]
    pub(crate) last_active_at: HashMap<Uuid, u64>,
}

impl Default for AutoCleanupState {
    fn default() -> Self {
        Self {
            idle_stop_hours: DEFAULT_AUTO_STOP_IDLE_HOURS,
            prune_ended_days: DEFAULT_AUTO_PRUNE_ENDED_DAYS,
            policy_customized: false,
            include_open_sessions: false,
            ended_at: HashMap::new(),
            last_active_at: HashMap::new(),
        }
    }
}

pub(crate) fn auto_cleanup_path(data_file: &Path) -> PathBuf {
    data_file
        .parent()
        .unwrap_or(Path::new("."))
        .join(AUTO_CLEANUP_FILE_NAME)
}

pub(crate) fn load_auto_cleanup_reporting(data_file: &Path) -> (AutoCleanupState, Option<PathBuf>) {
    let (state, aside) =
        read_sidecar_or_set_aside(&auto_cleanup_path(data_file), AUTO_CLEANUP_FILE_MAX_BYTES);
    let mut state: AutoCleanupState = state.unwrap_or_default();
    // Migrate uncustomized legacy defaults (24h / 7d) auto-written by change 423.
    if !state.policy_customized && state.idle_stop_hours == 24 && state.prune_ended_days == 7 {
        state.idle_stop_hours = DEFAULT_AUTO_STOP_IDLE_HOURS;
        state.prune_ended_days = DEFAULT_AUTO_PRUNE_ENDED_DAYS;
    }
    (state, aside)
}

pub(crate) fn save_auto_cleanup(data_file: &Path, state: &AutoCleanupState) -> Result<()> {
    let mut encoded = serde_json::to_vec(state)?;
    encoded.push(b'\n');
    write_file_atomically(&auto_cleanup_path(data_file), &encoded)?.accept_best_effort_dir_sync();
    Ok(())
}

pub(crate) fn is_session_ended_status(status: &SessionStatus) -> bool {
    matches!(
        status,
        SessionStatus::Exited
            | SessionStatus::Failed
            | SessionStatus::Cancelled
            | SessionStatus::Lost
    )
}

/// Best available timestamp for when an ended session finished: the recorded
/// end time when known, otherwise the latest of `launched_at`/`created_at` and
/// `meter.last_turn_at` for legacy records created before this sidecar existed.
pub(crate) fn session_ended_timestamp(
    session: &Session,
    recorded_ended_at: Option<u64>,
    meter_last_turn: Option<u64>,
) -> u64 {
    if let Some(at) = recorded_ended_at {
        return at;
    }
    let base = session.launched_at.unwrap_or(session.created_at);
    meter_last_turn.map_or(base, |turn| base.max(turn))
}

pub(crate) fn auto_stop_duration_label(hours: u64) -> String {
    if hours == 0 {
        tr("オフ").to_owned()
    } else if hours <= 24 || !hours.is_multiple_of(24) {
        tf!("{p0} 時間", p0 = hours)
    } else {
        tf!("{p0} 日", p0 = hours / 24)
    }
}

pub(crate) fn auto_prune_duration_label(days: u64) -> String {
    if days == 0 {
        tr("オフ").to_owned()
    } else {
        tf!("{p0} 日", p0 = days)
    }
}

impl OperonApp {
    pub(crate) fn apply_session_last_outputs(&mut self, last_outputs: &[(Uuid, u64)]) {
        for &(id, last_output) in last_outputs {
            if last_output > 0 {
                self.session_last_output.insert(id, last_output);
            }
        }
        let sessions = &self.store.sessions;
        self.session_last_output
            .retain(|id, _| sessions.iter().any(|session| session.id == *id));
    }

    pub(crate) fn is_session_archived(&self, session_id: Uuid) -> bool {
        self.workspace_seen_sessions.contains(&session_id) && !self.session_has_a_tab(session_id)
    }

    pub(crate) fn auto_idle_stop_running(&self) -> bool {
        self.background_tasks.contains(&BackgroundKey::AutoIdleStop)
    }

    pub(crate) fn record_session_ended_now(&mut self, session_id: Uuid, at: u64) {
        if let std::collections::hash_map::Entry::Vacant(entry) =
            self.auto_cleanup.ended_at.entry(session_id)
        {
            entry.insert(at);
            self.auto_cleanup_dirty = true;
        }
    }

    pub(crate) fn clear_session_ended_timestamp(&mut self, session_id: Uuid) {
        if self.auto_cleanup.ended_at.remove(&session_id).is_some() {
            self.auto_cleanup_dirty = true;
        }
    }

    pub(crate) fn record_session_activity(&mut self, session_id: Uuid, at: u64) {
        if at == 0 {
            return;
        }
        let should_update = match self.auto_cleanup.last_active_at.get(&session_id).copied() {
            None => true,
            Some(existing) => at >= existing.saturating_add(60),
        };
        if should_update {
            self.auto_cleanup.last_active_at.insert(session_id, at);
            self.auto_cleanup_dirty = true;
        }
    }

    pub(crate) fn clear_session_activity(&mut self, session_id: Uuid) {
        if self
            .auto_cleanup
            .last_active_at
            .remove(&session_id)
            .is_some()
        {
            self.auto_cleanup_dirty = true;
        }
    }

    pub(crate) fn sync_auto_cleanup_activity(&mut self, now_epoch: u64) {
        let sessions = &self.store.sessions;
        let before = self.auto_cleanup.last_active_at.len();
        self.auto_cleanup.last_active_at.retain(|id, _| {
            sessions
                .iter()
                .any(|session| session.id == *id && !is_session_ended_status(&session.status))
        });
        if self.auto_cleanup.last_active_at.len() != before {
            self.auto_cleanup_dirty = true;
        }
        struct ActiveSnapshot {
            id: Uuid,
            is_busy: bool,
            meter_turn: Option<u64>,
            output: Option<u64>,
            fallback: u64,
        }
        let active: Vec<ActiveSnapshot> = self
            .store
            .sessions
            .iter()
            .filter(|session| session.status == SessionStatus::Active)
            .map(|session| {
                let kind = self.session_status_kind_for(session);
                let is_plain =
                    kind == SessionStatusKind::AtPrompt || is_plain_terminal(&session.agent);
                let is_busy = matches!(
                    kind,
                    SessionStatusKind::Working | SessionStatusKind::RunningCommand
                );
                let meter_turn = (!is_plain)
                    .then(|| {
                        self.meter
                            .by_session
                            .get(&session.id)
                            .and_then(|meter| meter.last_turn_at)
                    })
                    .flatten()
                    .filter(|&at| at > 0);
                let output = self
                    .session_last_output
                    .get(&session.id)
                    .copied()
                    .filter(|&at| at > 0);
                let fallback = session.launched_at.unwrap_or(session.created_at);
                ActiveSnapshot {
                    id: session.id,
                    is_busy,
                    meter_turn,
                    output,
                    fallback,
                }
            })
            .collect();
        for ActiveSnapshot {
            id,
            is_busy,
            meter_turn,
            output,
            fallback,
        } in active
        {
            if is_busy {
                self.record_session_activity(id, now_epoch);
                continue;
            }
            match self.auto_cleanup.last_active_at.get(&id).copied() {
                None => {
                    let seed = meter_turn.or(output).unwrap_or(fallback);
                    if seed > 0 {
                        self.auto_cleanup.last_active_at.insert(id, seed);
                        self.auto_cleanup_dirty = true;
                    }
                }
                Some(recorded) => {
                    if let Some(turn) = meter_turn {
                        if turn > recorded {
                            self.auto_cleanup.last_active_at.insert(id, turn);
                            self.auto_cleanup_dirty = true;
                        }
                    }
                }
            }
        }
        self.save_auto_cleanup_if_dirty();
    }

    fn session_last_active_epoch(&self, session: &Session, is_plain: bool) -> Option<u64> {
        let recorded = self
            .auto_cleanup
            .last_active_at
            .get(&session.id)
            .copied()
            .filter(|&at| at > 0);
        let meter_turn = (!is_plain)
            .then(|| {
                self.meter
                    .by_session
                    .get(&session.id)
                    .and_then(|meter| meter.last_turn_at)
            })
            .flatten()
            .filter(|&at| at > 0);
        let output = self
            .session_last_output
            .get(&session.id)
            .copied()
            .filter(|&at| at > 0);
        let fallback = Some(session.launched_at.unwrap_or(session.created_at)).filter(|&at| at > 0);
        if is_plain {
            recorded.or(output).or(fallback)
        } else {
            match (recorded, meter_turn) {
                (Some(r), Some(t)) => Some(r.max(t)),
                (None, Some(t)) => Some(t),
                (Some(r), None) => Some(r),
                (None, None) => output.or(fallback),
            }
        }
    }

    fn session_owns_listening_port(&self, session: &Session) -> bool {
        self.session_ports(session).own.iter().any(|attributed| {
            match attributed
                .process
                .as_deref()
                .map(|process| &process.session_tag)
            {
                Some(SessionTag::Found(tmux_name)) => tmux_name == &session.tmux_name,
                Some(SessionTag::Absent) => false,
                Some(SessionTag::Unread) | None => true,
            }
        })
    }

    fn prune_sidecars_for_removed_sessions(&mut self, removed_ids: &HashSet<Uuid>) {
        if removed_ids.is_empty() {
            return;
        }
        let sessions_before = self.session_arrangement.sessions.len();
        let pinned_before = self.session_arrangement.pinned.len();
        self.session_arrangement
            .sessions
            .retain(|id| !removed_ids.contains(id));
        self.session_arrangement
            .pinned
            .retain(|id| !removed_ids.contains(id));
        if self.session_arrangement.sessions.len() != sessions_before
            || self.session_arrangement.pinned.len() != pinned_before
        {
            let _ = save_session_arrangement(&self.data_file, &self.session_arrangement);
        }
        let live: Vec<Uuid> = self.store.sessions.iter().map(|s| s.id).collect();
        let accounts_before = self.accounts.sessions.len();
        self.accounts.prune(&live);
        if self.accounts.sessions.len() != accounts_before {
            let _ = save_agent_accounts(&self.data_file, &self.accounts);
        }
    }

    pub(crate) fn save_auto_cleanup_if_dirty(&mut self) {
        if !self.auto_cleanup_dirty {
            return;
        }
        if save_auto_cleanup(&self.data_file, &self.auto_cleanup).is_ok() {
            self.auto_cleanup_dirty = false;
        }
    }

    pub(crate) fn sync_auto_cleanup_ended_timestamps(&mut self) {
        let sessions = &self.store.sessions;
        let before = self.auto_cleanup.ended_at.len();
        self.auto_cleanup.ended_at.retain(|id, _| {
            sessions
                .iter()
                .any(|session| session.id == *id && is_session_ended_status(&session.status))
        });
        if self.auto_cleanup.ended_at.len() != before {
            self.auto_cleanup_dirty = true;
        }
        self.save_auto_cleanup_if_dirty();
    }

    fn session_eligible_for_auto_idle_stop(&self, session: &Session) -> bool {
        session.status == SessionStatus::Active
            && (self.auto_cleanup.include_open_sessions || !self.session_is_open(session.id))
            && !self.setup_sessions.contains(&session.id)
            && !self.cancellation_pending(session.id)
            && !self
                .background_tasks
                .contains(&BackgroundKey::SessionStop(session.id))
            && !self.is_session_pinned(session.id)
            && queued_dependency_count(&self.store.sessions, session.id) == 0
            && !self.session_owns_listening_port(session)
    }

    /// Returns `(cli_ids, plain_terminal_targets)` eligible for automatic stop,
    /// each ordered longest-unused first.
    pub(crate) fn auto_idle_stop_candidates(
        &self,
        now_epoch: u64,
    ) -> (Vec<Uuid>, Vec<(Uuid, String)>) {
        if self.auto_cleanup.idle_stop_hours == 0
            || !self.tools.tmux
            || self.ports_scanned_at.is_none()
            || self.idle_stop_running()
            || self.auto_idle_stop_running()
        {
            return (Vec::new(), Vec::new());
        }
        let threshold = self.auto_cleanup.idle_stop_hours.saturating_mul(60 * 60);
        let mut cli_targets: Vec<(Uuid, u64)> = Vec::new();
        let mut plain_targets: Vec<(Uuid, String, u64)> = Vec::new();
        for session in &self.store.sessions {
            if !self.session_eligible_for_auto_idle_stop(session) {
                continue;
            }
            let kind = self.session_status_kind_for(session);
            // A terminal whose CLI has gone is a shell like any other: it ends
            // only once it is found to hold nothing else.
            let at_prompt = kind == SessionStatusKind::AtPrompt;
            if at_prompt || is_plain_terminal(&session.agent) {
                if !at_prompt && kind != SessionStatusKind::Running {
                    continue;
                }
                let Some(last) = self.session_last_active_epoch(session, true) else {
                    continue;
                };
                if now_epoch.saturating_sub(last) >= threshold {
                    plain_targets.push((session.id, session.tmux_name.clone(), last));
                }
            } else {
                if !matches!(
                    kind,
                    SessionStatusKind::Idle
                        | SessionStatusKind::NotStarted
                        | SessionStatusKind::Waiting
                        | SessionStatusKind::Running
                ) {
                    continue;
                }
                let resumable_or_disposable = cli_provider_for_agent(&session.agent).is_some()
                    || session.native_session_id.is_some()
                    || kind == SessionStatusKind::NotStarted
                    || self.is_session_archived(session.id);
                if !resumable_or_disposable {
                    continue;
                }
                let Some(last) = self.session_last_active_epoch(session, false) else {
                    continue;
                };
                if now_epoch.saturating_sub(last) >= threshold {
                    cli_targets.push((session.id, last));
                }
            }
        }
        cli_targets.sort_by_key(|(id, last)| (*last, *id));
        plain_targets.sort_by_key(|(id, _, last)| (*last, *id));
        (
            cli_targets.into_iter().map(|(id, _)| id).collect(),
            plain_targets
                .into_iter()
                .map(|(id, tmux_name, _)| (id, tmux_name))
                .collect(),
        )
    }

    pub(crate) fn start_auto_idle_stop(&mut self, ids: Vec<Uuid>) -> usize {
        if self.idle_stop_running() || self.auto_idle_stop_running() {
            return 0;
        }
        let stops: Vec<(Uuid, String)> = ids
            .into_iter()
            .filter_map(|id| {
                let session = self.store.sessions.iter().find(|s| s.id == id)?;
                self.session_eligible_for_auto_idle_stop(session)
                    .then(|| (id, session.tmux_name.clone()))
            })
            .collect();
        if stops.is_empty() {
            return 0;
        }
        let previous_store = self.store.clone();
        for (id, _) in &stops {
            if !self.cancellation_pending(*id) {
                self.store.pending_cancellations.push(*id);
            }
        }
        if !self.persist_cancellation_intent_copies(previous_store) {
            return 0;
        }
        let count = stops.len();
        self.spawn_background(BackgroundKey::AutoIdleStop, move || {
            BackgroundResult::AutoIdleSessionsStopped(
                stops
                    .into_iter()
                    .map(|(id, tmux_name)| (id, close_tmux_session_confirming_gone(&tmux_name)))
                    .collect(),
            )
        });
        count
    }

    pub(crate) fn finish_auto_idle_terminal_probe(&mut self, idle_ids: Vec<Uuid>, now_epoch: u64) {
        let (_, plain_candidates) = self.auto_idle_stop_candidates(now_epoch);
        let verified: Vec<Uuid> = idle_ids
            .into_iter()
            .filter(|id| plain_candidates.iter().any(|(cand, _)| cand == id))
            .collect();
        if !verified.is_empty() {
            self.start_auto_idle_stop(verified);
        }
    }

    pub(crate) fn finish_auto_idle_stop(&mut self, results: Vec<(Uuid, UiResult<()>)>) {
        let mut settled = 0;
        let mut stopped = Vec::new();
        let mut failure = None;
        for (id, result) in results {
            if !self.cancellation_pending(id) {
                settled += 1;
                continue;
            }
            match result {
                Ok(()) => stopped.push(id),
                Err(error) => failure = Some(error),
            }
        }
        self.store
            .pending_cancellations
            .retain(|pending| !stopped.contains(pending));
        let ended_at = now();
        let mut removed_ids = HashSet::new();
        let mut kept_stopped = Vec::new();
        for &id in &stopped {
            if queued_dependency_count(&self.store.sessions, id) == 0 {
                removed_ids.insert(id);
            } else {
                kept_stopped.push(id);
            }
        }
        self.store
            .sessions
            .retain(|session| !removed_ids.contains(&session.id));
        for session in &mut self.store.sessions {
            if kept_stopped.contains(&session.id) {
                session.status = SessionStatus::Cancelled;
            }
        }
        for &id in &kept_stopped {
            self.record_session_ended_now(id, ended_at);
        }
        let total = stopped.len() + settled;
        if total > 0 {
            self.persist_external_transition(
                &tf!(
                    "使っていないセッション {p0} 件を自動終了して削除しました。会話のあるセッションは履歴から再開できます。",
                    p0 = total
                ),
                tr("tmux セッションは停止されました"),
            );
        }
        if let Some(error) = failure {
            self.notice_failed(tf!(
                "一部のセッションが停止したか確認できませんでした: {error}。保存済みの停止指示は保留のままです。もう一度「停止」を実行してください。",
                error = error
            ));
        }
        for &id in &removed_ids {
            self.cleanup_removed_session_state(id);
        }
        self.prune_sidecars_for_removed_sessions(&removed_ids);
        for id in kept_stopped {
            if self.remove_after_close.remove(&id) {
                self.remove_session_record(id);
            } else {
                self.clear_cancelled_unread_and_close_tab(id);
            }
        }
        self.save_auto_cleanup_if_dirty();
    }

    pub(crate) fn expired_ended_session_ids(&self, now_epoch: u64) -> Vec<(Uuid, String)> {
        if self.auto_cleanup.prune_ended_days == 0 {
            return Vec::new();
        }
        let threshold = self
            .auto_cleanup
            .prune_ended_days
            .saturating_mul(24 * 60 * 60);
        self.store
            .sessions
            .iter()
            .filter(|session| {
                if !is_session_ended_status(&session.status)
                    || self.cancellation_pending(session.id)
                    || self.is_session_pinned(session.id)
                    || self.selected_session == Some(session.id)
                    || self.relaunch_candidates.contains(&session.id)
                    || self.exited_tabs_on_load.contains(&session.id)
                    || self.lost_tabs_on_load.contains(&session.id)
                    || self.scheduled_auto_restore.contains_key(&session.id)
                    || self
                        .background_tasks
                        .contains(&BackgroundKey::TerminalClose(session.id))
                    || self
                        .background_tasks
                        .contains(&BackgroundKey::SessionStop(session.id))
                    || self
                        .background_tasks
                        .contains(&BackgroundKey::SessionStart(session.id))
                    || self
                        .background_tasks
                        .contains(&BackgroundKey::EmptySessionStart(session.id))
                    || queued_dependency_count(&self.store.sessions, session.id) > 0
                {
                    return false;
                }
                let meter_last_turn = self
                    .meter
                    .by_session
                    .get(&session.id)
                    .and_then(|meter| meter.last_turn_at);
                let ended = session_ended_timestamp(
                    session,
                    self.auto_cleanup.ended_at.get(&session.id).copied(),
                    meter_last_turn,
                );
                ended > 0 && now_epoch.saturating_sub(ended) >= threshold
            })
            .map(|session| (session.id, session.tmux_name.clone()))
            .collect()
    }

    pub(crate) fn prune_expired_ended_sessions(&mut self, now_epoch: u64) -> usize {
        let expired = self.expired_ended_session_ids(now_epoch);
        if expired.is_empty() {
            return 0;
        }
        let removed_ids: HashSet<Uuid> = expired.iter().map(|(id, _)| *id).collect();
        let previous_store = self.store.clone();
        self.store
            .sessions
            .retain(|session| !removed_ids.contains(&session.id));
        if !self.persist() {
            self.store = previous_store;
            return 0;
        }
        let count = expired.len();
        for &(id, _) in &expired {
            self.cleanup_removed_session_state(id);
        }
        self.prune_sidecars_for_removed_sessions(&removed_ids);
        self.save_auto_cleanup_if_dirty();
        if self.tools.tmux
            && !self
                .background_tasks
                .contains(&BackgroundKey::PrunedTerminalCleanup)
        {
            let tmux_names: Vec<String> = expired.into_iter().map(|(_, name)| name).collect();
            self.spawn_background(BackgroundKey::PrunedTerminalCleanup, move || {
                for name in tmux_names {
                    if tmux_observation(&name).state == TmuxState::Dead {
                        let _ = close_tmux_session_confirming_gone(&name);
                    }
                }
                BackgroundResult::PrunedTerminalsCleaned
            });
        }
        if self.notice.is_none() {
            self.notice_briefly(tf!(
                "終了済みの古いセッション {p0} 件を自動整理しました。",
                p0 = count
            ));
        }
        count
    }

    pub(crate) fn run_auto_cleanup_at(&mut self, now_epoch: u64) {
        self.sync_auto_cleanup_ended_timestamps();
        self.sync_auto_cleanup_activity(now_epoch);
        let _ = self.prune_expired_ended_sessions(now_epoch);
        let (cli_targets, plain_targets) = self.auto_idle_stop_candidates(now_epoch);
        if !cli_targets.is_empty() {
            let _ = self.start_auto_idle_stop(cli_targets);
        }
        if !plain_targets.is_empty()
            && !self
                .background_tasks
                .contains(&BackgroundKey::AutoIdleTerminalProbe)
        {
            self.spawn_background(BackgroundKey::AutoIdleTerminalProbe, move || {
                let idle_ids = plain_targets
                    .into_iter()
                    .filter_map(|(id, name)| {
                        tmux_terminal_is_idle_for_auto_cleanup(&name).then_some(id)
                    })
                    .collect();
                BackgroundResult::AutoIdleTerminalsProbed(idle_ids)
            });
        }
    }

    pub(crate) fn tick_auto_cleanup(&mut self, now_instant: Instant, now_epoch: u64) {
        if now_instant.saturating_duration_since(self.last_auto_cleanup_check)
            < AUTO_CLEANUP_CHECK_INTERVAL
        {
            return;
        }
        self.last_auto_cleanup_check = now_instant;
        self.run_auto_cleanup_at(now_epoch);
    }

    pub(crate) fn set_auto_cleanup_policy(
        &mut self,
        idle_stop_hours: u64,
        prune_ended_days: u64,
        include_open_sessions: bool,
    ) -> bool {
        let previous = (
            self.auto_cleanup.idle_stop_hours,
            self.auto_cleanup.prune_ended_days,
            self.auto_cleanup.policy_customized,
            self.auto_cleanup.include_open_sessions,
        );
        self.auto_cleanup.idle_stop_hours = idle_stop_hours;
        self.auto_cleanup.prune_ended_days = prune_ended_days;
        self.auto_cleanup.policy_customized = true;
        self.auto_cleanup.include_open_sessions = include_open_sessions;
        match save_auto_cleanup(&self.data_file, &self.auto_cleanup) {
            Ok(()) => {
                self.auto_cleanup_dirty = false;
                true
            }
            Err(error) => {
                self.auto_cleanup.idle_stop_hours = previous.0;
                self.auto_cleanup.prune_ended_days = previous.1;
                self.auto_cleanup.policy_customized = previous.2;
                self.auto_cleanup.include_open_sessions = previous.3;
                self.notice_failed(tf!(
                    "データを保存できませんでした。直前の変更は適用されていません: {error}",
                    error = error
                ));
                false
            }
        }
    }
}
