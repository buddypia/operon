use crate::*;
use std::sync::{Condvar, Mutex};

#[derive(Debug)]
pub(crate) struct LimitedCommandOutput {
    pub(crate) output: Output,
    pub(crate) stdout_truncated: bool,
    pub(crate) stderr_truncated: bool,
}

pub(crate) fn run_command_with_output_limit(
    command: &mut Command,
    timeout: Duration,
    stdout_limit: usize,
    stderr_limit: usize,
) -> Result<LimitedCommandOutput> {
    run_command_cancellable(
        command,
        timeout,
        stdout_limit,
        stderr_limit,
        &AtomicBool::new(false),
    )
}

/// Like `run_command_with_output_limit`, but keeps the trailing `stdout_tail_limit`
/// bytes of stdout instead of stopping early at the head limit. Useful for large
/// failure logs whose diagnostic summary sits at the end.
pub(crate) fn run_command_with_tail_output_limit(
    command: &mut Command,
    timeout: Duration,
    stdout_tail_limit: usize,
    stderr_limit: usize,
) -> Result<LimitedCommandOutput> {
    run_command_cancellable_inner(
        command,
        timeout,
        stdout_tail_limit,
        stderr_limit,
        true,
        &AtomicBool::new(false),
    )
}

/// The error a cancelled child is reported with, so a caller can tell a
/// person's 「中止」 from a failure (`error.downcast_ref::<CommandCancelled>()`).
#[derive(Debug)]
pub(crate) struct CommandCancelled;

impl std::fmt::Display for CommandCancelled {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(tr("中止しました"))
    }
}

impl std::error::Error for CommandCancelled {}

/// `fresh`, a command nothing has been set on yet, naming its program by the
/// absolute path the runtime `PATH` finds it at (change 381).
///
/// `std` starts a child with `posix_spawn` only while it can leave the lookup
/// to the caller: a child given a `PATH` of its own and a bare program name is
/// started with `fork`, and for as long as a `fork` takes every other thread's
/// allocator waits. Once `apply_runtime_command_path` has a `PATH` to hand on,
/// that was every tmux and git this crate ran — a fifth of the main thread's
/// time with a handful of sessions open. A program that is not on the path
/// stays as it was and fails as it did.
pub(crate) fn on_command_path(fresh: Command) -> Command {
    match current_command_path_override() {
        Some(path) => on_path(fresh, &path),
        None => fresh,
    }
}

pub(crate) fn on_path(fresh: Command, path: &std::ffi::OsStr) -> Command {
    let program = Path::new(fresh.get_program());
    if program.components().count() != 1 {
        return fresh;
    }
    let Some(program_key) = program.to_str() else {
        return fresh;
    };
    type PathCache = (std::ffi::OsString, HashMap<String, Option<PathBuf>>);
    static PATH_CACHE: std::sync::LazyLock<Mutex<PathCache>> =
        std::sync::LazyLock::new(|| Mutex::new((std::ffi::OsString::new(), HashMap::new())));
    let cached = PATH_CACHE.lock().ok().and_then(|guard| {
        if guard.0 == path {
            guard.1.get(program_key).cloned()
        } else {
            None
        }
    });
    let resolved = if let Some(found) = cached {
        found
    } else {
        let resolved = std::env::split_paths(path)
            .filter(|directory| directory.is_absolute())
            .map(|directory| directory.join(program))
            .find(|candidate| {
                fs::metadata(candidate)
                    .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
            });
        if let Ok(mut guard) = PATH_CACHE.lock() {
            if guard.0 != path {
                guard.0 = path.to_os_string();
                guard.1.clear();
            }
            if guard.1.len() >= 128 {
                guard.1.clear();
            }
            guard.1.insert(program_key.to_owned(), resolved.clone());
        }
        resolved
    };
    resolved.map_or(fresh, Command::new)
}

fn apply_runtime_command_path(command: &mut Command) {
    let caller_set_path = command
        .get_envs()
        .any(|(key, _)| key == std::ffi::OsStr::new("PATH"));
    if !caller_set_path {
        if let Some(path) = current_command_path_override() {
            command.env("PATH", path);
        }
    }
}

/// `run_command_with_output_limit`, plus a flag another thread sets to stop the
/// child: the model download's 「中止」 and app exit (change 157). The poll
/// below never sleeps past 25 ms, so the child is asked to end within that of
/// the flag, and one that will not is killed `STOPPED_GROUP_GRACE` later.
///
/// `timeout` and that grace bound the whole call, not only the child (change 336).
/// A program the child starts inherits its stdout and stderr, and a pipe does
/// not end while any holder keeps it open: waiting for the end of the child's
/// output used to wait for the grandchild too, so a timeout that killed the
/// child could still hang its caller — and a background job's key with it —
/// for as long as the grandchild lived. The child leads a process group of its
/// own, so a stop reaches what it started; and the output is read only until a
/// deadline, so a holder that left the group cannot keep the call either.
pub(crate) fn run_command_cancellable(
    command: &mut Command,
    timeout: Duration,
    stdout_limit: usize,
    stderr_limit: usize,
    cancel: &AtomicBool,
) -> Result<LimitedCommandOutput> {
    run_command_cancellable_inner(command, timeout, stdout_limit, stderr_limit, false, cancel)
}

fn run_command_cancellable_inner(
    command: &mut Command,
    timeout: Duration,
    stdout_limit: usize,
    stderr_limit: usize,
    tail_stdout: bool,
    cancel: &AtomicBool,
) -> Result<LimitedCommandOutput> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    // Every external tool this crate runs arrives here, which makes it the one
    // place a repository pointer inherited from Operon's own environment can be
    // dropped for all of them. See INHERITED_REPOSITORY_POINTERS in
    // src/config.rs for what one did when it was not.
    for pointer in INHERITED_REPOSITORY_POINTERS {
        command.env_remove(pointer);
    }
    apply_runtime_command_path(command);
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[allow(clippy::disallowed_methods)]
    let mut child = command.spawn()?;
    let stdout = child
        .stdout
        .take()
        .context(tr("コマンドの標準出力の取得"))?;
    let stderr = child
        .stderr
        .take()
        .context(tr("コマンドの標準エラー出力の取得"))?;
    let shared = Arc::new(SharedCaptureState::new(
        stdout_limit,
        stderr_limit,
        tail_stdout,
    ));
    let _caller_done = CallerDoneGuard(Arc::clone(&shared));
    forward_stream(stdout, OutputStream::Stdout, Arc::clone(&shared));
    forward_stream(stderr, OutputStream::Stderr, Arc::clone(&shared));
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let mut cancelled = false;
    let mut output_limited = false;
    let mut seen_generation;
    let mut yield_spins = 4_u8;
    let mut wait_step = Duration::from_micros(100);
    let status = loop {
        {
            let guard = shared.lock();
            seen_generation = guard.generation;
            if guard.output.stdout.truncated && !tail_stdout {
                drop(guard);
                output_limited = true;
                break stop_process_group(&mut child)?;
            }
        }
        match child.try_wait()? {
            Some(status) => break status,
            None if cancel.load(Ordering::Acquire) => {
                cancelled = true;
                break stop_process_group(&mut child)?;
            }
            None => {
                let now = Instant::now();
                if now >= deadline {
                    timed_out = true;
                    break stop_process_group(&mut child)?;
                }
                if yield_spins > 0 {
                    yield_spins -= 1;
                    thread::yield_now();
                    continue;
                }
                let mut guard = shared.lock();
                if guard.generation == seen_generation
                    && !(guard.output.stdout.truncated && !tail_stdout)
                {
                    let both_ended = guard.output.stdout.ended && guard.output.stderr.ended;
                    let step = if both_ended {
                        Duration::from_micros(100)
                    } else {
                        wait_step
                    };
                    let wait_for = step.min(deadline - now);
                    let (next_guard, result) = shared
                        .cvar
                        .wait_timeout(guard, wait_for)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    guard = next_guard;
                    if result.timed_out() && !both_ended {
                        wait_step = (wait_step * 2).min(Duration::from_millis(25));
                    }
                }
                if guard.output.stdout.truncated && !tail_stdout {
                    drop(guard);
                    output_limited = true;
                    break stop_process_group(&mut child)?;
                }
            }
        }
    };
    // The child is gone; its output ends when the last holder closes it. After
    // a kill that is the group, at once, so a short grace is enough. After an
    // exit it may be a program the child left running, which owes this call
    // nothing: what the child wrote is read until the deadline the caller gave,
    // and whatever still holds the pipe after that is left to it. A cancel
    // ends that wait too.
    let read_until = if cancelled || output_limited || timed_out {
        Instant::now() + KILLED_OUTPUT_GRACE
    } else {
        deadline.max(Instant::now() + KILLED_OUTPUT_GRACE)
    };
    let (stdout, stdout_truncated, stderr, stderr_truncated) = {
        let mut guard = shared.lock();
        while !(guard.output.stdout.ended && guard.output.stderr.ended)
            && !cancel.load(Ordering::Acquire)
        {
            let Some(left) = read_until.checked_duration_since(Instant::now()) else {
                break;
            };
            let (next_guard, _) = shared
                .cvar
                .wait_timeout(guard, left.min(Duration::from_millis(25)))
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard = next_guard;
        }
        let stdout_truncated = guard.output.stdout.truncated;
        let stderr_truncated = guard.output.stderr.truncated;
        (
            guard.output.stdout.take_bytes(),
            stdout_truncated,
            guard.output.stderr.take_bytes(),
            stderr_truncated,
        )
    };
    if cancelled {
        return Err(anyhow::Error::new(CommandCancelled));
    }
    if timed_out {
        return Err(anyhow!(tf!(
            "コマンドが {timeout} でタイムアウトしました",
            timeout = format!("{timeout:?}")
        )));
    }
    Ok(LimitedCommandOutput {
        output: Output {
            status,
            stdout,
            stderr,
        },
        stdout_truncated: output_limited || stdout_truncated,
        stderr_truncated,
    })
}

pub(crate) fn run_command_with_timeout(command: &mut Command, timeout: Duration) -> Result<Output> {
    complete_output(run_command_with_output_limit(
        command,
        timeout,
        COMMAND_OUTPUT_MAX_BYTES,
        COMMAND_ERROR_MAX_BYTES,
    )?)
}

/// What a caller that did not name a limit is given: output past the safety
/// limit is an error rather than a silently shorter answer.
pub(crate) fn complete_output(limited: LimitedCommandOutput) -> Result<Output> {
    if limited.stdout_truncated {
        return Err(anyhow!(tf!(
            "コマンド出力が安全上限の {p0} KiB を超えました",
            p0 = COMMAND_OUTPUT_MAX_BYTES / 1024
        )));
    }
    let mut output = limited.output;
    if limited.stderr_truncated {
        output
            .stderr
            .extend_from_slice(tr("\n… コマンドのエラー出力を切り詰めました").as_bytes());
    }
    Ok(output)
}

/// Runs `command` feeding `input` on stdin with a hard timeout, killing the
/// child if it stalls (used for passing secrets to macOS `security -i` via
/// stdin so they never appear in process arguments).
#[cfg(target_os = "macos")]
pub(crate) fn run_command_with_stdin_timeout(
    command: &mut Command,
    input: &[u8],
    timeout: Duration,
) -> Result<std::process::ExitStatus> {
    use std::io::Write;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for pointer in INHERITED_REPOSITORY_POINTERS {
        command.env_remove(pointer);
    }
    apply_runtime_command_path(command);
    #[allow(clippy::disallowed_methods)]
    let mut child = command.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input)?;
    }
    let deadline = Instant::now() + timeout;
    let mut poll_sleep = Duration::from_millis(1);
    let mut yield_spins = 4_u8;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        match poll_pause(poll_sleep, deadline, &mut yield_spins) {
            Some(next) => poll_sleep = next,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(anyhow!(tf!(
                    "コマンドが {timeout} でタイムアウトしました",
                    timeout = format!("{timeout:?}")
                )));
            }
        }
    }
}

/// Runs `command` with stdin, stdout and stderr on `/dev/null`, killing it at
/// `timeout` (change 327). For a child whose answer travels some other way —
/// a file it writes — and whose own descriptors may be inherited by programs it
/// starts and leaves running, as a person's shell profile can. Nothing here
/// waits on a pipe, so the timeout is a hard bound, and no thread is spawned,
/// so a caller that must stay single-threaded can use it.
pub(crate) fn run_command_silently_with_timeout(
    command: &mut Command,
    timeout: Duration,
) -> Result<std::process::ExitStatus> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for pointer in INHERITED_REPOSITORY_POINTERS {
        command.env_remove(pointer);
    }
    apply_runtime_command_path(command);
    #[allow(clippy::disallowed_methods)]
    let mut child = command.spawn()?;
    let deadline = Instant::now() + timeout;
    let mut poll_sleep = Duration::from_millis(1);
    let mut yield_spins = 4_u8;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        match poll_pause(poll_sleep, deadline, &mut yield_spins) {
            Some(next) => poll_sleep = next,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(anyhow!(tf!(
                    "コマンドが {timeout} でタイムアウトしました",
                    timeout = format!("{timeout:?}")
                )));
            }
        }
    }
}

/// One step of a child's poll: yields briefly first, then sleeps `poll_sleep`
/// (or less if `deadline` is nearer) and returns the next step, doubled up to
/// 25 ms. `None` once the deadline has passed.
fn poll_pause(poll_sleep: Duration, deadline: Instant, yield_spins: &mut u8) -> Option<Duration> {
    let now = Instant::now();
    if now >= deadline {
        return None;
    }
    if *yield_spins > 0 {
        *yield_spins -= 1;
        thread::yield_now();
        return Some(poll_sleep);
    }
    thread::sleep(poll_sleep.min(deadline - now));
    let poll_sleep = (poll_sleep * 2).min(Duration::from_millis(25));
    Some(poll_sleep)
}

/// How long a killed group's output gets to end, and the least an exited
/// child's gets. A kill closes every descriptor the group held at once, so
/// this is scheduling slack, not a wait for anything (change 336).
const KILLED_OUTPUT_GRACE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy)]
enum OutputStream {
    Stdout,
    Stderr,
}

struct SharedCapture {
    output: CapturedOutput,
    generation: u64,
}

struct SharedCaptureState {
    inner: Mutex<SharedCapture>,
    cvar: Condvar,
    caller_done: AtomicBool,
}

impl SharedCaptureState {
    fn new(stdout_limit: usize, stderr_limit: usize, tail_stdout: bool) -> Self {
        Self {
            inner: Mutex::new(SharedCapture {
                output: CapturedOutput::new(stdout_limit, stderr_limit, tail_stdout),
                generation: 0,
            }),
            cvar: Condvar::new(),
            caller_done: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SharedCapture> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

struct CallerDoneGuard(Arc<SharedCaptureState>);

impl Drop for CallerDoneGuard {
    fn drop(&mut self) {
        self.0.caller_done.store(true, Ordering::Release);
        self.0.cvar.notify_all();
    }
}

/// Reads `reader` on a detached thread and writes directly into `state` up to
/// each stream's limit, waking `run_command_cancellable` via `Condvar` on new
/// output, truncation, or EOF. Past the limit the rest is read and dropped so
/// a child writing without end neither blocks nor fills memory before it is
/// killed. The thread outlives the call only while something else still holds
/// the pipe, and exits at its next read once `caller_done` is set.
fn forward_stream(
    mut reader: impl Read + Send + 'static,
    which: OutputStream,
    state: Arc<SharedCaptureState>,
) {
    thread::spawn(move || {
        let mut buffer = [0_u8; 16 * 1024];
        let mut stop_buffering = false;
        loop {
            if state.caller_done.load(Ordering::Acquire) {
                return;
            }
            let Ok(count) = reader.read(&mut buffer) else {
                break;
            };
            if count == 0 {
                break;
            }
            if state.caller_done.load(Ordering::Acquire) {
                return;
            }
            if !stop_buffering {
                let mut guard = state.lock();
                let stream = guard.output.stream_mut(which);
                stream.push(&buffer[..count]);
                if stream.truncated && !stream.keep_tail {
                    stop_buffering = true;
                }
                guard.generation = guard.generation.wrapping_add(1);
                drop(guard);
                state.cvar.notify_all();
            }
        }
        if !state.caller_done.load(Ordering::Acquire) {
            let mut guard = state.lock();
            guard.output.stream_mut(which).ended = true;
            guard.generation = guard.generation.wrapping_add(1);
            drop(guard);
            state.cvar.notify_all();
        }
    });
}

struct CapturedStream {
    bytes: Vec<u8>,
    ring: VecDeque<u8>,
    limit: usize,
    keep_tail: bool,
    truncated: bool,
    ended: bool,
}

impl CapturedStream {
    fn new(limit: usize, keep_tail: bool) -> Self {
        Self {
            bytes: Vec::new(),
            ring: VecDeque::new(),
            limit,
            keep_tail,
            truncated: false,
            ended: false,
        }
    }

    fn push(&mut self, data: &[u8]) {
        if !self.keep_tail {
            let retained = self.limit.saturating_sub(self.bytes.len()).min(data.len());
            self.bytes.extend_from_slice(&data[..retained]);
            if retained < data.len() {
                self.truncated = true;
            }
            return;
        }
        if self.limit == 0 {
            if !data.is_empty() {
                self.truncated = true;
            }
            return;
        }
        if data.len() >= self.limit {
            self.ring.clear();
            self.ring.extend(&data[data.len() - self.limit..]);
            self.truncated = true;
        } else {
            let excess = (self.ring.len() + data.len()).saturating_sub(self.limit);
            if excess > 0 {
                self.ring.drain(..excess);
                self.truncated = true;
            }
            self.ring.extend(data);
        }
    }

    fn take_bytes(&mut self) -> Vec<u8> {
        if !self.keep_tail {
            return std::mem::take(&mut self.bytes);
        }
        let mut out: Vec<u8> = self.ring.drain(..).collect();
        if self.truncated {
            let mut start = 0usize;
            while start < out.len() && start < 3 && (out[start] & 0b1100_0000) == 0b1000_0000 {
                start += 1;
            }
            if start > 0 {
                out.drain(..start);
            }
        }
        out
    }
}

struct CapturedOutput {
    stdout: CapturedStream,
    stderr: CapturedStream,
}

impl CapturedOutput {
    fn new(stdout_limit: usize, stderr_limit: usize, tail_stdout: bool) -> Self {
        Self {
            stdout: CapturedStream::new(stdout_limit, tail_stdout),
            stderr: CapturedStream::new(stderr_limit, false),
        }
    }

    fn stream_mut(&mut self, which: OutputStream) -> &mut CapturedStream {
        match which {
            OutputStream::Stdout => &mut self.stdout,
            OutputStream::Stderr => &mut self.stderr,
        }
    }
}

/// How long a command being stopped gets to clean up before it is killed. One
/// that ends when asked is gone in milliseconds, so only one that will not is
/// waited for this long (change 435).
const STOPPED_GROUP_GRACE: Duration = Duration::from_secs(5);

/// Asks `child` and every process in its group to end, kills what is left after
/// `STOPPED_GROUP_GRACE`, and reaps `child`.
///
/// Asked first because of git: it removes the lock files it holds when it is
/// asked to end and leaves them when it is killed, and every later git in that
/// repository then fails with 「File exists」 until a person deletes the file
/// (change 435). The wait is for the group and not for `child`: the process
/// holding the lock may be one `child` started, and `child` is gone before it.
fn stop_process_group(
    child: &mut std::process::Child,
) -> std::io::Result<std::process::ExitStatus> {
    use rustix_openpty::rustix::process::{
        kill_process_group, test_kill_process_group, Pid, Signal,
    };

    // The child was spawned with `process_group(0)` and is not reaped yet —
    // `try_wait` has just answered `None`, and only `wait` below reaps it — so
    // its id still names its own group and no other.
    let group = Pid::from_child(child);
    let _ = kill_process_group(group, Signal::TERM);
    let deadline = Instant::now() + STOPPED_GROUP_GRACE;
    let mut poll_sleep = Duration::from_millis(1);
    let mut yield_spins = 4_u8;
    // Whether a process of the group is still running: on macOS the question
    // reaches nobody once the only one left is `child`, ended and not yet reaped.
    while test_kill_process_group(group).is_ok() {
        match poll_pause(poll_sleep, deadline, &mut yield_spins) {
            Some(next) => poll_sleep = next,
            None => break,
        }
    }
    let _ = kill_process_group(group, Signal::KILL);
    let _ = child.kill();
    child.wait()
}

pub(crate) struct StreamingChild {
    child: Option<std::process::Child>,
    stdin: Option<std::process::ChildStdin>,
    stdout: Option<std::process::ChildStdout>,
}

impl StreamingChild {
    pub(crate) fn take_stdout(&mut self) -> Option<std::process::ChildStdout> {
        self.stdout.take()
    }

    pub(crate) fn take_stdin(&mut self) -> Option<std::process::ChildStdin> {
        self.stdin.take()
    }

    pub(crate) fn shutdown(&mut self) {
        let _ = self.stdin.take();
        let Some(mut child) = self.child.take() else {
            return;
        };
        let deadline = Instant::now() + Duration::from_millis(25);
        loop {
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => return,
                Ok(None) => {
                    let now = Instant::now();
                    if now < deadline {
                        let pause = thread::sleep;
                        pause(Duration::from_millis(2).min(deadline - now));
                    } else {
                        let _ = child.kill();
                        let _ = child.wait();
                        return;
                    }
                }
            }
        }
    }
}

impl Drop for StreamingChild {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub(crate) fn spawn_piped_streaming(command: &mut Command) -> Result<StreamingChild> {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for pointer in INHERITED_REPOSITORY_POINTERS {
        command.env_remove(pointer);
    }
    apply_runtime_command_path(command);
    #[allow(clippy::disallowed_methods)]
    let mut child = command.spawn()?;
    let mut streaming = StreamingChild {
        stdin: child.stdin.take(),
        stdout: child.stdout.take(),
        child: Some(child),
    };
    if streaming.stdout.is_none() {
        streaming.shutdown();
        return Err(anyhow!(tr("コマンドの標準出力の取得")));
    }
    Ok(streaming)
}

/// Real PTY-backed child process (`rustix-openpty`) used to attach a terminal
/// pane directly to a `tmux` session with kernel `TIOCSWINSZ` sizing and
/// zero-latency byte streaming (change 359).
pub(crate) struct PtyChild {
    child: Option<std::process::Child>,
    master: Option<std::fs::File>,
}

impl PtyChild {
    /// The PTY master as a descriptor of its own: one for the thread that reads
    /// the client's output, one for the thread that writes its input.
    pub(crate) fn clone_master(&self) -> Result<std::fs::File> {
        let master = self
            .master
            .as_ref()
            .ok_or_else(|| anyhow!("PTY master already closed"))?;
        master.try_clone().context("failed to clone PTY master fd")
    }

    /// Updates the kernel PTY window size (`TIOCSWINSZ`).
    pub(crate) fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let master = self
            .master
            .as_ref()
            .ok_or_else(|| anyhow!("PTY master already closed"))?;
        let ws = rustix_openpty::rustix::termios::Winsize {
            ws_row: rows.max(1),
            ws_col: cols.max(1),
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        rustix_openpty::rustix::termios::tcsetwinsize(master, ws).map_err(anyhow::Error::from)
    }

    /// Ends the attached client and reaps it. The session goes on: a tmux
    /// client is only a view of one. The client is killed rather than hung up
    /// on, because the reading and writing threads hold the same master and
    /// closing this descriptor hangs up nothing (change 381: every detach used
    /// to wait 50 ms for a hang-up that could not come, on the UI thread).
    pub(crate) fn shutdown(&mut self) {
        let _ = self.master.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// How much of what was written to a PTY master is still waiting to be read on
/// the other side. Nothing waits where there is no other side any more.
pub(crate) fn unread_input(master: &std::fs::File) -> usize {
    rustix_openpty::rustix::io::ioctl_fionread(master).unwrap_or(0) as usize
}

impl Drop for PtyChild {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Allocates a macOS PTY with `(cols, rows)` and spawns `command` as the
/// session leader of the slave side.
pub(crate) fn spawn_pty_streaming(command: &mut Command, cols: u16, rows: u16) -> Result<PtyChild> {
    use rustix_openpty::rustix::termios::{self, InputModes, OptionalActions, Winsize};
    use std::os::unix::process::CommandExt;

    let ws = Winsize {
        ws_row: rows.max(1),
        ws_col: cols.max(1),
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let pty = rustix_openpty::openpty(None, Some(&ws)).context("openpty failed")?;
    if let Ok(mut attrs) = termios::tcgetattr(&pty.controller) {
        attrs.input_modes.set(InputModes::IUTF8, true);
        let _ = termios::tcsetattr(&pty.controller, OptionalActions::Now, &attrs);
    }

    for pointer in INHERITED_REPOSITORY_POINTERS {
        command.env_remove(pointer);
    }
    apply_runtime_command_path(command);
    let has_term = command
        .get_envs()
        .any(|(key, _)| key == std::ffi::OsStr::new("TERM"));
    if !has_term {
        command.env("TERM", "xterm-256color");
    }
    let has_colorterm = command
        .get_envs()
        .any(|(key, _)| key == std::ffi::OsStr::new("COLORTERM"));
    if !has_colorterm {
        command.env("COLORTERM", "truecolor");
    }

    let stdin_fd = pty
        .user
        .try_clone()
        .context("failed to clone PTY slave for stdin")?;
    let stderr_fd = pty
        .user
        .try_clone()
        .context("failed to clone PTY slave for stderr")?;
    command.stdin(stdin_fd).stderr(stderr_fd).stdout(pty.user);

    // SAFETY: `pre_exec` runs in the forked child after stdin/stdout/stderr are
    // redirected to the PTY slave and before `exec`, invoking only
    // async-signal-safe syscalls (`setsid`, `ioctl(0, TIOCSCTTY, 0)`).
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::ioctl(0, libc::TIOCSCTTY as libc::c_ulong, 0) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }

    #[allow(clippy::disallowed_methods)]
    let child = command.spawn()?;

    Ok(PtyChild {
        child: Some(child),
        master: Some(std::fs::File::from(pty.controller)),
    })
}
