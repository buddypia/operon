//! The terminals on screen: one tmux client on a PTY for each that is running,
//! and one drawing of the last capture for each that is not (change 359).
//!
//! Nothing here makes the window wait (change 381). What goes into a pane —
//! keys, committed text, a paste, a report the terminal owes the program — is
//! queued, and one thread per pane writes the queue in order, so a program that
//! has stopped reading holds up its own pane and no other, and nothing typed
//! overtakes anything typed before it. Attaching, ending a client and reading
//! tmux's history happen on threads of their own.

use crate::*;
use alacritty_terminal::grid::Row;
use alacritty_terminal::term::cell::Cell;
use std::sync::atomic::AtomicU64;
use std::sync::Mutex;

const PTY_READ_BUF_BYTES: usize = 16 * 1024;
const PTY_ATTACH_COOLDOWN: Duration = Duration::from_millis(1500);
/// The least time between two repaints the panes ask for, all of them together:
/// one frame at 60 Hz. The first output after a pause is drawn at once.
const PTY_REPAINT_COALESCE: Duration = Duration::from_millis(16);
const PTY_MOUSE_PROBE_INTERVAL: Duration = Duration::from_millis(250);
const PTY_HISTORY_SYNC_INTERVAL: Duration = Duration::from_millis(300);
/// A screen that has stood still this long is taken to be all of an answer to
/// a jump, and one that never does is read after the longer time.
const PTY_JUMP_SETTLED: Duration = Duration::from_millis(25);
const PTY_JUMP_UNSETTLED: Duration = Duration::from_millis(200);
/// How long a jump may take.
const PTY_JUMP_LIMIT: Duration = Duration::from_secs(60);
/// How long tmux may take nothing of what went into a pane that is let go of
/// before the rest is given up.
const PTY_INPUT_STALL_LIMIT: Duration = TMUX_PATIENCE;
/// The same at the end of the app, where the person waits for it.
const PTY_EXIT_STALL_LIMIT: Duration = Duration::from_secs(10);
/// What macOS holds of the input of a terminal before a write has to wait.
const PTY_INPUT_ROOM: usize = 1022;
/// No key and no mark of a paste is a longer escape sequence.
const ESCAPE_SEQUENCE_BYTES: usize = 32;

/// Rows read again below the new ones, to see that both ends meet.
const HISTORY_OVERLAP_LINES: usize = 24;
/// Enough for `TERMINAL_SCROLLBACK_LINES` of a wide pane in full colour.
const HISTORY_MAX_BYTES: usize = 32 * 1024 * 1024;

/// How many finished panes keep their drawing, the ones last shown first. Each
/// can hold `TERMINAL_SCROLLBACK_LINES` rows of cells.
const STATIC_PANES_KEPT: usize = PANE_MAX;

/// What goes into a pane, in the order it was typed.
enum PaneInput {
    Typed(Typed),
    /// A paste of whatever the clipboard holds once it is this one's turn.
    Clipboard,
    /// Nothing until the other end of this is gone.
    After(Receiver<()>),
    /// Nothing more: the pane is being let go of.
    End,
}

/// One live pane as its threads see it.
struct PaneLink {
    tmux_name: String,
    keys: SessionKeys,
    engine: Mutex<TerminalEngine>,
    /// Counts what has been drawn into `engine`.
    output_epoch: AtomicU64,
    exited: AtomicBool,
    /// Counts the jumps begun and whatever a person sent: a jump goes on for
    /// as long as this is what it was when the jump began.
    jumps: AtomicU64,
    /// Set when a jump did not find its prompt.
    jump_lost: AtomicBool,
    readings: Mutex<PaneReadings>,
    /// When letting go of the pane last got anywhere.
    got_on_at: Mutex<Instant>,
}

/// What tmux said about the pane last.
#[derive(Default)]
struct PaneReadings {
    mouse: TerminalMouse,
    mouse_at: Option<Instant>,
    history_at: Option<Instant>,
    /// The output the history was last read after.
    history_epoch: u64,
    /// Monotonic count of completed `sync_history` passes for this pane.
    history_sync_seq: u64,
    asking_mouse: bool,
    asking_history: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PtyEpoch {
    pub(crate) output_epoch: u64,
    pub(crate) history_sync_seq: u64,
    pub(crate) history_syncing: bool,
}

impl PaneLink {
    fn engine(&self) -> std::sync::MutexGuard<'_, TerminalEngine> {
        self.engine
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn readings(&self) -> std::sync::MutexGuard<'_, PaneReadings> {
        self.readings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn got_on_at(&self) -> std::sync::MutexGuard<'_, Instant> {
        self.got_on_at
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

struct LivePtyPane {
    link: Arc<PaneLink>,
    size: (u16, u16),
    input: Sender<PaneInput>,
    /// Told as `input` is being written, closed once all of it is.
    writing: Receiver<()>,
    pty: PtyChild,
    reader: Option<thread::JoinHandle<()>>,
}

/// A pane that is being let go of. Whatever is typed into the same session next
/// waits for it, and so does the end of the app: it may still have a paste to
/// write.
struct Release {
    link: Arc<PaneLink>,
    over: Arc<AtomicBool>,
    thread: Mutex<Option<thread::JoinHandle<()>>>,
}

impl Release {
    fn of(pane: LivePtyPane, repaint: Arc<Repainter>) -> Arc<Self> {
        let link = Arc::clone(&pane.link);
        *link.got_on_at() = Instant::now();
        let over = Arc::new(AtomicBool::new(false));
        let ended = Arc::clone(&over);
        let thread = thread::spawn(move || {
            drop(pane);
            ended.store(true, Ordering::Release);
            repaint.request();
        });
        Arc::new(Self {
            link,
            over,
            thread: Mutex::new(Some(thread)),
        })
    }

    /// Returns once the pane is gone, to everybody who waits for it.
    fn wait(&self) {
        let mut thread = self
            .thread
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(thread) = thread.take() {
            let _ = thread.join();
        }
    }

    /// Returns once the pane is gone, or tmux has stood still for too long to
    /// keep the person waiting. The client ends with the app then, and a prefix
    /// that is still off is put back by the next attach.
    fn wait_at_exit(&self) {
        while !self.is_over() && self.link.got_on_at().elapsed() < PTY_EXIT_STALL_LIMIT {
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn is_over(&self) -> bool {
        self.over.load(Ordering::Acquire)
    }
}

impl Drop for LivePtyPane {
    fn drop(&mut self) {
        // A paste cut short leaves its program waiting for the end of it.
        if self.input.send(PaneInput::End).is_ok() {
            while self.writing.recv_timeout(PTY_INPUT_STALL_LIMIT).is_ok() {}
        }
        self.pty.shutdown();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        for arguments in &self.link.keys.to_put_back {
            let mut option = tmux_command();
            option.args(arguments);
            let _ = run_tmux(&mut option, TMUX_PATIENCE);
        }
    }
}

struct ReadyAttachResult {
    session_id: Uuid,
    tmux_name: String,
    result: Result<LivePtyPane>,
}

struct StaticTerminalPane {
    revision: u64,
    size: (u16, u16),
    engine: TerminalEngine,
    shown: u64,
}

/// Asks the window for a frame on behalf of every pane.
#[derive(Default)]
struct Repainter {
    window: Mutex<Option<egui::Context>>,
    last: Mutex<Option<Instant>>,
}

impl Repainter {
    fn window(&self) -> Option<egui::Context> {
        self.window
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// A frame now, or as soon as the last one is `PTY_REPAINT_COALESCE` old.
    fn request(&self) {
        let Some(window) = self.window() else {
            return;
        };
        let wait = {
            let mut last = self
                .last
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let now = Instant::now();
            let wait = last.map_or(Duration::ZERO, |last| {
                PTY_REPAINT_COALESCE.saturating_sub(now.saturating_duration_since(last))
            });
            if wait.is_zero() {
                *last = Some(now);
            }
            wait
        };
        if wait.is_zero() {
            window.request_repaint();
        } else {
            window.request_repaint_after(wait);
        }
    }
}

/// Manages real PTY (`openpty` + `tmux attach-session`) streams for visible
/// Active terminal panes and cached static VT engines for finished panes (change 359).
pub(crate) struct PtyTerminalManager {
    live: HashMap<Uuid, LivePtyPane>,
    releases: Vec<Arc<Release>>,
    static_panes: HashMap<Uuid, StaticTerminalPane>,
    static_clock: u64,
    pending_attaches: HashSet<Uuid>,
    /// What was typed into a session while it had no pane goes to tmux around
    /// it, and what is typed into the pane waits for that: `sent_around` closes
    /// once it is there. A pane is held while there is more to send.
    sent_around: HashMap<Uuid, Receiver<()>>,
    queued_around: HashSet<Uuid>,
    held: Vec<ReadyAttachResult>,
    desired_visible: HashMap<Uuid, (String, (u16, u16))>,
    attach_cooldowns: HashMap<(Uuid, String), Instant>,
    ready_tx: Sender<ReadyAttachResult>,
    ready_rx: Receiver<ReadyAttachResult>,
    repaint: Arc<Repainter>,
    pending_clipboard: Arc<Mutex<Option<String>>>,
}

impl Default for PtyTerminalManager {
    fn default() -> Self {
        let (ready_tx, ready_rx) = mpsc::channel();
        Self {
            live: HashMap::new(),
            releases: Vec::new(),
            static_panes: HashMap::new(),
            static_clock: 0,
            pending_attaches: HashSet::new(),
            sent_around: HashMap::new(),
            queued_around: HashSet::new(),
            held: Vec::new(),
            desired_visible: HashMap::new(),
            attach_cooldowns: HashMap::new(),
            ready_tx,
            ready_rx,
            repaint: Arc::default(),
            pending_clipboard: Arc::default(),
        }
    }
}

impl Drop for PtyTerminalManager {
    fn drop(&mut self) {
        self.shutdown_all();
    }
}

/// One pane as `display-message` describes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PaneState {
    pub(crate) history: usize,
    pub(crate) width: usize,
    pub(crate) mouse: TerminalMouse,
}

const PANE_STATE_FORMAT: &str =
    "#{history_size},#{pane_width},#{alternate_on},#{mouse_any_flag},#{mouse_sgr_flag}";

pub(crate) fn parse_pane_state(line: &str) -> Option<PaneState> {
    let mut fields = line.trim().split(',').map(|field| field.parse().ok());
    let mut next = || fields.next().flatten();
    let state = PaneState {
        history: next()?,
        width: next()?,
        mouse: TerminalMouse {
            alternate: next()? != 0,
            tracking: next()? != 0,
            sgr: next()? != 0,
        },
    };
    fields.next().is_none().then_some(state)
}

/// How the pane is, and the last `lines` rows of its history as tmux had them
/// at the same moment: both are asked in one breath.
fn ask_pane(tmux_name: &str, lines: usize) -> Option<(PaneState, String)> {
    let mut command = tmux_command();
    command.args(["display-message", "-p", "-t", tmux_name, PANE_STATE_FORMAT]);
    if lines > 0 {
        // `-N` keeps the spaces a line ends in, which may be in colour.
        command.args([";", "capture-pane", "-p", "-e", "-N", "-t", tmux_name]);
        command.args(["-S", &format!("-{lines}"), "-E", "-1"]);
    }
    let answer =
        run_tmux_with_output_limit(&mut command, TMUX_PATIENCE, HISTORY_MAX_BYTES, 64 * 1024)
            .ok()
            .filter(|answer| answer.output.status.success() && !answer.stdout_truncated)?;
    let text = String::from_utf8_lossy(&answer.output.stdout);
    let (state, history) = text.split_once('\n')?;
    let state = parse_pane_state(state)?;
    // Asked for history it does not have, tmux prints the top of the screen.
    let history = if state.history == 0 { "" } else { history };
    Some((state, history.to_owned()))
}

/// The last `lines` rows of a pane's history, newest first.
fn read_history(tmux_name: &str, lines: usize, cols: u16) -> Option<(PaneState, Vec<Row<Cell>>)> {
    let (state, history) = ask_pane(tmux_name, lines)?;
    Some((state, parse_history_rows(&history, cols)))
}

/// Brings a live pane's history to tmux's. Returns what tmux said about the
/// pane and whether any row moved.
///
/// Only the rows that are new are read, as long as the two histories still meet
/// where they last did. Reading all of it is for the first time, and for after
/// a new width, a cleared history or a flood.
fn sync_history(link: &PaneLink) -> Option<(PaneState, bool)> {
    let name = link.tmux_name.as_str();
    let (state, _) = ask_pane(name, 0)?;
    let (size, since) = {
        let engine = link.engine();
        (engine.grid_dimensions(), engine.history_since_sync())
    };
    let columns = usize::from(size.0);
    if since == Some((state.history, 0)) && state.width == columns {
        return Some((state, false));
    }
    let lines = since
        .and_then(|(before, _)| state.history.checked_sub(before))
        .map(|gained| gained + HISTORY_OVERLAP_LINES)
        .filter(|lines| *lines < TERMINAL_SCROLLBACK_LINES && state.width == columns);
    if let Some(lines) = lines {
        let (state, rows) = read_history(name, lines, size.0)?;
        // One row for each line, or the row numbers mean nothing.
        if state.width == columns
            && rows.len() == lines.min(state.history)
            && link.engine().extend_history(state.history, rows)
        {
            return Some((state, true));
        }
    }
    let (state, rows) = read_history(name, TERMINAL_SCROLLBACK_LINES, size.0)?;
    let mut engine = link.engine();
    let replaced = engine.replace_history(size, state.history, rows);
    if state.width != columns {
        engine.forget_history_sync();
    }
    Some((state, replaced))
}

/// Sends everything `queued` holds to the pane, one thing after another.
fn write_pane_input(
    mut terminal: std::fs::File,
    queued: &Receiver<PaneInput>,
    link: &PaneLink,
    going_on: &mpsc::SyncSender<()>,
) -> std::io::Result<()> {
    let is_over = || link.exited.load(Ordering::Acquire);
    let got_on = || {
        *link.got_on_at() = Instant::now();
        // One untaken sign is enough.
        let _ = going_on.try_send(());
    };
    while let Ok(input) = queued.recv() {
        let typed = match input {
            PaneInput::End => {
                // What tmux has not read is lost with its client. What it has
                // read it passes on before it hears that the client is gone.
                let mut left = usize::MAX;
                wait_until(is_over, || {
                    let unread = unread_input(&terminal);
                    if unread < left {
                        left = unread;
                        got_on();
                    }
                    unread == 0
                });
                break;
            }
            PaneInput::After(other) => {
                while other.recv_timeout(PTY_INPUT_STALL_LIMIT / 2)
                    == Err(mpsc::RecvTimeoutError::Timeout)
                {
                    let _ = going_on.try_send(());
                }
                continue;
            }
            PaneInput::Typed(typed) => typed,
            PaneInput::Clipboard => Typed::Paste(read_clipboard_text()),
        };
        // Until the client has taken the terminal over, a Return arrives as a
        // line feed, Ctrl+C ends the client, and an older tmux (3.2a) throws
        // everything away. It draws right after, and first of all it says which
        // modes the program has set: without them a paste is one Return after
        // another.
        wait_until(is_over, || link.output_epoch.load(Ordering::Acquire) > 0);
        let bytes = match typed {
            Typed::Keys(bytes) => bytes,
            Typed::Paste(text) => encode_terminal_paste_bytes(&text, link.engine().mode()),
        };
        write_whole(&mut terminal, &bytes, is_over, got_on)?;
    }
    Ok(())
}

/// Returns once `is_so`, or once the client is gone.
fn wait_until(is_over: impl Fn() -> bool, mut is_so: impl FnMut() -> bool) {
    let mut pause = Duration::from_micros(20);
    while !is_so() && !is_over() {
        thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(10));
    }
}

/// Writes `bytes` in parts that are read as they were written.
///
/// tmux waits for the rest of a character only as long as its `escape-time`,
/// 10 ms unless the person set less, and then drops the character. A write that
/// did not fit was read up to where it stopped, so on a busy machine a long
/// paste in Korean or Japanese lost a syllable here and there (change 381).
pub(crate) fn write_whole(
    terminal: &mut std::fs::File,
    mut bytes: &[u8],
    is_over: impl Fn() -> bool,
    mut wrote: impl FnMut(),
) -> std::io::Result<()> {
    while !bytes.is_empty() {
        let mut room = 0;
        wait_until(&is_over, || {
            room = PTY_INPUT_ROOM.saturating_sub(unread_input(terminal));
            room >= bytes.len().min(PTY_INPUT_ROOM / 2)
        });
        let (part, rest) = bytes.split_at(whole_input(bytes, room));
        if part.is_empty() {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        terminal.write_all(part)?;
        wrote();
        bytes = rest;
    }
    Ok(())
}

/// How much of `bytes` fits into `room` without a part of a character or of an
/// escape sequence at its end.
fn whole_input(bytes: &[u8], room: usize) -> usize {
    if bytes.len() <= room {
        return bytes.len();
    }
    let starts = |at: &usize| bytes[*at] & 0xc0 != 0x80;
    let end = (room.saturating_sub(3)..=room).rev().find(starts);
    let end = end.unwrap_or(room);
    let from = end.saturating_sub(ESCAPE_SEQUENCE_BYTES);
    let escape = bytes[from..end].iter().rposition(|byte| *byte == 0x1b);
    escape.map_or(end, |at| from + at)
}

/// Moves the pane's program to where `jump` leads, for as long as `link.jumps`
/// is `mine`. Returns whether the jump failed to find its prompt.
fn run_jump(link: &PaneLink, input: &Sender<PaneInput>, mut jump: PromptJump, mine: u64) -> bool {
    let began = Instant::now();
    let is_over = || {
        link.exited.load(Ordering::Acquire)
            || link.jumps.load(Ordering::Acquire) != mine
            || began.elapsed() > PTY_JUMP_LIMIT
    };
    let mut asked_at = began;
    let mut read = link.output_epoch.load(Ordering::Acquire);
    loop {
        let screen = link.engine().jump_screen();
        let step = jump.next(screen, asked_at.elapsed());
        if is_over() {
            return false;
        }
        match step {
            JumpStep::Landed => return false,
            JumpStep::Lost => return true,
            JumpStep::Look => {}
            JumpStep::Wheel(bytes) => {
                (read, asked_at) = (link.output_epoch.load(Ordering::Acquire), Instant::now());
                if input.send(PaneInput::Typed(Typed::Keys(bytes))).is_err() {
                    return false;
                }
            }
            JumpStep::Click(bytes) => {
                (read, asked_at) = (link.output_epoch.load(Ordering::Acquire), Instant::now());
                let click = [TerminalInput::Bytes(bytes)];
                if tmux_send_input_within(&link.tmux_name, &click, TMUX_PATIENCE).is_err() {
                    return true;
                }
            }
        }
        let looked_at = Instant::now();
        let mut drawn_at = None;
        wait_until(is_over, || {
            let now = link.output_epoch.load(Ordering::Acquire);
            if now != read {
                read = now;
                drawn_at = Some(Instant::now());
            }
            looked_at.elapsed() > PTY_JUMP_UNSETTLED
                || drawn_at.is_some_and(|at| at.elapsed() > PTY_JUMP_SETTLED)
        });
    }
}

/// The clipboard as text. `pbpaste` takes the encoding from the locale, and an
/// app started from the Finder has none: it printed Korean and Japanese as
/// question marks (change 381).
fn read_clipboard_text() -> String {
    let mut command = Command::new("/usr/bin/pbpaste");
    command.env("LC_ALL", "en_US.UTF-8");
    run_command_with_timeout(&mut command, Duration::from_secs(1))
        .ok()
        .filter(|answer| answer.status.success())
        .map(|answer| String::from_utf8_lossy(&answer.stdout).into_owned())
        .unwrap_or_default()
}

/// Draws everything the client prints until it is gone.
fn read_pane_output(
    mut terminal: std::fs::File,
    link: &PaneLink,
    replies: &Sender<PaneInput>,
    clipboard: &Mutex<Option<String>>,
    repaint: &Repainter,
) {
    let mut buf = [0u8; PTY_READ_BUF_BYTES];
    loop {
        let read = match terminal.read(&mut buf) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let effects = {
            let mut engine = link.engine();
            engine.feed(&buf[..read]);
            engine.take_side_effects()
        };
        // Counted once it is drawn: whoever sees the count sees the rows.
        link.output_epoch.fetch_add(1, Ordering::Release);
        for effect in effects {
            match effect {
                TermSideEffect::PtyWrite(reply) => {
                    let _ = replies.send(PaneInput::Typed(Typed::Keys(reply.into_bytes())));
                }
                TermSideEffect::ClipboardStore(text) => {
                    *clipboard
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(text);
                }
            }
        }
        repaint.request();
    }
}

/// What the client that shows a session does with the session's prefixes.
struct SessionKeys {
    /// Each prefix as it is typed, and what has tmux pass it on: the prefix and
    /// then the key that `send-prefix` is bound to.
    passed_on: Vec<(Vec<u8>, Vec<u8>)>,
    /// The commands that give the session back a prefix that was taken off it.
    to_put_back: Vec<Vec<String>>,
}

/// The key that runs `command` and nothing else after a prefix, as it is typed,
/// from what `list-keys -T prefix` printed.
pub(crate) fn key_bound_to(command: &str, bound: &str) -> Option<Vec<u8>> {
    bound.lines().find_map(|line| {
        let (_, binding) = line.split_once(" -T prefix ")?;
        let (key, runs) = binding.trim_start().split_once(' ')?;
        // tmux escapes the ones that mean something in its language.
        let key = key.strip_prefix('\\').unwrap_or(key);
        (runs.trim() == command)
            .then(|| tmux_prefix_bytes(key))
            .flatten()
    })
}

/// Prepares a session for the client that shows it here.
///
/// The prefix is the person's own and other clients of the session still need
/// it, so it stays. Only one that tmux has no way to pass on is taken off, for
/// as long as the session is shown here. The session remembers what it was, and
/// gets back first what an Operon that did not end in order left off.
///
/// Keys less than `assume-paste-time` apart are a paste to tmux before 3.8, and
/// a prefix in a paste is passed on with the one before it still waiting for
/// its key. A committed syllable and the prefix typed after it are that close.
/// Operon marks its own pastes, so nothing here is left to that guess.
///
/// A session that could not be prepared is not attached to: its status line
/// would be drawn as the program's own output, and its prefix would swallow
/// keys. The caller tries again.
fn prepare_session(tmux_name: &str) -> Result<SessionKeys> {
    const PREFIXES: [(&str, &str); 2] = [("prefix", "send-prefix"), ("prefix2", "send-prefix -2")];
    let mut options = tmux_command();
    options.args(["set-option", "-t", tmux_name, "status", "off", ";"]);
    options.args(["set-option", "-t", tmux_name, "window-size", "latest", ";"]);
    options.args(["set-option", "-t", tmux_name, "assume-paste-time", "0", ";"]);
    options.args(["display-message", "-p", "-t", tmux_name]);
    options.arg("#{prefix} #{prefix2} #{@operon_prefix} #{@operon_prefix2}");
    let named = loop {
        let named = answered(&mut options)?;
        let were = named.trim_end().split(' ').skip(PREFIXES.len());
        let left_off: Vec<_> = PREFIXES
            .iter()
            .zip(were)
            .filter(|(_, was)| !was.is_empty())
            .collect();
        if left_off.is_empty() {
            break named;
        }
        for ((option, _), was) in left_off {
            let mut back = tmux_command();
            back.args(put_back(tmux_name, option, was));
            answered(&mut back)?;
        }
    };
    let bound = {
        let mut keys = tmux_command();
        keys.args(["list-keys", "-T", "prefix"]);
        // It fails where nothing is bound at all.
        let keys = run_tmux(&mut keys, TMUX_PATIENCE)?;
        String::from_utf8_lossy(&keys.stdout).into_owned()
    };
    let mut keys = SessionKeys {
        passed_on: Vec::new(),
        to_put_back: Vec::new(),
    };
    for ((option, sender), name) in PREFIXES.into_iter().zip(named.split_whitespace()) {
        if name == "None" {
            continue;
        }
        if let (Some(typed), Some(sends)) = (tmux_prefix_bytes(name), key_bound_to(sender, &bound))
        {
            let passed_on = [typed.as_slice(), &sends].concat();
            keys.passed_on.push((typed, passed_on));
            continue;
        }
        // Empty when the session only follows everybody's.
        let mut own = tmux_command();
        own.args(["show-options", "-v", "-t", tmux_name, option]);
        let own = answered(&mut own)?;
        let was = Some(own.trim()).filter(|own| !own.is_empty());
        let was = was.unwrap_or(PREFIX_IS_EVERYBODYS);
        let mut taken_off = tmux_command();
        let memory = format!("@operon_{option}");
        taken_off.args(["set-option", "-t", tmux_name, &memory, was, ";"]);
        taken_off.args(["set-option", "-t", tmux_name, option, "None"]);
        answered(&mut taken_off)?;
        keys.to_put_back.push(put_back(tmux_name, option, was));
    }
    Ok(keys)
}

/// What a session remembers of a prefix it had none of its own for.
const PREFIX_IS_EVERYBODYS: &str = "inherited";

/// The command that gives a session back a prefix that was taken off it, and
/// has it forget that it was.
fn put_back(tmux_name: &str, option: &str, was: &str) -> Vec<String> {
    let memory = format!("@operon_{option}");
    let back = match was {
        PREFIX_IS_EVERYBODYS => ["set-option", "-u", "-t", tmux_name, option].to_vec(),
        own => ["set-option", "-t", tmux_name, option, own].to_vec(),
    };
    let forget = [";", "set-option", "-u", "-t", tmux_name, &memory];
    let arguments = back.into_iter().chain(forget);
    arguments.map(str::to_owned).collect()
}

/// What tmux printed, or what it said was wrong.
fn answered(command: &mut Command) -> Result<String> {
    let answer = run_tmux(command, TMUX_PATIENCE)?;
    if !answer.status.success() {
        return Err(anyhow!(String::from_utf8_lossy(&answer.stderr)
            .trim()
            .to_owned()));
    }
    Ok(String::from_utf8_lossy(&answer.stdout).into_owned())
}

fn spawn_live_pane(
    tmux_name: &str,
    size: (u16, u16),
    repaint: Arc<Repainter>,
    clipboard: Arc<Mutex<Option<String>>>,
) -> Result<LivePtyPane> {
    let cols = size.0.max(2);
    let rows = size.1.max(1);
    let keys = prepare_session(tmux_name)?;

    let mut command = tmux_command();
    command.args(["attach-session", "-t", tmux_name]);
    let pty = spawn_pty_streaming(&mut command, cols, rows)?;
    let output = pty.clone_master()?;
    let terminal = pty.clone_master()?;

    // The history follows the first output: by then tmux has wrapped it at the
    // width of this client.
    let link = Arc::new(PaneLink {
        tmux_name: tmux_name.to_owned(),
        keys,
        engine: Mutex::new(TerminalEngine::new_live(cols, rows)),
        output_epoch: AtomicU64::new(0),
        exited: AtomicBool::new(false),
        jumps: AtomicU64::new(0),
        jump_lost: AtomicBool::new(false),
        readings: Mutex::default(),
        got_on_at: Mutex::new(Instant::now()),
    });
    let (input, queued) = mpsc::channel();

    let written_to = Arc::clone(&link);
    let (going_on, writing) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let _ = write_pane_input(terminal, &queued, &written_to, &going_on);
    });
    let reading = Arc::clone(&link);
    let replies = input.clone();
    let reader = thread::spawn(move || {
        read_pane_output(output, &reading, &replies, &clipboard, &repaint);
        reading.exited.store(true, Ordering::Release);
        repaint.request();
    });

    Ok(LivePtyPane {
        link,
        size: (cols, rows),
        input,
        writing,
        pty,
        reader: Some(reader),
    })
}

impl PtyTerminalManager {
    pub(crate) fn set_repaint_ctx(&self, ctx: egui::Context) {
        *self
            .repaint
            .window
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(ctx);
    }

    pub(crate) fn has_live(&self, session_id: Uuid) -> bool {
        self.live
            .get(&session_id)
            .is_some_and(|pane| !pane.link.exited.load(Ordering::Acquire))
    }

    pub(crate) fn is_managing(&self, session_id: Uuid) -> bool {
        self.has_live(session_id) || self.pending_attaches.contains(&session_id)
    }

    /// Ends the client away from the caller, who may be drawing a frame:
    /// what it was given last, killing it, reaping it and joining its reader
    /// each take their time.
    fn release(&mut self, pane: LivePtyPane) {
        self.releases
            .push(Release::of(pane, Arc::clone(&self.repaint)));
    }

    /// Whether a pane that showed this session may still be writing to it.
    pub(crate) fn is_letting_go(&self, tmux_name: &str) -> bool {
        self.releases
            .iter()
            .any(|release| release.link.tmux_name == tmux_name && !release.is_over())
    }

    /// Says that input is being sent to the session around its pane, until what
    /// this returns is dropped.
    pub(crate) fn sending_around(&mut self, session_id: Uuid) -> Sender<()> {
        let (sending, sent) = mpsc::channel();
        self.sent_around.insert(session_id, sent);
        sending
    }

    /// Names the sessions with input still to be sent around their pane.
    pub(crate) fn set_queued_around(&mut self, sessions: HashSet<Uuid>) {
        self.queued_around = sessions;
    }

    pub(crate) fn drain_ready(&mut self) {
        let exited: Vec<Uuid> = self
            .live
            .iter()
            .filter(|(_, pane)| pane.link.exited.load(Ordering::Acquire))
            .map(|(id, _)| *id)
            .collect();
        for id in exited {
            if let Some(pane) = self.live.remove(&id) {
                self.attach_cooldowns
                    .insert((id, pane.link.tmux_name.clone()), Instant::now());
                self.release(pane);
            }
        }

        let mut arrived = std::mem::take(&mut self.held);
        arrived.extend(self.ready_rx.try_iter());
        for ready in arrived {
            if ready.result.is_ok() && self.queued_around.contains(&ready.session_id) {
                self.held.push(ready);
                continue;
            }
            self.pending_attaches.remove(&ready.session_id);
            match ready.result {
                Ok(pane) => {
                    let wanted_size = self
                        .desired_visible
                        .get(&ready.session_id)
                        .filter(|(name, _)| *name == ready.tmux_name)
                        .map(|(_, size)| *size);
                    let Some(size) = wanted_size else {
                        self.release(pane);
                        continue;
                    };
                    self.attach_cooldowns
                        .remove(&(ready.session_id, ready.tmux_name));
                    self.static_panes.remove(&ready.session_id);
                    if let Some(sent) = self.sent_around.remove(&ready.session_id) {
                        let _ = pane.input.send(PaneInput::After(sent));
                    }
                    if let Some(old) = self.live.insert(ready.session_id, pane) {
                        self.release(old);
                    }
                    if size != (0, 0) {
                        let _ = self.resize(ready.session_id, size);
                    }
                }
                Err(_) => {
                    self.attach_cooldowns
                        .insert((ready.session_id, ready.tmux_name), Instant::now());
                }
            }
        }
    }

    pub(crate) fn take_pending_clipboard(&self) -> Option<String> {
        self.pending_clipboard
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
    }

    /// Attaches to every session in `visible` and lets go of the others.
    /// Returns the sessions it began to attach to: until their stream is there
    /// the window shows the last capture it has, which is as old as the last
    /// time they were on screen.
    pub(crate) fn sync_visible(
        &mut self,
        visible: &[(Uuid, String, (u16, u16))],
        repaint_ctx: Option<egui::Context>,
    ) -> Vec<Uuid> {
        if let Some(ctx) = repaint_ctx {
            self.set_repaint_ctx(ctx);
        }
        self.drain_ready();

        let now = Instant::now();
        self.attach_cooldowns
            .retain(|_, at| now.saturating_duration_since(*at) < PTY_ATTACH_COOLDOWN * 4);

        self.desired_visible.clear();
        for (id, tmux_name, size) in visible {
            self.desired_visible.insert(*id, (tmux_name.clone(), *size));
        }

        let hidden: Vec<Uuid> = self
            .live
            .iter()
            .filter(|(id, pane)| {
                !self
                    .desired_visible
                    .get(id)
                    .is_some_and(|(name, _)| *name == pane.link.tmux_name)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in hidden {
            if let Some(pane) = self.live.remove(&id) {
                self.release(pane);
            }
        }
        self.releases.retain(|release| !release.is_over());

        let mut attaching = Vec::new();
        for (id, tmux_name, size) in visible {
            if self.live.contains_key(id) || self.pending_attaches.contains(id) {
                continue;
            }
            if self
                .attach_cooldowns
                .get(&(*id, tmux_name.clone()))
                .is_some_and(|at| now.saturating_duration_since(*at) < PTY_ATTACH_COOLDOWN)
            {
                continue;
            }
            self.pending_attaches.insert(*id);
            attaching.push(*id);
            let ready = self.ready_tx.clone();
            let repaint = Arc::clone(&self.repaint);
            let clipboard = Arc::clone(&self.pending_clipboard);
            let session_id = *id;
            let tmux_name = tmux_name.clone();
            let size = *size;
            let before: Vec<_> = self
                .releases
                .iter()
                .filter(|release| release.link.tmux_name == tmux_name)
                .cloned()
                .collect();
            thread::spawn(move || {
                // What was typed into the last client goes before anything
                // typed into this one.
                for release in before {
                    release.wait();
                }
                let result = spawn_live_pane(&tmux_name, size, Arc::clone(&repaint), clipboard);
                let _ = ready.send(ReadyAttachResult {
                    session_id,
                    tmux_name,
                    result,
                });
                repaint.request();
            });
        }
        attaching
    }

    #[cfg(test)]
    pub(crate) fn attach_live_sync_for_test(
        &mut self,
        session_id: Uuid,
        tmux_name: &str,
        size: (u16, u16),
    ) -> Result<()> {
        let pane = spawn_live_pane(
            tmux_name,
            size,
            Arc::clone(&self.repaint),
            Arc::clone(&self.pending_clipboard),
        )?;
        self.desired_visible
            .insert(session_id, (tmux_name.to_owned(), size));
        self.live.insert(session_id, pane);
        Ok(())
    }

    pub(crate) fn detach(&mut self, session_id: Uuid) {
        self.desired_visible.remove(&session_id);
        self.pending_attaches.remove(&session_id);
        self.static_panes.remove(&session_id);
        if let Some(pane) = self.live.remove(&session_id) {
            self.release(pane);
        }
    }

    /// Draws `output`, the last capture of a pane that is not running. The same
    /// `revision` at the same size is the same drawing, and what is selected in
    /// it stays selected.
    pub(crate) fn ensure_static(
        &mut self,
        session_id: Uuid,
        revision: u64,
        output: &str,
        size: (u16, u16),
    ) {
        let size = (size.0.max(2), size.1.max(1));
        self.static_clock += 1;
        let shown = self.static_clock;
        if let Some(existing) = self
            .static_panes
            .get_mut(&session_id)
            .filter(|existing| existing.revision == revision && existing.size == size)
        {
            existing.shown = shown;
            return;
        }
        let mut engine = TerminalEngine::new(size.0, size.1, TERMINAL_SCROLLBACK_LINES, false);
        engine.feed_static_snapshot(output);
        self.static_panes.insert(
            session_id,
            StaticTerminalPane {
                revision,
                size,
                engine,
                shown,
            },
        );
        while self.static_panes.len() > STATIC_PANES_KEPT {
            let oldest = self
                .static_panes
                .iter()
                .min_by_key(|(_, pane)| pane.shown)
                .map(|(id, _)| *id);
            let Some(oldest) = oldest else { break };
            self.static_panes.remove(&oldest);
        }
    }

    /// Ends every client and waits for it, and for those that were let go of
    /// before: the process is about to exit. All of them at once, so that one
    /// that is slow to take its input is waited for once.
    pub(crate) fn shutdown_all(&mut self) {
        self.desired_visible.clear();
        self.pending_attaches.clear();
        self.static_panes.clear();
        let held = self.held.drain(..).filter_map(|ready| ready.result.ok());
        let live = self.live.drain().map(|(_, pane)| pane);
        let ending: Vec<_> = live.chain(held).collect();
        for pane in ending {
            self.release(pane);
        }
        for release in self.releases.drain(..) {
            release.wait_at_exit();
        }
    }

    /// Queues `bytes` for the pane. `false` when there is no pane to take them.
    pub(crate) fn write_bytes(&self, session_id: Uuid, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return true;
        }
        self.queue_input(session_id, PaneInput::Typed(Typed::Keys(bytes.to_vec())))
    }

    /// Queues a report of the pointer with no button held. It asks nothing of
    /// the program, so unlike all else that is queued it ends no jump: the
    /// pointer comes back over the pane from the card that began it.
    pub(crate) fn write_hover(&self, session_id: Uuid, report: &str) {
        if let Some(pane) = self.live.get(&session_id) {
            let report = PaneInput::Typed(Typed::Keys(report.as_bytes().to_vec()));
            let _ = pane.input.send(report);
        }
    }

    /// Queues what a person typed, and shows the line it goes to: a pane
    /// scrolled back would take the text out of sight.
    pub(crate) fn type_bytes(&mut self, session_id: Uuid, bytes: &[u8]) -> bool {
        self.with_engine(session_id, TerminalEngine::scroll_to_bottom);
        self.write_bytes(session_id, bytes)
    }

    /// Queues what one frame typed and pasted, in that order.
    /// `false` when there is no pane to take it.
    pub(crate) fn type_all(&mut self, session_id: Uuid, typed: Vec<Typed>) -> bool {
        if !typed.is_empty() {
            self.with_engine(session_id, TerminalEngine::scroll_to_bottom);
        }
        typed
            .into_iter()
            .all(|typed| self.queue_input(session_id, PaneInput::Typed(typed)))
    }

    /// Pastes the clipboard at this place in what is being typed.
    pub(crate) fn paste_clipboard(&mut self, session_id: Uuid) {
        self.with_engine(session_id, TerminalEngine::scroll_to_bottom);
        self.queue_input(session_id, PaneInput::Clipboard);
    }

    /// Pastes `text` at this place in what is being typed. `false` when there is
    /// no pane to take it.
    pub(crate) fn paste_text(&mut self, session_id: Uuid, text: &str) -> bool {
        self.type_all(session_id, vec![Typed::Paste(text.to_owned())])
    }

    fn queue_input(&self, session_id: Uuid, input: PaneInput) -> bool {
        self.live.get(&session_id).is_some_and(|pane| {
            pane.link.jumps.fetch_add(1, Ordering::AcqRel);
            pane.input.send(input).is_ok()
        })
    }

    /// Has the pane's program show what `jump` leads to, on a thread of its own:
    /// each step waits for the program to draw. `false` when there is no pane.
    pub(crate) fn jump(&mut self, session_id: Uuid, jump: PromptJump) -> bool {
        self.with_engine(session_id, TerminalEngine::scroll_to_bottom);
        let Some(pane) = self.live.get(&session_id) else {
            return false;
        };
        let (link, input) = (Arc::clone(&pane.link), pane.input.clone());
        let mine = link.jumps.fetch_add(1, Ordering::AcqRel) + 1;
        let repaint = Arc::clone(&self.repaint);
        thread::spawn(move || {
            if run_jump(&link, &input, jump, mine) {
                link.jump_lost.store(true, Ordering::Release);
                repaint.request();
            }
        });
        true
    }

    /// Whether a jump failed to find its prompt since this was last asked.
    pub(crate) fn take_lost_jump(&self) -> bool {
        let mut links = self.live.values().map(|pane| &pane.link);
        links.any(|link| link.jump_lost.swap(false, Ordering::AcqRel))
    }

    pub(crate) fn resize(&mut self, session_id: Uuid, size: (u16, u16)) -> bool {
        let size = (size.0.max(2), size.1.max(1));
        let Some(pane) = self.live.get_mut(&session_id) else {
            return false;
        };
        if pane.size == size {
            return true;
        }
        pane.size = size;
        pane.link.engine().resize(size.0, size.1);
        pane.pty.resize(size.0, size.1).is_ok()
    }

    pub(crate) fn with_engine<R>(
        &mut self,
        session_id: Uuid,
        f: impl FnOnce(&mut TerminalEngine) -> R,
    ) -> Option<R> {
        if let Some(pane) = self.live.get(&session_id) {
            return Some(f(&mut pane.link.engine()));
        }
        self.static_panes
            .get_mut(&session_id)
            .map(|pane| f(&mut pane.engine))
    }

    fn read_engine<R>(&self, session_id: Uuid, f: impl FnOnce(&TerminalEngine) -> R) -> Option<R> {
        if let Some(pane) = self.live.get(&session_id) {
            return Some(f(&pane.link.engine()));
        }
        self.static_panes
            .get(&session_id)
            .map(|pane| f(&pane.engine))
    }

    pub(crate) fn content_line_count(&self, session_id: Uuid) -> Option<usize> {
        self.read_engine(session_id, TerminalEngine::content_line_count)
    }

    #[allow(dead_code)]
    pub(crate) fn for_each_plain_line(
        &self,
        session_id: Uuid,
        visit: impl FnMut(&str),
    ) -> Option<()> {
        self.read_engine(session_id, |engine| engine.for_each_plain_line(visit))
    }

    pub(crate) fn plain_lines(&self, session_id: Uuid) -> Option<Vec<String>> {
        self.read_engine(session_id, TerminalEngine::plain_lines)
    }

    pub(crate) fn search_matches(
        &self,
        session_id: Uuid,
        query: &str,
    ) -> Option<Vec<TerminalMatch>> {
        self.read_engine(session_id, |engine| engine.search_matches(query))
    }

    pub(crate) fn plain_text(&self, session_id: Uuid) -> Option<String> {
        self.read_engine(session_id, TerminalEngine::plain_text)
    }

    pub(crate) fn selected_text(&self, session_id: Uuid) -> Option<String> {
        self.read_engine(session_id, TerminalEngine::selected_text)
            .flatten()
    }

    pub(crate) fn live_mode(&self, session_id: Uuid) -> Option<alacritty_terminal::term::TermMode> {
        let pane = self.live.get(&session_id)?;
        let mode = pane.link.engine().mode();
        Some(mode)
    }

    /// The keys the pane's tmux client keeps for itself, each with what has it
    /// passed on.
    pub(crate) fn prefixes(&self, session_id: Uuid) -> &[(Vec<u8>, Vec<u8>)] {
        self.live
            .get(&session_id)
            .map_or(&[], |pane| &pane.link.keys.passed_on)
    }

    /// Returns the last known inner tmux alternate-screen/mouse state and
    /// schedules a non-blocking refresh when older than 250ms.
    pub(crate) fn probe_inner_mouse(&self, session_id: Uuid) -> TerminalMouse {
        let Some(pane) = self.live.get(&session_id) else {
            return TerminalMouse::default();
        };
        let mut readings = pane.link.readings();
        let stale = readings
            .mouse_at
            .is_none_or(|at| at.elapsed() >= PTY_MOUSE_PROBE_INTERVAL);
        if stale && !readings.asking_mouse {
            readings.asking_mouse = true;
            let link = Arc::clone(&pane.link);
            thread::spawn(move || {
                let answer = ask_pane(&link.tmux_name, 0);
                let mut readings = link.readings();
                readings.asking_mouse = false;
                readings.mouse_at = Some(Instant::now());
                if let Some((state, _)) = answer {
                    readings.mouse = state.mouse;
                }
            });
        }
        readings.mouse
    }

    /// Whether the program in the pane had asked for the mouse when the pane was
    /// last read, which every output of it leads to. The modes tmux sets on its
    /// client do not tell: with its `mouse on` it asks for clicks and drags over
    /// any program.
    pub(crate) fn program_tracks_mouse(&self, session_id: Uuid) -> bool {
        self.live
            .get(&session_id)
            .is_some_and(|pane| pane.link.readings().mouse.tracking)
    }

    pub(crate) fn output_epoch(&self, session_id: Uuid) -> u64 {
        self.live
            .get(&session_id)
            .map_or(0, |pane| pane.link.output_epoch.load(Ordering::Acquire))
    }

    pub(crate) fn history_sync_epoch(&self, session_id: Uuid) -> PtyEpoch {
        let Some(pane) = self.live.get(&session_id) else {
            return PtyEpoch::default();
        };
        let output_epoch = pane.link.output_epoch.load(Ordering::Acquire);
        let readings = pane.link.readings();
        PtyEpoch {
            output_epoch,
            history_sync_seq: readings.history_sync_seq,
            history_syncing: readings.asking_history,
        }
    }

    /// Synchronizes `tmux`'s own scrollback history (`#{history_size}`) into the
    /// live `TerminalEngine` whenever new PTY output arrives or on demand.
    pub(crate) fn maybe_sync_history(&self, session_id: Uuid, force: bool) {
        let Some(pane) = self.live.get(&session_id) else {
            return;
        };
        let epoch = pane.link.output_epoch.load(Ordering::Acquire);
        {
            let mut readings = pane.link.readings();
            if !force {
                if readings.history_epoch == epoch {
                    return;
                }
                let wait = readings.history_at.map_or(Duration::ZERO, |at| {
                    PTY_HISTORY_SYNC_INTERVAL.saturating_sub(at.elapsed())
                });
                if readings.asking_history || !wait.is_zero() {
                    // This may be the last frame the output asks for, and what
                    // came with it still has to be read.
                    if let Some(window) = self.repaint.window() {
                        window.request_repaint_after(wait.max(PTY_REPAINT_COALESCE));
                    }
                    return;
                }
            } else if readings.asking_history {
                return;
            }
            readings.asking_history = true;
        }
        let link = Arc::clone(&pane.link);
        let repaint = Arc::clone(&self.repaint);
        thread::spawn(move || {
            let synced = sync_history(&link);
            {
                let mut readings = link.readings();
                readings.asking_history = false;
                readings.history_at = Some(Instant::now());
                readings.history_sync_seq = readings.history_sync_seq.saturating_add(1);
                if let Some((state, _)) = synced {
                    readings.history_epoch = epoch;
                    readings.mouse = state.mouse;
                    readings.mouse_at = readings.history_at;
                }
            }
            if force || synced.is_some_and(|(_, moved)| moved) {
                repaint.request();
            }
        });
    }
}
