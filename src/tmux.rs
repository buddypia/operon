use crate::prelude::*;
use crate::*;

pub(crate) mod activity;
pub(crate) mod connection;
pub(crate) mod control;
pub(crate) mod hook_owner;
pub(crate) mod hooks;
pub(crate) mod observer;
pub(crate) use activity::*;
pub(crate) use connection::*;
pub(crate) use control::*;
pub(crate) use hook_owner::*;
pub(crate) use hooks::*;
pub(crate) use observer::*;

/// Every tmux this crate runs starts here, so this is the one place the test
/// build can be kept off the server a person's sessions live on (sdlc 098):
/// `-L` names a socket of the suite's own, and wins over `$TMUX`. Whichever
/// tmux runs first starts the server, which keeps that process's directory for
/// as long as it lives; from `/` it can never be left in a deleted worktree
/// (change 164).
///
/// The development install has a server of its own for the same reason
/// (change 362): on the default one it would list the stable install's
/// sessions as unregistered, and stop or resize them by name.
pub(crate) fn tmux_command() -> Command {
    let mut command = on_command_path(Command::new("tmux"));
    command.current_dir("/");
    command.env_remove("TMUX").env_remove("TMUX_PANE");
    forget_pane_identity(&mut command);
    #[cfg(test)]
    {
        // A server's global environment is that of the tmux that started it,
        // and a run's first tmux now starts the run's server. Run from a shell
        // inside an Operon session, the suite would hand every pane that
        // session's account variables too (change 363); what the session says
        // of its own panes is already gone, in every build (change 362).
        for key in MANAGED_TMUX_ENV_KEYS {
            command.env_remove(key);
        }
    }
    command.args(tmux_global_arguments());
    if std::env::var_os("LANG").is_none() {
        command.env("LANG", "ja_JP.UTF-8");
    }
    if std::env::var_os("LC_ALL").is_none() {
        command.env("LC_ALL", "ja_JP.UTF-8");
    }
    command
}

/// Takes what an install tells its panes about themselves out of the
/// environment `command` starts with (change 362). A process started in one of
/// those panes carries it — a development build run from a stable pane, the
/// suite — and a tmux server keeps the environment of the client that started
/// it as the default for every pane it opens later: handed on, a pane opened
/// without those variables would name the other install's session and socket.
pub(crate) fn forget_pane_identity(command: &mut Command) {
    for key in PANE_IDENTITY_ENV_KEYS {
        command.env_remove(key);
    }
}

/// The `-L` socket every tmux this process runs is given. A test gets its
/// run's own (change 363), whatever install it is being run as, so no test
/// reaches a server a person's sessions are on.
pub(crate) fn tmux_socket() -> Option<String> {
    #[cfg(test)]
    let suite = Some(suite_tmux_socket());
    #[cfg(not(test))]
    let suite = None;
    tmux_socket_for(suite, channel())
}

pub(crate) fn tmux_socket_for(suite: Option<String>, install: Channel) -> Option<String> {
    suite.or_else(|| install.tmux_socket().map(str::to_owned))
}

/// The suite's tmux server: one per run, named for the process whose end releases
/// it (change 363). `scripts/suite-tmux.sh`, cargo's runner, passes the name
/// and has the server killed once the run is gone. A test binary started
/// without it names a server after itself, which the script's next start
/// releases once this process is gone. Never a name two runs share: nobody
/// can kill that one.
#[cfg(test)]
pub(crate) fn suite_tmux_socket() -> String {
    suite_tmux_socket_from(
        std::env::var("OPERON_SUITE_TMUX_SOCKET").ok(),
        std::process::id(),
    )
}

#[cfg(test)]
pub(crate) fn suite_tmux_socket_from(given: Option<String>, pid: u32) -> String {
    given.unwrap_or_else(|| format!("operon_suite_{pid}"))
}

#[cfg(test)]
pub(crate) fn tmux_state(name: &str) -> TmuxState {
    tmux_observation(name).state
}

pub(crate) fn tmux_observation(name: &str) -> TmuxObservation {
    let mut command = tmux_command();
    command.args([
        "list-panes",
        "-t",
        name,
        "-F",
        "#{pane_dead}\t#{pane_dead_status}",
    ]);
    let output = run_tmux(&mut command, Duration::from_secs(5));
    match output {
        Ok(output) if output.status.success() => {
            parse_tmux_observation(&String::from_utf8_lossy(&output.stdout))
        }
        Ok(output) => TmuxObservation {
            state: tmux_error_state(&String::from_utf8_lossy(&output.stderr)),
            exit_status: None,
        },
        Err(_) => TmuxObservation {
            state: TmuxState::Unknown,
            exit_status: None,
        },
    }
}

pub(crate) fn parse_tmux_observation(output: &str) -> TmuxObservation {
    parse_tmux_observation_lines(output.lines())
}

fn parse_tmux_observation_lines<'a>(lines: impl IntoIterator<Item = &'a str>) -> TmuxObservation {
    let mut count = 0usize;
    let mut first_nonzero: Option<i32> = None;
    let mut all_zero = true;
    for line in lines {
        let Some((dead, status)) = line.trim_end_matches('\r').split_once('\t') else {
            continue;
        };
        count += 1;
        if dead != "1" {
            return TmuxObservation {
                state: TmuxState::Alive,
                exit_status: None,
            };
        }
        let parsed = status.parse::<i32>().ok();
        if parsed != Some(0) {
            all_zero = false;
        }
        if first_nonzero.is_none() {
            if let Some(code) = parsed.filter(|&code| code != 0) {
                first_nonzero = Some(code);
            }
        }
    }
    if count == 0 {
        return TmuxObservation {
            state: TmuxState::Unknown,
            exit_status: None,
        };
    }
    TmuxObservation {
        state: TmuxState::Dead,
        exit_status: first_nonzero.or_else(|| all_zero.then_some(0)),
    }
}

/// `list-panes -a` fields, the session name last so a name holding a tab
/// stays whole.
pub(crate) const TMUX_PANES_FORMAT: &str = "#{window_active}\t#{pane_dead}\t#{pane_dead_status}\t\
     #{pane_tty}\t#{window_activity}\t#{pane_id}:#{pane_active}:#{pane_width}x#{pane_height}:\
     #{history_size}:#{cursor_x},#{cursor_y}:#{alternate_on}\t#{pane_pid}\t#{pane_current_path}\t\
     #{session_name}";

/// Every session's panes, read with one `tmux list-panes -a` (change 344).
/// The session poll used to run `list-panes -t <name>` for each session every
/// two seconds, and a second one for a terminal's device: with twenty sessions,
/// forty-odd processes and twice as many reader threads a tick. One listing
/// answers for all of them.
pub(crate) struct TmuxPanes {
    sessions: HashMap<String, SessionPanes>,
    /// Every pane of a session with a program still in it, whichever window it
    /// is in.
    live: HashMap<String, Vec<LivePane>>,
    /// What every session reads as when the listing itself failed.
    failed: Option<TmuxState>,
}

/// One pane with a program still in it (change 433).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LivePane {
    /// tmux's own name for it: `%12`.
    pub(crate) id: String,
    /// The process it was started with.
    pub(crate) pid: u32,
    /// Its terminal device, as `ps -t` takes it.
    pub(crate) device: String,
}

impl TmuxPanes {
    fn failed(state: TmuxState) -> Self {
        Self {
            sessions: HashMap::new(),
            live: HashMap::new(),
            failed: Some(state),
        }
    }
}

/// What one session's panes say together.
struct SessionPanes {
    /// `pane_dead\tpane_dead_status` of each pane of the current window.
    dead: Vec<String>,
    /// Precomputed observation across `dead` so repeated lookups avoid re-parsing.
    observation: TmuxObservation,
    /// The live working directory of the current window's first pane.
    cwd: Option<PathBuf>,
    /// Of every window, since the agent can be in another than the current one.
    mark: PaneMark,
}

impl Default for SessionPanes {
    fn default() -> Self {
        Self {
            dead: Vec::new(),
            observation: TmuxObservation {
                state: TmuxState::Gone,
                exit_status: None,
            },
            cwd: None,
            mark: PaneMark::default(),
        }
    }
}

/// Everything the listing says that moves when a session's screen does (change
/// 381). Two equal marks, the later one asked for after the second of
/// `last_output` was over, are the same screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PaneMark {
    /// The second anything in the session last wrote, by tmux's clock.
    pub(crate) last_output: Option<u64>,
    /// Each pane's size, history, cursor and screen.
    pub(crate) shape: String,
}

pub(crate) fn tmux_panes() -> TmuxPanes {
    let mut command = tmux_command();
    command.args(["list-panes", "-a", "-F", TMUX_PANES_FORMAT]);
    match run_tmux(&mut command, Duration::from_secs(5)) {
        Ok(output) => tmux_panes_result(
            output.status.success(),
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
        ),
        Err(_) => TmuxPanes::failed(TmuxState::Unknown),
    }
}

/// A `list-panes -a` answer as `TmuxPanes`. A refusal reads for every session
/// as it reads for one (`tmux_error_state`): no server running is every
/// session gone, a permission error is every session unknown.
pub(crate) fn tmux_panes_result(success: bool, stdout: &str, stderr: &str) -> TmuxPanes {
    if !success {
        return TmuxPanes::failed(tmux_error_state(stderr));
    }
    let mut sessions: HashMap<String, SessionPanes> = HashMap::new();
    let mut live: HashMap<String, Vec<LivePane>> = HashMap::new();
    for line in stdout.lines() {
        let fields: Vec<&str> = line.trim_end_matches('\r').splitn(9, '\t').collect();
        // tmux gives up on a line it has spent 100 ms on, as it does on a busy
        // machine, and prints what it has. Passed over, the session on it would
        // read as gone and a running agent be started again (change 381).
        let whole = <[&str; 9]>::try_from(fields).ok();
        let Some([active, dead, status, device, last_output, shape, pid, cwd, name]) =
            whole.filter(|[.., name]| !name.is_empty())
        else {
            return TmuxPanes::failed(TmuxState::Unknown);
        };
        // The device of a pane whose program has gone can be another pane's.
        let device = pane_device(device).filter(|_| dead != "1");
        if let (Some(device), Ok(pid)) = (device, pid.parse()) {
            live.entry(name.to_owned()).or_default().push(LivePane {
                id: shape.split(':').next().unwrap_or_default().to_owned(),
                pid,
                device: device.to_owned(),
            });
        }
        let entry = sessions.entry(name.to_owned()).or_default();
        entry.mark.last_output = entry.mark.last_output.max(last_output.parse().ok());
        entry.mark.shape.push_str(shape);
        entry.mark.shape.push(' ');
        if active != "1" {
            continue;
        }
        if entry.dead.is_empty() {
            entry.cwd = (!cwd.is_empty()).then(|| PathBuf::from(cwd));
        }
        entry.dead.push(format!("{dead}\t{status}"));
    }
    for panes in sessions.values_mut() {
        panes.observation = parse_tmux_observation_lines(panes.dead.iter().map(String::as_str));
    }
    TmuxPanes {
        sessions,
        live,
        failed: None,
    }
}

impl TmuxPanes {
    /// Whether tmux could not be asked, or did not finish. What is known of
    /// every session then stands until the next poll (change 381): dropping it
    /// would lose the end of a turn that falls between the two.
    pub(crate) fn is_no_answer(&self) -> bool {
        self.failed == Some(TmuxState::Unknown)
    }

    /// What `tmux_observation(name)` reads, without a process of its own. The
    /// name is matched exactly: tmux's own `-t` falls back to a window of that
    /// name or a session it begins.
    pub(crate) fn observation(&self, name: &str) -> TmuxObservation {
        if let Some(state) = self.failed {
            return TmuxObservation {
                state,
                exit_status: None,
            };
        }
        match self.sessions.get(name) {
            Some(panes) => panes.observation,
            None => TmuxObservation {
                state: TmuxState::Gone,
                exit_status: None,
            },
        }
    }

    /// The live working directory of the session's first pane.
    pub(crate) fn cwd(&self, name: &str) -> Option<&Path> {
        self.sessions.get(name)?.cwd.as_deref()
    }

    /// The session's panes with a program still in them, in tmux's order.
    pub(crate) fn live(&self, name: &str) -> &[LivePane] {
        self.live.get(name).map_or(&[], Vec::as_slice)
    }

    /// What to compare a later listing with to tell whether the session's
    /// screen may have changed.
    pub(crate) fn mark(&self, name: &str) -> PaneMark {
        self.sessions
            .get(name)
            .map(|panes| panes.mark.clone())
            .unwrap_or_default()
    }
}

/// `foreground_cli_on` for one session, with a listing of its own. The poll
/// reads the device from `tmux_panes` instead (change 344).
#[cfg(test)]
pub(crate) fn tmux_foreground_cli(name: &str) -> Option<CliProvider> {
    let mut panes = tmux_command();
    panes.args(["list-panes", "-t", name, "-F", "#{pane_tty}"]);
    let output = run_command_with_timeout(&mut panes, Duration::from_secs(5)).ok()?;
    if !output.status.success() {
        return None;
    }
    let listing = String::from_utf8_lossy(&output.stdout);
    foreground_cli_on(pane_device(&listing)?)
}

/// OS-level liveness state of a pane's foreground process group (change 346, #10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PaneProcessState {
    Normal,
    Stopped,
    Zombie,
}

/// Process-table reading for a pane's foreground process group, used alongside
/// screen/hook/transcript progress to distinguish a genuinely hung CLI from a
/// legitimately long turn (change 346, #10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PaneProcessHealth {
    pub(crate) state: PaneProcessState,
    pub(crate) total_cpu_centis: u64,
    pub(crate) has_active_child: bool,
}

/// One `/bin/ps` listing of every process attached to `device`, carrying enough
/// columns to answer both `foreground_cli_on` and `pane_process_health_on` in a
/// single child process.
pub(crate) fn pane_device_processes(device: &str) -> Option<String> {
    let mut processes = Command::new("/bin/ps");
    processes.args([
        "-t",
        device,
        "-o",
        "pid=,ppid=,pgid=,tpgid=,stat=,time=,comm=",
    ]);
    let output = run_command_with_timeout(&mut processes, Duration::from_secs(5)).ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The agent CLI in the foreground of a managed terminal, read from the
/// processes on its pane's terminal device (`ttys012`, change 271).
///
/// A CLI's own hook is not enough to say a terminal now runs it: Codex runs its
/// hooks in a shared daemon that never sees the pane's variables, and
/// Antigravity says nothing before the first prompt. tmux's
/// `pane_current_command` is not enough either: it names Claude by its version
/// (`2.1.319`) and a wrapped `agy` as `bash`. The executable names `ps`
/// prints for the foreground process group do name all three.
#[cfg(test)]
pub(crate) fn foreground_cli_on(device: &str) -> Option<CliProvider> {
    let listing = pane_device_processes(device)?;
    parse_foreground_cli_from_extended(&listing)
}

/// `pane_device_processes` for several devices, from one `ps` (change 381).
/// One device that has just gone away fails the whole listing, so those are
/// left out, and should one go while `ps` starts, each is asked for alone.
pub(crate) fn devices_processes(devices: &[&str]) -> HashMap<String, String> {
    let devices: Vec<&str> = devices
        .iter()
        .copied()
        .filter(|device| Path::new("/dev").join(device).exists())
        .collect();
    if devices.is_empty() {
        return HashMap::new();
    }
    let mut processes = Command::new("/bin/ps");
    processes.args([
        "-t",
        &devices.join(","),
        "-o",
        "tty=,pid=,ppid=,pgid=,tpgid=,stat=,time=,comm=",
    ]);
    match run_command_with_timeout(&mut processes, Duration::from_secs(5)) {
        Ok(output) if output.status.success() => {
            split_by_device(&String::from_utf8_lossy(&output.stdout))
        }
        _ => devices
            .iter()
            .filter_map(|device| Some(((*device).to_owned(), pane_device_processes(device)?)))
            .collect(),
    }
}

/// Each device's rows of a `ps` listing whose first column names the device,
/// as `pane_device_processes` prints them.
pub(crate) fn split_by_device(listing: &str) -> HashMap<String, String> {
    let mut devices: HashMap<String, String> = HashMap::new();
    for line in listing.lines() {
        if let Some((device, row)) = line.trim_start().split_once(char::is_whitespace) {
            let rows = devices.entry(device.to_owned()).or_default();
            rows.push_str(row);
            rows.push('\n');
        }
    }
    devices
}

/// Parses macOS `ps -o time=` strings (`M:SS.CC`, `H:MM:SS`, `D-HH:MM:SS`, or
/// `M:SS`) into cumulative CPU centiseconds.
#[inline]
pub(crate) fn parse_ps_cpu_centis(raw: &str) -> Option<u64> {
    let bytes = raw.trim().as_bytes();
    if bytes.is_empty() {
        return None;
    }
    #[inline]
    fn parse_u64_ascii(b: &[u8]) -> Option<u64> {
        if b.is_empty() {
            return None;
        }
        let mut acc: u64 = 0;
        for &ch in b {
            let d = ch.wrapping_sub(b'0');
            if d > 9 {
                return None;
            }
            acc = acc.checked_mul(10)?.checked_add(u64::from(d))?;
        }
        Some(acc)
    }
    let (days, rest) = match bytes.iter().position(|&b| b == b'-') {
        Some(pos) => (parse_u64_ascii(&bytes[..pos])?, &bytes[pos + 1..]),
        None => (0, bytes),
    };
    let c1 = rest.iter().position(|&b| b == b':')?;
    let first = &rest[..c1];
    let after_first = &rest[c1 + 1..];
    let (hours, minutes, secs_raw) = match after_first.iter().position(|&b| b == b':') {
        Some(c2) => {
            let s = &after_first[c2 + 1..];
            if s.contains(&b':') {
                return None;
            }
            (
                parse_u64_ascii(first)?,
                parse_u64_ascii(&after_first[..c2])?,
                s,
            )
        }
        None => (0u64, parse_u64_ascii(first)?, after_first),
    };
    let (secs, centis) = match secs_raw.iter().position(|&b| b == b'.') {
        Some(dot) => {
            let secs = parse_u64_ascii(&secs_raw[..dot])?;
            let frac = &secs_raw[dot + 1..];
            let centis = match frac {
                [] => 0,
                [d1] => {
                    let v1 = d1.wrapping_sub(b'0');
                    if v1 > 9 {
                        return None;
                    }
                    u64::from(v1) * 10
                }
                [d1, d2, ..] => {
                    let v1 = d1.wrapping_sub(b'0');
                    let v2 = d2.wrapping_sub(b'0');
                    if v1 > 9 || v2 > 9 {
                        return None;
                    }
                    u64::from(v1) * 10 + u64::from(v2)
                }
            };
            (secs, centis)
        }
        None => (parse_u64_ascii(secs_raw)?, 0),
    };
    let total_secs = days
        .checked_mul(86_400)?
        .checked_add(hours.checked_mul(3_600)?)?
        .checked_add(minutes.checked_mul(60)?)?
        .checked_add(secs)?;
    total_secs.checked_mul(100)?.checked_add(centis)
}

pub(crate) fn parse_extended_ps_rows(
    listing: &str,
) -> impl Iterator<Item = (u32, u32, u32, u32, &str, u64, &str)> {
    listing.lines().filter_map(|line| {
        let mut rest = line.trim_start();
        let mut numbers = [0u32; 4];
        for number in &mut numbers {
            let end = rest.find(char::is_whitespace)?;
            *number = rest[..end].parse().ok()?;
            rest = rest[end..].trim_start();
        }
        let stat_end = rest.find(char::is_whitespace)?;
        let stat = &rest[..stat_end];
        rest = rest[stat_end..].trim_start();
        let time_end = rest.find(char::is_whitespace)?;
        let cpu_centis = parse_ps_cpu_centis(&rest[..time_end])?;
        let comm = rest[time_end..].trim();
        Some((
            numbers[0], numbers[1], numbers[2], numbers[3], stat, cpu_centis, comm,
        ))
    })
}

/// What the session poll observed about a foreground CLI running inside a
/// plain or adopted terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdoptedCliObservation {
    pub(crate) provider: CliProvider,
    pub(crate) pid: Option<u32>,
    pub(crate) started_at: Option<u64>,
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) native_session_id: Option<String>,
    /// Started for one answer, or as a server: see `cli_runs_once`.
    pub(crate) runs_once: bool,
}

/// The options people put before a prompt that take no value. Any other is taken
/// to have one, as Codex's `-c` does.
const BARE_OPTIONS: [&str; 9] = [
    "--continue",
    "--verbose",
    // Claude Code and Antigravity CLI.
    "--dangerously-skip-permissions",
    // Codex.
    "--dangerously-bypass-approvals-and-sandbox",
    "--full-auto",
    "--search",
    "--yolo",
    // Grok Build and OpenCode.
    "--always-approve",
    "--auto",
];

/// How one CLI is asked for something other than a conversation, in words from
/// its own `--help` (2026-12-30).
#[derive(Default)]
struct OneShot {
    /// The options that ask for one answer, and those whose words open a
    /// conversation.
    options: &'static [&'static str],
    opens: &'static [&'static str],
    /// The commands no prompt begins with, whatever follows them.
    commands: &'static [&'static str],
    /// The commands one can begin with (`claude auth が通らない`): they count
    /// alone, before an option, and before one of `COMMAND_ACTIONS`.
    topics: &'static [&'static str],
    /// The commands that read as an order (`claude update the docs`): they
    /// count alone and before an option.
    orders: &'static [&'static str],
}

/// What the commands in `OneShot::topics` are told to do.
const COMMAND_ACTIONS: [&str; 27] = [
    "add",
    "add-from-claude-desktop",
    "add-json",
    "configure",
    "create",
    "details",
    "disable",
    "enable",
    "get",
    "help",
    "import",
    "install",
    "list",
    "login",
    "logout",
    "marketplace",
    "pair",
    "remove",
    "rm",
    "serve",
    "show",
    "start",
    "status",
    "stop",
    "uninstall",
    "update",
    "validate",
];

fn one_shot(provider: CliProvider) -> OneShot {
    match provider {
        // `agents` and `attach` open a screen of their own.
        CliProvider::Claude => OneShot {
            options: &["-p", "--print"],
            commands: &["accept-program", "auto-mode", "setup-token", "ultrareview"],
            topics: &["auth", "gateway", "mcp", "plugin", "plugins"],
            orders: &[
                "doctor", "import", "install", "kill", "logs", "purge", "respawn", "rm", "stop",
                "update", "upgrade",
            ],
            ..OneShot::default()
        },
        // `agentview` opens a screen of its own.
        CliProvider::Gemini => OneShot {
            options: &["-p", "--print", "--prompt"],
            opens: &["-i", "--prompt-interactive"],
            commands: &["acp", "mic-serve", "remote-control"],
            topics: &["changelog", "mcp", "plugin", "plugins"],
            orders: &[
                "agent",
                "agents",
                "conversations",
                "help",
                "install",
                "login",
                "logout",
                "models",
                "server",
                "update",
                "usage",
            ],
        },
        // `dashboard` opens a screen of its own, and `persist` can attach to one.
        CliProvider::Grok => OneShot {
            options: &["-p", "--single", "--prompt-file", "--prompt-json"],
            commands: &[
                "agent-host",
                "ah",
                "completions",
                "disk-usage",
                "du",
                "generate-rule",
                "whoami",
            ],
            topics: &["agent", "bedrock", "mcp", "plugin", "worktree"],
            orders: &[
                "about",
                "automations",
                "clone",
                "cloud",
                "doctor",
                "env",
                "export",
                "help",
                "inspect",
                "leader",
                "login",
                "logout",
                "memory",
                "models",
                "rule",
                "sessions",
                "setup",
                "team",
                "trace",
                "update",
                "usage",
                "version",
                "worker",
                "wrap",
            ],
            ..OneShot::default()
        },
        // `agents`, `resume` and `fork` open a conversation.
        CliProvider::Codex => OneShot {
            commands: &[
                "exec",
                "e",
                "app-server",
                "exec-server",
                "mcp-server",
                "migrate-nfs-db",
                "migrate-rollouts",
                "remote-control",
            ],
            topics: &["completion", "mcp", "plugin", "sandbox"],
            orders: &[
                "app",
                "archive",
                "debug",
                "delete",
                "doctor",
                "features",
                "help",
                "login",
                "logout",
                "queue",
                "review",
                "unarchive",
                "update",
            ],
            ..OneShot::default()
        },
        // The word it takes is a folder and never a prompt. `mini` is a
        // conversation.
        CliProvider::OpenCode => OneShot {
            opens: &["-p", "--prompt"],
            commands: &[
                "run",
                "serve",
                "service",
                "acp",
                "api",
                "auth",
                "debug",
                "machine",
                "mcp",
                "models",
                "pair",
                "plugin",
                "reload",
                "session",
                "stats",
                "uninstall",
                "update",
                "upgrade",
            ],
            ..OneShot::default()
        },
    }
}

/// Whether the arguments of a CLI's process ask it for one answer, for a server
/// or for a command of its own, rather than for a conversation on the terminal
/// (changes 433 and 440). `ps` prints them without their quotes, so nothing
/// counts past the first word that can be neither an option nor the value of
/// one, since it may be the prompt, and a command a prompt can begin with
/// counts only where no prompt follows it.
pub(crate) fn cli_runs_once(provider: CliProvider, args: &str) -> bool {
    let known = one_shot(provider);
    let mut after_option = false;
    let mut words = args.split_whitespace().skip(1).peekable();
    while let Some(word) = words.next() {
        let name = word.split('=').next().unwrap_or(word);
        if known.options.contains(&name) || known.commands.contains(&word) {
            return true;
        }
        if known.opens.contains(&name) {
            return false;
        }
        if word.starts_with('-') {
            let bare =
                BARE_OPTIONS.contains(&name) || name == "-c" && provider != CliProvider::Codex;
            after_option = name == word && !bare;
        } else if !std::mem::take(&mut after_option) {
            let (topic, next) = (known.topics.contains(&word), words.peek());
            return (topic || known.orders.contains(&word))
                && next.is_none_or(|next| {
                    next.starts_with('-') || topic && COMMAND_ACTIONS.contains(next)
                });
        }
    }
    false
}

/// Parses macOS `ps -o etime=` strings (`[[DD-]HH:]MM:SS`) into elapsed seconds.
pub(crate) fn parse_ps_etime_secs(raw: &str) -> Option<u64> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    let (days, rest) = match text.split_once('-') {
        Some((d, r)) => (d.parse::<u64>().ok()?, r),
        None => (0, text),
    };
    let parts: Vec<&str> = rest.split(':').collect();
    let (hours, minutes, secs) = match parts.as_slice() {
        [m, s] => (0u64, m.parse::<u64>().ok()?, s.parse::<u64>().ok()?),
        [h, m, s] => (
            h.parse::<u64>().ok()?,
            m.parse::<u64>().ok()?,
            s.parse::<u64>().ok()?,
        ),
        _ => return None,
    };
    days.checked_mul(86_400)?
        .checked_add(hours.checked_mul(3_600)?)?
        .checked_add(minutes.checked_mul(60)?)?
        .checked_add(secs)
}

/// Extracts the working directory path from `lsof -a -p <pid> -d cwd -Fn`.
pub(crate) fn parse_lsof_cwd(stdout: &str) -> Option<PathBuf> {
    stdout.lines().find_map(|line| {
        let path = line.strip_prefix('n')?;
        (!path.is_empty() && path.starts_with('/')).then(|| PathBuf::from(path))
    })
}

/// Inspects a foreground CLI PID once when `(provider, pid)` changes to read
/// its real start time, explicit resume/session ID, and working directory.
/// Raw command arguments are never logged or persisted.
pub(crate) fn inspect_foreground_cli_process(
    provider: CliProvider,
    pid: u32,
    pane_cwd: Option<&Path>,
) -> AdoptedCliObservation {
    let mut obs = AdoptedCliObservation {
        provider,
        pid: Some(pid),
        started_at: None,
        cwd: pane_cwd.map(Path::to_path_buf),
        native_session_id: None,
        runs_once: false,
    };
    let pid_str = pid.to_string();
    let mut raw_args: Option<String> = None;
    let mut ps = Command::new("/bin/ps");
    ps.args(["-p", &pid_str, "-o", "etime=,args="]);
    if let Ok(output) = run_command_with_timeout(&mut ps, Duration::from_secs(2)) {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(line) = stdout.lines().find(|line| !line.trim().is_empty()) {
                let trimmed = line.trim();
                if let Some((etime, args)) = trimmed.split_once(char::is_whitespace) {
                    if let Some(elapsed) = parse_ps_etime_secs(etime) {
                        obs.started_at = Some(now().saturating_sub(elapsed));
                    }
                    let args = args.trim();
                    obs.native_session_id = native_session_id_from_process_args(provider, args);
                    obs.runs_once = cli_runs_once(provider, args);
                    if provider == CliProvider::Codex {
                        raw_args = Some(args.to_owned());
                    }
                }
            }
        }
    }
    let mut lsof_cwd: Option<PathBuf> = None;
    let mut lsof = Command::new("/usr/sbin/lsof");
    lsof.args(["-a", "-p", &pid_str, "-d", "cwd", "-Fn"]);
    if let Ok(output) = run_command_with_timeout(&mut lsof, Duration::from_secs(2)) {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            lsof_cwd = parse_lsof_cwd(&stdout);
            if let Some(cwd) = lsof_cwd.clone() {
                obs.cwd = Some(cwd);
            }
        }
    }
    if let Some(args) = raw_args.as_deref() {
        if let Some(cd) = codex_cd_from_process_args(args, lsof_cwd.as_deref().or(pane_cwd)) {
            obs.cwd = Some(cd);
        }
    }
    obs
}

/// Extracts foreground CLI and PID from the 7-column `pane_device_processes`
/// output directly without formatting an intermediate 5-column `String`.
pub(crate) fn parse_foreground_cli_pid_from_extended(listing: &str) -> Option<(CliProvider, u32)> {
    select_foreground_cli_with_pid(
        parse_extended_ps_rows(listing)
            .map(|(pid, ppid, pgid, tpgid, _stat, _cpu, comm)| (pid, ppid, pgid, tpgid, comm)),
    )
}

/// Extracts foreground CLI from the 7-column `pane_device_processes` output
/// directly without formatting an intermediate 5-column `String`.
#[cfg(test)]
pub(crate) fn parse_foreground_cli_from_extended(listing: &str) -> Option<CliProvider> {
    parse_foreground_cli_pid_from_extended(listing).map(|(provider, _)| provider)
}

/// The CLI a process is, going by the name `ps` prints for it.
fn cli_by_executable(comm: &str) -> Option<CliProvider> {
    let executable = comm.trim_end().rsplit('/').next()?;
    [
        CliProvider::Claude,
        CliProvider::Codex,
        CliProvider::Gemini,
        CliProvider::OpenCode,
        CliProvider::Grok,
    ]
    .into_iter()
    .find(|provider| provider.executable() == executable)
}

/// What has a terminal's foreground (change 433), the least telling first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TerminalFront {
    /// A shell, waiting at its prompt.
    Shell,
    /// A command that is not an agent CLI.
    Command,
    /// An agent CLI.
    Cli,
}

/// What the foreground process group (`pgid == tpgid`) of a terminal's device
/// is. The shell the person types into has that group to itself: a job gets one
/// of its own, and a script shares its shell's with whatever it runs. `cli` is
/// a process known to be a CLI by something other than its name, for one
/// installed through npm runs as `node`. `None` when no such group is listed.
pub(crate) fn terminal_front(listing: &str, cli: Option<u32>) -> Option<TerminalFront> {
    let mut front = None;
    for (pid, _, pgid, tpgid, stat, _, comm) in parse_extended_ps_rows(listing) {
        if pgid != tpgid || stat.starts_with('Z') {
            continue;
        }
        if cli == Some(pid) || cli_by_executable(comm).is_some() {
            return Some(TerminalFront::Cli);
        }
        if !is_shell_name(comm) {
            front = Some(TerminalFront::Command);
        }
        front = front.or(Some(TerminalFront::Shell));
    }
    front
}

/// Summarises the OS state, cumulative CPU time, and active child presence of
/// the foreground process group (`pgid == tpgid`) on a pane's terminal device.
pub(crate) fn parse_pane_process_health(listing: &str) -> Option<PaneProcessHealth> {
    let foreground: Vec<_> = parse_extended_ps_rows(listing)
        .filter(|&(_, _, pgid, tpgid, _, _, _)| tpgid != 0 && pgid == tpgid)
        .collect();
    if foreground.is_empty() {
        return None;
    }
    let fg_pids: HashSet<u32> = foreground.iter().map(|&(pid, ..)| pid).collect();
    let mut total_cpu_centis = 0u64;
    let mut all_stopped = true;
    let mut all_zombie = true;
    let mut has_active_child = false;
    for &(pid, ppid, _, _, stat, cpu, comm) in &foreground {
        total_cpu_centis = total_cpu_centis.saturating_add(cpu);
        let first = stat.chars().next().unwrap_or('S');
        let is_stopped = first == 'T';
        let is_zombie = first == 'Z';
        if !is_stopped {
            all_stopped = false;
        }
        if !is_zombie {
            all_zombie = false;
        }
        // A non-frozen descendant inside the foreground group (such as a tool
        // call running cargo/pytest/sleep) signals a real running turn, not a
        // deadlocked CLI.
        let is_cli = cli_by_executable(comm).is_some();
        if ppid != pid && fg_pids.contains(&ppid) && !is_cli && !is_stopped && !is_zombie {
            has_active_child = true;
        }
    }
    let state = if all_zombie {
        PaneProcessState::Zombie
    } else if all_stopped {
        PaneProcessState::Stopped
    } else {
        PaneProcessState::Normal
    };
    Some(PaneProcessHealth {
        state,
        total_cpu_centis,
        has_active_child,
    })
}

/// The shells a plain terminal can be waiting in. `exec "$SHELL" -l` leaves the
/// pane's one process under one of these names, with or without the leading
/// `-` a login shell may carry.
const IDLE_SHELLS: [&str; 9] = [
    "zsh", "bash", "sh", "fish", "dash", "ksh", "tcsh", "csh", "nu",
];

/// More shells a person can have made their own (change 433). A terminal at one
/// of their prompts reads as idle, but is not ended for it.
const OTHER_SHELLS: [&str; 5] = ["pwsh", "elvish", "xonsh", "mksh", "yash"];

/// The name of a program without its folder or a login shell's leading `-`.
fn shell_name(comm: &str) -> &str {
    let executable = comm.rsplit('/').next().unwrap_or(comm);
    executable.strip_prefix('-').unwrap_or(executable)
}

/// Whether a process goes by a shell's name.
pub(crate) fn is_shell_name(comm: &str) -> bool {
    let name = shell_name(comm);
    IDLE_SHELLS.contains(&name) || OTHER_SHELLS.contains(&name)
}

/// Whether a pane's terminal device holds nothing but a shell waiting at its
/// prompt (change 365): one process on the device, a shell, leading the
/// foreground group and not stopped. A command in the foreground, a job in the
/// background, or a line that cannot be read all say no. The answer ends the
/// terminal, so doubt keeps it running.
pub(crate) fn pane_holds_only_an_idle_shell(listing: &str) -> bool {
    let mut lines = listing.lines().filter(|line| !line.trim().is_empty());
    let (Some(only), None) = (lines.next(), lines.next()) else {
        return false;
    };
    let Some((pid, _, pgid, tpgid, stat, _, comm)) = parse_extended_ps_rows(only).next() else {
        return false;
    };
    pid == pgid
        && pgid == tpgid
        && !stat.starts_with(['T', 'Z'])
        && IDLE_SHELLS.contains(&shell_name(comm))
}

/// The process that started the tmux client `client`, read from the processes
/// on the client's own device. `None` when the client is no longer there.
pub(crate) fn client_parent(listing: &str, client: u32) -> Option<u32> {
    parse_extended_ps_rows(listing)
        .find(|row| row.0 == client)
        .map(|row| row.1)
}

/// Whether somebody else is looking at the terminal `name`: a client on a
/// terminal device that this process did not start — Terminal.app opened from
/// the header menu, a second Operon showing the same session. A control client
/// has no device and is nobody's screen. Doubt says yes.
fn tmux_terminal_has_a_foreign_client(name: &str) -> bool {
    let mut clients = tmux_command();
    clients.args([
        "list-clients",
        "-t",
        name,
        "-F",
        "#{client_pid} #{client_tty}",
    ]);
    let Ok(output) = run_tmux(&mut clients, Duration::from_secs(5)) else {
        return true;
    };
    if !output.status.success() {
        return true;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.trim().split_once(' '))
        .any(|(pid, tty)| {
            let (Ok(pid), Some(device)) = (pid.parse::<u32>(), pane_device(tty)) else {
                return true;
            };
            pane_device_processes(device)
                .and_then(|processes| client_parent(&processes, pid))
                .is_some_and(|parent| parent != std::process::id())
        })
}

/// Whether the terminal `name` is one pane holding an idle shell that nobody
/// else is looking at, read from the processes on that pane's device. A
/// session split into several panes, or one tmux cannot list, is not idle.
pub(crate) fn tmux_terminal_is_idle(name: &str) -> bool {
    let mut panes = tmux_command();
    panes.args(["list-panes", "-s", "-t", name, "-F", "#{pane_tty}"]);
    let Ok(output) = run_tmux(&mut panes, Duration::from_secs(5)) else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    let listing = String::from_utf8_lossy(&output.stdout);
    // An empty line is a pane too, one tmux did not finish telling about.
    if listing.lines().count() != 1 {
        return false;
    }
    pane_device(&listing)
        .and_then(pane_device_processes)
        .is_some_and(|processes| pane_holds_only_an_idle_shell(&processes))
        && !tmux_terminal_has_a_foreign_client(name)
}

/// Whether a pane's foreground process group holds only non-stopped idle shells
/// (no active command or agent CLI), ignoring background helpers such as
/// `gitstatusd` in other process groups (change 452). Fails closed on empty or
/// unparseable listings.
pub(crate) fn pane_foreground_is_idle_shell(listing: &str) -> bool {
    let mut saw_foreground = false;
    for (_, _, pgid, tpgid, stat, _, comm) in parse_extended_ps_rows(listing) {
        if tpgid == 0 || pgid != tpgid || stat.starts_with('Z') {
            continue;
        }
        saw_foreground = true;
        if stat.starts_with('T')
            || !IDLE_SHELLS.contains(&shell_name(comm))
            || cli_by_executable(comm).is_some()
        {
            return false;
        }
    }
    saw_foreground
}

/// Whether the terminal `name` has only idle shell foreground panes (or dead
/// panes) and no foreign client attached (change 452). Unlike
/// `tmux_terminal_is_idle`, background shell helpers and multiple idle panes do
/// not block automatic cleanup.
pub(crate) fn tmux_terminal_is_idle_for_auto_cleanup(name: &str) -> bool {
    let mut panes = tmux_command();
    panes.args([
        "list-panes",
        "-s",
        "-t",
        name,
        "-F",
        "#{pane_dead}\t#{pane_tty}",
    ]);
    let Ok(output) = run_tmux(&mut panes, Duration::from_secs(5)) else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    let listing = String::from_utf8_lossy(&output.stdout);
    let mut saw_pane = false;
    for line in listing.lines() {
        let Some((dead, tty)) = line.split_once('\t') else {
            return false;
        };
        saw_pane = true;
        match dead {
            "1" => continue,
            "0" => {
                let is_idle = pane_device(tty)
                    .and_then(pane_device_processes)
                    .is_some_and(|processes| pane_foreground_is_idle_shell(&processes));
                if !is_idle {
                    return false;
                }
            }
            _ => return false,
        }
    }
    saw_pane && !tmux_terminal_has_a_foreign_client(name)
}

/// The terminal device of the first pane `list-panes -F '#{pane_tty}'`
/// printed, as `ps -t` takes it: `ttys012` for `/dev/ttys012`. Anything but a
/// plain device name is refused, since `ps` would read it as an option or a
/// path.
pub(crate) fn pane_device(listing: &str) -> Option<&str> {
    let device = listing.lines().next()?.trim().strip_prefix("/dev/")?;
    (!device.is_empty() && device.chars().all(|c| c.is_ascii_alphanumeric())).then_some(device)
}

/// Which CLI a terminal's process listing (`pid ppid pgid tpgid comm` per line)
/// has in front. Only the foreground process group counts (`pgid == tpgid`): a
/// CLI's MCP servers sit in groups of their own, and a CLI sent to the
/// background is not what the person is looking at. A CLI started by another
/// CLI — Claude running `codex exec` as a tool — is the outer one's, so a named
/// process with a named ancestor in the group is passed over. Two CLIs left
/// side by side are not guessed between.
#[cfg(test)]
pub(crate) fn parse_foreground_cli(listing: &str) -> Option<CliProvider> {
    select_foreground_cli(listing.lines().filter_map(|line| {
        let mut rest = line.trim_start();
        let mut numbers = [0u32; 4];
        for number in &mut numbers {
            let end = rest.find(char::is_whitespace)?;
            *number = rest[..end].parse().ok()?;
            rest = rest[end..].trim_start();
        }
        let [pid, ppid, pgid, tpgid] = numbers;
        Some((pid, ppid, pgid, tpgid, rest))
    }))
}

#[cfg(test)]
fn select_foreground_cli<'a>(
    rows: impl Iterator<Item = (u32, u32, u32, u32, &'a str)>,
) -> Option<CliProvider> {
    select_foreground_cli_with_pid(rows).map(|(provider, _)| provider)
}

fn select_foreground_cli_with_pid<'a>(
    rows: impl Iterator<Item = (u32, u32, u32, u32, &'a str)>,
) -> Option<(CliProvider, u32)> {
    let foreground = rows
        .filter_map(|(pid, ppid, pgid, tpgid, comm)| {
            if pgid != tpgid {
                return None;
            }
            Some((pid, ppid, cli_by_executable(comm)))
        })
        .collect::<Vec<_>>();
    let named_parent = |mut pid: u32| {
        // Bounded by the listing's length, so a pid that is its own ancestor
        // cannot loop.
        for _ in 0..foreground.len() {
            let Some(&(_, ppid, _)) = foreground.iter().find(|(p, ..)| *p == pid) else {
                return false;
            };
            match foreground.iter().find(|(p, ..)| *p == ppid) {
                Some((_, _, Some(_))) => return true,
                Some(_) => pid = ppid,
                None => return false,
            }
        }
        false
    };
    let mut outermost = foreground
        .iter()
        .filter(|(pid, _, provider)| provider.is_some() && !named_parent(*pid))
        .filter_map(|(pid, _, provider)| provider.map(|p| (p, *pid)));
    let (first_provider, first_pid) = outermost.next()?;
    outermost
        .all(|(other, _)| other == first_provider)
        .then_some((first_provider, first_pid))
}

/// What one tmux observation is allowed to say about a session's state.
///
/// Only an exit status the app actually read is grounds for a verdict: `0` is
/// `Exited` and anything else is `Failed`. A pane that is dead without a status,
/// or a session that is not there at all, ends as `Lost` — the run is over and
/// the outcome was never observed. Calling either of those a failure puts a red
/// mark on work that most likely finished, which is what happens to every
/// session on the list after a reboot takes the tmux server with it.
pub(crate) fn tmux_error_state(stderr: &str) -> TmuxState {
    let error = stderr.to_lowercase();
    if error.contains("permission denied") || error.contains("operation not permitted") {
        return TmuxState::Unknown;
    }
    if [
        "can't find session",
        "can't find window",
        "can't find pane",
        "no server running",
        "no such session",
        "error connecting to",
        "failed to connect to",
        "connection refused",
    ]
    .iter()
    .any(|needle| error.contains(needle))
    {
        TmuxState::Gone
    } else {
        TmuxState::Unknown
    }
}

/// A session that ended without producing what it was asked for can be run
/// again from its own record. That covers the failures and it covers the runs
/// whose terminal disappeared — the second is the one a person most wants back,
/// because nothing about it says the work was finished.
pub(crate) fn can_retry_session(status: &SessionStatus) -> bool {
    matches!(status, SessionStatus::Failed | SessionStatus::Lost)
}

pub(crate) fn retry_tmux_action(observation: TmuxObservation) -> RetryTmuxAction {
    match observation.state {
        TmuxState::Alive => RetryTmuxAction::RefuseAlive,
        TmuxState::Dead => RetryTmuxAction::RemoveDead,
        TmuxState::Gone => RetryTmuxAction::Ready,
        TmuxState::Unknown => RetryTmuxAction::RefuseUnknown,
    }
}

pub(crate) fn tmux_cleanup_failure_result(
    error: String,
    observed_after: TmuxState,
) -> UiResult<()> {
    if observed_after == TmuxState::Gone {
        Ok(())
    } else {
        Err(error)
    }
}

pub(crate) fn close_tmux_session_confirming_gone(name: &str) -> UiResult<()> {
    let mut command = tmux_command();
    command.args(["kill-session", "-t", name]);
    let cleanup = run_command_with_timeout(&mut command, Duration::from_secs(5));
    let error = match cleanup {
        Ok(output)
            if output.status.success()
                || tmux_error_state(&String::from_utf8_lossy(&output.stderr))
                    == TmuxState::Gone =>
        {
            return Ok(());
        }
        Ok(output) => tf!(
            "ターミナルを閉じられませんでした: {p0}",
            p0 = String::from_utf8_lossy(&output.stderr).trim()
        ),
        Err(error) => tf!("tmux を実行できませんでした: {error}", error = error),
    };
    // The terminal may disappear between the initial observation and the
    // kill command, or the command may time out after completing. Re-observe
    // the requested end state before showing a false failure.
    tmux_cleanup_failure_result(error, tmux_observation(name).state)
}

pub(crate) fn prepare_tmux_for_retry(name: &str) -> UiResult<()> {
    match retry_tmux_action(tmux_observation(name)) {
        RetryTmuxAction::RefuseAlive => Err(
            tr("そのターミナルはまだ実行中です。「残ったターミナルを閉じる」を実行してから、もう一度「再試行」を選んでください。")
                .into(),
        ),
        RetryTmuxAction::RemoveDead => {
            let mut command = tmux_command();
            command.args(["kill-session", "-t", name]);
            let cleanup = run_command_with_timeout(&mut command, Duration::from_secs(5));
            let cleanup_error = match cleanup {
                Ok(output)
                    if output.status.success()
                        || tmux_error_state(&String::from_utf8_lossy(&output.stderr))
                            == TmuxState::Gone =>
                {
                    return Ok(());
                }
                Ok(output) => tf!("古いターミナルを停止できませんでした: {p0}", p0 = String::from_utf8_lossy(&output.stderr).trim()),
                Err(error) => tf!("古いターミナルを停止できませんでした: {error}", error = error),
            };
            // A timeout or non-zero result can arrive after tmux already
            // removed the session. Re-observe before refusing the retry so
            // externally completed cleanup is not reported as a failure.
            if retry_tmux_action(tmux_observation(name)) == RetryTmuxAction::Ready {
                Ok(())
            } else {
                Err(cleanup_error)
            }
        }
        RetryTmuxAction::Ready => Ok(()),
        RetryTmuxAction::RefuseUnknown => {
            Err(tr("古いターミナルがまだ開いているか判定できませんでした。").into())
        }
    }
}

/// Whether a stored session's launch finds `executable`. In the application,
/// wherever the PATH says.
///
/// The test build finds a bare name the system also holds, or one first found
/// in a folder a test put on the command path itself, never one first found in
/// a folder of the PATH it inherited (change 382, #67): there an installed, signed-in agent CLI would
/// be handed the test's prompt, permission prompts off, in the test's folder.
/// CI has no agent CLI, so a launch there already stopped here; a machine
/// with one installed now stops the same way.
fn launch_may_run(executable: &str) -> bool {
    #[cfg(test)]
    if !executable.contains('/') {
        return suite_may_run(
            executable,
            current_command_path().as_deref(),
            std::env::var_os("PATH").as_deref(),
        );
    }
    tool_available(executable)
}

/// Whether `path` holds `executable`, and either the system holds it too — a
/// person's wrapper named `sh` ahead of `/bin/sh` is still a shell — or the
/// first folder holding it is one `inherited` does not list.
#[cfg(test)]
pub(crate) fn suite_may_run(
    executable: &str,
    path: Option<&std::ffi::OsStr>,
    inherited: Option<&std::ffi::OsStr>,
) -> bool {
    const SYSTEM: [&str; 4] = ["/bin", "/usr/bin", "/sbin", "/usr/sbin"];
    let inherited = inherited
        .map(|paths| std::env::split_paths(paths).collect::<Vec<_>>())
        .unwrap_or_default();
    path.and_then(|paths| {
        std::env::split_paths(paths)
            .find(|directory| is_executable_file(&directory.join(executable)))
    })
    .is_some_and(|found| {
        SYSTEM
            .iter()
            .any(|system| is_executable_file(&Path::new(system).join(executable)))
            || !inherited.contains(&found)
    })
}

/// Picks the working directory to start `session` in. When reopening a native
/// conversation, prefer `native_session_cwd` (if it still exists) so a session
/// that switched worktrees during its run still resumes where the CLI stores
/// the conversation.
pub(crate) fn session_launch_directory(session: &Session, project_path: &Path) -> PathBuf {
    if is_native_resume_command(&session.agent_command) {
        if let Some(native_cwd) = session
            .native_session_cwd
            .as_deref()
            .filter(|path| path.is_dir())
        {
            return native_cwd.to_path_buf();
        }
    }
    session
        .worktree_path
        .clone()
        .unwrap_or_else(|| project_path.to_path_buf())
}

pub(crate) fn launch_stored_session(
    session: &Session,
    project_path: &Path,
    retrying: bool,
    auto_approve_workspace_prompts: bool,
    hooks: Option<&HookEnvironment>,
    // `account` is which login this session runs under, already resolved to
    // `KEY=VALUE` pairs by the caller. Empty is the machine's own, which is the
    // launch every build before change 031 made. It is resolved outside this
    // module so the tmux layer stays a layer that starts sessions rather than
    // one that knows what an account is.
    account: &[(&'static str, String)],
    unset_environment: &[&'static str],
) -> UiResult<Option<String>> {
    let worktree_path = session_launch_directory(session, project_path);
    if !worktree_path.is_dir() {
        return Err(tr("セッションの作業フォルダが存在しません。").into());
    }
    if !is_allowed_session_path(project_path, &worktree_path) {
        return Err(
            tr("作業フォルダが、登録済みのどのプロジェクトのフォルダでも Git worktree でもありません。").into(),
        );
    }
    if !tool_available("tmux") {
        return Err(tr(
            "tmux が必要です。次のコマンドでインストールしてください: brew install tmux",
        )
        .into());
    }
    if session.agent == "terminal" && session.agent_command.is_empty() {
        reopen_or_start_plain_terminal(
            &session.tmux_name,
            &worktree_path,
            &session_variables(hooks, account),
        )?;
    } else {
        if retrying {
            prepare_tmux_for_retry(&session.tmux_name)?;
        }
        let command = stored_launch_command(session, project_path)?;
        let executable = command.split_whitespace().next().unwrap_or_default();
        if !launch_may_run(executable) {
            return Err(tf!(
                "「{executable}」が PATH 上に見つかりません。",
                executable = executable
            ));
        }
        start_tmux_agent_session_with_unset(
            &session.tmux_name,
            &worktree_path,
            &agent_shell_command(&command, &session.goal),
            &session_variables(hooks, account),
            unset_environment,
        )
        .map_err(|error| error.to_string())?;
        if auto_approve_workspace_prompts {
            let tmux_name = session.tmux_name.clone();
            thread::spawn(move || {
                let _ = auto_approve_workspace_trust_prompt(&tmux_name);
            });
        }
    }
    Ok(git_branch(&worktree_path).ok())
}

/// The shell command a stored session starts or retries with. An agent launch
/// read back from the store goes through the same gate as one typed today: a
/// build before change 241 let a line break into a custom command and saved
/// it, and this string reaches tmux as one shell line. Run scripts and plain
/// terminals carry a person's own shell on purpose and are not agent launches.
pub(crate) fn stored_launch_command(session: &Session, project_path: &Path) -> UiResult<String> {
    // A CLI typed into a terminal has no command of its own, and its kind is
    // not always the name it runs by: Antigravity's is `agy` (change 436).
    let command = if session.agent_command.is_empty() {
        agent_binary(&session.agent)
    } else {
        &session.agent_command
    };
    let command = resolved_native_resume_command(
        command,
        session.native_session_id.as_deref(),
        session.native_session_path.as_deref(),
        project_path,
    )?;
    if AGENTS.contains(&session.agent.as_str()) && !is_safe_agent_command(&command) {
        return Err(tr("カスタムコマンドに指定できるのは実行ファイルと通常のフラグだけです。シェル演算子は使えません。").into());
    }
    Ok(command)
}

/// The `-e KEY=VALUE` arguments that tell a managed session who it is and, while
/// the status hooks are on, where to report. Set on the session rather than on
/// the pane, because `respawn-pane` builds the new process's environment from
/// the session's — which is how a retried launch keeps its identity.
fn hook_variables(hooks: Option<&HookEnvironment>) -> Vec<(&'static str, String)> {
    hooks.map(HookEnvironment::variables).unwrap_or_default()
}

/// Everything a managed session is created with: the hook identity, and the
/// login it runs under. One function so that a launch path cannot pick up one
/// and forget the other.
pub(crate) fn session_variables(
    hooks: Option<&HookEnvironment>,
    account: &[(&'static str, String)],
) -> Vec<(&'static str, String)> {
    session_variables_with_path(hooks, account, current_command_path().as_deref())
}

/// `session_variables` with an explicit `PATH` value so tests and runtime
/// refreshes share one path without mutating process environment variables
/// (change 346, #11).
pub(crate) fn session_variables_with_path(
    hooks: Option<&HookEnvironment>,
    account: &[(&'static str, String)],
    path: Option<&std::ffi::OsStr>,
) -> Vec<(&'static str, String)> {
    let mut variables = hook_variables(hooks);
    variables.extend(account.iter().cloned());
    // A command in the pane that runs an Operon by another name — `cargo run`,
    // or the stable bundle's `knowledge search` — is the development install
    // there too, and reads the data this session belongs to (change 362).
    if channel() == Channel::Dev {
        variables.push((CHANNEL_ENV, DEV_CHANNEL_VALUE.to_owned()));
    }
    // The PATH `tool_available` checked the command against (changes 327, 346).
    // A tmux server started earlier by another program keeps that program's
    // PATH, which could run a different `codex` than the one Operon found.
    if let Some(path) = path {
        variables.push(("PATH", path.to_string_lossy().into_owned()));
    }
    variables
}

pub(crate) fn start_tmux_agent_session(
    name: &str,
    cwd: &Path,
    command: &str,
    environment: &[(&'static str, String)],
) -> Result<()> {
    start_tmux_agent_session_with_unset(name, cwd, command, environment, &[])
}

pub(crate) fn start_tmux_agent_session_with_unset(
    name: &str,
    cwd: &Path,
    command: &str,
    environment: &[(&'static str, String)],
    unset_environment: &[&'static str],
) -> Result<()> {
    // tmux destroys a window whose command exits while retain-on-exit is still
    // off, taking the agent's exit status and its error output with it. An
    // agent that fails on its first line is exactly the case worth reporting,
    // so hold the window open with a placeholder that cannot exit, configure
    // the session, and only then hand the pane to the agent command.
    let (secret_env, public_env): (Vec<_>, Vec<_>) = environment
        .iter()
        .cloned()
        .partition(|(key, _)| SUPPORTED_API_KEY_ENVS.contains(key));
    let mut tmux = tmux_command();
    tmux.args(["new-session", "-d", "-s", name, "-c"])
        .arg(cwd)
        .args(
            public_env
                .iter()
                .flat_map(|(key, value)| ["-e".to_owned(), format!("{key}={value}")]),
        )
        // `cat` blocks on the pane's own tty forever and writes nothing, so it
        // neither races the configuration below nor leaves output behind.
        .arg("/bin/cat");
    let created = run_command_with_timeout(&mut tmux, TMUX_PATIENCE)?;
    if !created.status.success() {
        return Err(anyhow!(String::from_utf8_lossy(&created.stderr).to_string()));
    }
    let unset_steps = agent_session_unset_steps(name, environment, unset_environment);
    if let Err(error) = configure_tmux_session(name)
        .and_then(|()| {
            if unset_steps.is_empty() {
                Ok(())
            } else {
                run_tmux_steps(&unset_steps)
            }
        })
        .and_then(|()| {
            if secret_env.is_empty() {
                Ok(())
            } else {
                apply_tmux_secret_environment(name, &secret_env)
            }
        })
        .and_then(|()| retire_tmux_placeholder(name))
        .and_then(|()| respawn_tmux_pane(name, cwd, command))
    {
        kill_tmux_session(name);
        return Err(error);
    }
    Ok(())
}

/// Format a `tmux source-file -` script setting environment variables without
/// placing secret values in any process argv.
pub(crate) fn tmux_set_environment_script(
    name: &str,
    vars: &[(&'static str, String)],
) -> Result<String> {
    fn tmux_single_quote(value: &str) -> Result<String> {
        if value.contains('\n') || value.contains('\r') || value.contains('\0') {
            return Err(anyhow!("control character rejected in tmux environment"));
        }
        let mut out = String::with_capacity(value.len() + 2);
        out.push('\'');
        for ch in value.chars() {
            if ch == '\'' {
                out.push_str("'\"'\"'");
            } else {
                out.push(ch);
            }
        }
        out.push('\'');
        Ok(out)
    }

    let quoted_name = tmux_single_quote(name)?;
    let mut script = String::new();
    for (key, value) in vars {
        let quoted_key = tmux_single_quote(key)?;
        let quoted_value = tmux_single_quote(value)?;
        script.push_str("set-environment -t ");
        script.push_str(&quoted_name);
        script.push(' ');
        script.push_str(&quoted_key);
        script.push(' ');
        script.push_str(&quoted_value);
        script.push('\n');
    }
    Ok(script)
}

fn apply_tmux_secret_environment(name: &str, vars: &[(&'static str, String)]) -> Result<()> {
    let script = tmux_set_environment_script(name, vars)?;
    let mut tmux = tmux_command();
    tmux.args(["source-file", "-"]);
    let status = run_command_with_stdin_timeout(&mut tmux, script.as_bytes(), TMUX_PATIENCE)?;
    if !status.success() {
        return Err(anyhow!(
            "failed to apply secret session environment via tmux source-file"
        ));
    }
    Ok(())
}

/// What an agent session is cleared of before its placeholder hands the pane to
/// the agent: the variables its account unsets, and the pane identity it was not
/// given (change 383). One tmux, its commands joined by `;`: a launch with hooks
/// off leaves out three of the five identity variables, and three more processes
/// on the launch path cost seconds on a loaded machine.
pub(crate) fn agent_session_unset_steps(
    name: &str,
    environment: &[(&'static str, String)],
    unset_environment: &[&'static str],
) -> Vec<TmuxStep> {
    let commands = unset_environment
        .iter()
        .map(|key| ["set-environment", "-u", "-t", name, key])
        .chain(identity_left_out(environment).map(|key| ["set-environment", "-r", "-t", name, key]))
        .collect::<Vec<_>>();
    if commands.is_empty() {
        return Vec::new();
    }
    vec![TmuxStep::required(commands.join(&";"))]
}

/// Lets the placeholder `cat` exit before the agent is forked. `respawn-pane -k`
/// closes the pane's master and forks straight away, while the dying `cat`
/// still holds its terminal, so for that moment the launch needs a second pty;
/// with only one to spare macOS refuses with `fork failed: Device not
/// configured` (change 160). An end-of-file on the pane's tty ends `cat`, and
/// remain-on-exit — set by now — keeps the dead pane for the respawn.
fn retire_tmux_placeholder(name: &str) -> Result<()> {
    let mut tmux = tmux_command();
    tmux.args(["send-keys", "-t", name, "C-d"]);
    let sent = run_tmux(&mut tmux, TMUX_PATIENCE)?;
    if !sent.status.success() {
        return Err(anyhow!(String::from_utf8_lossy(&sent.stderr).to_string()));
    }
    // `cat` is gone within milliseconds. Should it outlive this, the respawn's
    // `-k` still replaces it, as it did before.
    let mut dead = false;
    for _ in 0..100 {
        if tmux_observation(name).state == TmuxState::Dead {
            dead = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if dead {
        clear_retired_placeholder(name);
    }
    Ok(())
}

/// The tty echoed the placeholder's end-of-file as "^D", and the respawn keeps
/// the pane's cells (change 161). The reset pushes the screen into the history,
/// which the clear then drops; neither alone empties both. Only a dead pane is
/// cleared, since a live `cat` could still echo. A failure costs one stray line,
/// not the launch, so it is not reported.
fn clear_retired_placeholder(name: &str) {
    let mut tmux = tmux_command();
    tmux.args([
        "send-keys",
        "-R",
        "-t",
        name,
        ";",
        "clear-history",
        "-t",
        name,
    ]);
    let _ = run_tmux(&mut tmux, Duration::from_secs(5));
}

/// Replaces whatever the pane is running with `command`, keeping the window and
/// its already-installed options.
pub(crate) fn respawn_tmux_pane(name: &str, cwd: &Path, command: &str) -> Result<()> {
    let mut tmux = tmux_command();
    tmux.args(["respawn-pane", "-k", "-t", name, "-c"])
        .arg(cwd)
        .arg(tmux_pane_command(cwd, command));
    let respawned = complete_output(run_tmux_child(
        &mut tmux,
        TMUX_PATIENCE,
        COMMAND_OUTPUT_MAX_BYTES,
        COMMAND_ERROR_MAX_BYTES,
    )?)?;
    if !respawned.status.success() {
        return Err(anyhow!(
            String::from_utf8_lossy(&respawned.stderr).to_string()
        ));
    }
    Ok(())
}

/// The command a pane runs, preceded by changing into its own directory. A
/// tmux server whose starting directory has since been deleted starts every
/// pane in that deleted directory, whatever `-c` says (measured on tmux 3.8,
/// change 164), and an agent there cannot read or write its project. If the
/// directory is gone the pane exits instead of running `command` elsewhere —
/// tmux's own fallback is the home directory. `exit` rather than `&&`, so the
/// guard holds whatever operators `command` contains.
pub(crate) fn tmux_pane_command(cwd: &Path, command: &str) -> String {
    format!(
        "cd -- {} || exit 1; {command}",
        shell_quote(&cwd.to_string_lossy())
    )
}

/// What a plain terminal runs: the login shell tmux would have started, in the
/// directory it was asked for (see `tmux_pane_command`). tmux sets `$SHELL` in
/// the pane to its `default-shell`.
const PLAIN_TERMINAL_COMMAND: &str = "exec \"$SHELL\" -l";

/// The login shell a fresh plain terminal runs. The shell is the session's
/// first process, started before any `set-environment` could reach it, so the
/// pane identity it was not given is unset in the shell itself (change 383).
pub(crate) fn plain_terminal_command(environment: &[(&'static str, String)]) -> String {
    let left_out = identity_left_out(environment).collect::<Vec<_>>();
    if left_out.is_empty() {
        PLAIN_TERMINAL_COMMAND.to_owned()
    } else {
        format!("unset {}; {PLAIN_TERMINAL_COMMAND}", left_out.join(" "))
    }
}

pub(crate) fn start_empty_tmux_session(
    name: &str,
    cwd: &Path,
    environment: &[(&'static str, String)],
) -> Result<()> {
    let mut command = tmux_command();
    command
        .args(["new-session", "-d", "-s", name, "-c"])
        .arg(cwd)
        .args(
            environment
                .iter()
                .flat_map(|(key, value)| ["-e".to_owned(), format!("{key}={value}")]),
        )
        .arg(tmux_pane_command(cwd, &plain_terminal_command(environment)));
    let created = run_command_with_timeout(&mut command, TMUX_PATIENCE)?;
    if !created.status.success() {
        return Err(anyhow!(String::from_utf8_lossy(&created.stderr).to_string()));
    }
    if let Err(error) = configure_tmux_session(name) {
        kill_tmux_session(name);
        return Err(error);
    }
    Ok(())
}

/// One `tmux` invocation in a multi-step session setup or dead-pane reopen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TmuxStep {
    pub(crate) args: Vec<std::ffi::OsString>,
    /// Whether a non-zero exit aborts the sequence (`false` for best-effort
    /// scrollback preservation on a dead pane).
    pub(crate) required: bool,
}

impl TmuxStep {
    fn required<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<std::ffi::OsString>,
    {
        Self {
            args: args.into_iter().map(Into::into).collect(),
            required: true,
        }
    }

    fn best_effort<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<std::ffi::OsString>,
    {
        Self {
            args: args.into_iter().map(Into::into).collect(),
            required: false,
        }
    }
}

fn run_tmux_steps(steps: &[TmuxStep]) -> Result<()> {
    for step in steps {
        let mut command = tmux_command();
        command.args(&step.args);
        let result = run_tmux(&mut command, TMUX_PATIENCE);
        if step.required {
            let output = result?;
            if !output.status.success() {
                return Err(anyhow!(String::from_utf8_lossy(&output.stderr).to_string()));
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PlainTerminalAction {
    StartNew,
    RespawnDead(Vec<TmuxStep>),
}

/// Decides whether opening a plain login shell in `name` starts a fresh tmux
/// session (`Gone`), respawns in place inside the dead pane (`Dead`) so prior
/// output stays in scrollback and any legacy `Pane is dead (...)` overlay is
/// cleared (change 288), or refuses a live or unreadable pane just like
/// `prepare_tmux_for_retry`.
pub(crate) fn plain_terminal_action(
    state: TmuxState,
    name: &str,
    cwd: &Path,
    environment: &[(&'static str, String)],
) -> UiResult<PlainTerminalAction> {
    match state {
        TmuxState::Gone => Ok(PlainTerminalAction::StartNew),
        TmuxState::Dead => Ok(PlainTerminalAction::RespawnDead(dead_pane_reopen_steps(
            name,
            cwd,
            environment,
        ))),
        TmuxState::Alive => Err(
            tr("そのターミナルはまだ実行中です。「残ったターミナルを閉じる」を実行してから、もう一度「再試行」を選んでください。")
                .into(),
        ),
        TmuxState::Unknown => {
            Err(tr("古いターミナルがまだ開いているか判定できませんでした。").into())
        }
    }
}

pub(crate) fn reopen_or_start_plain_terminal(
    name: &str,
    cwd: &Path,
    environment: &[(&'static str, String)],
) -> UiResult<()> {
    match plain_terminal_action(tmux_observation(name).state, name, cwd, environment)? {
        PlainTerminalAction::StartNew => {
            start_empty_tmux_session(name, cwd, environment).map_err(|error| error.to_string())
        }
        PlainTerminalAction::RespawnDead(steps) => {
            run_tmux_steps(&steps).map_err(|error| error.to_string())
        }
    }
}

/// Refreshes a dead pane's managed session environment and options, pushes its
/// visible cells into tmux scrollback history before `respawn-pane -k` resets
/// the cursor to `(0, 0)`, and respawns the login shell in place (change 288;
/// pair to `clear_retired_placeholder`, without `clear-history`).
pub(crate) fn dead_pane_reopen_steps(
    name: &str,
    cwd: &Path,
    environment: &[(&'static str, String)],
) -> Vec<TmuxStep> {
    let mut steps = tmux_session_environment_steps(name, environment);
    steps.extend(configure_tmux_session_steps(name));
    steps.push(TmuxStep::best_effort(["send-keys", "-R", "-t", name]));
    steps.push(TmuxStep {
        args: vec![
            "respawn-pane".into(),
            "-k".into(),
            "-t".into(),
            name.into(),
            "-c".into(),
            cwd.as_os_str().to_owned(),
            tmux_pane_command(cwd, PLAIN_TERMINAL_COMMAND).into(),
        ],
        required: true,
    });
    steps
}

/// What an install sets in a session to tell its panes which session they are
/// and where its hooks listen.
pub(crate) const PANE_IDENTITY_ENV_KEYS: [&str; 5] = [
    HOOK_SESSION_ENV,
    HOOK_LAUNCH_ENV,
    HOOK_ENDPOINT_ENV,
    HOOK_SOCKET_ENV,
    HOOK_EXECUTABLE_ENV,
];

pub(crate) const MANAGED_TMUX_ENV_KEYS: [&str; 18] = [
    HOOK_SESSION_ENV,
    HOOK_LAUNCH_ENV,
    HOOK_ENDPOINT_ENV,
    HOOK_SOCKET_ENV,
    HOOK_EXECUTABLE_ENV,
    CLAUDE_ACCOUNT_ENV,
    CODEX_ACCOUNT_ENV,
    GROK_ACCOUNT_ENV,
    OPENCODE_CONFIG_ENV,
    OPENCODE_DATA_ENV,
    OPENCODE_STATE_ENV,
    CLAUDE_API_KEY_ENV,
    CODEX_API_KEY_ENV,
    GEMINI_API_KEY_ENV,
    GROK_API_KEY_ENV,
    OPENROUTER_API_KEY_ENV,
    GOOGLE_API_KEY_ENV,
    AZURE_OPENAI_API_KEY_ENV,
];

/// The pane identity `environment` does not give a session (change 383, #60).
/// A server's global environment is that of whatever started it: started from
/// inside another Operon pane, it holds that pane's identity, which nobody sets
/// on purpose, and a session started or reopened without its own would report
/// hook events as that pane. Hidden with `set-environment -r`, or unset in a
/// process started before that can run.
pub(crate) fn identity_left_out<'a>(
    environment: &'a [(&'static str, String)],
) -> impl Iterator<Item = &'static str> + 'a {
    PANE_IDENTITY_ENV_KEYS
        .into_iter()
        .filter(|identity| !environment.iter().any(|(key, _)| key == identity))
}

pub(crate) fn tmux_session_environment_steps(
    name: &str,
    environment: &[(&'static str, String)],
) -> Vec<TmuxStep> {
    let mut steps = Vec::new();
    for managed in MANAGED_TMUX_ENV_KEYS {
        if !environment.iter().any(|(key, _)| *key == managed) {
            // `-u` drops the session's value and lets the server's global one
            // through. The pane identity is hidden instead (`identity_left_out`);
            // an account variable a person exports is theirs, and `-u` keeps it
            // reaching the pane.
            let removal = if PANE_IDENTITY_ENV_KEYS.contains(&managed) {
                "-r"
            } else {
                "-u"
            };
            steps.push(TmuxStep::required([
                "set-environment",
                removal,
                "-t",
                name,
                managed,
            ]));
        }
    }
    for (key, value) in environment {
        steps.push(TmuxStep::required([
            "set-environment",
            "-t",
            name,
            key,
            value.as_str(),
        ]));
    }
    steps
}

pub(crate) fn configure_tmux_session_steps(name: &str) -> Vec<TmuxStep> {
    vec![
        TmuxStep::required(["set-option", "-t", name, "remain-on-exit", "on"]),
        // Keep the pane open on exit so `#{pane_dead_status}` and error output
        // survive, without painting tmux's `Pane is dead (...)` footer (change 288).
        TmuxStep::required(["set-option", "-q", "-t", name, "remain-on-exit-format", ""]),
        TmuxStep::required(["set-option", "-t", name, "history-limit", "50000"]),
    ]
}

pub(crate) fn configure_tmux_session(name: &str) -> Result<()> {
    run_tmux_steps(&configure_tmux_session_steps(name))
}

pub(crate) fn kill_tmux_session(name: &str) {
    let mut command = tmux_command();
    command.args(["kill-session", "-t", name]);
    let _ = run_command_with_timeout(&mut command, TMUX_PATIENCE);
}

pub(crate) fn list_operon_tmux_sessions() -> Result<Vec<OrphanedTmuxSession>> {
    let mut command = tmux_command();
    command.args([
        "list-sessions",
        "-F",
        "#{session_name}\t#{session_created}\t#{pane_current_path}",
    ]);
    let output = run_tmux(&mut command, Duration::from_secs(5))?;
    tmux_session_listing_result(
        output.status.success(),
        &String::from_utf8_lossy(&output.stdout),
        &String::from_utf8_lossy(&output.stderr),
    )
}

pub(crate) fn tmux_session_listing_result(
    success: bool,
    stdout: &str,
    stderr: &str,
) -> Result<Vec<OrphanedTmuxSession>> {
    if success {
        Ok(parse_operon_tmux_sessions(stdout))
    } else if tmux_error_state(stderr) == TmuxState::Gone {
        Ok(Vec::new())
    } else {
        Err(anyhow!(stderr.trim().to_owned()))
    }
}

pub(crate) fn parse_operon_tmux_sessions(output: &str) -> Vec<OrphanedTmuxSession> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\t');
            let name = fields.next()?.to_owned();
            let created_at = fields.next()?.parse().ok()?;
            let cwd = PathBuf::from(fields.next()?);
            (is_safe_tmux_name(&name) && cwd.is_dir()).then_some(OrphanedTmuxSession {
                name,
                created_at,
                cwd: cwd.canonicalize().unwrap_or(cwd),
            })
        })
        .collect()
}
pub(crate) const OPERON_CURSOR_MARKER: &str = "__OPERON_CURSOR__:";

/// Two coordinates, the form only a test's cursor probe asks for. The pane's
/// marker is `parse_tmux_cursor_line`'s, which carries the grid height too.
#[cfg(test)]
pub(crate) fn parse_tmux_cursor_coordinate(text: &str) -> Result<(u16, u16)> {
    let mut parts = text.split(',');
    let x = parts
        .next()
        .ok_or_else(|| anyhow!("missing x coordinate"))?
        .trim()
        .parse::<u16>()?;
    let y = parts
        .next()
        .ok_or_else(|| anyhow!("missing y coordinate"))?
        .trim()
        .parse::<u16>()?;
    Ok((x, y))
}

/// The marker form: `x,y,pane_height[,alternate,mouse,sgr]`.
///
/// `pane_height` rides along so the pane can translate a row of the pane's grid
/// into a row of the capture, which is scrollback-taller than the grid (change
/// 155). Two coordinates cannot say where the grid sits in the capture. The
/// three flags say who owns the wheel (change 355); a marker without them
/// reads as a plain screen.
pub(crate) fn parse_tmux_cursor_line(text: &str) -> Result<TerminalCursor> {
    let mut parts = text.split(',');
    let (x, y, pane_rows) = (
        parts
            .next()
            .ok_or_else(|| anyhow!("missing x coordinate"))?,
        parts
            .next()
            .ok_or_else(|| anyhow!("missing y coordinate"))?,
        parts.next().ok_or_else(|| anyhow!("missing pane height"))?,
    );
    let mut flag = || parts.next().is_some_and(|flag| flag.trim() == "1");
    let mouse = TerminalMouse {
        alternate: flag(),
        tracking: flag(),
        sgr: flag(),
    };
    Ok(TerminalCursor {
        x: x.trim().parse::<u16>()?,
        y: y.trim().parse::<u16>()?,
        pane_rows: pane_rows.trim().parse::<u16>()?,
        mouse,
    })
}

pub(crate) fn parse_tmux_capture_with_cursor(raw: &str) -> TerminalCapture {
    // The marker line is the last thing the tmux client prints: the capture
    // command interpolates it after the pane body, so the genuine occurrence
    // always follows any `__OPERON_CURSOR__:` line the running agent printed
    // into the pane itself, and nothing printable follows it. rfind takes the
    // last occurrence — but only a split whose remainder is blank is the
    // genuine marker: a pane-echoed copy with body text after it (what the
    // lost-marker case leaves behind) reports none, and the clear-on-None
    // path in the app covers the rest. `find` would trust a spoof outright.
    if let Some(pos) = raw.rfind(OPERON_CURSOR_MARKER) {
        let (body, marker_part) = raw.split_at(pos);
        let cursor_str = &marker_part[OPERON_CURSOR_MARKER.len()..];
        let mut tail = cursor_str.lines();
        let cursor_line = tail.next().unwrap_or("").trim();
        let echo_tail = tail.any(|line| !line.trim().is_empty());
        // A rejected echo split keeps the capture whole: the pane's copy is
        // body text, not something the marker's rule may eat.
        let cursor = if echo_tail {
            None
        } else {
            parse_tmux_cursor_line(cursor_line).ok()
        };
        let output = if echo_tail {
            raw.to_string()
        } else {
            body.to_string()
        };
        TerminalCapture { output, cursor }
    } else {
        TerminalCapture {
            output: raw.to_string(),
            cursor: None,
        }
    }
}

pub(crate) fn tmux_capture_with_cursor(name: &str) -> Result<TerminalCapture> {
    tmux_capture_with_cursor_lines(name, TERMINAL_SCROLLBACK_LINES)
}

pub(crate) fn tmux_capture_with_cursor_lines(name: &str, lines: usize) -> Result<TerminalCapture> {
    let scrollback = format!("-{lines}");
    let marker_arg = format!(
        "{OPERON_CURSOR_MARKER}#{{cursor_x}},#{{cursor_y}},#{{pane_height}},#{{alternate_on}},#{{mouse_any_flag}},#{{mouse_sgr_flag}}"
    );
    let mut command = tmux_command();
    command.args([
        "capture-pane",
        "-e",
        "-p",
        "-S",
        scrollback.as_str(),
        "-t",
        name,
        ";",
        "display-message",
        "-p",
        "-t",
        name,
        &marker_arg,
    ]);
    let output = run_tmux(&mut command, Duration::from_secs(5))?;
    if !output.status.success() {
        return Err(anyhow!(String::from_utf8_lossy(&output.stderr).to_string()));
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    Ok(parse_tmux_capture_with_cursor(&raw))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ControlLineState {
    prefix: [u8; 20],
    len: u8,
    decided: bool,
    attached: bool,
    had_activity_in_chunk: bool,
}

impl ControlLineState {
    pub(crate) fn is_attached(&self) -> bool {
        self.attached
    }

    pub(crate) fn had_activity_in_last_chunk(&self) -> bool {
        self.had_activity_in_chunk
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ControlChunkSignal {
    None,
    Activity,
    Exited,
}

fn is_control_candidate_prefix(prefix: &[u8]) -> bool {
    const CANDIDATES: [&[u8]; 6] = [
        b"%output ",
        b"%extended-output ",
        b"%layout-change ",
        b"%session-changed ",
        b"%exit ",
        b"%exit\r",
    ];
    CANDIDATES
        .iter()
        .any(|candidate| candidate.starts_with(prefix))
}

pub(crate) fn tmux_control_chunk_has_activity(
    carry: &mut ControlLineState,
    chunk: &[u8],
) -> ControlChunkSignal {
    let mut saw_activity = false;
    let mut saw_exit = false;
    for &byte in chunk {
        if byte == b'\n' {
            if !carry.decided {
                let raw = &carry.prefix[..usize::from(carry.len)];
                let trimmed = raw.strip_suffix(b"\r").unwrap_or(raw);
                if trimmed == b"%exit" {
                    saw_exit = true;
                }
            }
            carry.len = 0;
            carry.decided = false;
            continue;
        }
        if carry.decided {
            continue;
        }
        let next_idx = usize::from(carry.len);
        if next_idx < carry.prefix.len() {
            carry.prefix[next_idx] = byte;
            carry.len += 1;
        }
        let current = &carry.prefix[..usize::from(carry.len)];
        if current == b"%output "
            || current == b"%extended-output "
            || current == b"%layout-change "
        {
            carry.attached = true;
            saw_activity = true;
            carry.decided = true;
        } else if current == b"%session-changed " {
            carry.attached = true;
            carry.decided = true;
        } else if current == b"%exit " || current == b"%exit\r" {
            saw_exit = true;
            carry.decided = true;
        } else if !is_control_candidate_prefix(current) {
            carry.decided = true;
        }
    }
    carry.had_activity_in_chunk = saw_activity;
    if saw_exit {
        ControlChunkSignal::Exited
    } else if saw_activity {
        ControlChunkSignal::Activity
    } else {
        ControlChunkSignal::None
    }
}

pub(crate) fn tmux_output_watcher_args(name: &str) -> Result<[&str; 5]> {
    if !is_safe_tmux_name(name) {
        return Err(anyhow!(tf!("管理ターミナル名が不正です")));
    }
    Ok(["-C", "attach-session", "-t", name, "-fignore-size"])
}

pub(crate) fn tmux_spawn_output_watcher(name: &str) -> Result<StreamingChild> {
    let args = tmux_output_watcher_args(name)?;
    if !may_add_control_client() {
        return Err(anyhow!("this tmux server is left without control clients"));
    }
    let mut command = tmux_command();
    command.args(args);
    spawn_piped_streaming(&mut command)
}

/// Scrollback and all, escapes kept, cursor position dropped.
///
/// `#[cfg(test)]` since change 053, and the reason is worth keeping: the only
/// production caller was the trust-prompt poll, which now reads the visible
/// screen instead. The terminal pane goes through `tmux_capture_with_cursor`
/// directly because it needs the cursor. So what is left is the tests' idea of
/// "everything the pane has ever shown", which is the right question for a test
/// waiting on output and the wrong one for any decision.
#[cfg(test)]
pub(crate) fn tmux_capture(name: &str) -> Result<String> {
    // `-e` preserves terminal SGR sequences. The in-app renderer turns the
    // safe color subset into egui text formatting instead of displaying escape
    // codes, so Claude's headings, prompts, and warnings retain their cues.
    tmux_capture_with_cursor(name).map(|capture| capture.output)
}

#[cfg(test)]
pub(crate) fn tmux_cursor_position(name: &str) -> Result<(u16, u16)> {
    let mut command = tmux_command();
    command.args([
        "display-message",
        "-p",
        "-t",
        name,
        "#{cursor_x},#{cursor_y}",
    ]);
    let output = run_command_with_timeout(&mut command, Duration::from_secs(5))?;
    if !output.status.success() {
        return Err(anyhow!(String::from_utf8_lossy(&output.stderr).to_string()));
    }
    parse_tmux_cursor_coordinate(&String::from_utf8_lossy(&output.stdout))
}

/// The visible screen, with its escapes, and nothing from the scrollback.
///
/// The third capture in this file, and the distinction each one makes is the
/// point. `tmux_capture` keeps 5 000 lines of history because the terminal pane
/// is something a person scrolls. `tmux_capture_screen` drops the escapes
/// because a run-state marker is a word. This keeps the escapes and drops the
/// history, which is what a *decision about what is on screen right now* needs:
/// a question that has scrolled away is not being asked, and answering it
/// presses a key into whatever replaced it.
///
/// It is also exactly the form the `--save` option of
/// `scripts/check-trust-prompts.sh` writes, so the fixtures in `src/tests.rs`
/// and the bytes the caller passes are the same bytes.
pub(crate) fn tmux_capture_visible_screen(name: &str) -> Result<String> {
    let mut command = tmux_command();
    command.args(["capture-pane", "-e", "-p", "-t", name]);
    let output = run_tmux(&mut command, Duration::from_secs(5))?;
    if !output.status.success() {
        return Err(anyhow!(String::from_utf8_lossy(&output.stderr).to_string()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// The screen of a pane, or of the one in front of the session named.
pub(crate) fn tmux_capture_screen(target: &str) -> Result<String> {
    // The visible screen only. Scrollback would keep an interrupt hint from a
    // turn that ended minutes ago on record, so every later poll would still
    // read as a running turn and the session would never report finishing.
    let mut command = tmux_command();
    command.args(["capture-pane", "-p", "-t", target]);
    let output = run_tmux(&mut command, Duration::from_secs(20))?;
    if !output.status.success() {
        return Err(anyhow!(String::from_utf8_lossy(&output.stderr).to_string()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// The bottom lines of the screen, where every supported CLI draws its footer.
pub(crate) fn agent_status_tail(screen: &str) -> String {
    let lines = screen
        .lines()
        .map(|line| line.trim_end())
        .filter(|line| !line.trim().is_empty())
        .collect::<Vec<_>>();
    lines[lines.len().saturating_sub(ACTIVITY_STATUS_TAIL_LINES)..].join("\n")
}

/// Whether these rows hold a hint a CLI shows only while a turn runs.
///
/// `esc to cancel` alone is not one: it stops a turn in Antigravity CLI and
/// closes a question or a menu in every other (change 433).
pub(crate) fn is_agent_working(tail: &str) -> bool {
    let lowercase = tail.to_ascii_lowercase();
    let interrupt_hint = [
        // Codex CLI: `• Working (7s • esc to interrupt)`.
        "esc to interrupt",
        // Gemini CLI and its forks: `⠏ Thinking... (esc to cancel, 5s)`, and
        // Copilot CLI: `Thinking (Esc to cancel · 312 B)`.
        "(esc to cancel, ",
        "(esc to cancel · ",
        "ctrl+c to interrupt",
        // OpenCode's footer while a turn runs (no "to").
        "esc interrupt",
        // Grok Build's footer while a turn runs.
        "ctrl+c:cancel",
    ]
    .iter()
    .any(|marker| lowercase.contains(marker));
    interrupt_hint || has_running_turn_timer(tail)
}

/// Claude Code runs a turn under `✻ Moonwalking… (7s · thinking with xhigh
/// effort)` and offers no interrupt hint there. The verb is picked at random
/// per turn and the suffix varies, so match the one stable part: an ellipsis
/// followed by an elapsed-time counter, `7s` or `1m 2s`. Its finished line —
/// `✻ Crunched for 21s` — has no parenthesized counter and so does not match.
pub(crate) fn has_running_turn_timer(tail: &str) -> bool {
    tail.lines().any(|line| {
        line.split("… (").skip(1).any(|rest| {
            let digits = rest
                .chars()
                .take_while(|character| character.is_ascii_digit())
                .count();
            digits > 0 && rest[digits..].starts_with(['s', 'm', 'h'])
        })
    })
}

/// Whether the CLI is blocked on a question only a person can answer.
///
/// Approval wording differs per CLI and per release, so this recognizes the
/// shared shapes — the workspace-trust prompt and a numbered yes/no list —
/// rather than trying to enumerate every prompt.
pub(crate) fn is_agent_input_prompt(tail: &str) -> bool {
    if is_workspace_trust_prompt(tail) {
        return true;
    }
    let tail = tail.to_ascii_lowercase();
    [
        "do you want to proceed",
        "yes, and don't ask again",
        "yes, allow always",
        "1. yes",
        "(y/n)",
    ]
    .iter()
    .any(|marker| tail.contains(marker))
}

/// The last exchange in a managed terminal, as a session row quotes it.
///
/// Either half may be missing and the row still says something worth reading: a
/// long answer pushes the request off the visible screen, and a turn that has
/// only just started has no answer yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ConversationPreview {
    pub(crate) request: Option<String>,
    pub(crate) reply: Option<String>,
}

/// How one CLI marks up its own conversation on screen.
///
/// Like the tmux error strings elsewhere, these are matching patterns against
/// another program's output rather than this app's copy: they are exactly the
/// glyphs the CLI prints today. A CLI that restyles its transcript stops being
/// quoted, which is the failure worth having — the alternative is a row that
/// confidently quotes the wrong half of the screen.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ScreenGrammar {
    /// In front of a line the person typed.
    pub(crate) request: char,
    /// In front of a line the agent wrote. Antigravity CLI marks its tool calls
    /// and leaves its prose unmarked, so it has none and its answer is found by
    /// where it sits instead.
    pub(crate) reply: Option<char>,
}

pub(crate) fn screen_grammar(provider: CliProvider) -> ScreenGrammar {
    match provider {
        CliProvider::Codex => ScreenGrammar {
            request: '›',
            reply: Some('•'),
        },
        CliProvider::Claude => ScreenGrammar {
            request: '❯',
            reply: Some('⏺'),
        },
        CliProvider::Gemini => ScreenGrammar {
            request: '>',
            reply: None,
        },
        // OpenCode frames what was sent in a `┃` bar and leaves its answer
        // unmarked.
        CliProvider::OpenCode => ScreenGrammar {
            request: '┃',
            reply: None,
        },
        // Grok Build marks its thinking and tool calls with `◆` and leaves the
        // answer itself unmarked.
        CliProvider::Grok => ScreenGrammar {
            request: '❯',
            reply: None,
        },
    }
}

/// Glyphs that start a line nobody said: tool calls and their results, warnings,
/// spinner frames, and the frames the CLIs draw their banners in.
pub(crate) const SCREEN_NOISE_MARKERS: &[char] = &[
    '⎿', '└', '├', '│', '╭', '╮', '╰', '╯', '┌', '┐', '┘', '┬', '┴', '┼', '⚠', '✻', '✽', '·', '●',
];

pub(crate) fn is_screen_noise_marker(marker: char) -> bool {
    // Two whole blocks are never prose here: braille, which is how all three
    // CLIs animate a spinner, and block elements, which is what every one of
    // them draws its startup banner out of. A banner matters because it is the
    // one thing on screen before anybody has said anything, and a row that
    // quoted it would open every session by reciting a logo.
    ('\u{2800}'..='\u{28FF}').contains(&marker)
        || ('\u{2580}'..='\u{259F}').contains(&marker)
        || SCREEN_NOISE_MARKERS.contains(&marker)
}

/// A horizontal rule, which is where a CLI separates one region of its screen
/// from the next.
pub(crate) fn is_screen_rule(line: &str) -> bool {
    !line.is_empty() && line.chars().all(|character| matches!(character, '─' | '━'))
}

/// `1. Yes, continue` and friends: the CLI offering choices, not the person
/// making one. Codex and Claude Code both draw those behind the same glyph they
/// echo a typed request with.
pub(crate) fn is_numbered_choice(text: &str) -> bool {
    let digits = text
        .chars()
        .take_while(|character| character.is_ascii_digit())
        .count();
    digits > 0 && text[digits..].starts_with('.')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScreenRole {
    Request,
    Reply,
}

pub(crate) enum ScreenLine<'a> {
    /// This line opens a message, and carries its first fragment.
    Opens(ScreenRole, &'a str),
    /// The pane wrapped the message being read; this is the rest of it.
    Continues(&'a str),
    /// Nothing quotable, and the end of whatever message was being read.
    Ends,
}

/// Which part of a conversation, if any, one screen line is.
///
/// `open` says whether a message is already being read, because the same
/// indented line means different things either side of that: inside a message
/// it is the pane's wrapping, and outside one it is either an unmarked answer
/// (Antigravity CLI) or a tool's own output (everywhere else).
pub(crate) fn classify_screen_line<'a>(
    line: &'a str,
    grammar: ScreenGrammar,
    open: bool,
) -> ScreenLine<'a> {
    let indented = line.starts_with([' ', '\t']);
    let trimmed = line.trim();
    if trimmed.is_empty() || is_screen_rule(trimmed) {
        return ScreenLine::Ends;
    }
    let mut characters = trimmed.chars();
    let Some(marker) = characters.next() else {
        return ScreenLine::Ends;
    };
    let rest = characters.as_str().trim_start();
    if marker == grammar.request {
        if rest.is_empty() || is_numbered_choice(rest) {
            return ScreenLine::Ends;
        }
        return ScreenLine::Opens(ScreenRole::Request, rest);
    }
    if Some(marker) == grammar.reply {
        // Codex CLI draws its run-state line behind the same bullet as its
        // prose — `• Working (4s • esc to interrupt)` is the CLI talking about
        // itself, not an answer.
        if rest.is_empty() || is_agent_working(trimmed) {
            return ScreenLine::Ends;
        }
        return ScreenLine::Opens(ScreenRole::Reply, rest);
    }
    if is_screen_noise_marker(marker) || !indented {
        return ScreenLine::Ends;
    }
    if open {
        return ScreenLine::Continues(trimmed);
    }
    match grammar.reply {
        Some(_) => ScreenLine::Ends,
        // Antigravity CLI leaves its prose unmarked, so an indented run that
        // follows something else is the only shape its answer has.
        None => ScreenLine::Opens(ScreenRole::Reply, trimmed),
    }
}

/// Where the composer starts, so the empty prompt waiting at the bottom is not
/// read as something the person just said.
///
/// Every supported CLI draws its composer last and behind the same glyph it
/// echoes a request with, so the bottom-most one is always the composer. Claude
/// Code and Antigravity CLI box theirs in rules, and the rule above the prompt
/// belongs to the composer too.
pub(crate) fn composer_start(lines: &[&str], grammar: ScreenGrammar) -> usize {
    let Some(prompt) = lines
        .iter()
        .rposition(|line| line.trim_start().starts_with(grammar.request))
    else {
        return lines.len();
    };
    match prompt.checked_sub(1) {
        Some(above) if is_screen_rule(lines[above].trim()) => above,
        _ => prompt,
    }
}

/// Quote the last thing each side said, from the visible tmux screen.
///
/// The screen is what the poller already reads for run state, so quoting it
/// costs no further work and covers every CLI the same way. The price is that
/// this is the CLI's drawing rather than its transcript: a request that scrolled
/// away is simply gone, and what Claude Code last "said" may be the sentence it
/// puts in front of a tool call, because that is what the screen last showed.
pub(crate) fn read_conversation_preview(agent: &str, screen: &str) -> ConversationPreview {
    let Some(grammar) = cli_provider_for_agent(agent).map(screen_grammar) else {
        return ConversationPreview::default();
    };
    let lines = screen
        .lines()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>();
    let mut messages: Vec<(ScreenRole, String)> = Vec::new();
    let mut open = false;
    for line in &lines[..composer_start(&lines, grammar)] {
        match classify_screen_line(line, grammar, open) {
            ScreenLine::Opens(role, text) => {
                messages.push((role, text.to_owned()));
                open = true;
            }
            ScreenLine::Continues(text) => {
                if let Some((_, body)) = messages.last_mut() {
                    append_wrapped_fragment(body, text);
                }
            }
            ScreenLine::Ends => open = false,
        }
    }
    let last = |wanted: ScreenRole| {
        messages
            .iter()
            .rev()
            .find(|(role, _)| *role == wanted)
            .and_then(|(_, body)| trim_conversation_preview(body))
    };
    ConversationPreview {
        request: last(ScreenRole::Request),
        reply: last(ScreenRole::Reply),
    }
}

/// Rejoin a line the pane wrapped.
///
/// A pane wraps wherever the column runs out. In English that is at a space the
/// pane then swallowed, so the space has to go back; in Japanese it is
/// mid-sentence with no space involved, and putting one there would insert a
/// character the person never typed.
///
/// Nothing on screen says which of the two happened, so this reads the seam and
/// takes the safer error. A Latin word that wrapped away from Japanese around it
/// rejoins without its space — `beta.txt を読んで` comes back as
/// `beta.txtを読んで`, which is ordinary Japanese. The error in the other
/// direction is a space dropped into the middle of a Japanese word, which is
/// not.
pub(crate) fn append_wrapped_fragment(body: &mut String, fragment: &str) {
    let seam_is_unspaced = body.chars().next_back().is_some_and(is_unspaced_script)
        || fragment.chars().next().is_some_and(is_unspaced_script);
    if !body.is_empty() && !seam_is_unspaced {
        body.push(' ');
    }
    body.push_str(fragment);
}

/// Scripts written without spaces between words.
pub(crate) fn is_unspaced_script(character: char) -> bool {
    matches!(character as u32,
        0x3000..=0x303F     // CJK punctuation
        | 0x3040..=0x30FF   // Hiragana and Katakana
        | 0x3400..=0x4DBF   // CJK ideographs, extension A
        | 0x4E00..=0x9FFF   // CJK unified ideographs
        | 0xAC00..=0xD7AF   // Hangul syllables
        | 0xF900..=0xFAFF   // CJK compatibility ideographs
        | 0xFF00..=0xFF60   // Fullwidth forms
        | 0xFFE0..=0xFFE6)
}

/// A row quotes one line, so a whole answer is more than it can hold. The cap is
/// on the string rather than only on the drawn width: an agent that pastes a
/// file into its reply would otherwise have every character of it laid out on
/// every frame, to be thrown away at the row's right edge.
pub(crate) const CONVERSATION_PREVIEW_MAX_CHARS: usize = 200;

pub(crate) fn trim_conversation_preview(body: &str) -> Option<String> {
    let body = body.trim();
    if body.is_empty() {
        return None;
    }
    let mut preview = body
        .chars()
        .take(CONVERSATION_PREVIEW_MAX_CHARS)
        .collect::<String>();
    if body.chars().count() > CONVERSATION_PREVIEW_MAX_CHARS {
        preview.push('…');
    }
    Some(preview)
}

/// Fold one observation into a session's tracker, reporting the change worth
/// telling the user about.
///
/// A visible interrupt hint is positive evidence and counts immediately; its
/// absence is not, so leaving `Working` needs repeated agreement. That keeps a
/// single redraw caught mid-frame from announcing a turn that is still running.
pub(crate) fn observe_agent_activity(
    tracker: &mut ActivityTracker,
    observed: AgentActivity,
) -> Option<ActivityNotice> {
    let required = match observed {
        AgentActivity::Working => 1,
        AgentActivity::AwaitingInput | AgentActivity::Idle => ACTIVITY_CONFIRMATIONS,
    };
    let agreed = match tracker.candidate {
        Some((candidate, seen)) if candidate == observed => seen.saturating_add(1),
        _ => 1,
    };
    tracker.candidate = Some((observed, agreed));
    if agreed < required {
        return None;
    }
    let previous = tracker.settled.replace(observed);
    activity_notice(previous, observed)
}

pub(crate) fn activity_notification_body(
    notice: ActivityNotice,
    session: &str,
    agent: &str,
) -> String {
    // Deliberately not `agent_choice_copy`: that copy is picker text describing
    // a choice ("別のコマンド"), while a notification has to name the CLI that
    // produced it.
    let agent = cli_provider_for_agent(agent).map_or_else(|| tr("カスタム CLI"), |cli| cli.label());
    match notice {
        ActivityNotice::Finished => tf!(
            "{agent} が完了しました: {session}",
            agent = agent,
            session = session
        ),
        ActivityNotice::NeedsInput => tf!(
            "{agent} が入力を待っています: {session}",
            agent = agent,
            session = session
        ),
    }
}

pub(crate) fn activity_notice(
    previous: Option<AgentActivity>,
    next: AgentActivity,
) -> Option<ActivityNotice> {
    match (previous, next) {
        // The first settled reading is a baseline: a session that was already
        // idle when Operon started did not just finish anything.
        (None, _) => None,
        (Some(AgentActivity::Working), AgentActivity::Idle) => Some(ActivityNotice::Finished),
        (Some(AgentActivity::Working | AgentActivity::Idle), AgentActivity::AwaitingInput) => {
            Some(ActivityNotice::NeedsInput)
        }
        _ => None,
    }
}

/// A phrase one of the agent CLIs prints, and the day somebody watched it print
/// it — `YYYY-MM-DD`, or `UNOBSERVED` for a phrase this repository carries
/// without a capture behind it.
///
/// The second field is not decoration. This function used to answer the trust
/// prompt with a blind `Enter` chosen from a guess about the layout, and the
/// guess was wrong for the CLI it was written for. A phrase nobody has watched
/// a CLI print is a guess wearing the same clothes as evidence, so it says so,
/// and `scripts/check-trust-prompts.sh` re-observes the rows on demand.
pub(crate) type TrustPhrase = (&'static str, &'static str);

/// Wording that identifies the one-time workspace-trust question.
///
/// Every row names trust, and `every_trust_marker_names_trust` requires it.
/// That is not a tidiness rule. An earlier cut of this searched
/// `TRUST_PROMPT_YES` as well, to avoid spelling `yes, i trust this folder` in
/// two lists — and it made `yes, continue` a reason to believe a screen was
/// about trust. Codex words an ordinary approval with that option, so Operon
/// would have pressed Enter on `Codex wants to run rm -rf build`. The option
/// half says which key; only the question says whether to press one.
///
/// No row here is also a `TRUST_PROMPT_YES` row, and
/// `no_trust_marker_is_also_an_option` holds that. Sharing even one phrase
/// would leave the separation true of every phrase except the shared one,
/// which is the same hole a size smaller: a menu offering
/// `Yes, I trust this folder` about something other than a folder would be
/// recognised by its option alone.
///
/// Lowercase throughout: the screen is lowercased before it is searched.
pub(crate) const TRUST_PROMPT_MARKERS: [TrustPhrase; 7] = [
    // Claude Code and Codex since they rewrote theirs, in the same three words.
    // The question mark is part of it: without one, the affirmative option of
    // Claude Code and `agy` would be a reason to believe the screen asks.
    ("trust this folder?", "2026-12-30"),
    (
        "quick safety check: is this a project you created or one you trust",
        "2026-09-17",
    ),
    // Codex, on this machine, on this date.
    ("do you trust the contents of this directory", "2026-09-17"),
    // Antigravity's `agy`, likewise. Its question and Codex's differ by one
    // word, which is exactly why neither is written from memory.
    ("do you trust the contents of this project", "2026-09-17"),
    // The three below are inherited. They were in this list before anything in
    // the repository recorded where a phrase came from, and no run of
    // `scripts/check-trust-prompts.sh` has yet put one on a screen. They stay
    // because dropping a marker can only narrow what is recognised, and a
    // narrower marker list means a prompt left unanswered — but they are
    // labelled so the next reader does not mistake them for measurements.
    ("do you trust this folder", "UNOBSERVED"),
    ("do you trust the files in this folder", "UNOBSERVED"),
    ("trust this workspace", "UNOBSERVED"),
];

/// The affirmative option, as each CLI prints it on its own line.
pub(crate) const TRUST_PROMPT_YES: [TrustPhrase; 4] = [
    // Claude Code and Antigravity's `agy` word it identically.
    ("yes, i trust this folder", "2026-09-17"),
    // Codex. Note it carries no "trust": the option half cannot stand in for
    // the recognition half.
    ("yes, continue", "2026-09-17"),
    // Codex since its rewrite. What it asks about hooks a person has not
    // approved offers `Trust all and continue`, which this does not match.
    ("trust and continue", "2026-12-30"),
    ("yes, i trust the authors", "UNOBSERVED"),
];

/// The refusing option. Needed even though it is never chosen: the option lines
/// have to be found in screen order before the cursor's distance from the
/// affirmative one can be counted, and on Claude Code the refusing option is
/// the one the cursor starts on.
pub(crate) const TRUST_PROMPT_NO: [TrustPhrase; 4] = [
    ("no, exit", "2026-09-17"),
    ("no, quit", "2026-09-17"),
    ("back to agent command center", "2026-12-30"),
    ("no, don't trust", "UNOBSERVED"),
];

/// The glyph each CLI parks at the start of the selected line. Three CLIs,
/// three different marks, and `>` is ASCII while the other two are not.
///
/// These are not Operon's icons and do not belong in `ICON_VOCABULARY`: nothing
/// draws them. They are matching patterns for another product's output, in the
/// same category as the tmux error strings elsewhere in this file.
pub(crate) const TRUST_PROMPT_CURSORS: [char; 3] = ['❯', '›', '>'];

/// How many option lines a trust prompt is allowed to have before this stops
/// believing it is looking at one.
///
/// Every prompt any of the three CLIs draws has two. The number is not a limit
/// on menus — it is the point past which a count of matching lines is better
/// explained by the screen having been misread than by a CLI having grown
/// options, and the answer to a misread screen is to press nothing. Without it
/// the movement keys are bounded only by the pane height.
const TRUST_PROMPT_MAX_OPTIONS: usize = 6;

/// The screen as this module searches it: escapes gone, ASCII lowercased.
///
/// Stripped and not merely lowercased, because the callers pass a
/// `capture-pane -e` capture, and a CLI is free to colour a word in the middle
/// of its question exactly the way Claude Code colours the words in its
/// options — at which point a marker stops being a substring and the question
/// goes unrecognised while plainly on screen.
fn as_searched(screen: &str) -> String {
    strip_terminal_escapes(screen).to_ascii_lowercase()
}

pub(crate) fn is_workspace_trust_prompt(output: &str) -> bool {
    holds_a_trust_question(&as_searched(output))
}

/// The recognition half, over an already-normalised screen, so the one caller
/// that has normalised it does not pay for a second copy of a whole pane.
fn holds_a_trust_question(searched: &str) -> bool {
    // Whitespace collapsed across line ends before the search, because a marker
    // is a sentence and a sentence wraps. Claude Code's is 66 characters and is
    // the only one it has: in an 80-column pane it clears the edge by a single
    // word, and at 60 it breaks in half and the prompt goes wholly
    // unrecognised. Measured, not supposed: the probe in
    // scripts/check-trust-prompts.sh was pointed at a 60-column pane and
    // reported Claude Code showing no trust prompt at all.
    // `start_tmux_agent_session` passes no `-x`, so the width is tmux's
    // `default-size` and belongs to whoever configured tmux.
    //
    // Only this half needs it. An option is two or three words and stays on its
    // line, and the line is where the cursor has to be found anyway.
    let unwrapped = searched.split_whitespace().collect::<Vec<_>>().join(" ");
    TRUST_PROMPT_MARKERS
        .iter()
        .any(|(phrase, _)| unwrapped.contains(phrase))
}

/// Which keys answer the workspace-trust prompt on screen, in the order they
/// must be sent — or `None`, meaning send nothing.
///
/// `None` covers two cases on purpose: the screen is not a trust prompt, and it
/// is one drawn in a shape this cannot read. Both leave the prompt up for a
/// person, which is the safe direction for a question about trust. The
/// alternative is what this replaces — a blind `Enter` that confirms whichever
/// option the cursor happens to be sitting on, which on Claude Code is
/// `No, exit`, so the session Operon had just opened exited instead.
pub(crate) fn workspace_trust_answer_keys(screen: &str) -> Option<Vec<&'static str>> {
    let screen = as_searched(screen);
    if !holds_a_trust_question(&screen) {
        return None;
    }

    // The option lines in screen order, each with whether it is the affirmative
    // one and whether the cursor is parked on it. Distance is counted in
    // options and not in rows: the three CLIs space their lists differently,
    // and one blank row between two options would otherwise cost a keypress.
    let mut options = Vec::new();
    for line in screen.lines() {
        let says_yes = TRUST_PROMPT_YES
            .iter()
            .any(|(phrase, _)| line.contains(phrase));
        let says_no = TRUST_PROMPT_NO
            .iter()
            .any(|(phrase, _)| line.contains(phrase));
        match (says_yes, says_no) {
            (false, false) => continue,
            // Both on one line is a layout nobody has seen, and guessing which
            // half the cursor would confirm is how this function got its bug.
            (true, true) => return None,
            _ => {}
        }
        // At the start of the line, after its indent. A cursor glyph anywhere
        // else belongs to the option's own text — `>` in particular is a
        // character an option is allowed to contain.
        let selected = line.trim_start().starts_with(&TRUST_PROMPT_CURSORS[..]);
        options.push((says_yes, selected));
        if options.len() > TRUST_PROMPT_MAX_OPTIONS {
            return None;
        }
    }

    // Exactly one affirmative option and exactly one cursor, or this is not a
    // list this can read. Half-drawn — body rendered, options not yet — lands
    // here too, and the caller's poll loop looks again in 160ms.
    let affirmative = single_position(options.iter().map(|(says_yes, _)| *says_yes))?;
    let cursor = single_position(options.iter().map(|(_, selected)| *selected))?;

    let step = if affirmative >= cursor { "Down" } else { "Up" };
    let mut keys = vec![step; affirmative.abs_diff(cursor)];
    keys.push("Enter");
    Some(keys)
}

/// The index of the one `true`, or `None` for none and for more than one.
fn single_position(flags: impl Iterator<Item = bool>) -> Option<usize> {
    let mut found = None;
    for (index, flag) in flags.enumerate() {
        if flag {
            if found.is_some() {
                return None;
            }
            found = Some(index);
        }
    }
    found
}

pub(crate) fn auto_approve_workspace_trust_prompt(name: &str) -> Result<bool> {
    // Do not blindly send Enter after launch: agents can subsequently ask
    // about tools, file changes, or privileged actions. This one-time, bounded
    // handshake only advances a recognized workspace-trust prompt, and it sends
    // what `workspace_trust_answer_keys` read off the screen rather than a key
    // chosen when this function was written. Which option `Enter` lands on is a
    // property of the screen, so it is decided by looking at the screen.
    //
    // The *visible* screen, through `tmux_capture_visible_screen` rather than
    // the `tmux_capture` the terminal pane uses. That one carries 5 000 lines of
    // scrollback, and this is also the resume path: `claude --resume` replays a
    // whole prior conversation into the pane before the first look, so a
    // restored message that merely *quotes* a trust prompt — a pasted
    // transcript, a diff of this file — would put a marker, a yes line and a
    // cursor into history, in a folder that was trusted long ago. The keys
    // would then land in a live agent's composer.
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        match tmux_capture_visible_screen(name) {
            Ok(output) => {
                if let Some(keys) = workspace_trust_answer_keys(&output) {
                    // Through `tmux_send_input` rather than a second `send-keys`
                    // loop beside it: it is already the one place that knows how a
                    // run of keys reaches a pane in a single tmux invocation, which
                    // is what keeps the move and the confirm from being split by a
                    // redraw in between.
                    tmux_send_input(
                        name,
                        &keys
                            .into_iter()
                            .map(|key| TerminalInput::Key(key.to_owned()))
                            .collect::<Vec<_>>(),
                    )?;
                    return Ok(true);
                }
            }
            Err(error) if tmux_error_state(&error.to_string()) == TmuxState::Gone => {
                return Ok(false);
            }
            Err(_) => {}
        }
        thread::sleep(Duration::from_millis(160));
    }
    Ok(false)
}

/// `text` as one tmux argument that stays text. tmux ends a command at an
/// argument whose last character is `;` and drops that character, and reads
/// a final `\;` as a plain `;`; a `;` anywhere else is left alone. So only
/// a final `;` is escaped (change 280).
pub(crate) fn tmux_literal_argument(text: &str) -> std::borrow::Cow<'_, str> {
    match text.strip_suffix(';') {
        Some(head) => std::borrow::Cow::Owned(format!("{head}\\;")),
        None => std::borrow::Cow::Borrowed(text),
    }
}

/// The arguments that type `input` into `name`, in order, as one tmux
/// invocation.
pub(crate) fn tmux_send_input_arguments(name: &str, input: &[TerminalInput]) -> Vec<String> {
    let mut arguments = Vec::new();
    for (index, event) in input.iter().enumerate() {
        match event {
            TerminalInput::Text(text) => {
                arguments.extend(["send-keys", "-t", name].map(str::to_owned));
                // `--` ends the flags: text that begins with `-` is text.
                arguments.extend(["-l", "--"].map(str::to_owned));
                arguments.push(tmux_literal_argument(text).into_owned());
            }
            TerminalInput::Key(key) => {
                arguments.extend(["send-keys", "-t", name].map(str::to_owned));
                arguments.push(tmux_literal_argument(key).into_owned());
            }
            TerminalInput::Paste(text) => {
                // A buffer of the session's own, deleted by the paste (`-d`);
                // `-p` brackets it only when the program asked for that.
                let buffer = format!("paste-{name}");
                arguments.extend(["set-buffer", "-b", &buffer, "--"].map(str::to_owned));
                arguments.push(tmux_literal_argument(text).into_owned());
                arguments.push(";".to_owned());
                arguments.extend(
                    ["paste-buffer", "-p", "-d", "-b", &buffer, "-t", name].map(str::to_owned),
                );
            }
            TerminalInput::Bytes(bytes) => {
                arguments.extend(["send-keys", "-t", name, "-H"].map(str::to_owned));
                arguments.extend(bytes.iter().map(|byte| format!("{byte:02x}")));
            }
        }
        if index + 1 < input.len() {
            arguments.push(";".to_owned());
        }
    }
    arguments
}

pub(crate) fn tmux_send_input(name: &str, input: &[TerminalInput]) -> Result<()> {
    tmux_send_input_within(name, input, Duration::from_secs(10))
}

/// `tmux_send_input` for a caller that nobody waits for: what is given up on
/// has to be typed again.
pub(crate) fn tmux_send_input_within(
    name: &str,
    input: &[TerminalInput],
    patience: Duration,
) -> Result<()> {
    if input.is_empty() {
        return Ok(());
    }
    // A single tmux invocation preserves the exact order of text and control
    // keys. This lets full-screen TUIs receive ordinary typing, cursor keys,
    // Enter, and control chords exactly as if the pane were attached.
    let mut command = tmux_command();
    command.args(tmux_send_input_arguments(name, input));
    let submitted = run_tmux(&mut command, patience)?;
    if submitted.status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            String::from_utf8_lossy(&submitted.stderr).to_string()
        ))
    }
}

pub(crate) fn tmux_resize(name: &str, (columns, rows): (u16, u16)) -> Result<()> {
    if !is_safe_tmux_name(name) {
        return Err(anyhow!(tf!("管理ターミナル名が不正です")));
    }
    let mut command = tmux_command();
    command.args([
        "resize-window",
        "-t",
        name,
        "-x",
        &columns.to_string(),
        "-y",
        &rows.to_string(),
    ]);
    let resized = run_tmux(&mut command, Duration::from_secs(5))?;
    if resized.status.success() {
        Ok(())
    } else {
        Err(anyhow!(String::from_utf8_lossy(&resized.stderr).to_string()))
    }
}

pub(crate) fn open_tmux(name: &str) -> Result<()> {
    if !is_safe_tmux_name(name) {
        return Err(anyhow!(tf!("管理ターミナル名が不正です")));
    }
    let script = terminal_attach_script(name, tmux_socket().as_deref());
    let mut command = Command::new("osascript");
    command.args(["-e", &script]);
    run_system_command(&mut command).context(tr("ターミナルに tmux への接続を依頼"))
}

/// What Terminal.app is asked to run. It starts a tmux of its own, which has
/// to be pointed at the server the session is on (change 362).
pub(crate) fn terminal_attach_script(name: &str, socket: Option<&str>) -> String {
    let server = socket.map_or_else(String::new, |socket| format!("-L {socket} "));
    format!(
        "tell application \"Terminal\" to do script \"tmux {server}attach -t {}\"",
        name.replace('"', "\\\"")
    )
}

/// Opens Terminal.app with the Plan account's isolated environment variables
/// exported and launches the CLI's interactive login command.
pub(crate) fn open_account_login_in_terminal(account: &AgentAccount) -> Result<()> {
    let Some(shell_cmd) = account_login_shell_command(account) else {
        return Err(anyhow!(tr(
            "このアカウントはログインコマンドに対応していません。"
        )));
    };
    let escaped = shell_cmd.replace('\\', "\\\\").replace('"', "\\\"");
    let script =
        format!("tell application \"Terminal\"\nactivate\ndo script \"{escaped}\"\nend tell");
    let mut command = Command::new("osascript");
    command.args(["-e", &script]);
    run_system_command(&mut command).context(tr("ターミナルでログイン画面を開く"))
}
/// The only place a managed tmux session gets its name. It sat inline at five
/// call sites, which is how the name the app wrote and the prefix
/// `is_safe_tmux_name` recognizes drifted apart without a test noticing: the
/// gate was only ever handed literals, never a name the app had built.
pub(crate) fn managed_tmux_name(id: Uuid) -> String {
    format!("{MANAGED_TMUX_PREFIX}{}", &id.simple().to_string()[..8])
}

pub(crate) fn is_safe_tmux_name(name: &str) -> bool {
    (name.starts_with(MANAGED_TMUX_PREFIX) || name.starts_with(MANAGED_TMUX_LEGACY_PREFIX))
        && name.len() <= 96
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
}

impl ConversationPreview {
    pub(crate) fn is_empty(&self) -> bool {
        self.request.is_none() && self.reply.is_none()
    }
}
