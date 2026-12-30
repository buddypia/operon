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
    pub(crate) opencode_db: Option<PathBuf>,
}

#[cfg(test)]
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
    recover_cli_conversation_in_workspaces(
        claude_registry,
        claude_projects,
        codex_sessions,
        codex_title_index,
        antigravity_history,
        None,
        source,
        provider,
        &[workspace.to_path_buf()],
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn recover_cli_conversation_in_workspaces(
    claude_registry: Option<&Path>,
    claude_projects: Option<&Path>,
    codex_sessions: Option<&Path>,
    codex_title_index: Option<&Path>,
    antigravity_history: Option<&Path>,
    opencode_db: Option<&Path>,
    source: &Session,
    provider: CliProvider,
    workspaces: &[PathBuf],
) -> UiResult<Option<CliSession>> {
    let expanded = expanded_recovery_workspaces(workspaces);
    if expanded.is_empty() {
        return Ok(None);
    }
    let started_at = source.launched_at.unwrap_or(source.created_at);
    let adopted_from_terminal = terminal_provenance(source).is_some();
    let skew_seconds = if adopted_from_terminal {
        TERMINAL_ADOPT_POLL_SKEW_SECONDS
    } else {
        MANAGED_SESSION_CLOCK_SKEW_SECONDS
    };
    match provider {
        CliProvider::Claude => {
            let (Some(registry_root), Some(projects_root)) = (claude_registry, claude_projects)
            else {
                return Ok(None);
            };
            let tmux_name = (!source.tmux_name.is_empty()).then_some(source.tmux_name.as_str());
            match registered_claude_conversation_in_workspaces(
                registry_root,
                &expanded,
                started_at,
                None,
                tmux_name,
                skew_seconds,
            )? {
                RegisteredConversationMatch::Named {
                    session_id: registered,
                    workspace: reg_workspace,
                    ..
                } => {
                    let mut search_workspaces = Vec::with_capacity(expanded.len() + 1);
                    search_workspaces.push(reg_workspace);
                    search_workspaces.extend(expanded.iter().cloned());
                    if claude_transcript_path_in_workspaces(
                        projects_root,
                        &search_workspaces,
                        &registered,
                    )
                    .is_none()
                    {
                        return Ok(None);
                    }
                    let mut unnamed = source.clone();
                    unnamed.native_session_id = None;
                    return corrected_managed_claude_conversation_in_workspaces(
                        registry_root,
                        projects_root,
                        &unnamed,
                        &search_workspaces,
                        None,
                    );
                }
                RegisteredConversationMatch::Unknown => {}
            }
            recover_managed_claude_session_in_workspaces(
                projects_root,
                &expanded,
                started_at,
                &source.goal,
                skew_seconds,
            )
        }
        CliProvider::Codex => match (codex_sessions, codex_title_index) {
            (Some(sessions_root), Some(title_index)) => {
                recover_managed_codex_session_in_workspaces(
                    sessions_root,
                    title_index,
                    &expanded,
                    started_at,
                    skew_seconds,
                )
            }
            _ => Ok(None),
        },
        CliProvider::Gemini => match antigravity_history {
            Some(history_path) => recover_managed_antigravity_session_in_workspaces(
                history_path,
                &expanded,
                started_at,
                skew_seconds,
            ),
            None => Ok(None),
        },
        CliProvider::OpenCode => match opencode_db {
            Some(database) => {
                recover_managed_opencode_session_in(database, &expanded, started_at, skew_seconds)
            }
            None => Ok(None),
        },
        // Launched with an ID Operon chose or host-managed; nothing to scan without one.
        CliProvider::Grok => Ok(None),
    }
}

/// Whether a launch brings its session forward — selects it, shows the
/// session page, and says it is starting — or starts it where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LaunchFocus {
    Bring,
    Keep,
}

/// Whether a launch hands the session's request to its CLI. An automatic start
/// on a new conversation withholds it (change 436): the request may have been
/// carried out before the terminal went away, and nobody asked for it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LaunchRequest {
    Send,
    Withhold,
}

impl LaunchRequest {
    /// The session as its launch is given it. The stored record is not this copy.
    pub(crate) fn given(self, mut session: Session) -> Session {
        if self == Self::Withhold {
            session.goal.clear();
        }
        session
    }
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
        /// Verified working directory where the provider created or tracks the
        /// conversation, preferred on relaunch so worktree switches do not
        /// break resume.
        cwd: Option<PathBuf>,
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

/// Whether an agent kind is a terminal no CLI has been seen in: one the person
/// opened, or one found running after a restart.
pub(crate) fn is_plain_terminal(agent: &str) -> bool {
    matches!(agent, "terminal" | "existing terminal")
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
    FreshConversation,
}

/// The sessions a batch brought back as something other than what they were,
/// by name, for the toasts that say so.
#[derive(Debug, Default)]
struct ReplacedSessions {
    /// Reopened as a plain terminal.
    shells: Vec<String>,
    /// The same CLI on a new conversation (change 436).
    fresh: Vec<String>,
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
                    self.notice_failed(tf!(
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
            stored.native_session_cwd = None;
            stored.origin = Some(origin);
        }
        let attempt = self.launch_session_record_attempt(session_id, LaunchFocus::Keep);
        if attempt != RelaunchAttempt::Launched {
            self.store = previous_store;
            return attempt;
        }
        self.forget_cli_state(session_id);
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
            let status = self.hook_status.get(&id);
            // A turn whose answer is out sits still while its agents work.
            let activity = self
                .session_activity_for(id)
                .filter(|_| !status.is_some_and(|status| status.background))
                .unwrap_or(AgentActivity::Idle);
            let hook_updated_at = status.map(|h| h.received_at);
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
                        to_restore.push((id, self.shown_title(session), session.tmux_name.clone()));
                    } else {
                        to_schedule.push((id, self.shown_title(session)));
                    }
                } else {
                    let tracker = self.hang_trackers.entry(id).or_default();
                    if !tracker.warned {
                        tracker.warned = true;
                        warnings.push(self.shown_title(session));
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
            self.notice_failed(tf!(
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
        let ended_at = crate::now();
        let lost_ids: Vec<Uuid> = sessions.iter().map(|(id, _)| *id).collect();
        for id in lost_ids {
            self.record_terminal_capture_missing(id);
            self.record_session_ended_now(id, ended_at);
        }
        let _ = self.persist();
        self.save_auto_cleanup_if_dirty();
        let mut persistent_notice = self.store_retry_pending;
        let mut replaced = ReplacedSessions::default();
        let (_, restored_names) =
            self.restore_forced_batch(sessions, now, &mut persistent_notice, &mut replaced);
        if !persistent_notice && !self.store_retry_pending {
            self.emit_hung_restore_toast(&restored_names);
            self.emit_replaced_toasts(&replaced);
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
            self.notice_failed(tf!(
                "{name} は自動復元のあとも繰り返し終了したため、自動での復元を止めました。「再試行」か「会話 ID から再開」を押すと再開できます。",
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
                restore.push((id, self.shown_title(session)));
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

    /// Deduplicated candidate directories to search when recovering or
    /// resuming a session's provider conversation: `native_session_cwd` first,
    /// then `worktree_path`, then the owning project's launch directory.
    pub(crate) fn session_recovery_workspaces(&self, session: &Session) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut push_unique = |path: PathBuf| {
            if !path.as_os_str().is_empty() && !out.contains(&path) {
                out.push(path);
            }
        };
        if let Some(cwd) = &session.native_session_cwd {
            push_unique(cwd.clone());
        }
        if let Some(worktree) = &session.worktree_path {
            push_unique(worktree.clone());
        }
        if let Some(project_dir) = self
            .store
            .projects
            .iter()
            .find(|project| project.id == session.project_id)
            .and_then(Project::launch_directory)
        {
            push_unique(project_dir);
        }
        out
    }

    pub(crate) fn can_attempt_session_relaunch(&self, session: &Session) -> bool {
        relaunch_kind(session).is_some()
            || (cli_provider_for_agent(&session.agent).is_some()
                && self
                    .session_recovery_workspaces(session)
                    .iter()
                    .any(|path| path.is_dir()))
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

    /// Whether an open CLI tab with no conversation to reopen may start its CLI
    /// again on a new one (change 436). Only when its terminal is gone, as every
    /// one is after macOS itself went down: the tab would show nothing but that
    /// it ended. A dead pane still holds what the CLI said last, so it stays.
    pub(crate) fn can_start_fresh_conversation(&self, session: &Session) -> bool {
        self.terminal_capture_missing.contains(&session.id)
            && self.session_is_open(session.id)
            && cli_provider_for_agent(&session.agent)
                .is_some_and(|provider| self.tools.missing_session_tools(provider).is_empty())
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

    fn recover_cli_conversation_for_session_workspaces(
        &self,
        source: &Session,
        provider: CliProvider,
        workspaces: &[PathBuf],
    ) -> UiResult<Option<CliSession>> {
        #[cfg(test)]
        if let Some(roots) = &self.cli_recovery_roots {
            return recover_cli_conversation_in_workspaces(
                roots.claude_registry.as_deref(),
                roots.claude_projects.as_deref(),
                roots.codex_sessions.as_deref(),
                roots.codex_title_index.as_deref(),
                roots.antigravity_history.as_deref(),
                roots.opencode_db.as_deref(),
                source,
                provider,
                workspaces,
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
        let opencode_db = home.as_ref().map(|h| opencode_database_path(h));
        recover_cli_conversation_in_workspaces(
            claude_registry.as_deref(),
            claude_projects.as_deref(),
            codex_sessions.as_deref(),
            codex_index.as_deref(),
            antigravity_history.as_deref(),
            opencode_db.as_deref(),
            source,
            provider,
            workspaces,
        )
    }

    pub(crate) fn resolve_or_recover_native_session(
        &self,
        source: &Session,
        provider: CliProvider,
        workspace: &Path,
    ) -> Result<Option<NativeResume>, String> {
        let mut workspaces = Vec::new();
        let mut push_ws = |path: PathBuf| {
            if !path.as_os_str().is_empty() && !workspaces.contains(&path) {
                workspaces.push(path);
            }
        };
        if let Some(native_cwd) = &source.native_session_cwd {
            push_ws(native_cwd.clone());
        }
        if !workspace.as_os_str().is_empty() {
            push_ws(workspace.to_path_buf());
        }
        for candidate in self.session_recovery_workspaces(source) {
            push_ws(candidate);
        }
        let expanded = expanded_recovery_workspaces(&workspaces);
        let launch_roots = session_launch_roots(&self.store.projects, source.project_id);
        let pick_owned_cwd = |candidates: &[Option<PathBuf>]| -> Option<PathBuf> {
            candidates.iter().flatten().find_map(|candidate| {
                (candidate.is_dir() && session_path_owner(&launch_roots, candidate).is_some())
                    .then(|| candidate.clone())
            })
        };
        let project_launch_dir = self
            .store
            .projects
            .iter()
            .find(|project| project.id == source.project_id)
            .and_then(Project::launch_directory);

        let explicit_or_command_id = source
            .native_session_id
            .clone()
            .or_else(|| native_session_id_from_agent_command(provider, &source.agent_command));
        let mut recovered_cwd: Option<PathBuf> = None;
        let (native_session_id, native_session_path) =
            if let Some(native_id) = explicit_or_command_id {
                if !is_safe_cli_session_id(&native_id) {
                    return Err(tr("保存されている会話 ID は安全に実行できません。").into());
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
                    .filter(|path| path.is_file())
                    .or_else(|| {
                        #[cfg(test)]
                        if provider == CliProvider::Claude {
                            if let Some(projects_root) = self
                                .cli_recovery_roots
                                .as_ref()
                                .and_then(|roots| roots.claude_projects.as_deref())
                            {
                                return claude_transcript_path_in_workspaces(
                                    projects_root,
                                    &expanded,
                                    &native_id,
                                )
                                .map(|(path, _)| path);
                            }
                        }
                        native_session_path_for_workspaces(provider, &expanded, &native_id)
                    });
                let corrected = {
                    #[cfg(test)]
                    if let Some(roots) = &self.cli_recovery_roots {
                        if let (Some(registry_root), Some(projects_root)) = (
                            roots.claude_registry.as_deref(),
                            roots.claude_projects.as_deref(),
                        ) {
                            corrected_managed_claude_conversation_in_workspaces(
                                registry_root,
                                projects_root,
                                source,
                                &expanded,
                                recorded_transcript.as_deref(),
                            )
                        } else {
                            Ok(None)
                        }
                    } else if let (Some(registry_root), Some(projects_root)) =
                        (claude_session_registry_root(), claude_projects_root())
                    {
                        corrected_managed_claude_conversation_in_workspaces(
                            &registry_root,
                            &projects_root,
                            source,
                            &expanded,
                            recorded_transcript.as_deref(),
                        )
                    } else {
                        Ok(None)
                    }
                    #[cfg(not(test))]
                    if let (Some(registry_root), Some(projects_root)) =
                        (claude_session_registry_root(), claude_projects_root())
                    {
                        corrected_managed_claude_conversation_in_workspaces(
                            &registry_root,
                            &projects_root,
                            source,
                            &expanded,
                            recorded_transcript.as_deref(),
                        )
                    } else {
                        Ok(None)
                    }
                };
                match corrected {
                    Ok(Some(found)) => {
                        recovered_cwd = found.cwd;
                        (found.native_id, Some(found.path))
                    }
                    Ok(None) => (native_id, recorded_transcript),
                    Err(error) => {
                        return Err(tf!(
                            "このターミナルの実際の会話を特定できませんでした: {error}",
                            error = error
                        ));
                    }
                }
            } else {
                let Some(found) = self.recover_cli_conversation_for_session_workspaces(
                    source,
                    provider,
                    &workspaces,
                )?
                else {
                    return Ok(None);
                };
                if !is_safe_cli_session_id(&found.native_id) {
                    return Err(tr("保存されている会話 ID は安全に実行できません。").into());
                }
                let missing = self.tools.missing_session_tools(provider);
                if !missing.is_empty() {
                    return Err(tf!(
                        "この会話を再開するには {tools} が PATH 上に必要です。",
                        tools = missing.join(tr(" と "))
                    ));
                }
                recovered_cwd = found.cwd;
                (found.native_id, Some(found.path))
            };

        if !is_safe_cli_session_id(&native_session_id) {
            return Err(tr("保存されている会話 ID は安全に実行できません。").into());
        }
        // Neither keeps a transcript file Operon reads. OpenCode's database says
        // whether the conversation is there; Grok Build's are kept by Grok
        // Build, and its own `--resume` is the only judge of one.
        match provider {
            CliProvider::OpenCode | CliProvider::Grok => {
                #[cfg(test)]
                let opencode_db = self
                    .cli_recovery_roots
                    .as_ref()
                    .and_then(|roots| roots.opencode_db.as_deref());
                #[cfg(not(test))]
                let opencode_db: Option<&Path> = None;
                let found = if provider == CliProvider::Grok {
                    true
                } else if let Some(db) = opencode_db {
                    opencode_session_exists_in(db, &native_session_id)
                } else {
                    opencode_session_exists(&native_session_id)
                };
                if !found {
                    return Ok(Some(NativeResume::NoTranscript));
                }
                let provider_cwd = if provider == CliProvider::OpenCode {
                    if let Some(db) = opencode_db {
                        opencode_session_directory_in(db, &native_session_id)
                    } else {
                        opencode_session_directory(&native_session_id)
                    }
                } else {
                    None
                };
                let resume_cwd = pick_owned_cwd(&[
                    recovered_cwd,
                    provider_cwd,
                    source.native_session_cwd.clone(),
                    source.worktree_path.clone(),
                    project_launch_dir,
                ]);
                return Ok(Some(NativeResume::Ready {
                    native_id: native_session_id,
                    path: None,
                    repaired_bytes: None,
                    cwd: resume_cwd,
                }));
            }
            _ => {}
        }
        let readiness = match native_session_path.as_deref().filter(|path| path.is_file()) {
            Some(path) => check_transcript_resume_readiness(path),
            None => validate_session_transcript_for_resume(
                provider,
                workspace,
                &native_session_id,
                native_session_path.as_deref(),
            ),
        };
        Ok(Some(match readiness {
            TranscriptResumeReadiness::Ready(path) => {
                let provider_cwd = match provider {
                    CliProvider::Claude => claude_transcript_cwd(&path).or_else(|| {
                        let parent_name = path.parent()?.file_name()?.to_str()?;
                        expanded
                            .iter()
                            .find(|ws| encode_claude_project_path(ws) == parent_name)
                            .cloned()
                    }),
                    CliProvider::Codex => codex_transcript_cwd(&path),
                    _ => None,
                };
                let resume_cwd = pick_owned_cwd(&[
                    recovered_cwd,
                    provider_cwd,
                    source.native_session_cwd.clone(),
                    source.worktree_path.clone(),
                    project_launch_dir,
                ]);
                NativeResume::Ready {
                    native_id: native_session_id,
                    path: Some(path),
                    repaired_bytes: None,
                    cwd: resume_cwd,
                }
            }
            TranscriptResumeReadiness::Sanitized {
                path,
                removed_bytes,
            } => {
                let provider_cwd = match provider {
                    CliProvider::Claude => claude_transcript_cwd(&path).or_else(|| {
                        let parent_name = path.parent()?.file_name()?.to_str()?;
                        expanded
                            .iter()
                            .find(|ws| encode_claude_project_path(ws) == parent_name)
                            .cloned()
                    }),
                    CliProvider::Codex => codex_transcript_cwd(&path),
                    _ => None,
                };
                let resume_cwd = pick_owned_cwd(&[
                    recovered_cwd,
                    provider_cwd,
                    source.native_session_cwd.clone(),
                    source.worktree_path.clone(),
                    project_launch_dir,
                ]);
                NativeResume::Ready {
                    native_id: native_session_id,
                    path: Some(path),
                    repaired_bytes: Some(removed_bytes),
                    cwd: resume_cwd,
                }
            }
            TranscriptResumeReadiness::EmptyOrMissing => NativeResume::NoTranscript,
        }))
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
                tr("セッションを停止しました。"),
                tr("tmux セッションは停止されました"),
            );
            self.record_session_ended_now(session_id, crate::now());
            self.save_auto_cleanup_if_dirty();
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
            self.record_terminal_capture_missing(session_id);
            self.record_session_ended_now(session_id, crate::now());
            self.save_auto_cleanup_if_dirty();
            if !self.persist() {
                self.store_retry_pending = true;
                self.notice_failed(tr("tmux が見つからないためセッションを停止扱いにしましたが、保存できませんでした。Operon が自動的に再試行します。"));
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
            .map(|session| self.shown_title(session))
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
            let attempt = self.attempt_keeping_notice(persistent_notice, |app| {
                app.relaunch_lost_session_attempt(session_id)
            });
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
        let can_start_fresh = !can_fallback
            && self
                .store
                .sessions
                .iter()
                .find(|session| session.id == session_id)
                .is_some_and(|session| self.can_start_fresh_conversation(session));
        let (attempt, outcome) = if can_fallback {
            let attempt = self.attempt_keeping_notice(persistent_notice, |app| {
                app.reopen_exited_session_as_shell_attempt(session_id)
            });
            (attempt, RecoveryOutcome::FallbackShell)
        } else if can_start_fresh {
            let attempt = self.attempt_keeping_notice(persistent_notice, |app| {
                app.start_fresh_conversation_attempt(
                    session_id,
                    LaunchFocus::Keep,
                    LaunchRequest::Withhold,
                )
            });
            (attempt, RecoveryOutcome::FreshConversation)
        } else {
            return RecoveryOutcome::NotRecovered;
        };
        match attempt {
            RelaunchAttempt::Launched => {
                self.record_auto_restore(session_id, now);
                outcome
            }
            RelaunchAttempt::PersistFailed => RecoveryOutcome::PersistFailed,
            RelaunchAttempt::LaunchRefused | RelaunchAttempt::ConversationUnavailable => {
                RecoveryOutcome::NotRecovered
            }
        }
    }

    /// Runs one automatic attempt and leaves the notice on screen as it was,
    /// unless the attempt raised one of its own, which then stays.
    fn attempt_keeping_notice(
        &mut self,
        persistent_notice: &mut bool,
        attempt: impl FnOnce(&mut Self) -> RelaunchAttempt,
    ) -> RelaunchAttempt {
        let saved_notice = self.notice.take();
        let attempt = attempt(self);
        if self.notice.is_some() {
            self.brief_notice = None;
            *persistent_notice = true;
        } else {
            self.notice = saved_notice;
        }
        attempt
    }

    /// Starts a CLI session whose conversation cannot be reopened on a new one:
    /// the same record, tab, kind and launch options (change 436). A CLI that
    /// names its own conversations keeps the recorded ID until it reports the
    /// new one. Rolls the record back when the launch is refused or cannot be
    /// persisted.
    fn start_fresh_conversation_attempt(
        &mut self,
        session_id: Uuid,
        focus: LaunchFocus,
        request: LaunchRequest,
    ) -> RelaunchAttempt {
        let Some(session) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
        else {
            return RelaunchAttempt::LaunchRefused;
        };
        let Some(provider) = cli_provider_for_agent(&session.agent) else {
            return RelaunchAttempt::ConversationUnavailable;
        };
        let project_launch_dir = self
            .store
            .projects
            .iter()
            .find(|project| project.id == session.project_id)
            .and_then(Project::launch_directory)
            .filter(|path| path.is_dir());
        let previous_store = self.store.clone();
        if let Some(stored) = self
            .store
            .sessions
            .iter_mut()
            .find(|stored| stored.id == session_id)
        {
            let (command, conversation) =
                fresh_launch_command(&stored.agent, &stored.agent_command, Uuid::new_v4());
            if conversation.is_some() {
                stored.native_session_id = conversation;
                stored.native_session_path = None;
                stored.native_session_cwd = None;
            } else if stored.native_session_id.is_none() {
                stored.native_session_id =
                    native_session_id_from_agent_command(provider, &stored.agent_command);
            }
            stored.agent_command = command;
            if stored
                .worktree_path
                .as_deref()
                .is_none_or(|path| !path.is_dir())
                && project_launch_dir.is_some()
            {
                stored.worktree_path = project_launch_dir;
            }
        }
        let attempt = self.launch_session_record_with(session_id, focus, request);
        if attempt != RelaunchAttempt::Launched {
            self.store = previous_store;
        }
        attempt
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

    fn emit_replaced_toasts(&mut self, replaced: &ReplacedSessions) {
        self.emit_fallback_shell_toast(&replaced.shells);
        self.emit_fresh_conversation_toast(&replaced.fresh);
    }

    fn emit_fresh_conversation_toast(&mut self, names: &[String]) {
        match names {
            [] => {}
            [name] => self.notice_briefly(tf!(
                "再開できる会話がなかったため、新しい会話で開き直しました: {name}",
                name = name
            )),
            many => self.notice_briefly(tf!(
                "再開できる会話がなかったため、{count} 件を新しい会話で開き直しました。",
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
        replaced: &mut ReplacedSessions,
    ) -> HashSet<Uuid> {
        let mut started = HashSet::new();
        for id in ids {
            let name = self
                .store
                .sessions
                .iter()
                .find(|session| session.id == id)
                .map(|session| self.shown_title(session))
                .unwrap_or_default();
            match self.recover_session_or_fallback_shell(id, now, persistent_notice) {
                RecoveryOutcome::Resumed => {
                    self.lost_tabs_on_load.remove(&id);
                    started.insert(id);
                }
                RecoveryOutcome::FallbackShell => {
                    self.lost_tabs_on_load.remove(&id);
                    replaced.shells.push(name);
                }
                RecoveryOutcome::FreshConversation => {
                    self.lost_tabs_on_load.remove(&id);
                    replaced.fresh.push(name);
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
        replaced: &mut ReplacedSessions,
    ) -> (HashSet<Uuid>, Vec<String>) {
        let mut restored_ids = HashSet::new();
        let mut restored_names = Vec::new();
        for (id, name) in sessions {
            match self.recover_session_or_fallback_shell(id, now, persistent_notice) {
                RecoveryOutcome::Resumed => {
                    restored_ids.insert(id);
                    restored_names.push(name);
                }
                RecoveryOutcome::FallbackShell => replaced.shells.push(name),
                RecoveryOutcome::FreshConversation => replaced.fresh.push(name),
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
        let mut replaced = ReplacedSessions::default();
        let started = self.relaunch_remembered_batch(ids, now, persistent_notice, &mut replaced);
        if !*persistent_notice && !self.store_retry_pending {
            self.emit_startup_relaunch_toast(started.len());
            self.emit_replaced_toasts(&replaced);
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
        let mut replaced = ReplacedSessions::default();
        let (restored_ids, restored_names) =
            self.restore_forced_batch(sessions, now, persistent_notice, &mut replaced);
        if !*persistent_notice && !self.store_retry_pending {
            self.emit_forced_restore_toast(&restored_names);
            self.emit_replaced_toasts(&replaced);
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
                    let warning = tf!("停止復旧用メタデータは書き込まれましたが、ディスクに保存されたことを確認できませんでした。Operon が自動的に再試行します。エラー: {error}", error = error);
                    self.durability_warning = Some(warning);
                }
                Err(error) => {
                    self.store_retry_pending = true;
                    self.brief_notice = None;
                    self.notice_failed(tf!("セッション状態は保存しましたが、停止復旧用メタデータが保留中です。Operon が自動的に再試行します。エラー: {error}", error = error));
                    persistent_notice = true;
                }
            }
        }
        for (id, status) in finished_setups {
            self.setup_sessions.remove(&id);
            match status {
                Some(0) => self.notice_briefly(tr("セットアップが完了しました。")),
                Some(code) => self.notice_failed(tf!(
                    "セットアップが終了コード {p0} で終わりました。セッションを開いて確認してください。",
                    p0 = code
                )),
                None => self.notice_failed(tr(
                    "セットアップがどう終わったか読み取れませんでした。セッションを開いて確認してください。",
                )),
            }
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
        let mut replaced = ReplacedSessions::default();
        let mut relaunched_ids =
            self.relaunch_remembered_batch(relaunch, now, &mut persistent_notice, &mut replaced);
        let (forced_ids, forced_names) =
            self.restore_forced_batch(forced_restore, now, &mut persistent_notice, &mut replaced);
        let startup_count = relaunched_ids.len();
        relaunched_ids.extend(forced_ids);
        if !persistent_notice && !self.store_retry_pending {
            self.emit_startup_relaunch_toast(startup_count);
            self.emit_forced_restore_toast(&forced_names);
            self.emit_replaced_toasts(&replaced);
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
    /// whose transcript was never written is `ConversationUnavailable`, which
    /// `recover_session_or_fallback_shell` answers with a new one.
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
            if session.worktree_path.as_deref().is_none_or(|p| !p.is_dir()) {
                let project_launch_dir = self
                    .store
                    .projects
                    .iter()
                    .find(|project| project.id == session.project_id)
                    .and_then(Project::launch_directory)
                    .filter(|p| p.is_dir());
                if let Some(fallback) = project_launch_dir {
                    let previous_store = self.store.clone();
                    if let Some(stored) = self
                        .store
                        .sessions
                        .iter_mut()
                        .find(|stored| stored.id == session_id)
                    {
                        stored.worktree_path = Some(fallback);
                    }
                    if !self.persist() {
                        self.store = previous_store;
                        return RelaunchAttempt::PersistFailed;
                    }
                }
            }
            return self.launch_session_record_attempt(session_id, LaunchFocus::Keep);
        }
        let Some(provider) = cli_provider_for_agent(&session.agent) else {
            return RelaunchAttempt::ConversationUnavailable;
        };
        let workspace = self.session_workspace_path(&session);
        let (native_id, path, cwd) =
            match self.resolve_or_recover_native_session(&session, provider, &workspace) {
                Ok(Some(NativeResume::Ready {
                    native_id,
                    path,
                    cwd,
                    ..
                })) => (native_id, path, cwd),
                Ok(Some(NativeResume::NoTranscript)) | Ok(None) => {
                    return RelaunchAttempt::ConversationUnavailable;
                }
                // Not the same as having none (change 436): there may be one
                // that could not be read or told from another, and a new
                // conversation in its place would lose the way back to it.
                Err(notice) => {
                    self.notice_failed(notice);
                    return RelaunchAttempt::LaunchRefused;
                }
            };
        let project_launch_dir = self
            .store
            .projects
            .iter()
            .find(|project| project.id == session.project_id)
            .and_then(Project::launch_directory)
            .filter(|p| p.is_dir());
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
            if cwd.is_some() {
                stored.native_session_cwd = cwd.clone();
            }
            if stored.worktree_path.as_deref().is_none_or(|p| !p.is_dir()) {
                if let Some(fallback) = cwd.filter(|p| p.is_dir()).or(project_launch_dir) {
                    stored.worktree_path = Some(fallback);
                }
            }
        }
        if !self.persist() {
            self.store = previous_store;
            return RelaunchAttempt::PersistFailed;
        }
        self.launch_session_record_attempt(session_id, LaunchFocus::Keep)
    }

    /// Applies an observed foreground CLI reading (`provider`, optional real
    /// `started_at`, `cwd`, and explicit resume/session ID) without any disk
    /// or process I/O on the UI thread.
    pub(crate) fn adopt_terminal_cli_observed(
        &mut self,
        session_id: Uuid,
        obs: AdoptedCliObservation,
    ) {
        // Asked before the store is cloned: every poll repeats the reading.
        let Some(index) = self.store.sessions.iter().position(|session| {
            if session.id != session_id || terminal_provenance(session).is_none() {
                return false;
            }
            let kind_changed = session.agent != obs.provider.agent();
            if kind_changed {
                return true;
            }
            let new_explicit_id = obs.native_session_id.is_some()
                && session.native_session_id != obs.native_session_id;
            let newer_run = obs.started_at.is_some_and(|started| {
                session.launched_at.is_some_and(|prev| {
                    started > prev.saturating_add(MANAGED_SESSION_CLOCK_SKEW_SECONDS)
                })
            });
            let missing_cwd = session.native_session_cwd.is_none() && obs.cwd.is_some();
            let missing_launched = session.launched_at.is_none() && obs.started_at.is_some();
            new_explicit_id || newer_run || missing_cwd || missing_launched
        }) else {
            return;
        };
        let previous_store = self.store.clone();
        let kind_changed = self.store.sessions[index].agent != obs.provider.agent();
        let sync_cwd = {
            let session = &mut self.store.sessions[index];
            let new_explicit_id = obs.native_session_id.is_some()
                && session.native_session_id != obs.native_session_id;
            let newer_run = obs.started_at.is_some_and(|started| {
                session.launched_at.is_some_and(|prev| {
                    started > prev.saturating_add(MANAGED_SESSION_CLOCK_SKEW_SECONDS)
                })
            });
            if kind_changed {
                take_cli_kind(session, obs.provider);
                session.launched_at = Some(obs.started_at.unwrap_or_else(now));
                session.native_session_id = obs.native_session_id.clone();
                session.native_session_path = None;
                session.native_session_cwd = obs.cwd.clone();
            } else if new_explicit_id || newer_run {
                if let Some(started) = obs.started_at {
                    session.launched_at = Some(started);
                }
                session.native_session_id = obs.native_session_id.clone();
                session.native_session_path = None;
                if obs.cwd.is_some() {
                    session.native_session_cwd = obs.cwd.clone();
                }
            } else {
                if session.launched_at.is_none() {
                    session.launched_at = obs.started_at;
                }
                if session.native_session_cwd.is_none() && obs.cwd.is_some() {
                    session.native_session_cwd = obs.cwd.clone();
                }
            }
            obs.cwd
                .filter(|cwd| session.worktree_path.as_deref() != Some(cwd.as_path()))
        };
        if !self.persist() {
            self.store = previous_store;
            return;
        }
        // What the CLI before it was doing is not what this one is doing.
        if kind_changed {
            let facts = self.pane_facts.entry(session_id).or_default();
            let heard = facts.owner.as_ref().map(|owner| owner.source);
            if heard != Some(obs.provider) {
                facts.owner = None;
                self.forget_cli_state(session_id);
            }
        }
        if let Some(cwd) = sync_cwd {
            self.request_session_workspace_sync(
                session_id,
                HookWorkspaceHint {
                    explicit_path: None,
                    explicit_branch: None,
                    cwd: Some(cwd),
                    command: None,
                    mentions_worktree: false,
                },
            );
        }
    }

    /// Applies pre-filtered owned working directories for live plain terminals
    /// whose `#{pane_current_path}` moved, persisting once per batch with no
    /// disk or git I/O on the UI thread.
    pub(crate) fn apply_plain_terminal_cwds(&mut self, pane_cwds: &[(Uuid, PathBuf)]) {
        let mut updates: Vec<(usize, PathBuf)> = Vec::new();
        for (session_id, cwd) in pane_cwds {
            if cwd.as_os_str().is_empty() {
                continue;
            }
            let Some(index) = self.store.sessions.iter().position(|session| {
                session.id == *session_id
                    && session.status == SessionStatus::Active
                    && is_plain_terminal(&session.agent)
                    && session.worktree_path.as_deref() != Some(cwd.as_path())
            }) else {
                continue;
            };
            updates.push((index, cwd.clone()));
        }
        if updates.is_empty() {
            return;
        }
        let previous_store = self.store.clone();
        for (index, cwd) in updates {
            self.store.sessions[index].worktree_path = Some(cwd);
        }
        if !self.persist() {
            self.store = previous_store;
        }
    }

    /// Everything a resume checks before it reopens a conversation: an ID that
    /// is safe to put on a command line, the tools on `PATH`, the identity
    /// Claude actually holds for this terminal, and a transcript that exists
    /// (repaired when its last line was cut off). The manual 「再開」 and the
    /// relaunch at start-up both reopen through this. `Err` is the sentence
    /// that says why not.
    pub(crate) fn prepare_native_resume(
        &self,
        source: &Session,
        provider: CliProvider,
    ) -> Result<NativeResume, String> {
        let workspace = self.session_workspace_path(source);
        self.resolve_or_recover_native_session(source, provider, &workspace)?
            .ok_or_else(|| {
                tr("このターミナルには会話 ID がまだ保存されていません。初回起動の完了を待つか、ローカル CLI セッションを検出してください。")
                    .into()
            })
    }

    pub(crate) fn resume_managed_native_session(&mut self, source_id: Uuid) {
        self.clear_auto_restore_cooldown(source_id);
        let Some(source) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == source_id)
            .cloned()
        else {
            return;
        };
        let Some(provider) = cli_provider_for_agent(&source.agent) else {
            return;
        };
        let (native_session_id, native_session_path, resume_cwd) = match self
            .prepare_native_resume(&source, provider)
        {
            Err(notice) => {
                self.notice_failed(notice);
                return;
            }
            Ok(NativeResume::NoTranscript) => {
                self.notice = Some(
                        tr("会話ログが記録される前に終了したため、会話 ID からの再開はできません。新しいセッションとして開始します。")
                            .into(),
                    );
                // Not `start_session`: for a stopped session with an ID
                // that hands it straight back here, until the stack runs
                // out (change 270).
                self.start_fresh_conversation_attempt(
                    source_id,
                    LaunchFocus::Bring,
                    LaunchRequest::Send,
                );
                return;
            }
            Ok(NativeResume::Ready {
                native_id,
                path,
                repaired_bytes,
                cwd,
            }) => {
                if let Some(removed_bytes) = repaired_bytes {
                    self.notice = Some(tf!(
                            "強制終了で破損したトランスクリプトの末尾（{removed_bytes} バイト）を安全に修復して再開します。",
                            removed_bytes = removed_bytes
                        ));
                }
                (native_id, path, cwd)
            }
        };
        let project_launch_dir = self
            .store
            .projects
            .iter()
            .find(|project| project.id == source.project_id)
            .and_then(Project::launch_directory)
            .filter(|path| path.is_dir());
        let id = Uuid::new_v4();
        let tmux_name = managed_tmux_name(id);
        let name = self.shown_title(&source);
        let worktree_path = source
            .worktree_path
            .filter(|path| path.is_dir())
            .or_else(|| resume_cwd.clone().filter(|path| path.is_dir()))
            .or(project_launch_dir);
        let native_session_cwd = resume_cwd.or(source.native_session_cwd);
        let previous_store = self.store.clone();
        self.store.sessions.push(Session {
            id,
            project_id: source.project_id,
            // Reopening a conversation keeps its title: naming the mechanism
            // would only push the subject of the work out of view, and every
            // resumed session would read the same way.
            name,
            goal: source.goal,
            agent: provider.agent().into(),
            tmux_name,
            created_at: now(),
            launched_at: None,
            status: SessionStatus::Starting,
            worktree_path,
            branch: source.branch,
            // Reopening the conversation reopens the agent that was having it:
            // the model, the mode, and the switches this terminal was launched
            // with travel with the resume, minus the ones that would contradict
            // it.
            agent_command: resume_command_with_launch_options(
                provider,
                &source.agent,
                &source.agent_command,
                &native_session_id,
            ),
            native_session_id: Some(native_session_id),
            native_session_path,
            native_session_cwd,
            origin: Some(SessionOrigin::Resumed { from: provider }),
            depends_on: Vec::new(),
            auto_named: false,
        });
        if !self.persist() {
            self.store = previous_store;
            return;
        }
        // Change 027 made a resume carry the options its launch was started
        // with. The login is one of those: reopening a work conversation under
        // a personal account is a refusal at best, and a second conversation
        // nobody meant to start at worst.
        self.remember_session_account(id, self.accounts.account_of_session(source_id));
        self.start_session(id);
    }
}

/// Filters polled plain-terminal working directories off the UI thread,
/// keeping only existing directories owned by a registered project (or its
/// linked worktrees) that differ from the stored `worktree_path`.
pub(crate) fn filter_owned_plain_terminal_cwds(
    pane_cwds: &[(Uuid, PathBuf)],
    plain_sessions: &[(Uuid, Uuid, Option<PathBuf>)],
    projects: &[Project],
) -> Vec<(Uuid, PathBuf)> {
    let mut kept = Vec::new();
    for (session_id, cwd) in pane_cwds {
        if cwd.as_os_str().is_empty() {
            continue;
        }
        let Some((_, project_id, current_worktree)) =
            plain_sessions.iter().find(|(id, _, _)| id == session_id)
        else {
            continue;
        };
        if current_worktree.as_deref() == Some(cwd.as_path()) {
            continue;
        }
        let roots = session_launch_roots(projects, *project_id);
        if cwd.is_dir() && session_path_owner(&roots, cwd).is_some() {
            kept.push((*session_id, cwd.clone()));
        }
    }
    kept
}
