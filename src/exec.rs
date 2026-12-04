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
    let stdout_limit_hit = Arc::new(AtomicBool::new(false));
    let stderr_limit_hit = Arc::new(AtomicBool::new(false));
    let stdout_signal = Arc::clone(&stdout_limit_hit);
    let stderr_signal = Arc::clone(&stderr_limit_hit);
    let stdout_reader =
        thread::spawn(move || read_stream_limited(stdout, stdout_limit, stdout_signal));
    let stderr_reader =
        thread::spawn(move || read_stream_limited(stderr, stderr_limit, stderr_signal));
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let mut cancelled = false;
    let mut output_limited = false;
    let mut poll_sleep = Duration::from_millis(1);
    let status = loop {
        match child.try_wait()? {
            Some(status) => break status,
            None if cancel.load(Ordering::Acquire) => {
                cancelled = true;
                let _ = child.kill();
                break child.wait()?;
            }
            None if stdout_limit_hit.load(Ordering::Acquire) => {
                output_limited = true;
                let _ = child.kill();
                break child.wait()?;
            }
            None => match poll_pause(poll_sleep, deadline) {
                Some(next) => poll_sleep = next,
                None => {
                    timed_out = true;
                    let _ = child.kill();
                    break child.wait()?;
                }
            },
        }
    };
    let (stdout, stdout_truncated) = stdout_reader.join().unwrap_or_default();
    let (stderr, stderr_truncated) = stderr_reader.join().unwrap_or_default();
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

pub(crate) fn read_stream_limited(
    mut reader: impl Read,
    limit: usize,
    limit_hit: Arc<AtomicBool>,
) -> (Vec<u8>, bool) {
    let mut bytes = Vec::with_capacity(limit.min(64 * 1024));
    let mut buffer = [0_u8; 16 * 1024];
    let mut truncated = false;
    while let Ok(count) = reader.read(&mut buffer) {
        if count == 0 {
            break;
        }
        let remaining = limit.saturating_sub(bytes.len());
        let retained = remaining.min(count);
        bytes.extend_from_slice(&buffer[..retained]);
        if retained < count {
            truncated = true;
            limit_hit.store(true, Ordering::Release);
        }
    }
    (bytes, truncated)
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
