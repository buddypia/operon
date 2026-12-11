use crate::*;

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

/// `run_command_with_output_limit`, plus a flag another thread sets to kill the
/// child: the model download's 「中止」 and app exit (change 157). The poll
/// below never sleeps past 25 ms, so the child dies within that of the flag.
///
/// `timeout` is a bound on the whole call, not only on the child (change 336).
/// A program the child starts inherits its stdout and stderr, and a pipe does
/// not end while any holder keeps it open: waiting for the end of the child's
/// output used to wait for the grandchild too, so a timeout that killed the
/// child could still hang its caller — and a background job's key with it —
/// for as long as the grandchild lived. The child leads a process group of its
/// own, so a kill reaches what it started; and the output is read only until a
/// deadline, so a holder that left the group cannot keep the call either.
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

pub(crate) fn run_command_cancellable(
    command: &mut Command,
    timeout: Duration,
    stdout_limit: usize,
    stderr_limit: usize,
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
    let (sender, chunks) = mpsc::channel();
    forward_stream(stdout, OutputStream::Stdout, stdout_limit, sender.clone());
    forward_stream(stderr, OutputStream::Stderr, stderr_limit, sender);
    let mut captured = CapturedOutput::new(stdout_limit, stderr_limit);
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let mut cancelled = false;
    let mut output_limited = false;
    let mut poll_sleep = Duration::from_millis(1);
    let status = loop {
        captured.take_ready(&chunks);
        match child.try_wait()? {
            Some(status) => break status,
            None if cancel.load(Ordering::Acquire) => {
                cancelled = true;
                break kill_process_group(&mut child)?;
            }
            None if captured.stdout.truncated => {
                output_limited = true;
                break kill_process_group(&mut child)?;
            }
            None => match poll_pause(poll_sleep, deadline) {
                Some(next) => poll_sleep = next,
                None => {
                    timed_out = true;
                    break kill_process_group(&mut child)?;
                }
            },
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
    captured.take_until(&chunks, read_until, cancel);
    let CapturedOutput { stdout, stderr } = captured;
    let (stdout, stdout_truncated) = (stdout.bytes, stdout.truncated);
    let (stderr, stderr_truncated) = (stderr.bytes, stderr.truncated);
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
    let limited = run_command_with_output_limit(
        command,
        timeout,
        COMMAND_OUTPUT_MAX_BYTES,
        COMMAND_ERROR_MAX_BYTES,
    )?;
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
            .extend_from_slice(tr("\n... コマンドのエラー出力を切り詰めました").as_bytes());
    }
    Ok(output)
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
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        match poll_pause(poll_sleep, deadline) {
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

/// One step of a child's poll: sleeps `poll_sleep`, or less if `deadline` is
/// nearer, and returns the next step, doubled up to 25 ms. `None` once the
/// deadline has passed. The one sleep every poll here takes, so a fast command
/// is never held to a floor (change 201, lesson 064).
fn poll_pause(poll_sleep: Duration, deadline: Instant) -> Option<Duration> {
    let now = Instant::now();
    if now >= deadline {
        return None;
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

/// One read from a child's stream, or `None` at its end.
type OutputChunk = (OutputStream, Option<Vec<u8>>);

/// Reads `reader` on a thread of its own and hands what it reads to `sender`:
/// everything up to `limit` and the read that crosses it, so the receiver can
/// see the limit was passed, and nothing after — the rest is read and dropped,
/// so a child writing without end neither blocks nor fills memory before it is
/// killed. The thread outlives the call only while something else still holds
/// the pipe, and stops at its next read once nobody is listening.
fn forward_stream(
    mut reader: impl Read + Send + 'static,
    which: OutputStream,
    limit: usize,
    sender: Sender<OutputChunk>,
) {
    thread::spawn(move || {
        let mut buffer = [0_u8; 16 * 1024];
        let mut forwarded = 0_usize;
        while let Ok(count) = reader.read(&mut buffer) {
            if count == 0 {
                break;
            }
            let chunk = (forwarded <= limit).then(|| buffer[..count].to_vec());
            forwarded = forwarded.saturating_add(count);
            if chunk.is_some() && sender.send((which, chunk)).is_err() {
                return;
            }
        }
        let _ = sender.send((which, None));
    });
}

struct CapturedStream {
    bytes: Vec<u8>,
    limit: usize,
    truncated: bool,
    ended: bool,
}

impl CapturedStream {
    fn new(limit: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(limit.min(64 * 1024)),
            limit,
            truncated: false,
            ended: false,
        }
    }

    fn take(&mut self, chunk: Option<Vec<u8>>) {
        let Some(chunk) = chunk else {
            self.ended = true;
            return;
        };
        let retained = self.limit.saturating_sub(self.bytes.len()).min(chunk.len());
        self.bytes.extend_from_slice(&chunk[..retained]);
        if retained < chunk.len() {
            self.truncated = true;
        }
    }
}

struct CapturedOutput {
    stdout: CapturedStream,
    stderr: CapturedStream,
}

impl CapturedOutput {
    fn new(stdout_limit: usize, stderr_limit: usize) -> Self {
        Self {
            stdout: CapturedStream::new(stdout_limit),
            stderr: CapturedStream::new(stderr_limit),
        }
    }

    fn take(&mut self, (which, chunk): OutputChunk) {
        match which {
            OutputStream::Stdout => self.stdout.take(chunk),
            OutputStream::Stderr => self.stderr.take(chunk),
        }
    }

    /// Everything already read, without waiting.
    fn take_ready(&mut self, chunks: &Receiver<OutputChunk>) {
        while let Ok(chunk) = chunks.try_recv() {
            self.take(chunk);
        }
    }

    /// Both streams to their end, or as much as arrives before `until` or
    /// `cancel`, which is looked at as often as the poll looks at it.
    fn take_until(&mut self, chunks: &Receiver<OutputChunk>, until: Instant, cancel: &AtomicBool) {
        while !(self.stdout.ended && self.stderr.ended) && !cancel.load(Ordering::Acquire) {
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                return;
            };
            match chunks.recv_timeout(left.min(Duration::from_millis(25))) {
                Ok(chunk) => self.take(chunk),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

/// Kills `child` and every process still in its group, then reaps it.
fn kill_process_group(
    child: &mut std::process::Child,
) -> std::io::Result<std::process::ExitStatus> {
    if let Ok(group) = libc::pid_t::try_from(child.id()) {
        // SAFETY: killpg takes two integers and touches no memory. `group` is
        // the id of a child spawned with `process_group(0)` and not yet reaped
        // — `try_wait` has just answered `None`, and only `wait` below reaps
        // it — so the id still names that child's group and no other.
        unsafe {
            libc::killpg(group, libc::SIGKILL);
        }
    }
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
