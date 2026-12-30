//! `Operon agents list|read|send|wait` (change 309): one agent asks about, and
//! types into, the other agents of its own project.
//!
//! The window already knows every session's state — it merges what the CLIs'
//! hooks report with what is on each screen — so it writes that answer to
//! `AGENTS_SNAPSHOT_FILE` and this command reads it, rather than judging
//! states a second time and disagreeing with the window. The command reaches a
//! terminal directly through tmux; it never asks the window to do anything.
//!
//! Three guardrails keep one agent from typing into the wrong place: only
//! sessions of the caller's own project, only an agent that has finished its
//! turn (the rule broadcast and diff notes already follow), and the screen is
//! looked at again just before typing, because the snapshot may be a second —
//! or, if the window stalled, longer — old. They are guardrails, not a
//! security boundary: the caller names itself through its environment and
//! its directory, and anything running as the same user can already reach
//! tmux. Letting an agent run `agents send` lets it prompt the other agents
//! of the project with their permissions.

use crate::*;

/// What the window publishes. `written_at` is how the command tells a running
/// Operon from one that quit or crashed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AgentSnapshot {
    pub(crate) written_at: u64,
    pub(crate) projects: Vec<AgentProject>,
    pub(crate) sessions: Vec<AgentEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AgentProject {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    pub(crate) path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AgentEntry {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) name: String,
    pub(crate) agent: String,
    pub(crate) branch: Option<String>,
    pub(crate) folder: PathBuf,
    pub(crate) tmux_name: String,
    /// The pane the agent is in, where the session has more than one: `%12`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pane: Option<String>,
    /// The conversation it shows, which a command an agent runs is told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) conversation: Option<String>,
    pub(crate) state: String,
    /// Unix epoch seconds when the current `working` turn began (change 345).
    /// Stored as a start timestamp rather than elapsed seconds so the snapshot
    /// stays byte-stable while the turn runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) working_since: Option<u64>,
    /// Rounded percentage (0..=100) of the session's active context window
    /// filled, from the local runtime meter when available (change 345).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) context_percent: Option<u8>,
}

impl AgentEntry {
    /// Where its screen is read and what is sent to it goes, as tmux takes it.
    pub(crate) fn target(&self) -> String {
        match &self.pane {
            Some(pane) => pane_target(&self.tmux_name, pane),
            None => self.tmux_name.clone(),
        }
    }
}

pub(crate) const AGENT_STATE_IDLE: &str = "idle";
pub(crate) const AGENT_STATE_WAITING: &str = "waiting";
pub(crate) const AGENT_STATE_WORKING: &str = "working";
/// Up, at its prompt, and not yet given a first request (change 308).
pub(crate) const AGENT_STATE_NOT_STARTED: &str = "not-started";
/// The terminal waits at the shell's prompt, where the agent has left it or
/// none was started: nothing there takes an instruction (change 433).
pub(crate) const AGENT_STATE_AT_PROMPT: &str = "at-prompt";

/// The word a state is published as, or `None` for the two that belong to
/// history rather than to the workspace.
pub(crate) fn agent_state_token(kind: SessionStatusKind) -> Option<&'static str> {
    Some(match kind {
        SessionStatusKind::Stopping => "stopping",
        SessionStatusKind::Starting => "starting",
        SessionStatusKind::Working => AGENT_STATE_WORKING,
        SessionStatusKind::Waiting => AGENT_STATE_WAITING,
        SessionStatusKind::Idle => AGENT_STATE_IDLE,
        SessionStatusKind::NotStarted => AGENT_STATE_NOT_STARTED,
        SessionStatusKind::AtPrompt => AGENT_STATE_AT_PROMPT,
        SessionStatusKind::Running | SessionStatusKind::RunningCommand => "running",
        SessionStatusKind::Blocked => "blocked",
        SessionStatusKind::Ready => "ready",
        SessionStatusKind::Queued => "queued",
        SessionStatusKind::Failed => "failed",
        SessionStatusKind::Lost => "lost",
        SessionStatusKind::Checking => "checking",
        SessionStatusKind::Done | SessionStatusKind::Stopped => return None,
    })
}

pub(crate) fn agents_snapshot_path(data_file: &Path) -> PathBuf {
    data_file
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(AGENTS_SNAPSHOT_FILE)
}

/// The snapshot at `path`, or `None` when it is missing, larger than its
/// ceiling, or not a snapshot.
pub(crate) fn read_agent_snapshot(path: &Path) -> Option<AgentSnapshot> {
    use std::io::Read;
    let file = fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(AGENTS_SNAPSHOT_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > AGENTS_SNAPSHOT_MAX_BYTES {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

/// Everything the command needs from outside itself, so the suite can run it
/// against a scripted world.
pub(crate) trait AgentHost {
    /// The snapshot as it is on disk now.
    fn snapshot(&mut self) -> Option<AgentSnapshot>;
    fn now(&mut self) -> u64;
    /// One wait between looks at the snapshot.
    fn pause(&mut self);
    /// The visible screen only: what the agent is showing right now.
    fn visible_screen(&mut self, target: &str) -> Result<String>;
    /// The last `lines` lines of screen and scrollback.
    fn tail(&mut self, target: &str, lines: usize) -> Result<String>;
    /// `text` and Enter, typed into the terminal.
    fn send(&mut self, target: &str, text: &str) -> Result<()>;
}

/// Who is asking: the managed terminal named in `HOOK_SESSION_ENV`, if any,
/// and the directory the command was run in.
pub(crate) struct AgentCaller {
    pub(crate) tmux_name: Option<String>,
    /// The conversation that Codex CLI and Claude Code each say it is run in.
    pub(crate) codex: Option<String>,
    pub(crate) claude: Option<String>,
    pub(crate) directory: PathBuf,
}

/// The real world: the snapshot beside the store and the tmux server the
/// caller's `TMUX` names (the default one outside a pane).
pub(crate) struct LiveAgentHost {
    pub(crate) snapshot_path: PathBuf,
}

impl AgentHost for LiveAgentHost {
    fn snapshot(&mut self) -> Option<AgentSnapshot> {
        read_agent_snapshot(&self.snapshot_path)
    }

    fn now(&mut self) -> u64 {
        now()
    }

    fn pause(&mut self) {
        thread::sleep(Duration::from_secs(1));
    }

    fn visible_screen(&mut self, target: &str) -> Result<String> {
        tmux_capture_screen(target)
    }

    fn tail(&mut self, target: &str, lines: usize) -> Result<String> {
        let mut command = tmux_command();
        let start = format!("-{lines}");
        command.args(["capture-pane", "-p", "-J", "-S", &start, "-t", target]);
        let limited = run_command_with_output_limit(
            &mut command,
            Duration::from_secs(10),
            AGENTS_READ_MAX_BYTES,
            COMMAND_ERROR_MAX_BYTES,
        )?;
        if !limited.output.status.success() {
            return Err(anyhow!(String::from_utf8_lossy(&limited.output.stderr)
                .trim()
                .to_owned()));
        }
        Ok(String::from_utf8_lossy(&limited.output.stdout).to_string())
    }

    fn send(&mut self, target: &str, text: &str) -> Result<()> {
        tmux_send_input(
            target,
            &[
                TerminalInput::Text(text.to_owned()),
                TerminalInput::Key("Enter".into()),
            ],
        )
    }
}

/// The entry `src/main.rs` calls when the first argument is
/// `AGENTS_CLI_SUBCOMMAND`. Opens no window and takes no lock.
pub(crate) fn run_agents_cli(arguments: &[String]) -> i32 {
    let said = |key: &str| std::env::var(key).ok().filter(|value| !value.is_empty());
    let caller = AgentCaller {
        tmux_name: said(HOOK_SESSION_ENV),
        codex: said("CODEX_THREAD_ID"),
        claude: said("CLAUDE_CODE_SESSION_ID"),
        directory: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    };
    let mut host = LiveAgentHost {
        snapshot_path: agents_snapshot_path(&app_data_file()),
    };
    let outcome = agents_cli(arguments, &caller, &mut host);
    // `write!` rather than `print!`: `agents read … | head` closes the pipe
    // early, and a print into a closed pipe panics.
    use std::io::Write;
    let _ = std::io::stdout().write_all(outcome.stdout.as_bytes());
    let _ = std::io::stderr().write_all(outcome.stderr.as_bytes());
    outcome.code
}

pub(crate) fn agents_usage() -> &'static str {
    tr(
        "使い方: Operon agents <list [--json] | read <ID> [--lines N] | send <ID> <内容> | wait <ID> [--until idle|waiting|either] [--timeout 秒]>\nID は list に出る先頭 8 文字（4 文字以上の前方一致）です。",
    )
}

pub(crate) const AGENTS_EXIT_TERMINAL: i32 = 1;
pub(crate) const AGENTS_EXIT_TARGET: i32 = 2;
pub(crate) const AGENTS_EXIT_NOT_RUNNING: i32 = 3;
pub(crate) const AGENTS_EXIT_TIMEOUT: i32 = 4;
pub(crate) const AGENTS_EXIT_BUSY: i32 = 5;
pub(crate) const AGENTS_EXIT_USAGE: i32 = 64;

fn fail(code: i32, message: impl std::fmt::Display) -> CliOutcome {
    CliOutcome {
        code,
        stdout: String::new(),
        stderr: format!("{message}\n"),
    }
}

fn succeed(stdout: impl Into<String>) -> CliOutcome {
    let stdout: String = stdout.into();
    let stdout = if stdout.ends_with('\n') {
        stdout
    } else {
        format!("{stdout}\n")
    };
    CliOutcome {
        code: 0,
        stdout,
        stderr: String::new(),
    }
}

fn short_id(id: Uuid) -> String {
    id.simple().to_string()[..8].to_owned()
}

/// A snapshot a running Operon wrote, or the reason there is none.
fn fresh_snapshot(host: &mut dyn AgentHost) -> Result<AgentSnapshot, CliOutcome> {
    let now = host.now();
    match host.snapshot() {
        Some(snapshot)
            if now.saturating_sub(snapshot.written_at) <= AGENTS_SNAPSHOT_STALE_SECONDS =>
        {
            Ok(snapshot)
        }
        _ => Err(fail(
            AGENTS_EXIT_NOT_RUNNING,
            tr("Operon が起動していないため、エージェントの状態を取得できません。"),
        )),
    }
}

/// The session the command was run in: the one that shows the conversation the
/// command was told of, else the one whose terminal is named.
///
/// The name is that of the pane a CLI was started in. Codex CLI runs the
/// commands of all its panes from one server, which was started in one of them
/// (change 440), so what it runs goes by the name only where nothing speaks
/// against it.
fn caller_session<'a>(caller: &AgentCaller, snapshot: &'a AgentSnapshot) -> Option<&'a AgentEntry> {
    let mut told = [&caller.codex, &caller.claude].into_iter().flatten();
    let shown = |conversation: &String| {
        let mut entries = snapshot.sessions.iter();
        entries.find(|entry| entry.conversation.as_ref() == Some(conversation))
    };
    if let Some(entry) = told.find_map(shown) {
        return Some(entry);
    }
    let name = caller.tmux_name.as_ref()?;
    let mut entries = snapshot.sessions.iter();
    let named = entries.find(|entry| &entry.tmux_name == name)?;
    let kind = cli_provider_for_agent(&named.agent);
    let from_server = caller.codex.is_some() && matches!(kind, None | Some(CliProvider::Codex));
    let elsewhere = || {
        let project = folder_project(caller, snapshot);
        project.is_some_and(|project| project != named.project_id)
    };
    let another = from_server && (named.conversation.is_some() || elsewhere());
    (!another).then_some(named)
}

/// The caller's project: its own session's, else the nearest registered
/// folder at or above where it stands.
fn caller_project(caller: &AgentCaller, snapshot: &AgentSnapshot) -> Option<Uuid> {
    let own = caller_session(caller, snapshot).map(|entry| entry.project_id);
    own.or_else(|| folder_project(caller, snapshot))
}

fn folder_project(caller: &AgentCaller, snapshot: &AgentSnapshot) -> Option<Uuid> {
    let projects: Vec<Project> = snapshot
        .projects
        .iter()
        .map(|project| Project {
            id: project.id,
            path: project.path.clone(),
            name: project.name.clone(),
            added_at: 0,
        })
        .collect();
    project_for_directory(&caller.directory, &projects).map(|project| project.id)
}

/// The one session of `project` that `prefix` names.
fn find_target<'a>(
    snapshot: &'a AgentSnapshot,
    project: Uuid,
    prefix: &str,
) -> Result<&'a AgentEntry, CliOutcome> {
    let wanted = prefix
        .chars()
        .filter(|character| *character != '-')
        .collect::<String>()
        .to_ascii_lowercase();
    if wanted.chars().count() < AGENTS_ID_PREFIX_MIN {
        return Err(fail(
            AGENTS_EXIT_TARGET,
            tr("セッション ID は 4 文字以上で指定してください。"),
        ));
    }
    let matches: Vec<&AgentEntry> = snapshot
        .sessions
        .iter()
        .filter(|entry| entry.project_id == project)
        .filter(|entry| entry.id.simple().to_string().starts_with(&wanted))
        .collect();
    match matches.as_slice() {
        [entry] if is_safe_tmux_name(&entry.tmux_name) => Ok(entry),
        [_] => Err(fail(
            AGENTS_EXIT_TARGET,
            tf!("{id} のターミナル名が不正です。", id = prefix),
        )),
        [] => Err(fail(
            AGENTS_EXIT_TARGET,
            tf!("{id} に一致するセッションがありません。", id = prefix),
        )),
        many => Err(fail(
            AGENTS_EXIT_TARGET,
            tf!(
                "{id} は複数のセッションに一致します: {list}",
                id = prefix,
                list = many
                    .iter()
                    .map(|entry| short_id(entry.id))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )),
    }
}

pub(crate) fn agents_cli(
    arguments: &[String],
    caller: &AgentCaller,
    host: &mut dyn AgentHost,
) -> CliOutcome {
    let Some((verb, rest)) = arguments.split_first() else {
        return succeed(agents_usage());
    };
    match verb.as_str() {
        "help" | "--help" | "-h" => return succeed(agents_usage()),
        "list" | "read" | "send" | "wait" => {}
        _ => return fail(AGENTS_EXIT_USAGE, agents_usage()),
    }
    let snapshot = match fresh_snapshot(host) {
        Ok(snapshot) => snapshot,
        Err(outcome) => return outcome,
    };
    let Some(project) = caller_project(caller, &snapshot) else {
        return fail(
            AGENTS_EXIT_TARGET,
            tf!(
                "{path} は Operon に登録されたプロジェクトではありません。",
                path = caller.directory.display()
            ),
        );
    };
    match verb.as_str() {
        "list" => agents_list(rest, caller, &snapshot, project, host.now()),
        "read" => agents_read(rest, &snapshot, project, host),
        "send" => agents_send(rest, caller, &snapshot, project, host),
        _ => agents_wait(rest, &snapshot, project, host),
    }
}

fn agents_list(
    rest: &[String],
    caller: &AgentCaller,
    snapshot: &AgentSnapshot,
    project: Uuid,
    now: u64,
) -> CliOutcome {
    let json = match rest {
        [] => false,
        [flag] if flag == "--json" => true,
        _ => return fail(AGENTS_EXIT_USAGE, agents_usage()),
    };
    let own = caller_session(caller, snapshot).map(|entry| entry.id);
    let is_self = |entry: &AgentEntry| own == Some(entry.id);
    let sessions: Vec<&AgentEntry> = snapshot
        .sessions
        .iter()
        .filter(|entry| entry.project_id == project)
        .collect();
    if json {
        let rows: Vec<serde_json::Value> = sessions
            .iter()
            .map(|entry| {
                let working_seconds = (entry.state == AGENT_STATE_WORKING)
                    .then_some(entry.working_since)
                    .flatten()
                    .map(|since| now.saturating_sub(since));
                serde_json::json!({
                    "id": short_id(entry.id),
                    "name": entry.name,
                    "agent": entry.agent,
                    "state": entry.state,
                    "branch": entry.branch,
                    "folder": entry.folder,
                    "self": is_self(entry),
                    "working_seconds": working_seconds,
                    "context_percent": entry.context_percent,
                })
            })
            .collect();
        let name = snapshot
            .projects
            .iter()
            .find(|candidate| candidate.id == project)
            .map(|candidate| candidate.name.as_str())
            .unwrap_or_default();
        return succeed(serde_json::json!({ "project": name, "sessions": rows }).to_string());
    }
    let mut stdout: String = sessions
        .iter()
        .map(|entry| agents_list_row(entry, is_self(entry)))
        .collect();
    if sessions.iter().all(|entry| is_self(entry)) {
        stdout.push_str(tr("このプロジェクトに他のセッションはありません。"));
    }
    succeed(stdout)
}

/// `text` with every control character dropped: a name or a screen is
/// another program's text, and a stray escape or carriage return in it would
/// redraw the caller's terminal or forge a row.
fn without_controls(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .collect()
}

fn agents_list_row(entry: &AgentEntry, own: bool) -> String {
    let mark = if own { tr("（自分）") } else { "" };
    format!(
        "{}  {:<8}  {:<8}  {}  {}{}\n",
        short_id(entry.id),
        without_controls(&entry.state),
        without_controls(&entry.agent),
        without_controls(entry.branch.as_deref().unwrap_or("-")),
        without_controls(&entry.name),
        mark
    )
}

fn terminal_failure(error: &anyhow::Error) -> CliOutcome {
    fail(
        AGENTS_EXIT_TERMINAL,
        tf!("ターミナルを操作できませんでした: {error}", error = error),
    )
}

fn agents_read(
    rest: &[String],
    snapshot: &AgentSnapshot,
    project: Uuid,
    host: &mut dyn AgentHost,
) -> CliOutcome {
    let (target, lines) = match rest {
        [target] => (target, AGENTS_READ_LINES_DEFAULT),
        [target, flag, count] if flag == "--lines" => match count.parse::<usize>() {
            Ok(count) if (1..=AGENTS_READ_LINES_MAX).contains(&count) => (target, count),
            _ => {
                return fail(
                    AGENTS_EXIT_USAGE,
                    tf!(
                        "--lines は 1〜{max} で指定してください。",
                        max = AGENTS_READ_LINES_MAX
                    ),
                );
            }
        },
        _ => return fail(AGENTS_EXIT_USAGE, agents_usage()),
    };
    let entry = match find_target(snapshot, project, target) {
        Ok(entry) => entry,
        Err(outcome) => return outcome,
    };
    match host.tail(&entry.target(), lines) {
        Ok(text) => {
            let text: String = strip_terminal_escapes(&text)
                .chars()
                .filter(|character| !character.is_control() || matches!(character, '\n' | '\t'))
                .collect();
            let kept: Vec<&str> = text.trim_end_matches('\n').lines().collect();
            let start = kept.len().saturating_sub(lines);
            succeed(kept[start..].join("\n"))
        }
        Err(error) => terminal_failure(&error),
    }
}

/// There is nobody to hand anything to, or to wait for.
fn ended(entry: &AgentEntry) -> CliOutcome {
    let message = if entry.state == AGENT_STATE_AT_PROMPT {
        tf!(
            "{name} ではエージェントが動いていません。",
            name = entry.name
        )
    } else {
        tf!("{name} は終了しました。", name = entry.name)
    };
    fail(AGENTS_EXIT_TARGET, message)
}

fn agents_send(
    rest: &[String],
    caller: &AgentCaller,
    snapshot: &AgentSnapshot,
    project: Uuid,
    host: &mut dyn AgentHost,
) -> CliOutcome {
    let Some((target, words)) = rest.split_first() else {
        return fail(AGENTS_EXIT_USAGE, agents_usage());
    };
    let joined = words.join(" ");
    // Judged before trimming: a newline or a tab at either end is still a
    // control character, and trimming it away would hide it (change 309, F1).
    let has_control = joined.chars().any(char::is_control);
    let text = joined.trim();
    if text.is_empty() {
        return fail(AGENTS_EXIT_USAGE, tr("送信する内容が空です。"));
    }
    if text.chars().count() > AGENTS_SEND_MAX_CHARS {
        return fail(
            AGENTS_EXIT_USAGE,
            tf!(
                "送信する内容が長すぎます（最大 {max} 文字）。",
                max = AGENTS_SEND_MAX_CHARS
            ),
        );
    }
    if has_control {
        return fail(
            AGENTS_EXIT_USAGE,
            tr("改行や制御文字を含む内容は送信できません。1 行にまとめてください。"),
        );
    }
    let entry = match find_target(snapshot, project, target) {
        Ok(entry) => entry,
        Err(outcome) => return outcome,
    };
    if caller_session(caller, snapshot).is_some_and(|own| own.id == entry.id) {
        return fail(AGENTS_EXIT_TARGET, tr("自分自身には送信できません。"));
    }
    let busy = |state: &str| {
        let why = if state == AGENT_STATE_WORKING {
            tf!(
                "{name} は作業中のため送信しません（状態: {state}）。",
                name = entry.name,
                state = state
            )
        } else {
            tf!(
                "{name} は今は指示を受け付けられないため送信しません（状態: {state}）。",
                name = entry.name,
                state = state
            )
        };
        fail(AGENTS_EXIT_BUSY, why)
    };
    if entry.state == AGENT_STATE_AT_PROMPT {
        return ended(entry);
    }
    // Free to take an instruction: after a turn, or before the first one.
    if entry.state != AGENT_STATE_IDLE && entry.state != AGENT_STATE_NOT_STARTED {
        return busy(&entry.state);
    }
    // The snapshot can be a second old, or older if the window stalled: the
    // screen right now has the last word on whether a turn has begun. It can
    // only withhold a send, never grant one the snapshot did not.
    match host.visible_screen(&entry.target()) {
        Ok(screen) => match withholds_message(&entry.agent, &screen) {
            Some(Withheld::Working) => return busy(AGENT_STATE_WORKING),
            Some(Withheld::Asking) => return busy(AGENT_STATE_WAITING),
            Some(Withheld::Covered) => {
                return fail(
                    AGENTS_EXIT_BUSY,
                    tf!(
                        "{name} の画面に入力欄が出ていないため送信しません。",
                        name = entry.name
                    ),
                )
            }
            None => {}
        },
        Err(error) => return terminal_failure(&error),
    }
    match host.send(&entry.target(), text) {
        Ok(()) => succeed(tf!("{name} に送信しました。", name = entry.name)),
        Err(error) => terminal_failure(&error),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WaitFor {
    Idle,
    Waiting,
    Either,
}

impl WaitFor {
    fn reached(self, state: &str) -> bool {
        match self {
            WaitFor::Idle => state == AGENT_STATE_IDLE,
            WaitFor::Waiting => state == AGENT_STATE_WAITING,
            WaitFor::Either => state == AGENT_STATE_IDLE || state == AGENT_STATE_WAITING,
        }
    }
}

fn agents_wait(
    rest: &[String],
    snapshot: &AgentSnapshot,
    project: Uuid,
    host: &mut dyn AgentHost,
) -> CliOutcome {
    let Some((target, mut options)) = rest.split_first() else {
        return fail(AGENTS_EXIT_USAGE, agents_usage());
    };
    let mut until = WaitFor::Either;
    let mut timeout = AGENTS_WAIT_SECONDS_DEFAULT;
    while let [flag, value, tail @ ..] = options {
        match flag.as_str() {
            "--until" => {
                until = match value.as_str() {
                    "idle" => WaitFor::Idle,
                    "waiting" => WaitFor::Waiting,
                    "either" => WaitFor::Either,
                    _ => return fail(AGENTS_EXIT_USAGE, agents_usage()),
                };
            }
            "--timeout" => match value.parse::<u64>() {
                Ok(seconds) if (1..=AGENTS_WAIT_SECONDS_MAX).contains(&seconds) => {
                    timeout = seconds;
                }
                _ => {
                    return fail(
                        AGENTS_EXIT_USAGE,
                        tf!(
                            "--timeout は 1〜{max} 秒で指定してください。",
                            max = AGENTS_WAIT_SECONDS_MAX
                        ),
                    );
                }
            },
            _ => return fail(AGENTS_EXIT_USAGE, agents_usage()),
        }
        options = tail;
    }
    if !options.is_empty() {
        return fail(AGENTS_EXIT_USAGE, agents_usage());
    }
    let mut current = match find_target(snapshot, project, target) {
        Ok(entry) => entry.clone(),
        Err(outcome) => return outcome,
    };
    let started = host.now();
    let deadline = started.saturating_add(timeout);
    // Right after a `send`, the snapshot still says `idle` until the turn it
    // started is reported. So a state that was already the one asked for
    // counts only once it has been left, or once it has held for
    // `AGENTS_WAIT_SETTLE_SECONDS` — long enough for a turn to show.
    let mut left = !until.reached(&current.state);
    loop {
        if !until.reached(&current.state) {
            left = true;
        } else if left || host.now().saturating_sub(started) >= AGENTS_WAIT_SETTLE_SECONDS {
            return succeed(tf!(
                "{name} は {state} になりました。",
                name = current.name,
                state = current.state
            ));
        }
        if matches!(
            current.state.as_str(),
            "failed" | "lost" | AGENT_STATE_AT_PROMPT
        ) {
            return ended(&current);
        }
        if host.now() >= deadline {
            if until.reached(&current.state) {
                // It has held for as long as the caller would wait.
                return succeed(tf!(
                    "{name} は {state} になりました。",
                    name = current.name,
                    state = current.state
                ));
            }
            return fail(
                AGENTS_EXIT_TIMEOUT,
                tf!(
                    "{secs} 秒待ちましたが {name} は {state} のままです。",
                    secs = timeout,
                    name = current.name,
                    state = current.state
                ),
            );
        }
        host.pause();
        let snapshot = match fresh_snapshot(host) {
            Ok(snapshot) => snapshot,
            Err(outcome) => return outcome,
        };
        let id = current.id;
        match snapshot.sessions.into_iter().find(|next| next.id == id) {
            Some(next) => current = next,
            None => {
                return fail(
                    AGENTS_EXIT_TARGET,
                    tf!("{name} は終了しました。", name = current.name),
                );
            }
        }
    }
}
