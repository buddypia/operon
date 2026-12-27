//! Single-instance launch handoff: when a second Operon starts while one is
//! already running (for example because macOS opened another copy of
//! `local.operon` for a notification click), the second launch forwards its
//! click over a Unix socket beside the lock file, activates the running PID,
//! and exits without showing an error dialog.

use crate::prelude::*;
use crate::sys;
use std::io::{Seek, SeekFrom};
use std::os::unix::net::{UnixListener, UnixStream};

pub(crate) const INSTANCE_SOCKET_NAME: &str = ".operon-instance.sock";

/// What a second launch asks the running instance to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Handoff {
    Show,
    Open(Uuid),
}

impl Handoff {
    fn encode(self) -> String {
        match self {
            Self::Show => "show\n".to_owned(),
            Self::Open(session) => format!("open {session}\n"),
        }
    }

    pub(crate) fn parse(line: &str) -> Option<Self> {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed == "show" {
            return Some(Self::Show);
        }
        let id = trimmed.strip_prefix("open ")?;
        Uuid::parse_str(id).ok().map(Self::Open)
    }
}

pub(crate) fn instance_socket_file(lock_file: &Path) -> PathBuf {
    lock_file.with_file_name(INSTANCE_SOCKET_NAME)
}

/// Writes the holder's PID into the already-locked primary instance lock file.
/// Best effort: a running instance that fails to record its PID simply falls
/// back to the existing dialog on a second launch.
pub(crate) fn record_instance_holder(file: &mut fs::File) {
    let _ = file.set_len(0);
    let _ = file.seek(SeekFrom::Start(0));
    let _ = writeln!(file, "{}", std::process::id());
    let _ = file.flush();
}

/// Reads a positive PID from the instance lock file.
pub(crate) fn instance_holder(lock_file: &Path) -> Option<i32> {
    fs::read_to_string(lock_file)
        .ok()?
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|pid| *pid > 0)
}

/// Listening socket owned for the lifetime of the running app. Dropping it
/// stops the accept thread and removes the socket file.
pub(crate) struct InstanceListener {
    socket: PathBuf,
    stopping: Arc<AtomicBool>,
}

impl InstanceListener {
    pub(crate) fn bind(
        socket: &Path,
        repaint: Option<egui::Context>,
    ) -> Result<(Self, Receiver<Handoff>)> {
        // macOS gives `sockaddr_un` a 104-byte `sun_path`, one byte of which is
        // the terminator.
        if socket.as_os_str().len() > 103 {
            return Err(anyhow!(tf!(
                "ソケットのパスが長すぎます: {p0}",
                p0 = socket.display()
            )));
        }
        // A socket left behind by a process that is gone would refuse the bind.
        let _ = fs::remove_file(socket);
        let listener = UnixListener::bind(socket)?;
        fs::set_permissions(socket, fs::Permissions::from_mode(0o600))?;
        let (sender, receiver) = mpsc::channel();
        let stopping = Arc::new(AtomicBool::new(false));
        let thread_stopping = Arc::clone(&stopping);
        thread::spawn(move || {
            for stream in listener.incoming() {
                if thread_stopping.load(Ordering::Acquire) {
                    break;
                }
                let Ok(mut stream) = stream else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                let mut line = String::new();
                let read = { BufReader::new(&stream).take(128).read_line(&mut line) };
                let reply = match read.ok().and_then(|_| Handoff::parse(&line)) {
                    Some(handoff) => {
                        if sender.send(handoff).is_err() {
                            break;
                        }
                        if let Some(repaint) = &repaint {
                            repaint.request_repaint();
                        }
                        b"ok\n".as_slice()
                    }
                    None => b"error\n".as_slice(),
                };
                let _ = stream.write_all(reply);
                let _ = stream.flush();
            }
        });
        Ok((
            Self {
                socket: socket.to_path_buf(),
                stopping,
            },
            receiver,
        ))
    }
}

impl Drop for InstanceListener {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        // Unblock the accept so the thread can see the flag and end.
        let _ = UnixStream::connect(&self.socket);
        let _ = fs::remove_file(&self.socket);
    }
}

pub(crate) fn send_handoff(socket: &Path, handoff: Handoff) -> Result<()> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(handoff.encode().as_bytes())?;
    stream.flush()?;
    let mut reply = String::new();
    BufReader::new(&stream).take(16).read_line(&mut reply)?;
    if reply.trim() == "ok" {
        Ok(())
    } else {
        Err(anyhow!("unexpected handoff reply: {}", reply.trim()))
    }
}

/// Forwards a second launch to the process holding `lock_file`. Returns `true`
/// when the running instance accepted the handoff and this process can exit.
pub(crate) fn hand_off_to_running_instance(lock_file: &Path) -> bool {
    let Some(pid) = instance_holder(lock_file) else {
        return false;
    };
    let click = sys::launch_notification_click(Duration::from_millis(1500));
    let handoff = click.map_or(Handoff::Show, Handoff::Open);
    if send_handoff(&instance_socket_file(lock_file), handoff).is_err() {
        return false;
    }
    let _ = sys::activate_process(pid);
    true
}
