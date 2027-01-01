//! The snapshot `Operon agents` reads (change 309): every live session and
//! the state the window shows for it, written beside the store whenever that
//! changes, and its time refreshed on a heartbeat by the writer thread.

use crate::app::session_order::hash_session_origin;
use crate::*;
use std::hash::{Hash, Hasher};
use std::sync::mpsc;

/// What the writer thread is asked to do, in the order it was asked.
pub(crate) enum AgentSnapshotWrite {
    Write(AgentSnapshot),
    Remove,
}

/// One thread owns the file, so a removal at quit cannot be overtaken by a
/// write that was still in flight.
pub(crate) struct AgentSnapshotWriter {
    sender: mpsc::Sender<AgentSnapshotWrite>,
    handle: thread::JoinHandle<()>,
}

impl AgentSnapshotWriter {
    pub(crate) fn start(path: PathBuf) -> Self {
        let (sender, receiver) = mpsc::channel();
        let handle = thread::spawn(move || {
            apply_agent_snapshot_writes(
                &path,
                receiver,
                Duration::from_secs(AGENTS_SNAPSHOT_HEARTBEAT_SECONDS),
                &mut now,
            );
        });
        Self { sender, handle }
    }

    pub(crate) fn write(&self, snapshot: AgentSnapshot) {
        let _ = self.sender.send(AgentSnapshotWrite::Write(snapshot));
    }

    /// Removes the file after every earlier write and waits for that to be
    /// done.
    pub(crate) fn finish(self) {
        let _ = self.sender.send(AgentSnapshotWrite::Remove);
        drop(self.sender);
        let _ = self.handle.join();
    }
}

/// The writer thread's whole life: each request in turn, until the sender is
/// gone. With nothing asked for `heartbeat`, the last snapshot is written again
/// under a new time, so its age says Operon is still running even while the
/// window is not drawing. A removal forgets it, so nothing brings the file
/// back. A failed write is left for the next one; the file is derived.
pub(crate) fn apply_agent_snapshot_writes(
    path: &Path,
    receiver: mpsc::Receiver<AgentSnapshotWrite>,
    heartbeat: Duration,
    clock: &mut dyn FnMut() -> u64,
) {
    let mut last: Option<AgentSnapshot> = None;
    loop {
        match receiver.recv_timeout(heartbeat) {
            Ok(AgentSnapshotWrite::Write(snapshot)) => {
                if let Ok(bytes) = serde_json::to_vec(&snapshot) {
                    let _ = write_file_atomically_no_sync(path, &bytes);
                }
                last = Some(snapshot);
            }
            Ok(AgentSnapshotWrite::Remove) => {
                last = None;
                let _ = fs::remove_file(path);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Some(snapshot) = last.as_mut() {
                    snapshot.written_at = clock();
                    if let Ok(bytes) = serde_json::to_vec(snapshot) {
                        let _ = write_file_atomically_no_sync(path, &bytes);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

impl OperonApp {
    /// Every session the workspace still holds, with the state the window
    /// shows for it.
    pub(crate) fn agent_snapshot(&self, written_at: u64) -> AgentSnapshot {
        let projects = self
            .store
            .projects
            .iter()
            .map(|project| AgentProject {
                id: project.id,
                name: project.name.clone(),
                path: project.path.clone(),
            })
            .collect();
        let sessions = self
            .store
            .sessions
            .iter()
            .filter_map(|session| {
                let state = agent_state_token(self.session_status_kind_for(session))?;
                let folder = session.worktree_path.clone().or_else(|| {
                    self.store
                        .projects
                        .iter()
                        .find(|project| project.id == session.project_id)
                        .and_then(Project::launch_directory)
                })?;
                Some(AgentEntry {
                    id: session.id,
                    project_id: session.project_id,
                    name: self.shown_title(session),
                    agent: session.agent.clone(),
                    branch: session.branch.clone(),
                    folder,
                    tmux_name: session.tmux_name.clone(),
                    pane: self
                        .pane_facts
                        .get(&session.id)
                        .and_then(|facts| facts.pane.clone()),
                    conversation: self
                        .pane_facts
                        .get(&session.id)
                        .and_then(|facts| facts.owner.as_ref()?.conversation.clone())
                        .or_else(|| session.native_session_id.clone()),
                    state: state.to_owned(),
                    working_since: (state == AGENT_STATE_WORKING)
                        .then(|| self.working_since_epoch.get(&session.id).copied())
                        .flatten(),
                    context_percent: self
                        .meter
                        .by_session
                        .get(&session.id)
                        .and_then(SessionMeter::context_percent),
                })
            })
            .collect();
        AgentSnapshot {
            written_at,
            projects,
            sessions,
        }
    }

    fn agent_snapshot_fingerprint(&self) -> u64 {
        let mut h = FastHasher::new();
        std::mem::discriminant(&crate::i18n::active_language()).hash(&mut h);
        std::mem::discriminant(&self.store.language).hash(&mut h);
        self.store.projects.len().hash(&mut h);
        for project in &self.store.projects {
            project.id.hash(&mut h);
            project.name.hash(&mut h);
            project.path.hash(&mut h);
        }
        self.store.sessions.len().hash(&mut h);
        for session in &self.store.sessions {
            session.id.hash(&mut h);
            let state = agent_state_token(self.session_status_kind_for(session));
            state.hash(&mut h);
            if let Some(state_tok) = state {
                session.project_id.hash(&mut h);
                session.worktree_path.hash(&mut h);
                session.name.hash(&mut h);
                session.goal.hash(&mut h);
                session.agent.hash(&mut h);
                session.branch.hash(&mut h);
                session.tmux_name.hash(&mut h);
                session.native_session_id.hash(&mut h);
                hash_session_origin(session.origin, &mut h);
                self.session_prompt_turns
                    .get(&session.id)
                    .and_then(|turns| turns.first())
                    .map(|turn| turn.prompt.as_str())
                    .hash(&mut h);
                if let Some(facts) = self.pane_facts.get(&session.id) {
                    1u8.hash(&mut h);
                    facts.pane.hash(&mut h);
                    facts
                        .owner
                        .as_ref()
                        .and_then(|owner| owner.conversation.as_deref())
                        .hash(&mut h);
                } else {
                    0u8.hash(&mut h);
                }
                if state_tok == AGENT_STATE_WORKING {
                    self.working_since_epoch
                        .get(&session.id)
                        .copied()
                        .hash(&mut h);
                }
                self.meter
                    .by_session
                    .get(&session.id)
                    .and_then(SessionMeter::context_percent)
                    .hash(&mut h);
            }
        }
        h.finish()
    }

    /// From `logic`: at most once a second, hand a changed snapshot to the
    /// writer thread. Nothing here touches the disk; the heartbeat is the
    /// writer's.
    pub(crate) fn track_agent_snapshot(&mut self, now: Instant) {
        self.agent_snapshot_held = self.agent_snapshot_checked.is_some_and(|at| {
            now.duration_since(at) < Duration::from_secs(AGENTS_SNAPSHOT_CHECK_SECONDS)
        });
        if self.agent_snapshot_held {
            return;
        }
        self.agent_snapshot_checked = Some(now);
        let fp = self.agent_snapshot_fingerprint();
        if self.agent_snapshot_written.is_some() && self.agent_snapshot_fingerprint == Some(fp) {
            return;
        }
        let mut snapshot = self.agent_snapshot(0);
        let Ok(content) = serde_json::to_string(&snapshot) else {
            return;
        };
        if self.agent_snapshot_written.as_deref() == Some(content.as_str()) {
            self.agent_snapshot_fingerprint = Some(fp);
            return;
        }
        snapshot.written_at = crate::now();
        self.agent_snapshot_writer
            .get_or_insert_with(|| {
                AgentSnapshotWriter::start(agents_snapshot_path(&self.data_file))
            })
            .write(snapshot);
        self.agent_snapshot_written = Some(content);
        self.agent_snapshot_fingerprint = Some(fp);
    }

    /// From `on_exit`: the file goes with the window.
    pub(crate) fn finish_agent_snapshot(&mut self) {
        if let Some(writer) = self.agent_snapshot_writer.take() {
            writer.finish();
        }
    }
}
