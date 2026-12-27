//! What a relaunch puts back (change 270): the workspace's tabs, splits, and
//! front tabs, kept in `workspace-layout.json` beside the store; the sessions
//! that were running at the last quit and whose terminals are gone, started
//! again in place; and the kind a terminal takes from the CLI running in it.

use crate::*;

#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub(crate) struct CliRecoveryRoots {
    pub(crate) claude_registry: Option<PathBuf>,
    pub(crate) claude_projects: Option<PathBuf>,
    pub(crate) codex_sessions: Option<PathBuf>,
    pub(crate) codex_title_index: Option<PathBuf>,
    pub(crate) antigravity_history: Option<PathBuf>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn recover_cli_conversation_in(
    claude_registry: Option<&Path>,
    claude_projects: Option<&Path>,
    codex_sessions: Option<&Path>,
    codex_title_index: Option<&Path>,
    antigravity_history: Option<&Path>,
    source: &Session,
    provider: CliProvider,
    workspace: &Path,
) -> UiResult<Option<CliSession>> {
    if !workspace.is_dir() {
        return Ok(None);
    }
    let started_at = source.launched_at.unwrap_or(source.created_at);
    match provider {
        CliProvider::Claude => {
            let (Some(registry_root), Some(projects_root)) = (claude_registry, claude_projects)
            else {
                return Ok(None);
            };
            match registered_claude_conversation_in(registry_root, workspace, started_at, None)? {
                RegisteredConversation::Named(registered) => {
                    if claude_transcript_path_in(projects_root, workspace, &registered).is_none() {
                        return Ok(None);
                    }
                    let mut unnamed = source.clone();
                    unnamed.native_session_id = None;
                    return corrected_managed_claude_conversation_in(
                        registry_root,
                        projects_root,
                        &unnamed,
                        workspace,
                        None,
                    );
                }
                RegisteredConversation::Unknown => {}
            }
            recover_managed_claude_session_in(projects_root, workspace, started_at, &source.goal)
        }
        CliProvider::Codex => match (codex_sessions, codex_title_index) {
            (Some(sessions_root), Some(title_index)) => {
                recover_managed_codex_session_in(sessions_root, title_index, workspace, started_at)
            }
            _ => Ok(None),
        },
        CliProvider::Gemini => match antigravity_history {
            Some(history_path) => {
                recover_managed_antigravity_session_in(history_path, workspace, started_at)
            }
            None => Ok(None),
        },
        // Launched with an ID Operon chose; nothing to recover without one.
        CliProvider::OpenCode | CliProvider::Grok => Ok(None),
    }
}

/// Whether a launch brings its session forward — selects it, shows the
/// session page, and says it is starting — or starts it where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LaunchFocus {
    Bring,
    Keep,
}

/// What `prepare_native_resume` found: a conversation to reopen, or an ID
/// whose transcript was never written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NativeResume {
    Ready {
        native_id: String,
        path: Option<PathBuf>,
        /// Bytes cut from a transcript whose last line a crash left torn.
        repaired_bytes: Option<usize>,
    },
    NoTranscript,
}

/// How a session found gone at the first look after a start is started again
/// (change 270): a plain terminal opens a shell, a CLI with a saved
/// conversation reopens it. Anything else — a custom command, a recovered
/// terminal, a CLI with no conversation to reopen — is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RelaunchKind {
    Shell,
    Resume(CliProvider),
}

pub(crate) fn relaunch_kind(session: &Session) -> Option<RelaunchKind> {
    if session.agent == "terminal" && session.agent_command.is_empty() {
        return Some(RelaunchKind::Shell);
    }
    let provider = cli_provider_for_agent(&session.agent)?;
    session
        .native_session_id
        .as_ref()
        .cloned()
        .or_else(|| native_session_id_from_agent_command(provider, &session.agent_command))
        .map(|_| RelaunchKind::Resume(provider))
}

/// Interactive terminal and agent kinds whose pane should stay usable as a
/// login shell when the person ends its top-level command (change 288): every
/// CLI a + menu starts, Grok and OpenCode included (change 375). One-shot
/// `.operon/run.sh` runs (`RUN_SCRIPT_AGENT`) and synthetic test fixtures are
/// excluded.
pub(crate) fn is_interactive_terminal_session(session: &Session) -> bool {
    matches!(
        session.agent.as_str(),
        "terminal"
            | "existing terminal"
            | "claude"
            | "codex"
            | "gemini"
            | "opencode"
            | "grok"
            | "custom"
    )
}

/// The status a command ends with when the person stops it with Ctrl+C: 128
/// plus SIGINT. Antigravity's CLI leaves with it after 「press ctrl+c again to
/// exit」 (measured on agy 1.6.1, change 375), which is the person quitting,
/// not a crash to report or restore.
pub(crate) const INTERRUPTED_EXIT_STATUS: i32 = 130;

/// Whether `session` began as a terminal rather than as a CLI launch, and
/// which kind of terminal: its recorded origin, or for a record written before
/// origins were, what its name and kind say. A terminal keeps this provenance
/// after it takes the kind of the CLI running in it, which is how a second CLI
/// typed into it later is recognised too (change 270).
pub(crate) fn terminal_provenance(session: &Session) -> Option<SessionOrigin> {
    match session.origin.or_else(|| legacy_session_origin(session)) {
        Some(provenance @ (SessionOrigin::PlainTerminal | SessionOrigin::Adopted)) => {
            Some(provenance)
        }
        _ => None,
    }
}

/// A terminal the person typed a CLI into is a session of that CLI from here
/// on (change 270): the mark, the label, the state reading, and the resume all
/// read the kind, which was otherwise decided once, at creation. A session
/// launched as a CLI keeps its kind. Whether the kind moved.
pub(crate) fn take_cli_kind(session: &mut Session, provider: CliProvider) -> bool {
    let Some(provenance) =
        terminal_provenance(session).filter(|_| session.agent != provider.agent())
    else {
        return false;
    };
    session.agent = provider.agent().to_owned();
    session.goal.clear();
    session.origin = Some(provenance);
    true
}

/// Why a live CLI session was classified as hung rather than running a long turn
/// (change 346, #10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HangReason {
    /// The foreground process group on the pane's tty stayed OS-stopped (`T`)
    /// or zombie (`Z`) for `HANG_OS_FREEZE_CONFIRMATIONS` consecutive polls.
    OsFrozen,
    /// A `Working` CLI session showed zero screen, CPU, hook, or transcript
    /// progress and no active child process for `HANG_DETECT_TIMEOUT`.
    UnresponsiveTurn,
}

/// Outcome of evaluating one poll's liveness signals for a live CLI session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HangVerdict {
    Healthy,
    Stalled { elapsed: Duration },
    Hung(HangReason),
}

/// One poll's raw observations collected off the UI thread for hang detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HangSample {
    pub(crate) screen_hash: u64,
    pub(crate) process: Option<PaneProcessHealth>,
    pub(crate) transcript_stamp: Option<(u64, u64)>,
}

/// Full signal handed to the pure `evaluate_session_hang` state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HangSignal {
    pub(crate) activity: AgentActivity,
    pub(crate) screen_hash: u64,
    pub(crate) process: Option<PaneProcessHealth>,
    pub(crate) hook_updated_at: Option<Instant>,
    pub(crate) transcript_stamp: Option<(u64, u64)>,
}

/// Per-session in-memory liveness tracker (bounded by `store.sessions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct HangTracker {
    pub(crate) last_screen_hash: Option<u64>,
    pub(crate) last_cpu_centis: Option<u64>,
    pub(crate) last_hook_updated_at: Option<Instant>,
    pub(crate) last_transcript_stamp: Option<(u64, u64)>,
    pub(crate) stalled_since: Option<Instant>,
    pub(crate) os_frozen_polls: u32,
    pub(crate) warned: bool,
}

/// Stable FNV-1a 64-bit hash of captured screen bytes for change detection.
pub(crate) fn screen_content_hash(screen: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in screen.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Pure multi-signal hang detector (change 346, #10).
///
/// A legitimately long turn changes screen content (streaming output, spinner,
/// turn timer), advances foreground CPU time, runs an active child process
/// (e.g. a build/test tool call), posts hook events, or writes its transcript.
/// Only an OS-confirmed freeze (`T`/`Z` for consecutive polls) or complete
/// silence across EVERY signal while `Working` for `timeout` produces `Hung`.
/// Missing process telemetry (`process: None`) fails safe to `Healthy`.
pub(crate) fn evaluate_session_hang(
    tracker: &mut HangTracker,
    signal: HangSignal,
    now: Instant,
    timeout: Duration,
) -> HangVerdict {
    if signal.process.is_some_and(|p| {
        matches!(
            p.state,
            PaneProcessState::Stopped | PaneProcessState::Zombie
        )
    }) {
        tracker.os_frozen_polls = tracker.os_frozen_polls.saturating_add(1);
        if tracker.os_frozen_polls >= HANG_OS_FREEZE_CONFIRMATIONS {
            return HangVerdict::Hung(HangReason::OsFrozen);
        }
        return HangVerdict::Healthy;
    }
    tracker.os_frozen_polls = 0;

    let cpu_now = signal.process.map(|p| p.total_cpu_centis);
    if signal.activity != AgentActivity::Working {
        tracker.last_screen_hash = Some(signal.screen_hash);
        tracker.last_cpu_centis = cpu_now;
        tracker.last_hook_updated_at = signal.hook_updated_at;
        tracker.last_transcript_stamp = signal.transcript_stamp;
        tracker.stalled_since = None;
        tracker.warned = false;
        return HangVerdict::Healthy;
    }

    let screen_changed = tracker.last_screen_hash != Some(signal.screen_hash);
    let cpu_advanced = match (tracker.last_cpu_centis, cpu_now) {
        (Some(prev), Some(curr)) => curr > prev,
        (None, Some(_)) => true,
        _ => false,
    };
    let active_child = signal.process.is_some_and(|p| p.has_active_child);
    let hook_advanced =
        signal.hook_updated_at.is_some() && signal.hook_updated_at != tracker.last_hook_updated_at;
    let transcript_advanced = signal.transcript_stamp.is_some()
        && signal.transcript_stamp != tracker.last_transcript_stamp;

    tracker.last_screen_hash = Some(signal.screen_hash);
    tracker.last_cpu_centis = cpu_now;
    tracker.last_hook_updated_at = signal.hook_updated_at;
    tracker.last_transcript_stamp = signal.transcript_stamp;

    if signal.process.is_none()
        || screen_changed
        || cpu_advanced
        || active_child
        || hook_advanced
        || transcript_advanced
    {
        tracker.stalled_since = None;
        tracker.warned = false;
        return HangVerdict::Healthy;
    }

    let since = *tracker.stalled_since.get_or_insert(now);
    let elapsed = now.saturating_duration_since(since);
    if elapsed >= timeout {
        HangVerdict::Hung(HangReason::UnresponsiveTurn)
    } else {
        HangVerdict::Stalled { elapsed }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RelaunchAttempt {
    Launched,
    ConversationUnavailable,
    LaunchRefused,
    PersistFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecoveryOutcome {
    NotRecovered,
    PersistFailed,
    Resumed,
    FallbackShell,
}

/// The registered folder a stored session launches against, for the gate in
/// `launch_stored_session`, and whether its folder-trust prompt may be
/// answered (change 330). The folder `session_path_owner` finds among `roots`,
/// or `fallback` — the session's own project — when none owns `directory`, so
/// the gate refuses it. The 「未分類」 folder is the home folder: a trust
/// prompt there is the person's to answer, never Operon's.
pub(crate) fn session_launch_folder(
    roots: &[(PathBuf, bool)],
    directory: &Path,
    fallback: PathBuf,
    auto_approve: bool,
) -> (PathBuf, bool) {
    let owner = session_path_owner(roots, directory);
    let at_unsorted_root = owner.is_some_and(|owner| {
        roots
            .iter()
            .any(|(root, root_only)| *root_only && root.as_path() == owner)
    });
    (
        owner.map_or(fallback, Path::to_path_buf),
        auto_approve && !at_unsorted_root,
    )
}

/// The folders of the projects a paired phone registered (see
/// `Store::remote_added_projects`).
pub(crate) fn remote_added_project_paths(store: &Store) -> Vec<PathBuf> {
    store
        .projects
        .iter()
        .filter(|project| store.remote_added_projects.contains(&project.id))
        .map(|project| project.path.clone())
        .collect()
}

/// Whether `project_path`, the folder `session_launch_folder` chose, is one a
/// phone registered. Compared canonically, as `session_path_owner` compares.
pub(crate) fn launches_in_remote_added_project(
    remote_added: &[PathBuf],
    project_path: &Path,
) -> bool {
    let normalize = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let project_path = normalize(project_path);
    remote_added
        .iter()
        .any(|root| normalize(root) == project_path)
}

/// The folders a stored session may launch in, for `session_path_owner`: the
/// session's own project first, then every other. 「未分類」 and pathless
/// projects are root-only at the home folder, and home stays allowed after a
/// pathless project later links a folder so older `~` sessions still relaunch.
pub(crate) fn session_launch_roots(projects: &[Project], own: Uuid) -> Vec<(PathBuf, bool)> {
    let home = home_directory();
    let mut roots = projects
        .iter()
        .filter_map(|project| {
            let (root, root_only) = if project.has_folder() {
                (project.path.clone(), false)
            } else if project.is_unsorted() {
                (project.path.clone(), true)
            } else {
                (home.clone()?, true)
            };
            Some((project.id != own, root, root_only))
        })
        .collect::<Vec<_>>();
    roots.sort_by_key(|(other, _, _)| *other);
    let mut out: Vec<(PathBuf, bool)> = roots
        .into_iter()
        .map(|(_, path, root_only)| (path, root_only))
        .collect();
    if let Some(home) = home {
        if !out.iter().any(|(path, _)| path == &home) {
            out.push((home, true));
        }
    }
    out
}

impl OperonApp {
    /// Puts back the workspace a previous run left (change 270). A project
    /// whose saved tabs cannot be drawn as saved is left to today's start, and
    /// its sessions are not counted as placed, so its live ones come back as
    /// tabs rather than staying hidden.
    pub(crate) fn restore_workspace_layout(&mut self, layout: &WorkspaceLayout) {
        let Some(project) = layout
            .project
            .filter(|id| self.store.projects.iter().any(|project| project.id == *id))
        else {
            return;
        };
        let sessions = &self.store.sessions;
        let mut placed = layout
            .placed
            .iter()
            .copied()
            .filter(|id| sessions.iter().any(|session| session.id == *id))
            .collect::<HashSet<_>>();
        let mut selected = None;
        for saved in &layout.workspaces {
            if !self
                .store
                .projects
                .iter()
                .any(|known| known.id == saved.project)
            {
                continue;
            }
            let in_project = |id: Uuid| {
                sessions
                    .iter()
                    .any(|session| session.id == id && session.project_id == saved.project)
            };
            // A tab saved under a project its session has since left
            // (change 330) is not drawn here, so the session is not counted
            // as placed: the sync opens it in its own project's workspace.
            for group in &saved.groups {
                for id in &group.sessions {
                    if !in_project(*id) {
                        placed.remove(id);
                    }
                }
            }
            let Some(tabs) = WorkspaceTabs::from_saved(saved, in_project) else {
                placed.retain(|id| !in_project(*id));
                continue;
            };
            let chosen = saved.selected.filter(|id| in_project(*id));
            if saved.project == project {
                self.workspace = tabs;
                selected = chosen;
            } else {
                self.project_workspaces
                    .insert(saved.project, (tabs, chosen));
            }
        }
        self.workspace_seen_sessions = placed;
        self.workspace_project = Some(project);
        self.selected_project = Some(project);
        self.workspace_initialized = true;
        self.set_terminal_session_context(selected);
    }

    /// Every project's tabs as a relaunch keeps them, in an order that does
    /// not depend on the map's, so two snapshots of one workspace compare
    /// equal. `None` until the workspace has been laid out once.
    pub(crate) fn workspace_layout_snapshot(&self) -> Option<WorkspaceLayout> {
        let project = self.workspace_project?;
        let selected = self.selected_session.filter(|id| {
            self.store
                .sessions
                .iter()
                .any(|session| session.id == *id && session.project_id == project)
        });
        let mut workspaces = vec![self.workspace.to_saved(project, selected)];
        workspaces.extend(
            self.project_workspaces
                .iter()
                .map(|(id, (tabs, selected))| tabs.to_saved(*id, *selected)),
        );
        workspaces.sort_by_key(|saved| saved.project);
        let mut placed = self
            .workspace_seen_sessions
            .iter()
            .copied()
            .collect::<Vec<_>>();
        placed.sort();
        Some(WorkspaceLayout {
            project: Some(project),
            workspaces,
            placed,
        })
    }

    /// Writes the workspace layout when it differs from the last one written.
    /// Called on the two-second tick and at quit. A failed write is tried
    /// again at the next tick, and said once per streak of failures.
    pub(crate) fn save_workspace_layout_if_changed(&mut self) {
        let Some(snapshot) = self.workspace_layout_snapshot() else {
            return;
        };
        if self.saved_workspace_layout.as_ref() == Some(&snapshot) {
            return;
        }
        match save_workspace_layout(&self.data_file, &snapshot) {
            Ok(()) => {
                self.saved_workspace_layout = Some(snapshot);
                self.workspace_layout_save_failed = false;
            }
            Err(error) => {
                if !self.workspace_layout_save_failed {
                    self.notice = Some(tf!(
                        "タブの配置を保存できませんでした: {error}",
                        error = error
                    ));
                }
                self.workspace_layout_save_failed = true;
            }
        }
    }

    fn collect_open_workspace_tab_sessions(
        &self,
        status_filter: impl Fn(&SessionStatus) -> bool,
    ) -> Vec<Uuid> {
        if !self.tools.tmux {
            return Vec::new();
        }
        let mut open_tabs = self.workspace.session_ids().collect::<HashSet<_>>();
        for (tabs, _) in self.project_workspaces.values() {
            open_tabs.extend(tabs.session_ids());
        }
        if open_tabs.is_empty() {
            return Vec::new();
        }
        self.store
            .sessions
            .iter()
            .filter(|session| {
                status_filter(&session.status)
                    && open_tabs.contains(&session.id)
                    && !self.store.pending_cancellations.contains(&session.id)
                    && is_interactive_terminal_session(session)
                    && queued_dependency_count(&self.store.sessions, session.id) == 0
            })
            .map(|session| session.id)
            .collect()
    }

    /// Queues interactive sessions that a previous run left as `Lost` or
    /// `Failed` while their workspace tab remained open so the first poll
    /// recovers their CLI conversation or reopens them as login shells instead
    /// of leaving an unrecoverable missing-pane tab on screen (change 303).
    pub(crate) fn reopen_lost_workspace_tabs_on_load(&mut self) {
        let candidates = self.collect_open_workspace_tab_sessions(|status| {
            matches!(status, SessionStatus::Lost | SessionStatus::Failed)
        });
        self.lost_tabs_on_load.extend(candidates);
    }

    /// Queues interactive sessions that an older build saved as `Exited` while
    /// their workspace tab was still open so the first poll reopens them as
    /// live login shells instead of leaving `Pane is dead` on screen
    /// (change 288). Closed historical sessions stay `Exited`.
    pub(crate) fn reopen_exited_workspace_tabs_on_load(&mut self) {
        let candidates =
            self.collect_open_workspace_tab_sessions(|status| *status == SessionStatus::Exited);
        self.exited_tabs_on_load.extend(candidates);
    }

    /// Converts a cleanly exited interactive session in place into a plain
    /// login shell in the same tab and tmux session, keeping its terminal
    /// provenance and scrollback while clearing finished CLI conversation
    /// pointers so future retries or typed CLIs start clean (change 288).
    /// Rolls back the whole record if launching the shell is refused or cannot
    /// be persisted.
    #[cfg(test)]
    pub(crate) fn reopen_exited_session_as_shell(&mut self, session_id: Uuid) -> bool {
        self.reopen_exited_session_as_shell_attempt(session_id) == RelaunchAttempt::Launched
    }

    pub(crate) fn reopen_exited_session_as_shell_attempt(
        &mut self,
        session_id: Uuid,
    ) -> RelaunchAttempt {
        if self.session_launch_running(session_id) {
            return RelaunchAttempt::LaunchRefused;
        }
        let Some(existing) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .cloned()
        else {
            return RelaunchAttempt::LaunchRefused;
        };
        let origin = terminal_provenance(&existing).unwrap_or(SessionOrigin::PlainTerminal);
        let previous_store = self.store.clone();
        if let Some(stored) = self
            .store
            .sessions
            .iter_mut()
            .find(|stored| stored.id == session_id)
        {
            stored.agent = "terminal".into();
            stored.agent_command.clear();
            stored.goal.clear();
            stored.native_session_id = None;
            stored.native_session_path = None;
            stored.origin = Some(origin);
        }
        let attempt = self.launch_session_record_attempt(session_id, LaunchFocus::Keep);
        if attempt != RelaunchAttempt::Launched {
            self.store = previous_store;
            return attempt;
        }
        self.hook_status.remove(&session_id);
        self.background_tasks
            .remove(&BackgroundKey::NativeSessionResolution(session_id));
        RelaunchAttempt::Launched
    }

    /// Automatic restores in `session_id`'s current streak as of `now`: none
    /// before the first, and none again once the session has stayed up for
    /// `AUTO_RESTORE_STABLE` since the last one (change 326).
    pub(crate) fn auto_restore_streak_at(&self, session_id: Uuid, now: Instant) -> u32 {
        match self.last_auto_restore.get(&session_id) {
            Some(last) if now.saturating_duration_since(*last) < AUTO_RESTORE_STABLE => self
                .auto_restore_streak
                .get(&session_id)
                .copied()
                .unwrap_or(1),
            _ => 0,
        }
    }

    /// The pause after the `streak`-th automatic restore: the cooldown, doubled
    /// for each restore before it (change 326).
    pub(crate) fn auto_restore_pause(streak: u32) -> Duration {
        AUTO_RESTORE_COOLDOWN.saturating_mul(1 << streak.saturating_sub(1).min(16))
    }

    /// Whether `session_id` may be restored automatically now: it has no
    /// streak, or the pause after its last restore is over and retries remain.
    pub(crate) fn auto_restore_ready(&self, session_id: Uuid, now: Instant) -> bool {
        let streak = self.auto_restore_streak_at(session_id, now);
        if streak == 0 {
            return true;
        }
        streak <= AUTO_RESTORE_MAX_RETRIES
            && self.last_auto_restore.get(&session_id).is_some_and(|last| {
                now.saturating_duration_since(*last) >= Self::auto_restore_pause(streak)
            })
    }

    /// Records an automatic restore of `session_id` at `now`, one more in its
    /// streak, after pruning removed sessions so the maps stay bounded by
    /// `store.sessions`.
    pub(crate) fn record_auto_restore(&mut self, session_id: Uuid, now: Instant) {
        let streak = self.auto_restore_streak_at(session_id, now) + 1;
        let sessions = &self.store.sessions;
        let known = |id: &Uuid| sessions.iter().any(|session| session.id == *id);
        self.last_auto_restore.retain(|id, _| known(id));
        self.auto_restore_streak.retain(|id, _| known(id));
        self.scheduled_auto_restore.retain(|id, _| known(id));
        self.last_auto_restore.insert(session_id, now);
        self.auto_restore_streak.insert(session_id, streak);
        self.scheduled_auto_restore.remove(&session_id);
    }

    /// Clears the automatic-restore cooldown, streak, and any scheduled retry
    /// when the person explicitly starts or resumes a session.
    pub(crate) fn clear_auto_restore_cooldown(&mut self, session_id: Uuid) {
        self.last_auto_restore.remove(&session_id);
        self.auto_restore_streak.remove(&session_id);
        self.scheduled_auto_restore.remove(&session_id);
        self.hang_trackers.remove(&session_id);
    }

    fn emit_hung_restore_toast(&mut self, names: &[String]) {
        match names {
            [] => {}
            [name] => self.notice_briefly(tf!(
                "応答がなくなったセッションを自動で復元しました: {name}",
                name = name
            )),
            many => self.notice_briefly(tf!(
                "応答がなくなったセッションを {count} 件自動で復元しました。",
                count = many.len()
            )),
        }
    }

    /// Evaluates hang signals collected for live CLI sessions during a session
    /// poll (change 346, #10). A confirmed hung session that has a recoverable
    /// conversation is terminated and restored through the existing auto-restore
    /// cooldown/streak machinery; an unrecoverable hung session is warned about
    /// without being killed. Its terminal ends off the frame (change 381): a
    /// tmux that is slow to answer held every frame for up to five seconds.
    pub(crate) fn apply_hang_observations(
        &mut self,
        samples: Vec<(Uuid, HangSample)>,
        now: Instant,
    ) {
        let known: HashSet<Uuid> = self.store.sessions.iter().map(|s| s.id).collect();
        self.hang_trackers.retain(|id, _| known.contains(id));

        let mut to_restore: Vec<(Uuid, String, String)> = Vec::new();
        let mut to_schedule: Vec<(Uuid, String)> = Vec::new();
        let mut warnings: Vec<String> = Vec::new();

        for (id, sample) in samples {
            if self.session_launch_running(id)
                || self.hung_session_ending(id)
                || self.cancellation_pending(id)
                || self.setup_sessions.contains(&id)
            {
                self.hang_trackers.remove(&id);
                continue;
            }
            let Some(session) = self.store.sessions.iter().find(|s| s.id == id) else {
                continue;
            };
            if session.status != SessionStatus::Active
                || cli_provider_for_agent(&session.agent).is_none()
            {
                self.hang_trackers.remove(&id);
                continue;
            }
            let activity = self.session_activity_for(id).unwrap_or(AgentActivity::Idle);
            let hook_updated_at = self.hook_status.get(&id).map(|h| h.received_at);
            let signal = HangSignal {
                activity,
                screen_hash: sample.screen_hash,
                process: sample.process,
                hook_updated_at,
                transcript_stamp: sample.transcript_stamp,
            };
            let verdict = {
                let tracker = self.hang_trackers.entry(id).or_default();
                evaluate_session_hang(tracker, signal, now, HANG_DETECT_TIMEOUT)
            };
            if let HangVerdict::Hung(_) = verdict {
                let can_recover = self.tools.tmux && self.can_attempt_session_relaunch(session);
                if can_recover {
                    if self.auto_restore_ready(id, now) {
                        to_restore.push((id, session.name.clone(), session.tmux_name.clone()));
                    } else {
                        to_schedule.push((id, session.name.clone()));
                    }
                } else {
                    let tracker = self.hang_trackers.entry(id).or_default();
                    if !tracker.warned {
                        tracker.warned = true;
                        warnings.push(session.name.clone());
                    }
                }
            }
        }

        for (id, name) in to_schedule {
            self.hang_trackers.remove(&id);
            self.schedule_auto_restore(id, &name, now);
        }

        if !to_restore.is_empty() {
            let mut ids = Vec::with_capacity(to_restore.len());
            let mut ending = Vec::with_capacity(to_restore.len());
            let mut tmux_names = Vec::with_capacity(to_restore.len());
            for (id, name, tmux_name) in to_restore {
                self.hang_trackers.remove(&id);
                ids.push(id);
                ending.push((id, name));
                tmux_names.push(tmux_name);
            }
            self.spawn_background(BackgroundKey::HungSessionsEnd(ids), move || {
                for name in &tmux_names {
                    kill_tmux_session(name);
                }
                BackgroundResult::HungSessionsEnded(ending)
            });
        }

        if let Some(name) = warnings.first() {
            self.brief_notice = None;
            self.notice = Some(tf!(
                "{name} の CLI が応答していません。ターミナルを確認し、必要なら停止してやり直してください。",
                name = name
            ));
        }
    }

    /// Whether the terminal of this session is being ended because its CLI
    /// stopped answering.
    pub(crate) fn hung_session_ending(&self, session_id: Uuid) -> bool {
        self.background_tasks.iter().any(
            |key| matches!(key, BackgroundKey::HungSessionsEnd(ids) if ids.contains(&session_id)),
        )
    }

    /// Restores the sessions whose hung terminal has been ended. One the person
    /// stopped or removed meanwhile is left as they left it.
    pub(crate) fn restore_hung_sessions(
        &mut self,
        mut sessions: Vec<(Uuid, String)>,
        now: Instant,
    ) {
        sessions.retain(|(id, _)| {
            !self.cancellation_pending(*id)
                && self
                    .store
                    .sessions
                    .iter()
                    .any(|session| session.id == *id && session.status == SessionStatus::Active)
        });
        if sessions.is_empty() {
            return;
        }
        for session in &mut self.store.sessions {
            if sessions.iter().any(|(id, _)| *id == session.id) {
                session.status = SessionStatus::Lost;
            }
        }
        let _ = self.persist();
        let mut persistent_notice = self.store_retry_pending;
        let mut fallback_names = Vec::new();
        let (_, restored_names) =
            self.restore_forced_batch(sessions, now, &mut persistent_notice, &mut fallback_names);
        if !persistent_notice && !self.store_retry_pending {
            self.emit_hung_restore_toast(&restored_names);
            self.emit_fallback_shell_toast(&fallback_names);
        }
    }

    /// A session that went down again inside its pause (change 326): tried
    /// again when the pause is over, or, past the last retry, left stopped
    /// with a banner that says how to bring it back.
    pub(crate) fn schedule_auto_restore(&mut self, session_id: Uuid, name: &str, now: Instant) {
        let streak = self.auto_restore_streak_at(session_id, now);
        let Some(last) = self.last_auto_restore.get(&session_id).copied() else {
            return;
        };
        if streak == 0 {
            return;
        }
        if streak > AUTO_RESTORE_MAX_RETRIES {
            self.scheduled_auto_restore.remove(&session_id);
            self.brief_notice = None;
            self.notice = Some(tf!(
                "{name} は自動復元のあとも繰り返し終了したため、自動での復元を止めました。「再試行」か「再開」を押すと再開できます。",
                name = name
            ));
            return;
        }
        if let Some(due) = last.checked_add(Self::auto_restore_pause(streak)) {
            self.scheduled_auto_restore.insert(session_id, due);
        }
    }

    /// Restores the scheduled sessions whose pause is over and that are still
    /// down: a session the person started, stopped, or removed meanwhile, or
    /// one with a pending cancellation, is dropped (change 326). Runs every
    /// frame; an empty schedule costs one check.
    pub(crate) fn run_scheduled_auto_restores(&mut self, now: Instant) {
        // Without tmux nothing can be restored; the schedule waits for it.
        if self.scheduled_auto_restore.is_empty() || !self.tools.tmux {
            return;
        }
        let due = self
            .scheduled_auto_restore
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        if due.is_empty() {
            return;
        }
        let mut restore = Vec::new();
        for id in due {
            // A launch already under way decides the session; its retry waits
            // for it rather than being lost.
            if self.session_launch_running(id) {
                continue;
            }
            self.scheduled_auto_restore.remove(&id);
            if self.cancellation_pending(id) || self.setup_sessions.contains(&id) {
                continue;
            }
            if let Some(session) = self.store.sessions.iter().find(|session| {
                session.id == id
                    && matches!(session.status, SessionStatus::Lost | SessionStatus::Failed)
                    && self.can_auto_recover_session(session)
            }) {
                restore.push((id, session.name.clone()));
            }
        }
        if restore.is_empty() {
            return;
        }
        let mut persistent_notice = self.store_retry_pending;
        self.restore_forced_sessions(restore.clone(), now, &mut persistent_notice);
        // A retry that could not start the session counts as one of its
        // retries: it is scheduled again after the next pause, or, past the
        // last, stopped with the banner — never left down in silence.
        for (id, name) in restore {
            let still_down = self.store.sessions.iter().any(|session| {
                session.id == id
                    && matches!(session.status, SessionStatus::Lost | SessionStatus::Failed)
            });
            if still_down && self.last_auto_restore.get(&id) != Some(&now) {
                self.record_auto_restore(id, now);
                self.schedule_auto_restore(id, &name, now);
            }
        }
    }

    pub(crate) fn session_workspace_path(&self, session: &Session) -> PathBuf {
        session.worktree_path.clone().unwrap_or_else(|| {
            self.store
                .projects
                .iter()
                .find(|project| project.id == session.project_id)
                .and_then(Project::launch_directory)
                .unwrap_or_default()
        })
    }

    pub(crate) fn can_attempt_session_relaunch(&self, session: &Session) -> bool {
        relaunch_kind(session).is_some()
            || (cli_provider_for_agent(&session.agent).is_some()
                && self.session_workspace_path(session).is_dir())
    }

    /// Whether an open tab that could not be restored may be reopened as a
    /// plain shell. A CLI tab may not (change 305): the shell would take its
    /// kind, its saved conversation, and its mark for good, so it stays
    /// stopped with 「再試行」 instead.
    pub(crate) fn can_fallback_open_tab_to_shell(&self, session: &Session) -> bool {
        self.session_has_a_tab(session.id)
            && is_interactive_terminal_session(session)
            && cli_provider_for_agent(&session.agent).is_none()
            && queued_dependency_count(&self.store.sessions, session.id) == 0
    }

    /// Whether a session whose terminal vanished comes back without being
    /// asked. Only an open one does (change 365): a session whose tab the
    /// person closed is drawn nowhere, and starting it again at every launch
    /// and after every kill held a terminal device for each one that nothing
    /// short of 「停止」 could give back. It stays stopped, with its manual
    /// verb.
    /// An interactive CLI the person quit with Ctrl+C has exited, as one quit
    /// with its own exit command has (change 375): its pane goes back to a
    /// shell instead of reporting a failure. A setup run, and a session others
    /// wait on, keep the failure they had. `next` is what the poll decided for
    /// the session at `idx`.
    pub(crate) fn interrupt_as_exit(
        &self,
        idx: usize,
        observation: TmuxObservation,
        next: Option<SessionStatus>,
    ) -> Option<SessionStatus> {
        let session = &self.store.sessions[idx];
        match next {
            Some(SessionStatus::Failed)
                if observation.exit_status == Some(INTERRUPTED_EXIT_STATUS)
                    && !self.setup_sessions.contains(&session.id)
                    && is_interactive_terminal_session(session)
                    && queued_dependency_count(&self.store.sessions, session.id) == 0 =>
            {
                Some(SessionStatus::Exited)
            }
            other => other,
        }
    }

    pub(crate) fn can_auto_recover_session(&self, session: &Session) -> bool {
        self.session_is_open(session.id)
            && (self.can_attempt_session_relaunch(session)
                || self.can_fallback_open_tab_to_shell(session))
    }

    fn recover_cli_conversation_for_session(
        &self,
        source: &Session,
        provider: CliProvider,
        workspace: &Path,
    ) -> UiResult<Option<CliSession>> {
        #[cfg(test)]
        if let Some(roots) = &self.cli_recovery_roots {
            return recover_cli_conversation_in(
                roots.claude_registry.as_deref(),
                roots.claude_projects.as_deref(),
                roots.codex_sessions.as_deref(),
                roots.codex_title_index.as_deref(),
                roots.antigravity_history.as_deref(),
                source,
                provider,
                workspace,
            );
        }
        let claude_registry = claude_session_registry_root();
        let claude_projects = claude_projects_root();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let codex_sessions = home.as_ref().map(|h| h.join(".codex").join("sessions"));
        let codex_index = home
            .as_ref()
            .map(|h| h.join(".codex").join("session_index.jsonl"));
        let antigravity_history = antigravity_history_index_path().ok();
        recover_cli_conversation_in(
            claude_registry.as_deref(),
            claude_projects.as_deref(),
            codex_sessions.as_deref(),
            codex_index.as_deref(),
            antigravity_history.as_deref(),
            source,
            provider,
            workspace,
        )
    }

    pub(crate) fn resolve_or_recover_native_session(
        &self,
        source: &Session,
        provider: CliProvider,
        workspace: &Path,
    ) -> Result<Option<NativeResume>, String> {
        let explicit_or_command_id = source
            .native_session_id
            .clone()
            .or_else(|| native_session_id_from_agent_command(provider, &source.agent_command));
        let (native_session_id, native_session_path) = if let Some(native_id) =
            explicit_or_command_id
        {
            if !is_safe_cli_session_id(&native_id) {
                return Err(tr("保存されているネイティブ再開 ID は安全に実行できません。").into());
            }
            let missing = self.tools.missing_session_tools(provider);
            if !missing.is_empty() {
                return Err(tf!(
                    "この会話を再開するには {tools} が PATH 上に必要です。",
                    tools = missing.join(tr(" と "))
                ));
            }
            let recorded_transcript = source
                .native_session_path
                .clone()
                .or_else(|| native_session_path_for_project(provider, workspace, &native_id));
            let corrected = {
                #[cfg(test)]
                if let Some(roots) = &self.cli_recovery_roots {
                    if let (Some(registry_root), Some(projects_root)) = (
                        roots.claude_registry.as_deref(),
                        roots.claude_projects.as_deref(),
                    ) {
                        corrected_managed_claude_conversation_in(
                            registry_root,
                            projects_root,
                            source,
                            workspace,
                            recorded_transcript.as_deref(),
                        )
                    } else {
                        Ok(None)
                    }
                } else {
                    corrected_managed_claude_conversation(
                        source,
                        workspace,
                        recorded_transcript.as_deref(),
                    )
                }
                #[cfg(not(test))]
                corrected_managed_claude_conversation(
                    source,
                    workspace,
                    recorded_transcript.as_deref(),
                )
            };
            match corrected {
                Ok(Some(found)) => (found.native_id, Some(found.path)),
                Ok(None) => (native_id, recorded_transcript),
                Err(error) => {
                    return Err(tf!(
                        "このターミナルの実際の会話を特定できませんでした: {error}",
                        error = error
                    ));
                }
            }
        } else {
            let Some(found) =
                self.recover_cli_conversation_for_session(source, provider, workspace)?
            else {
                return Ok(None);
            };
            if !is_safe_cli_session_id(&found.native_id) {
                return Err(tr("保存されているネイティブ再開 ID は安全に実行できません。").into());
            }
            let missing = self.tools.missing_session_tools(provider);
            if !missing.is_empty() {
                return Err(tf!(
                    "この会話を再開するには {tools} が PATH 上に必要です。",
                    tools = missing.join(tr(" と "))
                ));
            }
            (found.native_id, Some(found.path))
        };

        if !is_safe_cli_session_id(&native_session_id) {
            return Err(tr("保存されているネイティブ再開 ID は安全に実行できません。").into());
        }
        // Neither keeps a transcript file Operon reads. OpenCode's database says
        // whether the conversation is there; Grok Build's are kept by Grok
        // Build, and its own `--resume` is the only judge of one.
        match provider {
            CliProvider::OpenCode | CliProvider::Grok => {
                let found =
                    provider == CliProvider::Grok || opencode_session_exists(&native_session_id);
                return Ok(Some(if found {
                    NativeResume::Ready {
                        native_id: native_session_id,
                        path: None,
                        repaired_bytes: None,
                    }
                } else {
                    NativeResume::NoTranscript
                }));
            }
            _ => {}
        }
        Ok(Some(
            match validate_session_transcript_for_resume(
                provider,
                workspace,
                &native_session_id,
                native_session_path.as_deref(),
            ) {
                TranscriptResumeReadiness::Ready(path) => NativeResume::Ready {
                    native_id: native_session_id,
                    path: Some(path),
                    repaired_bytes: None,
                },
                TranscriptResumeReadiness::Sanitized {
                    path,
                    removed_bytes,
                } => NativeResume::Ready {
                    native_id: native_session_id,
                    path: Some(path),
                    repaired_bytes: Some(removed_bytes),
                },
                TranscriptResumeReadiness::EmptyOrMissing => NativeResume::NoTranscript,
            },
        ))
    }

    pub(crate) fn reconcile_observed_tmux_gone(&mut self, session_id: Uuid, now: Instant) {
        if self.session_launch_running(session_id) {
            return;
        }
        if self.cancellation_pending(session_id) {
            self.store
                .pending_cancellations
                .retain(|pending| *pending != session_id);
            if let Some(session) = self.store.sessions.iter_mut().find(|session| {
                session.id == session_id
                    && matches!(
                        session.status,
                        SessionStatus::Active | SessionStatus::Starting | SessionStatus::Unknown
                    )
            }) {
                session.status = SessionStatus::Cancelled;
            }
            self.persist_external_transition(
                tr("セッションをキャンセルしました。"),
                tr("tmux セッションはキャンセルされました"),
            );
            if !self.remove_after_close.contains(&session_id) {
                self.clear_cancelled_unread_and_close_tab(session_id);
            }
        } else if self.hung_session_ending(session_id) {
            // Restored once the background is done ending it, and only once.
        } else if let Some(session) = self.store.sessions.iter_mut().find(|session| {
            session.id == session_id
                && matches!(
                    session.status,
                    SessionStatus::Active | SessionStatus::Starting | SessionStatus::Unknown
                )
        }) {
            // The server is gone whether or not the store can be written.
            // Rolling back to `Active` would ask for a resize or capture every
            // frame; stay `Lost` and retry the save.
            session.status = SessionStatus::Lost;
            if !self.persist() {
                self.store_retry_pending = true;
                self.notice = Some(tr("tmux が見つからないためセッションを停止扱いにしましたが、保存できませんでした。Operon が自動的に再試行します。").into());
            } else {
                self.auto_restore_after_resize_gone(session_id, now);
            }
        }
    }

    /// Handles automatic restore after `TerminalResized`, `TerminalInputSent`,
    /// or passive `SessionOutput` observed `TmuxState::Gone` and persisted
    /// `SessionStatus::Lost` (changes 291, 303).
    pub(crate) fn auto_restore_after_resize_gone(&mut self, session_id: Uuid, now: Instant) {
        let first_look = self.relaunch_candidates.remove(&session_id);
        if !self.tools.tmux || self.setup_sessions.contains(&session_id) {
            return;
        }
        let Some(name) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id && self.can_auto_recover_session(session))
            .map(|session| session.name.clone())
        else {
            return;
        };
        let mut persistent_notice = self.store_retry_pending;
        if first_look {
            self.relaunch_remembered_sessions(vec![session_id], now, &mut persistent_notice);
        } else if self.auto_restore_ready(session_id, now) {
            self.restore_forced_sessions(vec![(session_id, name)], now, &mut persistent_notice);
        } else {
            self.schedule_auto_restore(session_id, &name, now);
        }
    }

    fn recover_session_or_fallback_shell(
        &mut self,
        session_id: Uuid,
        now: Instant,
        persistent_notice: &mut bool,
    ) -> RecoveryOutcome {
        let can_try_relaunch = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .is_some_and(|session| self.can_attempt_session_relaunch(session));
        if can_try_relaunch {
            let saved_notice = self.notice.take();
            let attempt = self.relaunch_lost_session_attempt(session_id);
            if self.notice.is_some() {
                self.brief_notice = None;
                *persistent_notice = true;
            } else {
                self.notice = saved_notice;
            }
            match attempt {
                RelaunchAttempt::Launched => {
                    self.record_auto_restore(session_id, now);
                    return RecoveryOutcome::Resumed;
                }
                RelaunchAttempt::LaunchRefused => return RecoveryOutcome::NotRecovered,
                RelaunchAttempt::PersistFailed => return RecoveryOutcome::PersistFailed,
                RelaunchAttempt::ConversationUnavailable => {}
            }
        }
        let can_fallback = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .is_some_and(|session| self.can_fallback_open_tab_to_shell(session));
        if can_fallback {
            let saved_notice = self.notice.take();
            let attempt = self.reopen_exited_session_as_shell_attempt(session_id);
            if self.notice.is_some() {
                self.brief_notice = None;
                *persistent_notice = true;
            } else {
                self.notice = saved_notice;
            }
            match attempt {
                RelaunchAttempt::Launched => {
                    self.record_auto_restore(session_id, now);
                    return RecoveryOutcome::FallbackShell;
                }
                RelaunchAttempt::PersistFailed => return RecoveryOutcome::PersistFailed,
                RelaunchAttempt::LaunchRefused | RelaunchAttempt::ConversationUnavailable => {
                    return RecoveryOutcome::NotRecovered;
                }
            }
        }
        RecoveryOutcome::NotRecovered
    }

    fn emit_startup_relaunch_toast(&mut self, count: usize) {
        if count > 0 {
            self.notice_briefly(tf!(
                "前回開いていたセッションを {count} 件再開しました。",
                count = count
            ));
        }
    }

    fn emit_forced_restore_toast(&mut self, names: &[String]) {
        match names {
            [] => {}
            [name] => self.notice_briefly(tf!(
                "強制終了されたセッションを自動で復元しました: {name}",
                name = name
            )),
            many => self.notice_briefly(tf!(
                "強制終了されたセッションを {count} 件自動で復元しました。",
                count = many.len()
            )),
        }
    }

    fn emit_fallback_shell_toast(&mut self, names: &[String]) {
        match names {
            [] => {}
            [name] => self.notice_briefly(tf!(
                "会話を復元できなかったため、ターミナルとして開き直しました: {name}",
                name = name
            )),
            many => self.notice_briefly(tf!(
                "会話を復元できなかったため、{count} 件をターミナルとして開き直しました。",
                count = many.len()
            )),
        }
    }

    fn relaunch_remembered_batch(
        &mut self,
        ids: Vec<Uuid>,
        now: Instant,
        persistent_notice: &mut bool,
        fallback_names: &mut Vec<String>,
    ) -> HashSet<Uuid> {
        let mut started = HashSet::new();
        for id in ids {
            let name = self
                .store
                .sessions
                .iter()
                .find(|session| session.id == id)
                .map(|session| session.name.clone())
                .unwrap_or_default();
            match self.recover_session_or_fallback_shell(id, now, persistent_notice) {
                RecoveryOutcome::Resumed => {
                    self.lost_tabs_on_load.remove(&id);
                    started.insert(id);
                }
                RecoveryOutcome::FallbackShell => {
                    self.lost_tabs_on_load.remove(&id);
                    fallback_names.push(name);
                }
                RecoveryOutcome::NotRecovered => {
                    self.lost_tabs_on_load.remove(&id);
                }
                RecoveryOutcome::PersistFailed => {}
            }
        }
        started
    }

    fn restore_forced_batch(
        &mut self,
        sessions: Vec<(Uuid, String)>,
        now: Instant,
        persistent_notice: &mut bool,
        fallback_names: &mut Vec<String>,
    ) -> (HashSet<Uuid>, Vec<String>) {
        let mut restored_ids = HashSet::new();
        let mut restored_names = Vec::new();
        for (id, name) in sessions {
            match self.recover_session_or_fallback_shell(id, now, persistent_notice) {
                RecoveryOutcome::Resumed => {
                    restored_ids.insert(id);
                    restored_names.push(name);
                }
                RecoveryOutcome::FallbackShell => {
                    fallback_names.push(name);
                }
                RecoveryOutcome::NotRecovered | RecoveryOutcome::PersistFailed => {}
            }
        }
        (restored_ids, restored_names)
    }

    /// Starts again, in place, the sessions the first look found gone that
    /// were running when Operon last closed, and says how many it started
    /// unless a persistent notice was raised during the same poll.
    pub(crate) fn relaunch_remembered_sessions(
        &mut self,
        ids: Vec<Uuid>,
        now: Instant,
        persistent_notice: &mut bool,
    ) -> HashSet<Uuid> {
        let mut fallback_names = Vec::new();
        let started =
            self.relaunch_remembered_batch(ids, now, persistent_notice, &mut fallback_names);
        if !*persistent_notice && !self.store_retry_pending {
            self.emit_startup_relaunch_toast(started.len());
            self.emit_fallback_shell_toast(&fallback_names);
        }
        started
    }

    /// Automatically restores sessions that were force-terminated or crashed
    /// while Operon was running, stamps their cooldown, and shows a brief
    /// Japanese toast naming the session (or the count when more than one)
    /// unless a persistent error banner was raised during the same poll.
    pub(crate) fn restore_forced_sessions(
        &mut self,
        sessions: Vec<(Uuid, String)>,
        now: Instant,
        persistent_notice: &mut bool,
    ) -> HashSet<Uuid> {
        let mut fallback_names = Vec::new();
        let (restored_ids, restored_names) =
            self.restore_forced_batch(sessions, now, persistent_notice, &mut fallback_names);
        if !*persistent_notice && !self.store_retry_pending {
            self.emit_forced_restore_toast(&restored_names);
            self.emit_fallback_shell_toast(&fallback_names);
        }
        restored_ids
    }

    /// Runs the post-persist side effects of `apply_session_poll`: closing
    /// finished unpinned tabs, sidecar sync, setup banners, clean-exit shell
    /// transitions, startup relaunches, mid-run forced restorations, and
    /// ambient notifications.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn finish_session_poll_transitions(
        &mut self,
        changed: bool,
        exited_ids: Vec<Uuid>,
        completed_cancellations: Vec<Uuid>,
        completed: Vec<(Uuid, String)>,
        failed: Vec<(Uuid, String)>,
        finished_setups: Vec<(Uuid, Option<i32>)>,
        reopen_shells: Vec<Uuid>,
        relaunch: Vec<Uuid>,
        forced_restore: Vec<(Uuid, String)>,
        now: Instant,
    ) {
        for id in exited_ids {
            self.close_finished_session_tab(id);
        }
        for id in completed_cancellations {
            self.clear_cancelled_unread_and_close_tab(id);
        }
        let mut persistent_notice = self.store_retry_pending;
        if changed {
            match save_cancellation_intents(&self.data_file, &self.store.pending_cancellations) {
                Ok(WriteOutcome::Durable) => {}
                Ok(WriteOutcome::CommittedButNotSynced(error)) => {
                    self.store_retry_pending = true;
                    let warning = tf!("キャンセル復旧用メタデータは書き込まれましたが、ディスクに保存されたことを確認できませんでした。Operon が自動的に再試行します。エラー: {error}", error = error);
                    self.durability_warning = Some(warning);
                }
                Err(error) => {
                    self.store_retry_pending = true;
                    self.brief_notice = None;
                    self.notice = Some(tf!("セッション状態は保存しましたが、キャンセル復旧用メタデータが保留中です。Operon が自動的に再試行します。エラー: {error}", error = error));
                    persistent_notice = true;
                }
            }
        }
        for (id, status) in finished_setups {
            self.setup_sessions.remove(&id);
            self.brief_notice = None;
            self.notice = Some(match status {
                Some(0) => tr("セットアップが完了しました。").into(),
                Some(code) => tf!(
                    "セットアップが終了コード {p0} で終わりました。セッションを開いて確認してください。",
                    p0 = code
                ),
                None => tr(
                    "セットアップがどう終わったか読み取れませんでした。セッションを開いて確認してください。",
                )
                .into(),
            });
            persistent_notice = true;
        }
        for id in reopen_shells {
            let saved_notice = self.notice.take();
            let attempt = self.reopen_exited_session_as_shell_attempt(id);
            if attempt != RelaunchAttempt::PersistFailed {
                self.exited_tabs_on_load.remove(&id);
            }
            if self.notice.is_some() {
                self.brief_notice = None;
                persistent_notice = true;
            } else {
                self.notice = saved_notice;
            }
        }
        let mut fallback_names = Vec::new();
        let mut relaunched_ids = self.relaunch_remembered_batch(
            relaunch,
            now,
            &mut persistent_notice,
            &mut fallback_names,
        );
        let (forced_ids, forced_names) = self.restore_forced_batch(
            forced_restore,
            now,
            &mut persistent_notice,
            &mut fallback_names,
        );
        let startup_count = relaunched_ids.len();
        relaunched_ids.extend(forced_ids);
        if !persistent_notice && !self.store_retry_pending {
            self.emit_startup_relaunch_toast(startup_count);
            self.emit_forced_restore_toast(&forced_names);
            self.emit_fallback_shell_toast(&fallback_names);
        }
        if changed && self.store.notifications_enabled {
            for (id, name) in completed {
                self.send_notification(id, tf!("セッションが完了しました: {name}", name = name));
            }
            for (id, name) in failed {
                // A crash actually undone by auto-relaunch is not news; one
                // whose relaunch could not proceed (no transcript, busy
                // worktree, broken store) still notifies the person.
                if !relaunched_ids.contains(&id) {
                    self.send_notification(
                        id,
                        tf!("セッションが失敗しました: {name}", name = name),
                    );
                }
            }
        }
    }

    /// One session of `relaunch_remembered_sessions`: the same record, the
    /// same tab, the same tmux name. A CLI reopens its conversation through
    /// the checks the manual 「再開」 makes, with the options it was launched
    /// with; a plain terminal opens a shell in its folder. A conversation
    /// whose transcript was never written is not started fresh by itself —
    /// that would send its first request again — and keeps its 「再試行」.
    /// Which sessions come here — Lost or Failed at the first look, never one
    /// the person exited — is `apply_session_poll`'s decision alone.
    #[cfg(test)]
    pub(crate) fn relaunch_lost_session(&mut self, session_id: Uuid) -> bool {
        self.relaunch_lost_session_attempt(session_id) == RelaunchAttempt::Launched
    }

    pub(crate) fn relaunch_lost_session_attempt(&mut self, session_id: Uuid) -> RelaunchAttempt {
        let Some(session) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .cloned()
        else {
            return RelaunchAttempt::LaunchRefused;
        };
        if session.agent == "terminal" && session.agent_command.is_empty() {
            return self.launch_session_record_attempt(session_id, LaunchFocus::Keep);
        }
        let Some(provider) = cli_provider_for_agent(&session.agent) else {
            return RelaunchAttempt::ConversationUnavailable;
        };
        let workspace = self.session_workspace_path(&session);
        let has_saved_id = session.native_session_id.is_some()
            || native_session_id_from_agent_command(provider, &session.agent_command).is_some();
        let (native_id, path) =
            match self.resolve_or_recover_native_session(&session, provider, &workspace) {
                Ok(Some(NativeResume::Ready {
                    native_id, path, ..
                })) => (native_id, path),
                Ok(Some(NativeResume::NoTranscript)) | Ok(None) => {
                    return RelaunchAttempt::ConversationUnavailable;
                }
                Err(notice) => {
                    self.notice = Some(notice);
                    return if has_saved_id {
                        RelaunchAttempt::LaunchRefused
                    } else {
                        RelaunchAttempt::ConversationUnavailable
                    };
                }
            };
        let previous_store = self.store.clone();
        if let Some(stored) = self
            .store
            .sessions
            .iter_mut()
            .find(|stored| stored.id == session_id)
        {
            stored.agent_command = resume_command_with_launch_options(
                provider,
                &session.agent,
                &session.agent_command,
                &native_id,
            );
            stored.native_session_id = Some(native_id);
            stored.native_session_path = path;
        }
        if !self.persist() {
            self.store = previous_store;
            return RelaunchAttempt::PersistFailed;
        }
        self.launch_session_record_attempt(session_id, LaunchFocus::Keep)
    }
}
