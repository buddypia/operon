//! Whose hook event it is (change 433).
//!
//! A pane hands its identity to everything started in it, so a CLI that an
//! agent runs for itself — `claude -p` in a shell tool, a server that outlives
//! the pane it was started in — posts its events under the same session. Taken
//! at their word they end the outer turn, announce it, and write their own
//! conversation down as the one to resume. What tells them apart is where the
//! script ran: the processes above it, and the terminal each of them is on.

use crate::*;
use std::sync::Mutex;

/// More levels than any chain of shells and CLIs seen; one that is longer is
/// going round.
const ANCESTORS_MAX: usize = 64;

/// One of the processes above a hook script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HookAncestor {
    pub(crate) pid: u32,
    /// When it started, in microseconds, which tells it from a later process
    /// under the same number.
    pub(crate) started: u64,
    /// A shell: how a CLI starts its hooks and its tools, never a CLI itself.
    pub(crate) shell: bool,
    /// The device of the terminal it is on, if it is on one. What an agent runs
    /// for itself is not, or is on one the agent opened for it.
    pub(crate) terminal: Option<u32>,
    /// The CLI that fired the hook, started for one answer: see `cli_runs_once`.
    pub(crate) runs_once: bool,
}

/// The CLI a session's events are taken from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HookOwner {
    pub(crate) source: CliProvider,
    pub(crate) conversation: Option<String>,
    /// Its process and when that started, unless it could not be found or
    /// serves other panes too.
    pub(crate) process: Option<(u32, u64)>,
}

impl HookOwner {
    pub(crate) fn of(event: &HookEvent) -> Self {
        Self {
            source: event.source,
            conversation: hook_conversation(&event.payload),
            process: speaker(event.source, &event.ancestors)
                .filter(|_| !from_cli_server(event))
                .map(|at| &event.ancestors[at])
                .filter(|cli| cli.terminal.is_some())
                .map(|cli| (cli.pid, cli.started)),
        }
    }
}

/// What is known about the processes in a session's panes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PaneFacts {
    /// When the session was last launched: a poll that began before then saw
    /// the processes of the launch it replaced.
    pub(crate) launched: Option<Instant>,
    /// The first process of every pane. Empty until a poll has listed them.
    pub(crate) pids: Vec<u32>,
    /// The pane the agent is in, where the session has more than one.
    pub(crate) pane: Option<String>,
    /// The CLI seen in front of a terminal, and its process.
    pub(crate) cli: Option<(CliProvider, u32)>,
    /// What a terminal has in front when that is not a CLI.
    pub(crate) front: Option<TerminalFront>,
    /// The CLI the hooks speak for.
    pub(crate) owner: Option<HookOwner>,
    /// Latest known working directory reported for this pane.
    pub(crate) cwd: Option<PathBuf>,
}

impl PaneFacts {
    /// Takes an event of the pane's own CLI as word of which one that is.
    /// Whether it took the place of another kind.
    pub(crate) fn heard(&mut self, event: &HookEvent) -> bool {
        let said = HookOwner::of(event);
        let before = self.owner.take();
        let replaced = before
            .as_ref()
            .is_some_and(|owner| owner.source != said.source);
        let known = before.filter(|_| !replaced);
        self.front = None;
        self.owner = Some(HookOwner {
            source: said.source,
            // What this event leaves out still stands.
            process: said
                .process
                .or_else(|| known.as_ref().and_then(|owner| owner.process)),
            conversation: said
                .conversation
                .or_else(|| known.and_then(|owner| owner.conversation)),
        });
        replaced
    }
}

/// Where in the chain above a hook the CLI that fired it is.
fn speaker(source: CliProvider, ancestors: &[HookAncestor]) -> Option<usize> {
    let mut programs = ancestors
        .iter()
        .enumerate()
        .filter(|(_, process)| !process.shell);
    let (nearest, process) = programs.next()?;
    // Grok Build fires from a helper that has no terminal, below the process on
    // screen.
    let helper = source == CliProvider::Grok && process.terminal.is_none();
    Some(match programs.next() {
        Some((on_screen, _)) if helper => on_screen,
        _ => nearest,
    })
}

/// Whether a server fired it that a CLI keeps for all its panes. One of those
/// runs every hook under the identity of the pane that happened to start it, so
/// the session such an event names is not the one it is about.
///
/// Codex has all its conversations in one, which has no terminal. Neither has a
/// `codex exec` that an agent runs, which is below that agent's shell or server:
/// the server itself is below the Codex on screen, or below nothing once that
/// has gone.
///
/// Claude Code moves a conversation to one when the left arrow leaves it for the
/// list of sessions, and every task started from there is in it too. Each has a
/// terminal, held by a helper that has none, as the server over it has none:
///
/// ```text
/// claude bg-spare:ttys061 < claude bg-pty-host < claude < claude:ttys056 < tmux
/// ```
pub(crate) fn from_cli_server(event: &HookEvent) -> bool {
    let Some(at) = speaker(event.source, &event.ancestors) else {
        return false;
    };
    let mut from_cli = event.ancestors[at..].iter();
    let mut next = || from_cli.next();
    let off_terminal = |process: &HookAncestor| process.terminal.is_none();
    match event.source {
        CliProvider::Codex => next().is_some_and(off_terminal) && !next().is_some_and(off_terminal),
        CliProvider::Claude => {
            let serves = |process: &HookAncestor| off_terminal(process) && !process.shell;
            !next().is_some_and(off_terminal)
                && next().is_some_and(serves)
                && next().is_some_and(serves)
        }
        _ => false,
    }
}

/// A turn that such a server reported, of a conversation that no session is
/// known to show. The session whose screen goes to work takes it up.
#[derive(Debug, Clone)]
pub(crate) struct StrayTurn {
    /// The prompt that opened it.
    pub(crate) prompt: HookEvent,
    /// The last thing heard of it since.
    pub(crate) latest: Option<HookEvent>,
    pub(crate) heard_at: Instant,
    /// Sessions that were already at work when it began.
    pub(crate) busy: Vec<Uuid>,
    /// The session it looks to be of, and on how many polls in a row.
    pub(crate) shown_by: Option<(Uuid, u8)>,
}

/// Whether an event is about the CLI the session shows, rather than one that
/// CLI started or one that left the pane.
pub(crate) fn speaks_for_pane(event: &HookEvent, session: &Session, pane: &PaneFacts) -> bool {
    // A script's session is the script: a CLI it runs is one of its steps.
    if session.agent == RUN_SCRIPT_AGENT {
        return false;
    }
    let kind = cli_provider_for_agent(&session.agent);
    let is_terminal = terminal_provenance(session).is_some();
    // A session launched as one CLI stays that CLI for as long as it runs.
    if !is_terminal && kind.is_some_and(|provider| provider != event.source) {
        return false;
    }
    let speaker = speaker(event.source, &event.ancestors)
        .map(|at| (&event.ancestors[at], &event.ancestors[at + 1..]));
    // What is on screen is on a terminal. One that the person asks for a single
    // answer there is a command like any other, unless it is what the session
    // was started as. A command of their own can ask several in turn, or one
    // beside the CLI it keeps.
    let on_the_side = |cli: &HookAncestor| {
        let owner = pane.owner.as_ref().map(|owner| owner.process);
        let another = owner.filter(|process| *process != Some((cli.pid, cli.started)));
        is_terminal
            || another.is_some_and(|process| kind.is_some() || process.is_some_and(still_runs))
    };
    if speaker.is_some_and(|(cli, _)| cli.terminal.is_none() || cli.runs_once && on_the_side(cli)) {
        return false;
    }
    let child = is_child_event(&event.payload);
    // A subagent speaks under its parent's conversation (Claude's `session_id`,
    // Antigravity's `rootConversationId`). A teammate in a pane of its own has
    // another one.
    let conversation = if child {
        hook_root_conversation(&event.payload).or_else(|| hook_conversation(&event.payload))
    } else {
        hook_conversation(&event.payload)
    };
    let recorded = conversation.is_some() && conversation == session.native_session_id;
    if let Some(owner) = &pane.owner {
        let same = conversation.is_none() || conversation == owner.conversation;
        if owner.source == event.source && same {
            return true;
        }
    }
    if child {
        return pane.owner.is_none() && recorded;
    }
    let Some((cli, above)) = speaker else {
        // Nothing to go by. A CLI does not wait for these handlers, so one that
        // has already gone was not the one on screen.
        return pane.owner.is_none() || !hook_runs_async(event.source, &event.event);
    };
    let owner = pane.owner.as_ref().and_then(|owner| owner.process);
    let is_owner = |process: &HookAncestor| owner == Some((process.pid, process.started));
    // The same process on another conversation, after a `/clear`.
    if is_owner(cli) {
        return true;
    }
    // Two panes of one session can each have a CLI. The row is the first one's
    // until that has gone, or a poll has found another in front. The poll is all
    // that knows of one whose hooks come by way of a server, or are silent.
    let mut holder = owner.map_or_else(Vec::new, |(pid, _)| hook_ancestors(pid));
    if !holder.first().is_some_and(is_owner) {
        let found = pane.cli.filter(|_| pane.front.is_none());
        holder = found.map_or_else(Vec::new, |(_, pid)| hook_ancestors(pid));
    }
    let its_pane = |above: &[HookAncestor]| pane_process(above, pane).map(|first| first.pid);
    let in_another_pane =
        its_pane(&holder).is_some_and(|first| its_pane(&event.ancestors) != Some(first));
    if in_another_pane && pane.cli.is_none_or(|(_, pid)| pid != cli.pid) {
        return false;
    }
    // Only where the kinds differ: a wrapper can carry the name of the CLI it
    // starts.
    let in_front = pane.cli.filter(|(kind, _)| *kind != event.source);
    let started_by_another = above
        .iter()
        .any(|process| is_owner(process) || in_front.is_some_and(|(_, pid)| pid == process.pid));
    if started_by_another {
        return false;
    }
    let on_screen = pane_terminal(event, pane).is_some_and(|pane| cli.terminal == Some(pane));
    if on_screen || pane.front.is_some() {
        return on_screen;
    }
    // One wrapped in a program that gives it a terminal of its own is taken for
    // the session's when it is the first to speak.
    let first = session.native_session_id.is_none()
        && match kind {
            Some(provider) => provider == event.source,
            None => !is_plain_terminal(&session.agent),
        };
    recorded || first
}

/// The first process of the pane that a process is in, going by the ones above
/// it. `None` until a poll has listed those.
fn pane_process<'a>(ancestors: &'a [HookAncestor], pane: &PaneFacts) -> Option<&'a HookAncestor> {
    let mut outermost_first = ancestors.iter().rev();
    outermost_first.find(|process| pane.pids.contains(&process.pid))
}

/// The terminal of the pane an event comes from. Until a poll has listed the
/// panes, the outermost terminal it is under.
fn pane_terminal(event: &HookEvent, pane: &PaneFacts) -> Option<u32> {
    if pane.pids.is_empty() {
        let mut outermost_first = event.ancestors.iter().rev();
        return outermost_first.find_map(|process| process.terminal);
    }
    pane_process(&event.ancestors, pane)?.terminal
}

/// The processes above a script run for `source`, and what the CLI among them
/// was started for.
pub(crate) fn hook_chain(source: CliProvider, parent: u32) -> Vec<HookAncestor> {
    let mut ancestors = hook_ancestors(parent);
    let cli = speaker(source, &ancestors).map(|at| &mut ancestors[at]);
    if let Some(cli) = cli.filter(|cli| cli.terminal.is_some()) {
        cli.runs_once = asked_for_one_answer(source, cli.pid);
    }
    ancestors
}

/// Whether a CLI's process was started for one answer. That is asked of `ps`,
/// once for each: the arguments can hold a prompt, and nothing but the answer is
/// kept.
pub(crate) fn asked_for_one_answer(source: CliProvider, pid: u32) -> bool {
    static ASKED: Mutex<Vec<(u32, u64, bool)>> = Mutex::new(Vec::new());
    let asked = || {
        ASKED
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    };
    let Some(started) = process_info(pid).map(|info| started_at(&info)) else {
        return false;
    };
    let is_it = |(known, since, _): &&(u32, u64, bool)| (*known, *since) == (pid, started);
    if let Some((.., once)) = asked().iter().find(is_it).copied() {
        return once;
    }
    let mut ps = Command::new("/bin/ps");
    ps.args(["-o", "args=", "-p", &pid.to_string()]);
    let Ok(output) = run_command_with_timeout(&mut ps, Duration::from_secs(1)) else {
        return false;
    };
    let once = cli_runs_once(source, &String::from_utf8_lossy(&output.stdout));
    asked().push((pid, started, once));
    once
}

/// The processes from `parent` up to launchd. Empty when one of them could not
/// be read, since a chain with an end missing proves nothing about what is not
/// in it.
pub(crate) fn hook_ancestors(parent: u32) -> Vec<HookAncestor> {
    let mut ancestors = Vec::new();
    let mut pid = parent;
    while pid > 1 {
        let found = process_info(pid).filter(|_| ancestors.len() < ANCESTORS_MAX);
        let Some(info) = found else {
            return Vec::new();
        };
        // The name the kernel keeps, not the one a login shell goes by.
        let name: Vec<u8> = info
            .pbi_comm
            .iter()
            .map(|&letter| letter as u8)
            .take_while(|&letter| letter != 0)
            .collect();
        ancestors.push(HookAncestor {
            pid,
            started: started_at(&info),
            shell: std::str::from_utf8(&name).is_ok_and(is_shell_name),
            // `NODEV`, all bits set, stands for none.
            terminal: Some(info.e_tdev).filter(|device| *device != u32::MAX),
            runs_once: false,
        });
        pid = info.pbi_ppid;
    }
    ancestors
}

/// Whether a process known by its number and its start is still there.
fn still_runs((pid, started): (u32, u64)) -> bool {
    process_info(pid).is_some_and(|info| started_at(&info) == started)
}

/// When a process started, in microseconds.
fn started_at(info: &libc::proc_bsdinfo) -> u64 {
    info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec
}

/// What the kernel says about one process: a system call, where `ps` would be a
/// process of its own for every level of every event.
fn process_info(pid: u32) -> Option<libc::proc_bsdinfo> {
    let pid = libc::c_int::try_from(pid).ok()?;
    let size = libc::c_int::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    // SAFETY: `info` is a writable buffer of exactly `size` bytes, which is all
    // `proc_pidinfo` is told it may fill, and it is read only when the call
    // reports that it filled every one of them. Any bit pattern is a valid
    // `proc_bsdinfo`, which holds integers and arrays of them.
    unsafe {
        let written = libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        );
        (written == size).then(|| info.assume_init())
    }
}
