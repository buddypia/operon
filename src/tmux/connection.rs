//! One long-lived connection to the tmux server (change 381).
//!
//! The app asks tmux something many times a second: what every session's screen
//! says, where a pane's cursor is, how long its history has grown. Each of
//! those used to be a `tmux` of its own — a process to start, a socket to
//! connect, two pipes and two threads to read them with — and starting a
//! process is what the whole window waited on: 33 ms in the middle, 55 ms at
//! the 99th percentile, against 0.3 ms and 0.5 ms for the same question asked
//! over a connection that is already open.
//!
//! The connection is a control client (`tmux -C`) attached to a hidden session
//! of its own. `run_tmux` takes the same `Command` a child would be started
//! from, sends its arguments down the connection, and answers with the same
//! `Output` that child would have produced, so a caller does not know which of
//! the two answered. Whenever there is no connection — the server is not up
//! yet, it just went away, this is a command-line run of Operon — the child is
//! started as before.
//!
//! **Telling an answer from what is on a screen.** tmux frames an answer in
//! `%begin` and `%end` lines, and the answer to `capture-pane` is whatever a
//! program drew, which may be those very lines: a session looking at a tmux
//! transcript is enough. So every question is followed by a second command that
//! prints a token no pane has seen, and an answer ends at the last `%end`
//! before that token.

use crate::*;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::sync::Mutex;

/// How long tmux has where giving up on it would lose what was typed or leave a
/// session half made, and nobody waits: starting a session, typing into one,
/// attaching, reading a history, opening the connection. On a busy machine a
/// `tmux` can take many seconds to start.
pub(crate) const TMUX_PATIENCE: Duration = Duration::from_secs(30);

/// How long after a failed or lost connection the next attempt waits, doubled
/// for every further failure up to `REOPEN_PAUSE_MAX`. Children answer in the
/// meantime.
const REOPEN_PAUSE: Duration = Duration::from_secs(1);
const REOPEN_PAUSE_MAX: Duration = Duration::from_secs(16);

/// The hidden session a connection is attached to. Not `operon-`: that is a
/// managed terminal, which this must never be listed, stopped or resized as.
const HIDDEN_SESSION_PREFIX: &str = "_operon_";

/// The option that marks the one pane of that session which belongs there.
const OWN_PANE: &str = "@operon_own";

/// Commands that only read, so asking again after a lost connection changes
/// nothing. Their answers can hold anything a pane can.
const READING_COMMANDS: [&str; 8] = [
    "capture-pane",
    "display-message",
    "has-session",
    "list-clients",
    "list-keys",
    "list-panes",
    "list-sessions",
    "show-options",
];

/// Commands that leave the same state however often they run.
const REPEATABLE_COMMANDS: [&str; 2] = ["resize-window", "set-option"];

/// The arguments `tmux_command` puts before the command itself.
pub(crate) fn tmux_global_arguments() -> Vec<String> {
    let mut arguments = Vec::new();
    if let Some(socket) = tmux_socket() {
        arguments.extend(["-L".to_owned(), socket]);
    }
    arguments.push("-u".to_owned());
    arguments
}

/// Runs `command`, built on `tmux_command()`, over the app's connection when
/// there is one and as a child otherwise. The answer is what
/// `run_command_with_timeout` gives.
pub(crate) fn run_tmux(command: &mut Command, timeout: Duration) -> Result<Output> {
    complete_output(run_tmux_with_output_limit(
        command,
        timeout,
        COMMAND_OUTPUT_MAX_BYTES,
        COMMAND_ERROR_MAX_BYTES,
    )?)
}

/// `run_tmux` with the caller's own limits, as `run_command_with_output_limit`
/// takes them.
pub(crate) fn run_tmux_with_output_limit(
    command: &mut Command,
    timeout: Duration,
    stdout_limit: usize,
    stderr_limit: usize,
) -> Result<LimitedCommandOutput> {
    if let Some(answer) = shared_connection()
        .and_then(|connection| connection.run(command, timeout, stdout_limit, stderr_limit))
    {
        return answer;
    }
    run_tmux_child(command, timeout, stdout_limit, stderr_limit)
}

/// The longest command line given to a `tmux` as its arguments. It hands them
/// to the server in one message of 16 KB and refuses what does not fit
/// ("command too long"): a paste, or a first prompt of some five thousand
/// Korean or Japanese characters. It refuses more than a thousand arguments
/// the same way: some hundred and thirty separate things typed while a busy
/// machine was still sending the ones before.
const COMMAND_LINE_BYTES: usize = 16_000;
const COMMAND_LINE_ARGUMENTS: usize = 1_000;

/// Runs `command`, built on `tmux_command()`, as a child. One too long for its
/// arguments is written to it as tmux's own command language instead, which
/// has neither limit.
pub(crate) fn run_tmux_child(
    command: &mut Command,
    timeout: Duration,
    stdout_limit: usize,
    stderr_limit: usize,
) -> Result<LimitedCommandOutput> {
    let length = command.get_args().map(|argument| argument.len() + 1);
    let too_long = length.sum::<usize>() > COMMAND_LINE_BYTES
        || command.get_args().len() > COMMAND_LINE_ARGUMENTS;
    let request = too_long
        .then(|| TmuxRequest::from_command(command))
        .flatten();
    let Some(request) = request else {
        return run_command_with_output_limit(command, timeout, stdout_limit, stderr_limit);
    };
    let (read, mut write) = std::io::pipe()?;
    // Ends with the child, or with `long` below should that never read.
    thread::spawn(move || {
        for line in request.lines {
            if write.write_all(&[&line.text[..], b"\n"].concat()).is_err() {
                break;
            }
        }
    });
    let mut long = tmux_command();
    long.args(["source-file", "-"]).stdin(read);
    run_command_with_output_limit(&mut long, timeout, stdout_limit, stderr_limit)
}

/// Set once by the window. A command-line run (`Operon hook …`, `Operon agents
/// …`) asks one question and exits, so it never pays for a connection; a test
/// that wants one opens its own.
static WINDOW_IS_RUNNING: AtomicBool = AtomicBool::new(false);

/// Lets `run_tmux` keep a connection open for the rest of the process.
pub(crate) fn use_shared_tmux_connection() {
    if !cfg!(test) {
        WINDOW_IS_RUNNING.store(true, Ordering::Release);
    }
}

fn shared_connection() -> Option<&'static Arc<TmuxConnection>> {
    static SHARED: std::sync::LazyLock<Arc<TmuxConnection>> =
        std::sync::LazyLock::new(Arc::default);
    WINDOW_IS_RUNNING
        .load(Ordering::Acquire)
        .then_some(&*SHARED)
}

/// A connection that opens itself in the background, is given up when tmux goes
/// away, and is opened again when next asked for.
pub(crate) struct TmuxConnection {
    slot: Mutex<Slot>,
    /// Whether a session of this name is a person's, to send somebody on to who
    /// has come to the connection's own. The tests share one server and name
    /// their own.
    is_a_persons: fn(&str) -> bool,
}

impl Default for TmuxConnection {
    fn default() -> Self {
        Self::sending_on_to(|name| !name.starts_with(HIDDEN_SESSION_PREFIX))
    }
}

#[derive(Default)]
struct Slot {
    channel: Option<Arc<Channel>>,
    opening: bool,
    failures: u32,
    retry_at: Option<Instant>,
}

impl Slot {
    fn pause(&mut self) {
        let pause = REOPEN_PAUSE * 2_u32.pow(self.failures.min(8));
        self.failures = self.failures.saturating_add(1);
        self.retry_at = Some(Instant::now() + pause.min(REOPEN_PAUSE_MAX));
    }
}

impl TmuxConnection {
    pub(crate) fn sending_on_to(is_a_persons: fn(&str) -> bool) -> Self {
        Self {
            slot: Mutex::default(),
            is_a_persons,
        }
    }

    /// The answer to `command`, or `None` when a child has to be started for
    /// it: there is no connection, or the connection was lost while it was
    /// being asked something that is safe to ask twice.
    pub(crate) fn run(
        self: &Arc<Self>,
        command: &Command,
        timeout: Duration,
        stdout_limit: usize,
        stderr_limit: usize,
    ) -> Option<Result<LimitedCommandOutput>> {
        let channel = self.channel()?;
        let request = TmuxRequest::from_command(command)?;
        match channel.ask(&request, timeout, stdout_limit, stderr_limit) {
            Asked::Answered(output) => Some(Ok(output)),
            Asked::TimedOut => Some(Err(anyhow!(tf!(
                "コマンドが {timeout} でタイムアウトしました",
                timeout = format!("{timeout:?}")
            )))),
            Asked::NotSent => None,
            Asked::Lost if request.repeatable => None,
            // Typed text may already be in the pane. Typing it a second time is
            // worse than saying so.
            Asked::Lost => Some(Err(anyhow!(tr(
                "tmux との接続が切れたため、操作が届いたか確認できませんでした。"
            )))),
        }
    }

    /// The open channel, or `None` — after having one opened in the background
    /// if it is time to try.
    fn channel(self: &Arc<Self>) -> Option<Arc<Channel>> {
        let mut slot = self.slot();
        if let Some(channel) = &slot.channel {
            if channel.is_open() {
                return Some(Arc::clone(channel));
            }
            slot.channel = None;
            slot.pause();
        }
        if slot.opening || slot.retry_at.is_some_and(|at| Instant::now() < at) {
            return None;
        }
        slot.opening = true;
        let connection = Arc::clone(self);
        thread::spawn(move || connection.open());
        None
    }

    /// Opens a channel and keeps it for the next question.
    pub(crate) fn open(&self) -> bool {
        let opened = Channel::open(self.is_a_persons);
        let mut slot = self.slot();
        slot.opening = false;
        match opened {
            Ok(channel) => {
                slot.failures = 0;
                slot.channel = Some(channel);
                true
            }
            Err(_) => {
                slot.pause();
                false
            }
        }
    }

    fn slot(&self) -> std::sync::MutexGuard<'_, Slot> {
        self.slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// `a` as one argument in tmux's own command language. Inside double quotes
/// tmux still reads `\`, `$` and a leading `~`, and a line ends at a newline.
/// `None` for a NUL, which no argument of a child could hold either.
fn quote_argument(argument: &[u8], line: &mut Vec<u8>) -> Option<()> {
    let plain = !argument.is_empty()
        && argument
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_./:@,+".contains(byte));
    if plain {
        line.extend_from_slice(argument);
        return Some(());
    }
    line.push(b'"');
    for &byte in argument {
        match byte {
            0 => return None,
            b'\\' | b'"' | b'$' | b'~' => line.extend([b'\\', byte]),
            0x01..=0x1f | 0x7f => line.extend(format!("\\{byte:03o}").bytes()),
            _ => line.push(byte),
        }
    }
    line.push(b'"');
    Some(())
}

/// The commands in `arguments`, separated the way tmux separates its own
/// argument list: at an argument that ends in `;`, unless it ends in `\;`,
/// which is the character.
fn split_commands<'a>(arguments: impl Iterator<Item = &'a [u8]>) -> Vec<Vec<Cow<'a, [u8]>>> {
    let mut commands = vec![Vec::new()];
    for argument in arguments {
        let (argument, ends) = match argument.strip_suffix(b";") {
            Some(head) => match head.strip_suffix(b"\\") {
                Some(text) => (Cow::Owned([text, b";"].concat()), false),
                None => (Cow::Borrowed(head), true),
            },
            None => (Cow::Borrowed(argument), false),
        };
        if !ends || !argument.is_empty() {
            if let Some(command) = commands.last_mut() {
                command.push(argument);
            }
        }
        if ends {
            commands.push(Vec::new());
        }
    }
    commands.retain(|command| !command.is_empty());
    commands
}

/// A tmux command line as lines of the control protocol.
struct TmuxRequest {
    lines: Vec<RequestLine>,
    repeatable: bool,
}

struct RequestLine {
    text: Vec<u8>,
    /// The line is one command that reads, so what it prints may look like the
    /// protocol. Several commands on a line print nothing that could.
    reads: bool,
}

impl TmuxRequest {
    fn from_command(command: &Command) -> Option<Self> {
        let commands = split_commands(
            command
                .get_args()
                .skip(tmux_global_arguments().len())
                .map(|argument| argument.as_bytes()),
        );
        let named = |command: &[Cow<'_, [u8]>], names: &[&str]| {
            names.iter().any(|name| *command[0] == *name.as_bytes())
        };
        let all_read = commands
            .iter()
            .all(|command| named(command, &READING_COMMANDS));
        let repeatable = commands.iter().all(|command| {
            named(command, &READING_COMMANDS) || named(command, &REPEATABLE_COMMANDS)
        });
        let mut lines: Vec<RequestLine> = Vec::new();
        for command in &commands {
            let mut text = Vec::new();
            for (index, argument) in command.iter().enumerate() {
                if index > 0 {
                    text.push(b' ');
                }
                quote_argument(argument, &mut text)?;
            }
            match lines.last_mut() {
                // What types into a pane stays one line, which tmux runs without
                // looking at anything else in between, and stops at the first
                // command that fails.
                Some(line) if !all_read => {
                    line.text.extend_from_slice(b" ; ");
                    line.text.extend_from_slice(&text);
                }
                _ => lines.push(RequestLine {
                    text,
                    reads: all_read,
                }),
            }
        }
        (!lines.is_empty()).then_some(Self { lines, repeatable })
    }
}

enum Asked {
    Answered(LimitedCommandOutput),
    TimedOut,
    /// The connection was already gone, so tmux never saw the request.
    NotSent,
    /// The connection went away before the answer came.
    Lost,
}

/// What one request line printed.
struct Answer {
    failed: bool,
    text: Vec<u8>,
    truncated: bool,
}

/// An answer being read.
struct Pending {
    token: Vec<u8>,
    reads: bool,
    limit: usize,
    /// The guard of the command being answered: `<time> <number> <flags>`.
    guard: Option<Vec<u8>>,
    /// The answer as the last guard line that closed it left it.
    ended: Option<Ended>,
    failed: bool,
    text: Vec<u8>,
    /// More came than `limit` lets `text` hold.
    truncated: bool,
    reply: Sender<Answer>,
}

#[derive(Clone, Copy)]
struct Ended {
    length: usize,
    failed: bool,
    truncated: bool,
}

impl Pending {
    fn new(token: Vec<u8>, reads: bool, limit: usize, reply: Sender<Answer>) -> Self {
        Self {
            token,
            reads,
            limit,
            guard: None,
            ended: None,
            failed: false,
            text: Vec::new(),
            truncated: false,
            reply,
        }
    }

    /// Takes one line of the connection, without its newline. `true` once the
    /// token has come and the answer is complete.
    fn take_line(&mut self, line: &[u8]) -> bool {
        if line == self.token.as_slice() {
            return true;
        }
        let Some(guard) = &self.guard else {
            // Between answers: a notification, or the next command's first
            // guard. A guard with flags 0 frames what a hook ran.
            self.guard = line
                .strip_prefix(b"%begin ")
                .filter(|guard| guard.ends_with(b" 1"))
                .map(<[u8]>::to_vec);
            return false;
        };
        let closes = |keyword: &[u8]| {
            line.strip_prefix(keyword)
                .is_some_and(|rest| rest == guard.as_slice())
        };
        let failed = closes(b"%error ");
        if failed || closes(b"%end ") {
            if self.reads {
                // Perhaps only a line on the screen: the last one counts.
                self.ended = Some(Ended {
                    length: self.text.len(),
                    failed,
                    truncated: self.truncated,
                });
            } else {
                self.failed |= failed;
                self.guard = None;
                return false;
            }
        }
        if self.text.len() + line.len() < self.limit {
            self.text.extend_from_slice(line);
            self.text.push(b'\n');
        } else {
            self.truncated = true;
        }
        false
    }

    fn finish(mut self) {
        let ended = self.ended.unwrap_or(Ended {
            length: self.text.len(),
            failed: self.failed,
            truncated: self.truncated,
        });
        self.text.truncate(ended.length);
        let _ = self.reply.send(Answer {
            failed: ended.failed,
            text: self.text,
            truncated: ended.truncated,
        });
    }
}

/// One control client and the threads that write to it and read from it.
struct Channel {
    queue: Arc<Mutex<Queue>>,
    client: Arc<Mutex<StreamingChild>>,
    token: String,
    /// The connection's own session.
    session: String,
}

/// Whether a line of the connection may mean that a person's client has come to
/// its own session, which `arrived` ends the line with, or that a window or a
/// pane has been opened there. A pane can show such a line too, and all that
/// costs is a look.
fn tells_of_a_stray(line: &[u8], arrived: &[u8]) -> bool {
    line.starts_with(b"%window-add ")
        || line.starts_with(b"%layout-change ")
        || (line.starts_with(b"%client-session-changed ") && line.ends_with(arrived))
}

/// The person's session that a client is sent on to from the connection's own,
/// `hidden`. `by_use` holds the id and the name of each, the one used last
/// first.
///
/// The hidden one is among those that tmux looks for its next and its previous
/// session in, so whoever comes from beside it is taken on in the same
/// direction. Whoever picked it from further away is taken back, and whoever
/// comes from no session, as by an `attach` that names none, is taken to the
/// one used last.
pub(crate) fn session_to_send_on_to<'a>(
    hidden: &str,
    by_use: &'a [(String, String)],
    came_from: &str,
) -> Option<&'a str> {
    let used_last = by_use.first()?;
    let Some(left) = by_use.iter().find(|(_, name)| name == came_from) else {
        return Some(&used_last.0);
    };
    let mut by_name: Vec<_> = by_use.iter().collect();
    by_name.sort_by(|one, other| one.1.cmp(&other.1));
    let after = by_name.partition_point(|(_, name)| name.as_str() < hidden);
    let next = by_name[after % by_name.len()];
    let previous = by_name[(after + by_name.len() - 1) % by_name.len()];
    let on = if left == next {
        previous
    } else if left == previous {
        next
    } else {
        left
    };
    Some(&on.0)
}

/// How often what is in the connection's own session is looked at until it is
/// gone, and how long after one look the next one comes. tmux gives up on
/// anything it is in the middle of printing after 100 ms, which on a busy
/// machine happens.
const LOOKS_FOR_STRAYS: usize = 50;
const PAUSE_BETWEEN_LOOKS: Duration = Duration::from_millis(100);

/// Sends on whatever comes to the connection's own session, for as long as the
/// connection lasts.
///
/// Not a hook of that session, which tmux would run by itself: which session to
/// go to is one long format there, 22 ms of work with 200 sessions and ten
/// clients, and with a busy machine tmux stopped in the middle of it and left
/// one client in three looking at nothing.
fn send_strays_on(
    channel: &std::sync::Weak<Channel>,
    signs: &Receiver<()>,
    is_a_persons: fn(&str) -> bool,
) {
    while signs.recv().is_ok() {
        for _ in 0..LOOKS_FOR_STRAYS {
            while signs.try_recv().is_ok() {}
            let Some(channel) = channel.upgrade() else {
                return;
            };
            if channel.send_on(is_a_persons) == Some(0) {
                break;
            }
            drop(channel);
            thread::sleep(PAUSE_BETWEEN_LOOKS);
        }
    }
}

/// What has been asked and not answered, in the order it was sent.
struct Queue {
    /// `None` once the connection is over.
    lines: Option<Sender<Vec<u8>>>,
    pending: VecDeque<Pending>,
    asked: u64,
}

fn lock_queue(queue: &Mutex<Queue>) -> std::sync::MutexGuard<'_, Queue> {
    queue
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Ends the connection for everybody waiting on it.
fn close_queue(queue: &Mutex<Queue>) {
    let mut queue = lock_queue(queue);
    queue.lines = None;
    queue.pending.clear();
}

/// Whether a server of this version (`#{version}`) can be trusted with a
/// control client. Before 3.7 one that is still arriving or already leaving
/// when anything else happens on the server is written to through a pointer
/// that is not there, and the server goes down with every session on it.
pub(crate) fn takes_control_clients(version: &str) -> bool {
    let (number, first) = match version.trim().strip_prefix("next-") {
        // On the way to 3.7, which may be before either was fixed.
        Some(number) => (number, (3, 8)),
        None => (version.trim(), (3, 7)),
    };
    number
        .split_once('.')
        .and_then(|(major, minor)| {
            let minor = minor.trim_end_matches(|letter: char| letter.is_ascii_lowercase());
            Some((major.parse::<u32>().ok()?, minor.parse::<u32>().ok()?))
        })
        .is_some_and(|version| version >= first)
}

/// Asks the server that is running, which stays the one it was started as when
/// the `tmux` on disk is replaced.
pub(crate) fn server_takes_control_clients() -> Result<bool> {
    let mut command = tmux_command();
    command.args(["display-message", "-p", "#{version}"]);
    let output = run_tmux(&mut command, TMUX_PATIENCE)?;
    Ok(output.status.success() && takes_control_clients(&String::from_utf8_lossy(&output.stdout)))
}

/// Whether the server may be given a control client besides the connection's.
/// The window goes by its connection, which asked as it opened: this is called
/// while a frame is drawn, and a question can take seconds.
pub(crate) fn may_add_control_client() -> bool {
    match shared_connection() {
        Some(connection) => connection.channel().is_some(),
        None => server_takes_control_clients().unwrap_or(false),
    }
}

impl Channel {
    /// Connects to a server that is already running (`-N`), attached to a
    /// session of the connection's own that goes with it.
    ///
    /// `no-output` keeps every program's output off this connection, and
    /// `ignore-size` keeps it from having a say in how large a window is.
    /// `is_a_persons` tells from its name whether a session is one to send
    /// somebody on to who has come to the connection's own.
    fn open(is_a_persons: fn(&str) -> bool) -> Result<Arc<Self>> {
        if !server_takes_control_clients()? {
            return Err(anyhow!("this tmux server is left without control clients"));
        }
        static OPENED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let session = format!(
            "{HIDDEN_SESSION_PREFIX}{}_{}",
            std::process::id(),
            OPENED.fetch_add(1, Ordering::Relaxed)
        );
        let mut command = tmux_command();
        command.args(["-N", "-C", "new-session", "-s", &session]);
        command.args(["-x", "80", "-y", "24", "-fno-output,ignore-size"]);
        // Two words, so tmux starts `cat` itself and not a shell to start it.
        command.args(["/bin/cat", "-", ";", "set-option", "-t", &session]);
        command.args(["destroy-unattached", "on"]);
        command.args([";", "set-option", "-p", "-t", &session, OWN_PANE, "1"]);
        let mut client = spawn_piped_streaming(&mut command)?;
        let (Some(mut input), Some(output)) = (client.take_stdin(), client.take_stdout()) else {
            return Err(anyhow!(tr("コマンドの標準出力の取得")));
        };
        let (lines, queued) = mpsc::channel::<Vec<u8>>();
        let queue = Arc::new(Mutex::new(Queue {
            lines: Some(lines),
            pending: VecDeque::new(),
            asked: 0,
        }));
        let client = Arc::new(Mutex::new(client));

        // A full pipe must hold up neither the caller nor its lock.
        let writing = Arc::clone(&queue);
        thread::spawn(move || {
            while let Ok(line) = queued.recv() {
                if input.write_all(&line).is_err() {
                    close_queue(&writing);
                    break;
                }
            }
        });
        let reading = Arc::clone(&queue);
        let reaped = Arc::clone(&client);
        let (sign, signs) = mpsc::channel();
        let arrived = format!(" {session}").into_bytes();
        thread::spawn(move || {
            let output = BufReader::with_capacity(64 * 1024, output);
            read_answers(output, &reading, |line| {
                if tells_of_a_stray(line, &arrived) {
                    let _ = sign.send(());
                }
            });
            drop(sign);
            close_queue(&reading);
            end_client(&reaped);
        });

        let channel = Arc::new(Self {
            queue,
            client,
            token: format!("answered-{}", Uuid::new_v4().simple()),
            session,
        });
        let looked_after = Arc::downgrade(&channel);
        thread::spawn(move || send_strays_on(&looked_after, &signs, is_a_persons));
        let hello = TmuxRequest {
            lines: vec![RequestLine {
                text: b"display-message -p ready".to_vec(),
                reads: true,
            }],
            repeatable: true,
        };
        match channel.ask(&hello, TMUX_PATIENCE, 1024, 1024) {
            Asked::Answered(answer) if answer.output.stdout == b"ready\n" => Ok(channel),
            _ => Err(anyhow!("tmux control client did not answer")),
        }
    }

    fn is_open(&self) -> bool {
        lock_queue(&self.queue).lines.is_some()
    }

    /// Sends on what is in the connection's own session and is not the
    /// connection's, and says how much there was. `None` when tmux did not say.
    fn send_on(&self, is_a_persons: fn(&str) -> bool) -> Option<usize> {
        let here = format!("={}:", self.session);
        let mut clients = self.listed(
            &["list-clients", "-t", &here],
            ["client_control_mode", "client_last_session", "client_name"],
        )?;
        clients.retain(|[control, ..]| control != "1");
        let mut panes = self.listed(
            &["list-panes", "-s", "-t", &here],
            [
                OWN_PANE,
                "window_id",
                "window_active",
                "pane_active",
                "pane_id",
            ],
        )?;
        let own_window = panes
            .iter()
            .find(|[own, ..]| own == "1")
            .map(|[_, window, ..]| window.clone());
        panes.retain(|[own, ..]| own != "1");
        let beside_ours = |window: &String| own_window.as_ref() == Some(window);
        // A window of its own goes on whole.
        panes.dedup_by(|[_, one, ..], [_, other, ..]| one == other && !beside_ours(one));
        if clients.is_empty() && panes.is_empty() {
            return Some(0);
        }
        let by_use: Vec<_> = self
            .listed(
                &["list-sessions", "-O", "activity"],
                ["session_id", "session_name"],
            )?
            .into_iter()
            .filter(|[_, name]| is_a_persons(name))
            .map(|[id, name]| (id, name))
            .collect();
        for [_, came_from, client] in &clients {
            match session_to_send_on_to(&self.session, &by_use, came_from) {
                Some(on) => self.tell(&["switch-client", "-c", client, "-t", on])?,
                None => self.tell(&["detach-client", "-t", client])?,
            };
        }
        // What was opened stays while there is nowhere to take it.
        let Some((used_last, _)) = by_use.first() else {
            return Some(clients.len());
        };
        // As current there as it was here.
        let home = format!("{used_last}:");
        for [_, window, is_current, is_active, pane] in &panes {
            let (moved, id, stays_current) = if beside_ours(window) {
                ("join-pane", pane, is_active)
            } else {
                ("move-window", window, is_current)
            };
            let mut command = vec![moved, "-s", id, "-t", &home];
            if stays_current != "1" {
                command.push("-d");
            }
            self.tell(&command)?;
        }
        Some(clients.len() + panes.len())
    }

    /// Runs one command. `None` when tmux did not answer.
    fn tell(&self, arguments: &[&str]) -> Option<Output> {
        let mut command = tmux_command();
        command.args(arguments);
        let request = TmuxRequest::from_command(&command)?;
        match self.ask(&request, TMUX_PATIENCE, COMMAND_OUTPUT_MAX_BYTES, 1024) {
            Asked::Answered(answer) => Some(answer.output),
            _ => None,
        }
    }

    /// The `fields` of everything `command` lists, or `None` when it failed. The
    /// last of them is one that is never empty: without it tmux gave the line up
    /// half way.
    fn listed<const FIELDS: usize>(
        &self,
        command: &[&str],
        fields: [&str; FIELDS],
    ) -> Option<Vec<[String; FIELDS]>> {
        let format = fields.map(|field| format!("#{{{field}}}")).join("\t");
        let listing = self
            .tell(&[command, &["-F", &format]].concat())
            .filter(|listing| listing.status.success())?;
        let listing = String::from_utf8_lossy(&listing.stdout);
        let read = |line: &str| {
            let fields: Vec<_> = line.split('\t').map(str::to_owned).collect();
            <[String; FIELDS]>::try_from(fields)
                .ok()
                .filter(|fields| !fields[FIELDS - 1].is_empty())
        };
        listing.lines().map(read).collect()
    }

    fn ask(
        &self,
        request: &TmuxRequest,
        timeout: Duration,
        stdout_limit: usize,
        stderr_limit: usize,
    ) -> Asked {
        let (reply, answers) = mpsc::channel();
        {
            // Queued and handed to the writer under one lock, so answers are
            // read in the order the questions are written.
            let mut queue = lock_queue(&self.queue);
            let Some(lines) = queue.lines.clone() else {
                return Asked::NotSent;
            };
            let mut text = Vec::new();
            for line in &request.lines {
                queue.asked += 1;
                let token = format!("{}-{}", self.token, queue.asked);
                text.extend_from_slice(&line.text);
                text.extend_from_slice(format!("\ndisplay-message -p {token}\n").as_bytes());
                queue.pending.push_back(Pending::new(
                    token.into_bytes(),
                    line.reads,
                    stdout_limit,
                    reply.clone(),
                ));
            }
            if lines.send(text).is_err() {
                queue.lines = None;
                queue.pending.clear();
                return Asked::NotSent;
            }
        }
        drop(reply);
        let deadline = Instant::now() + timeout;
        let mut stdout = Vec::new();
        let mut truncated = false;
        for _ in &request.lines {
            let left = deadline.saturating_duration_since(Instant::now());
            match answers.recv_timeout(left) {
                Ok(answer) if answer.failed => {
                    let mut stderr = answer.text;
                    let stderr_truncated = stderr.len() > stderr_limit;
                    stderr.truncate(stderr_limit);
                    return Asked::Answered(LimitedCommandOutput {
                        output: Output {
                            status: std::process::ExitStatus::from_raw(1 << 8),
                            stdout,
                            stderr,
                        },
                        stdout_truncated: truncated,
                        stderr_truncated,
                    });
                }
                Ok(answer) => {
                    truncated |= answer.truncated;
                    stdout.extend_from_slice(&answer.text);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Asked::Lost,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    // A server that has stopped answering holds up everything
                    // queued behind this. Start over rather than wait in line.
                    close_queue(&self.queue);
                    end_client(&self.client);
                    return Asked::TimedOut;
                }
            }
        }
        if stdout.len() > stdout_limit {
            stdout.truncate(stdout_limit);
            truncated = true;
        }
        Asked::Answered(LimitedCommandOutput {
            output: Output {
                status: std::process::ExitStatus::from_raw(0),
                stdout,
                stderr: Vec::new(),
            },
            stdout_truncated: truncated,
            stderr_truncated: false,
        })
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        // The writer ends with its queue and closes the client's input, which
        // ends the client, which ends the reader.
        close_queue(&self.queue);
    }
}

fn end_client(client: &Mutex<StreamingChild>) {
    client
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .shutdown();
}

/// Hands each line of `output` to the oldest question that has not been
/// answered. Lines nobody asked for are notifications.
/// `notice` sees every line.
fn read_answers(mut output: impl BufRead, queue: &Mutex<Queue>, notice: impl Fn(&[u8])) {
    let mut line = Vec::new();
    let mut current: Option<Pending> = None;
    loop {
        line.clear();
        match output.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        notice(&line);
        if current.is_none() {
            current = lock_queue(queue).pending.pop_front();
        }
        if current
            .as_mut()
            .is_some_and(|pending| pending.take_line(&line))
        {
            if let Some(answered) = current.take() {
                answered.finish();
            }
        }
    }
}
