use crate::*;
use std::sync::Mutex;

const PTY_READ_BUF_BYTES: usize = 16 * 1024;
const PTY_ATTACH_COOLDOWN: Duration = Duration::from_millis(1500);
const PTY_REPAINT_COALESCE: Duration = Duration::from_millis(8);
const PTY_MOUSE_PROBE_INTERVAL: Duration = Duration::from_millis(250);

struct LivePtyPane {
    tmux_name: String,
    size: (u16, u16),
    engine: Arc<Mutex<TerminalEngine>>,
    pty: Arc<Mutex<PtyChild>>,
    exited: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    reader_join: Option<thread::JoinHandle<()>>,
}

impl LivePtyPane {
    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Ok(mut pty) = self.pty.lock() {
            pty.shutdown();
        }
        if let Some(join) = self.reader_join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for LivePtyPane {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct ReadyAttachResult {
    session_id: Uuid,
    tmux_name: String,
    result: Result<LivePtyPane>,
}

#[derive(Default)]
struct MouseProbeEntry {
    mouse: TerminalMouse,
    probed_at: Option<Instant>,
    in_flight: bool,
}

struct StaticTerminalPane {
    fingerprint: u64,
    size: (u16, u16),
    engine: TerminalEngine,
}

/// Manages real PTY (`openpty` + `tmux attach-session`) streams for visible
/// Active terminal panes and cached static VT engines for finished panes (change 359).
pub(crate) struct PtyTerminalManager {
    live: HashMap<Uuid, LivePtyPane>,
    static_panes: HashMap<Uuid, StaticTerminalPane>,
    pending_attaches: HashSet<Uuid>,
    desired_visible: HashMap<Uuid, (String, (u16, u16))>,
    attach_cooldowns: HashMap<(Uuid, String), Instant>,
    ready_tx: Sender<ReadyAttachResult>,
    ready_rx: Receiver<ReadyAttachResult>,
    mouse_probes: Arc<Mutex<HashMap<Uuid, MouseProbeEntry>>>,
    repaint: Arc<Mutex<Option<egui::Context>>>,
    pending_clipboard: Arc<Mutex<Option<String>>>,
}

impl Default for PtyTerminalManager {
    fn default() -> Self {
        let (ready_tx, ready_rx) = mpsc::channel();
        Self {
            live: HashMap::new(),
            static_panes: HashMap::new(),
            pending_attaches: HashSet::new(),
            desired_visible: HashMap::new(),
            attach_cooldowns: HashMap::new(),
            ready_tx,
            ready_rx,
            mouse_probes: Arc::new(Mutex::new(HashMap::new())),
            repaint: Arc::new(Mutex::new(None)),
            pending_clipboard: Arc::new(Mutex::new(None)),
        }
    }
}

impl Drop for PtyTerminalManager {
    fn drop(&mut self) {
        self.shutdown_all();
    }
}

fn prepare_tmux_and_capture_history(tmux_name: &str) -> String {
    for args in [
        ["set-option", "-t", tmux_name, "status", "off"],
        ["set-option", "-t", tmux_name, "window-size", "latest"],
    ] {
        let mut cmd = tmux_command();
        cmd.args(args);
        let _ = run_command_with_timeout(&mut cmd, Duration::from_secs(2));
    }
    let scrollback = format!("-{TERMINAL_SCROLLBACK_LINES}");
    let mut capture = tmux_command();
    capture.args([
        "capture-pane",
        "-p",
        "-e",
        "-S",
        scrollback.as_str(),
        "-E",
        "-1",
        "-t",
        tmux_name,
    ]);
    match run_command_with_output_limit(
        &mut capture,
        Duration::from_secs(3),
        8 * 1024 * 1024,
        64 * 1024,
    ) {
        Ok(out) if out.output.status.success() => {
            String::from_utf8_lossy(&out.output.stdout).into_owned()
        }
        _ => String::new(),
    }
}

fn spawn_live_pane(
    tmux_name: &str,
    size: (u16, u16),
    repaint: Arc<Mutex<Option<egui::Context>>>,
    pending_clipboard: Arc<Mutex<Option<String>>>,
) -> Result<LivePtyPane> {
    let cols = size.0.max(2);
    let rows = size.1.max(1);
    let history = prepare_tmux_and_capture_history(tmux_name);

    let mut engine = TerminalEngine::new(cols, rows, TERMINAL_SCROLLBACK_LINES, true);
    if !history.is_empty() {
        engine.seed_scrollback(&history);
    }

    let mut cmd = tmux_command();
    cmd.args(["attach-session", "-t", tmux_name]);
    let pty = spawn_pty_streaming(&mut cmd, cols, rows)?;
    let mut reader = pty.clone_reader()?;

    let engine = Arc::new(Mutex::new(engine));
    let pty = Arc::new(Mutex::new(pty));
    let exited = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));

    let reader_engine = Arc::clone(&engine);
    let reader_pty = Arc::clone(&pty);
    let reader_exited = Arc::clone(&exited);
    let reader_stop = Arc::clone(&stop);
    let reader_repaint = Arc::clone(&repaint);
    let reader_clipboard = Arc::clone(&pending_clipboard);

    let reader_join = thread::spawn(move || {
        let mut buf = [0u8; PTY_READ_BUF_BYTES];
        let mut last_repaint_at: Option<Instant> = None;
        loop {
            if reader_stop.load(Ordering::Acquire) {
                break;
            }
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let effects = {
                        let mut guard = reader_engine
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        guard.feed(&buf[..n]);
                        guard.take_effects_or_empty()
                    };
                    for effect in effects {
                        match effect {
                            TermSideEffect::PtyWrite(reply) => {
                                if let Ok(mut pty_guard) = reader_pty.lock() {
                                    let _ = pty_guard.write_all(reply.as_bytes());
                                }
                            }
                            TermSideEffect::ClipboardStore(text) => {
                                if let Ok(mut clip_guard) = reader_clipboard.lock() {
                                    *clip_guard = Some(text);
                                }
                            }
                        }
                    }
                    if let Ok(guard) = reader_repaint.lock() {
                        if let Some(ctx) = guard.as_ref() {
                            let now = Instant::now();
                            let elapsed = last_repaint_at.map_or(PTY_REPAINT_COALESCE, |prev| {
                                now.saturating_duration_since(prev)
                            });
                            if elapsed >= PTY_REPAINT_COALESCE {
                                last_repaint_at = Some(now);
                                ctx.request_repaint();
                            } else {
                                ctx.request_repaint_after(PTY_REPAINT_COALESCE - elapsed);
                            }
                        }
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        reader_exited.store(true, Ordering::Release);
        if !reader_stop.load(Ordering::Acquire) {
            if let Ok(guard) = reader_repaint.lock() {
                if let Some(ctx) = guard.as_ref() {
                    ctx.request_repaint();
                }
            }
        }
    });

    Ok(LivePtyPane {
        tmux_name: tmux_name.to_owned(),
        size: (cols, rows),
        engine,
        pty,
        exited,
        stop,
        reader_join: Some(reader_join),
    })
}

trait TerminalEngineEffectsExt {
    fn take_effects_or_empty(&self) -> Vec<TermSideEffect>;
}

impl TerminalEngineEffectsExt for TerminalEngine {
    fn take_effects_or_empty(&self) -> Vec<TermSideEffect> {
        self.take_side_effects()
    }
}

impl PtyTerminalManager {
    pub(crate) fn set_repaint_ctx(&self, ctx: egui::Context) {
        if let Ok(mut guard) = self.repaint.lock() {
            *guard = Some(ctx);
        }
    }

    pub(crate) fn has_live(&self, session_id: Uuid) -> bool {
        self.live
            .get(&session_id)
            .is_some_and(|pane| !pane.exited.load(Ordering::Acquire))
    }

    pub(crate) fn is_managing(&self, session_id: Uuid) -> bool {
        self.has_live(session_id) || self.pending_attaches.contains(&session_id)
    }

    pub(crate) fn drain_ready(&mut self) {
        let mut exited_ids = Vec::new();
        for (&id, pane) in &self.live {
            if pane.exited.load(Ordering::Acquire) {
                exited_ids.push(id);
            }
        }
        for id in exited_ids {
            if let Some(mut pane) = self.live.remove(&id) {
                self.attach_cooldowns
                    .insert((id, pane.tmux_name.clone()), Instant::now());
                pane.shutdown();
            }
        }

        while let Ok(msg) = self.ready_rx.try_recv() {
            self.pending_attaches.remove(&msg.session_id);
            match msg.result {
                Ok(mut pane) => {
                    let still_wanted = self
                        .desired_visible
                        .get(&msg.session_id)
                        .filter(|(name, _)| *name == msg.tmux_name)
                        .map(|(_, size)| *size);
                    if let Some(desired_size) = still_wanted {
                        self.attach_cooldowns
                            .remove(&(msg.session_id, msg.tmux_name.clone()));
                        if let Some(mut old) = self.live.insert(msg.session_id, pane) {
                            old.shutdown();
                        }
                        if desired_size != (0, 0) {
                            let _ = self.resize(msg.session_id, desired_size);
                        }
                    } else {
                        pane.shutdown();
                    }
                }
                Err(_) => {
                    self.attach_cooldowns
                        .insert((msg.session_id, msg.tmux_name), Instant::now());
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

    pub(crate) fn sync_visible(
        &mut self,
        visible: &[(Uuid, String, (u16, u16))],
        repaint_ctx: Option<egui::Context>,
    ) {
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

        let to_remove: Vec<Uuid> = self
            .live
            .iter()
            .filter_map(|(&id, pane)| {
                let keep = self
                    .desired_visible
                    .get(&id)
                    .is_some_and(|(name, _)| *name == pane.tmux_name);
                (!keep).then_some(id)
            })
            .collect();
        for id in to_remove {
            if let Some(mut pane) = self.live.remove(&id) {
                pane.shutdown();
            }
        }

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
            let tx = self.ready_tx.clone();
            let repaint = Arc::clone(&self.repaint);
            let clipboard = Arc::clone(&self.pending_clipboard);
            let session_id = *id;
            let tmux_name = tmux_name.clone();
            let attach_size = *size;
            thread::spawn(move || {
                let result = spawn_live_pane(&tmux_name, attach_size, repaint.clone(), clipboard);
                let _ = tx.send(ReadyAttachResult {
                    session_id,
                    tmux_name,
                    result,
                });
                if let Ok(guard) = repaint.lock() {
                    if let Some(ctx) = guard.as_ref() {
                        ctx.request_repaint();
                    }
                }
            });
        }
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
        if let Some(mut old) = self.live.insert(session_id, pane) {
            old.shutdown();
        }
        Ok(())
    }

    pub(crate) fn detach(&mut self, session_id: Uuid) {
        self.desired_visible.remove(&session_id);
        self.pending_attaches.remove(&session_id);
        if let Ok(mut guard) = self.mouse_probes.lock() {
            guard.remove(&session_id);
        }
        if let Some(mut pane) = self.live.remove(&session_id) {
            pane.shutdown();
        }
    }

    pub(crate) fn ensure_static(&mut self, session_id: Uuid, output: &str, size: (u16, u16)) {
        let cols = size.0.max(2);
        let rows = size.1.max(1);
        let fingerprint = terminal_output::terminal_output_fingerprint(output);
        if let Some(existing) = self.static_panes.get(&session_id) {
            if existing.fingerprint == fingerprint && existing.size == (cols, rows) {
                return;
            }
        }
        let mut engine = TerminalEngine::new(cols, rows, TERMINAL_SCROLLBACK_LINES, false);
        engine.feed_static_snapshot(output);
        self.static_panes.insert(
            session_id,
            StaticTerminalPane {
                fingerprint,
                size: (cols, rows),
                engine,
            },
        );
    }

    pub(crate) fn shutdown_all(&mut self) {
        self.desired_visible.clear();
        self.pending_attaches.clear();
        self.static_panes.clear();
        let panes: Vec<LivePtyPane> = self.live.drain().map(|(_, pane)| pane).collect();
        for mut pane in panes {
            pane.shutdown();
        }
    }

    pub(crate) fn write_bytes(&self, session_id: Uuid, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return true;
        }
        let Some(pane) = self.live.get(&session_id) else {
            return false;
        };
        if bytes.len() <= 4096 {
            if let Ok(mut pty) = pane.pty.lock() {
                return pty.write_all(bytes).is_ok();
            }
            return false;
        }
        let pty = Arc::clone(&pane.pty);
        let owned = bytes.to_vec();
        thread::spawn(move || {
            if let Ok(mut guard) = pty.lock() {
                let _ = guard.write_all(&owned);
            }
        });
        true
    }

    pub(crate) fn resize(&mut self, session_id: Uuid, size: (u16, u16)) -> bool {
        let cols = size.0.max(2);
        let rows = size.1.max(1);
        let Some(pane) = self.live.get_mut(&session_id) else {
            return false;
        };
        if pane.size == (cols, rows) {
            return true;
        }
        pane.size = (cols, rows);
        if let Ok(mut engine) = pane.engine.lock() {
            engine.resize(cols, rows);
        }
        if let Ok(pty) = pane.pty.lock() {
            return pty.resize(cols, rows).is_ok();
        }
        false
    }

    pub(crate) fn with_engine<R>(
        &mut self,
        session_id: Uuid,
        f: impl FnOnce(&mut TerminalEngine) -> R,
    ) -> Option<R> {
        if let Some(pane) = self.live.get(&session_id) {
            let mut guard = pane
                .engine
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            return Some(f(&mut guard));
        }
        self.static_panes
            .get_mut(&session_id)
            .map(|pane| f(&mut pane.engine))
    }

    pub(crate) fn plain_lines(&self, session_id: Uuid) -> Option<Vec<String>> {
        if let Some(pane) = self.live.get(&session_id) {
            let guard = pane
                .engine
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            return Some(guard.plain_lines());
        }
        self.static_panes
            .get(&session_id)
            .map(|pane| pane.engine.plain_lines())
    }

    pub(crate) fn plain_text(&self, session_id: Uuid) -> Option<String> {
        if let Some(pane) = self.live.get(&session_id) {
            let guard = pane
                .engine
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            return Some(guard.plain_text());
        }
        self.static_panes
            .get(&session_id)
            .map(|pane| pane.engine.plain_text())
    }

    pub(crate) fn selected_text(&self, session_id: Uuid) -> Option<String> {
        if let Some(pane) = self.live.get(&session_id) {
            let guard = pane
                .engine
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            return guard.selected_text();
        }
        self.static_panes
            .get(&session_id)
            .and_then(|pane| pane.engine.selected_text())
    }

    pub(crate) fn live_mode(&self, session_id: Uuid) -> Option<alacritty_terminal::term::TermMode> {
        let pane = self.live.get(&session_id)?;
        let guard = pane
            .engine
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Some(guard.mode())
    }

    /// Returns the last known inner tmux alternate-screen/mouse state and
    /// schedules a non-blocking refresh when older than 250ms.
    pub(crate) fn probe_inner_mouse(&self, session_id: Uuid, tmux_name: &str) -> TerminalMouse {
        let now = Instant::now();
        let (cached, should_probe) = {
            let mut guard = self
                .mouse_probes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let entry = guard.entry(session_id).or_default();
            let stale = entry
                .probed_at
                .is_none_or(|at| now.saturating_duration_since(at) >= PTY_MOUSE_PROBE_INTERVAL);
            let trigger = stale && !entry.in_flight;
            if trigger {
                entry.in_flight = true;
            }
            (entry.mouse, trigger)
        };
        if should_probe {
            let probes = Arc::clone(&self.mouse_probes);
            let tmux_name = tmux_name.to_owned();
            thread::spawn(move || {
                let mut cmd = tmux_command();
                cmd.args([
                    "display-message",
                    "-p",
                    "-t",
                    &tmux_name,
                    "0,0,1,#{alternate_on},#{mouse_any_flag},#{mouse_sgr_flag}",
                ]);
                let observed = run_command_with_timeout(&mut cmd, Duration::from_secs(1))
                    .ok()
                    .filter(|out| out.status.success())
                    .and_then(|out| {
                        let text = String::from_utf8_lossy(&out.stdout);
                        parse_tmux_cursor_line(text.trim()).ok()
                    })
                    .map(|cursor| cursor.mouse);
                let mut guard = probes
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let entry = guard.entry(session_id).or_default();
                if let Some(mouse) = observed {
                    entry.mouse = mouse;
                }
                entry.probed_at = Some(Instant::now());
                entry.in_flight = false;
            });
        }
        cached
    }

    pub(crate) fn paste_clipboard(&self, session_id: Uuid) {
        let Some(pane) = self.live.get(&session_id) else {
            return;
        };
        let pty = Arc::clone(&pane.pty);
        let mode = self.live_mode(session_id).unwrap_or_default();
        thread::spawn(move || {
            let mut cmd = Command::new("/usr/bin/pbpaste");
            if let Ok(out) = run_command_with_timeout(&mut cmd, Duration::from_secs(1)) {
                if out.status.success() {
                    let clip = String::from_utf8_lossy(&out.stdout);
                    if !clip.is_empty() {
                        let bytes = encode_terminal_paste_bytes(&clip, mode);
                        if let Ok(mut guard) = pty.lock() {
                            let _ = guard.write_all(&bytes);
                        }
                    }
                }
            }
        });
    }
}
