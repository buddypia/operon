//! A terminal's captured text, incremental ANSI layout, and event-driven
//! `tmux -C` output stream manager (changes 276, 292).

use crate::*;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::sync::{atomic::AtomicU8, Condvar, Mutex};

/// Rows a capture thread laid out for the text it read, or its word that the
/// text is the one the app already holds.
#[derive(Debug)]
pub(crate) struct LaidOutTerminal {
    /// The theme whose ANSI table coloured `layouts`.
    pub(crate) theme: AppTheme,
    pub(crate) fingerprint: u64,
    /// `None` when the text's fingerprint was the known one. Only a hint:
    /// `set_session_output` still compares the text itself.
    pub(crate) layouts: Option<Vec<LayoutJob>>,
}

#[derive(Clone, Debug)]
pub(crate) struct PrelaidIncremental {
    pub(crate) theme: AppTheme,
    pub(crate) incremental: Arc<IncrementalTerminalLayout>,
    pub(crate) line_ids: Vec<u64>,
    pub(crate) dirty_lines: Option<Vec<usize>>,
}

pub(crate) fn terminal_empty_placeholder(
    status: &SessionStatus,
    capture_missing: bool,
) -> &'static str {
    match status {
        SessionStatus::Queued => tr("開始の順番待ちのため、まだターミナル出力はありません。"),
        SessionStatus::Lost
        | SessionStatus::Failed
        | SessionStatus::Exited
        | SessionStatus::Cancelled
            if capture_missing =>
        {
            tr("このセッションのターミナルは終了しているため、表示できる出力はありません。")
        }
        _ => tr("ターミナル出力を待っています…"),
    }
}

pub(crate) fn terminal_output_fingerprint(output: &str) -> u64 {
    const K1: u64 = 0x517c_c1b7_2722_0a95;
    const K2: u64 = 0x9e37_79b9_7f4a_7c15;
    const K3: u64 = 0xbf58_476d_1ce4_e5b9;
    const K4: u64 = 0x94d0_49bb_1331_11eb;
    let bytes = output.as_bytes();
    let mut h0: u64 = (bytes.len() as u64).wrapping_mul(K1) ^ K2;
    let mut h1: u64 = (bytes.len() as u64).wrapping_mul(K2) ^ K3;
    let mut h2: u64 = (bytes.len() as u64).wrapping_mul(K3) ^ K4;
    let mut h3: u64 = (bytes.len() as u64).wrapping_mul(K4) ^ K1;
    let (blocks, rest) = bytes.as_chunks::<32>();
    for &[b0, b1, b2, b3, b4, b5, b6, b7, b8, b9, b10, b11, b12, b13, b14, b15, b16, b17, b18, b19, b20, b21, b22, b23, b24, b25, b26, b27, b28, b29, b30, b31] in
        blocks
    {
        let w0 = u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7]);
        let w1 = u64::from_le_bytes([b8, b9, b10, b11, b12, b13, b14, b15]);
        let w2 = u64::from_le_bytes([b16, b17, b18, b19, b20, b21, b22, b23]);
        let w3 = u64::from_le_bytes([b24, b25, b26, b27, b28, b29, b30, b31]);
        h0 = (h0.rotate_left(5) ^ w0).wrapping_mul(K1);
        h1 = (h1.rotate_left(7) ^ w1).wrapping_mul(K2);
        h2 = (h2.rotate_left(11) ^ w2).wrapping_mul(K3);
        h3 = (h3.rotate_left(13) ^ w3).wrapping_mul(K4);
    }
    let mut hash = h0 ^ h1.rotate_left(17) ^ h2.rotate_left(31) ^ h3.rotate_left(47);
    let (chunks, remainder) = rest.as_chunks::<8>();
    for &chunk in chunks {
        let word = u64::from_le_bytes(chunk);
        hash = (hash.rotate_left(5) ^ word).wrapping_mul(K1);
    }
    for &byte in remainder {
        hash = (hash.rotate_left(5) ^ u64::from(byte)).wrapping_mul(K1);
    }
    hash ^= hash >> 32;
    hash = hash.wrapping_mul(0xff51_afd7_ed55_8ccd);
    hash ^= hash >> 32;
    hash
}

/// Lays `output` out unless its fingerprint is `known`. Runs off the frame.
pub(crate) fn lay_out_capture(
    output: &str,
    theme: AppTheme,
    known: Option<u64>,
) -> LaidOutTerminal {
    let fingerprint = terminal_output_fingerprint(output);
    LaidOutTerminal {
        theme,
        fingerprint,
        layouts: (known != Some(fingerprint))
            .then(|| terminal_line_layouts(output, theme.palette())),
    }
}

/// One tmux capture with its rows, for a background thread.
pub(crate) fn capture_laid_out(
    tmux_name: &str,
    theme: AppTheme,
    known: Option<u64>,
) -> (UiResult<TerminalCapture>, Option<LaidOutTerminal>) {
    match tmux_capture_with_cursor(tmux_name) {
        Ok(capture) => {
            let laid_out = lay_out_capture(&capture.output, theme, known);
            (Ok(capture), Some(laid_out))
        }
        Err(error) => (Err(error.to_string()), None),
    }
}

/// Pure frame-budget coalescing delay for `tmux -C` output notifications.
pub(crate) fn stream_coalesce_delay(
    last_capture_at: Option<Instant>,
    now: Instant,
    budget: Duration,
) -> Duration {
    match last_capture_at {
        None => Duration::ZERO,
        Some(last) => budget.saturating_sub(now.saturating_duration_since(last)),
    }
}

/// How long until the pane should next read tmux for an echo: zero when it is
/// due, `None` when the last keystroke is `TERMINAL_ECHO_WINDOW` old.
pub(crate) fn terminal_echo_poll_wait(
    last_input: Option<Instant>,
    last_poll: Option<Instant>,
    now: Instant,
) -> Option<Duration> {
    if now.saturating_duration_since(last_input?) >= TERMINAL_ECHO_WINDOW {
        return None;
    }
    Some(last_poll.map_or(Duration::ZERO, |polled| {
        TERMINAL_ECHO_POLL.saturating_sub(now.saturating_duration_since(polled))
    }))
}

#[derive(Clone, Debug)]
pub(crate) enum StreamedTerminalUpdate {
    CursorOnly {
        session_id: Uuid,
        theme: AppTheme,
        fingerprint: u64,
        cursor: Option<TerminalCursor>,
    },
    Full {
        session_id: Uuid,
        capture: TerminalCapture,
        theme: AppTheme,
        fingerprint: u64,
        incremental: Arc<IncrementalTerminalLayout>,
        jobs: Vec<LayoutJob>,
        line_ids: Vec<u64>,
        dirty_lines: Option<Vec<usize>>,
    },
}

#[derive(Default)]
struct WatcherSignal {
    dirty: bool,
    exited: bool,
    stop: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct LastDeliveredSnapshot {
    pub(crate) theme: AppTheme,
    pub(crate) fingerprint: u64,
    pub(crate) output: String,
    pub(crate) cursor: Option<TerminalCursor>,
}

/// Classifies a newly captured terminal snapshot against `last_delivered`:
/// returns `None` when `(theme, fingerprint, output, cursor)` is unchanged (zero
/// repaint, zero channel message), `Some(CursorOnly)` when only `cursor` moved
/// under the same theme and text (zero ANSI re-parse), or `Some(Full)` after
/// incremental line-level ANSI layout when text or theme changed.
pub(crate) fn classify_captured_snapshot(
    session_id: Uuid,
    capture: TerminalCapture,
    theme: AppTheme,
    worker_inc: &mut Option<Arc<IncrementalTerminalLayout>>,
    last_delivered: &mut Option<LastDeliveredSnapshot>,
) -> Option<StreamedTerminalUpdate> {
    let fingerprint = terminal_output_fingerprint(&capture.output);
    if let Some(prev) = last_delivered.as_mut() {
        if prev.theme == theme && prev.fingerprint == fingerprint && prev.output == capture.output {
            if prev.cursor == capture.cursor {
                return None;
            }
            prev.cursor = capture.cursor;
            return Some(StreamedTerminalUpdate::CursorOnly {
                session_id,
                theme,
                fingerprint,
                cursor: capture.cursor,
            });
        }
    }
    let (mut inc, jobs, line_ids) =
        terminal_line_layouts_incremental(&capture.output, theme, worker_inc.as_deref());
    let dirty_lines = inc.take_dirty_lines();
    let inc_arc = Arc::new(inc);
    *worker_inc = Some(Arc::clone(&inc_arc));
    if let Some(prev) = last_delivered.as_mut() {
        prev.theme = theme;
        prev.fingerprint = fingerprint;
        prev.output.clear();
        prev.output.push_str(&capture.output);
        if prev.output.capacity() > capture.output.len().saturating_mul(4)
            && prev.output.capacity() > 64 * 1024
        {
            prev.output.shrink_to(capture.output.len());
        }
        prev.cursor = capture.cursor;
    } else {
        *last_delivered = Some(LastDeliveredSnapshot {
            theme,
            fingerprint,
            output: capture.output.clone(),
            cursor: capture.cursor,
        });
    }
    Some(StreamedTerminalUpdate::Full {
        session_id,
        capture,
        theme,
        fingerprint,
        incremental: inc_arc,
        jobs,
        line_ids,
        dirty_lines: Some(dirty_lines),
    })
}

struct StreamSeed {
    theme: AppTheme,
    output: Option<String>,
    cursor: Option<TerminalCursor>,
    incremental: Option<Arc<IncrementalTerminalLayout>>,
}

struct SessionStreamHandle {
    tmux_name: String,
    signal: Arc<(Mutex<WatcherSignal>, Condvar)>,
    child: Arc<Mutex<StreamingChild>>,
    live: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    reader_join: Option<thread::JoinHandle<()>>,
    coalescer_join: Option<thread::JoinHandle<()>>,
}

impl SessionStreamHandle {
    fn stop(&mut self, wait_coalescer: bool) {
        self.live.store(false, Ordering::Release);
        self.done.store(true, Ordering::Release);
        if let Ok(mut state) = self.signal.0.lock() {
            state.stop = true;
            self.signal.1.notify_all();
        }
        if let Ok(mut child) = self.child.lock() {
            child.shutdown();
        }
        if let Some(join) = self.reader_join.take() {
            let _ = join.join();
        }
        if wait_coalescer {
            if let Some(join) = self.coalescer_join.take() {
                let _ = join.join();
            }
        }
    }
}

pub(crate) struct TerminalStreamManager {
    entries: HashMap<Uuid, SessionStreamHandle>,
    cooldowns: HashMap<(Uuid, String), Instant>,
    sender: Sender<StreamedTerminalUpdate>,
    receiver: Receiver<StreamedTerminalUpdate>,
    focused: Arc<AtomicBool>,
    theme_code: Arc<AtomicU8>,
    repaint: Arc<Mutex<Option<egui::Context>>>,
    #[cfg(test)]
    total_spawns: usize,
    #[cfg(test)]
    total_captures: Arc<AtomicUsize>,
    #[cfg(test)]
    total_deliveries: Arc<AtomicUsize>,
}

impl Default for TerminalStreamManager {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            entries: HashMap::new(),
            cooldowns: HashMap::new(),
            sender,
            receiver,
            focused: Arc::new(AtomicBool::new(true)),
            theme_code: Arc::new(AtomicU8::new(app_theme_code(AppTheme::default()))),
            repaint: Arc::new(Mutex::new(None)),
            #[cfg(test)]
            total_spawns: 0,
            #[cfg(test)]
            total_captures: Arc::new(AtomicUsize::new(0)),
            #[cfg(test)]
            total_deliveries: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl Drop for TerminalStreamManager {
    fn drop(&mut self) {
        self.shutdown_all();
    }
}

impl TerminalStreamManager {
    pub(crate) fn is_watching(&self, session_id: Uuid) -> bool {
        self.entries.get(&session_id).is_some_and(|entry| {
            entry.live.load(Ordering::Acquire) && !entry.done.load(Ordering::Acquire)
        })
    }

    pub(crate) fn notify_theme_changed(&self, theme: AppTheme) {
        self.theme_code
            .store(app_theme_code(theme), Ordering::Release);
        for entry in self.entries.values() {
            if let Ok(mut state) = entry.signal.0.lock() {
                state.dirty = true;
                entry.signal.1.notify_one();
            }
        }
    }

    pub(crate) fn shutdown_all(&mut self) {
        for (_, mut entry) in self.entries.drain() {
            entry.stop(true);
        }
    }

    #[cfg(test)]
    pub(crate) fn active_watcher_count(&self) -> usize {
        self.entries
            .values()
            .filter(|entry| {
                entry.live.load(Ordering::Acquire) && !entry.done.load(Ordering::Acquire)
            })
            .count()
    }

    #[cfg(test)]
    pub(crate) fn has_active_entry(&self, session_id: Uuid) -> bool {
        self.entries
            .get(&session_id)
            .is_some_and(|entry| !entry.done.load(Ordering::Acquire))
    }

    #[cfg(test)]
    pub(crate) fn total_spawns(&self) -> usize {
        self.total_spawns
    }

    #[cfg(test)]
    pub(crate) fn total_captures(&self) -> usize {
        self.total_captures.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub(crate) fn total_deliveries(&self) -> usize {
        self.total_deliveries.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub(crate) fn insert_live_watcher_for_test(
        &mut self,
        session_id: Uuid,
        tmux_name: String,
        streaming: StreamingChild,
    ) {
        let signal = Arc::new((Mutex::new(WatcherSignal::default()), Condvar::new()));
        let child = Arc::new(Mutex::new(streaming));
        let live = Arc::new(AtomicBool::new(true));
        let done = Arc::new(AtomicBool::new(false));
        self.entries.insert(
            session_id,
            SessionStreamHandle {
                tmux_name,
                signal,
                child,
                live,
                done,
                reader_join: None,
                coalescer_join: None,
            },
        );
    }

    #[cfg(test)]
    pub(crate) fn send_stream_update_for_test(&self, update: StreamedTerminalUpdate) {
        let _ = self.sender.send(update);
    }

    fn spawn_watcher(
        &mut self,
        session_id: Uuid,
        tmux_name: String,
        seed: StreamSeed,
        visible_sessions: Arc<std::sync::RwLock<HashSet<Uuid>>>,
        now: Instant,
    ) {
        #[cfg(test)]
        {
            self.total_spawns += 1;
        }
        let mut streaming = match tmux_spawn_output_watcher(&tmux_name) {
            Ok(streaming) => streaming,
            Err(_) => {
                self.cooldowns.insert((session_id, tmux_name), now);
                return;
            }
        };
        let Some(mut stdout) = streaming.take_stdout() else {
            streaming.shutdown();
            self.cooldowns.insert((session_id, tmux_name), now);
            return;
        };

        let signal = Arc::new((Mutex::new(WatcherSignal::default()), Condvar::new()));
        let child = Arc::new(Mutex::new(streaming));
        let live = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));

        let reader_signal = Arc::clone(&signal);
        let reader_child = Arc::clone(&child);
        let reader_live = Arc::clone(&live);
        let reader_done = Arc::clone(&done);
        let reader_join = thread::spawn(move || {
            let mut buf = [0_u8; 8192];
            let mut carry = ControlLineState::default();
            let mut attached = false;
            while let Ok(count) = stdout.read(&mut buf) {
                if count == 0 {
                    break;
                }
                let chunk_signal = tmux_control_chunk_has_activity(&mut carry, &buf[..count]);
                if carry.is_attached() && !attached {
                    attached = true;
                    if let Ok(mut state) = reader_signal.0.lock() {
                        if !state.stop {
                            reader_live.store(true, Ordering::Release);
                            state.dirty = true;
                            reader_signal.1.notify_one();
                        }
                    }
                }
                match chunk_signal {
                    ControlChunkSignal::Activity => {
                        if let Ok(mut state) = reader_signal.0.lock() {
                            if state.stop {
                                break;
                            }
                            state.dirty = true;
                            reader_signal.1.notify_one();
                        }
                    }
                    ControlChunkSignal::Exited => {
                        if let Ok(mut state) = reader_signal.0.lock() {
                            if carry.had_activity_in_last_chunk() && !state.stop {
                                state.dirty = true;
                            }
                            state.exited = true;
                            reader_signal.1.notify_all();
                        }
                        break;
                    }
                    ControlChunkSignal::None => {}
                }
            }
            reader_live.store(false, Ordering::Release);
            reader_done.store(true, Ordering::Release);
            if let Ok(mut state) = reader_signal.0.lock() {
                state.exited = true;
                reader_signal.1.notify_all();
            }
            if let Ok(mut child) = reader_child.lock() {
                child.shutdown();
            }
        });

        let coalescer_signal = Arc::clone(&signal);
        let coalescer_focused = Arc::clone(&self.focused);
        let coalescer_theme = Arc::clone(&self.theme_code);
        let coalescer_repaint = Arc::clone(&self.repaint);
        let coalescer_sender = self.sender.clone();
        let coalescer_name = tmux_name.clone();
        #[cfg(test)]
        let coalescer_captures = Arc::clone(&self.total_captures);
        #[cfg(test)]
        let coalescer_deliveries = Arc::clone(&self.total_deliveries);

        let coalescer_join = thread::spawn(move || {
            let mut last_capture_at: Option<Instant> = None;
            let mut worker_inc = seed.incremental;
            let mut last_delivered = seed.output.map(|output| LastDeliveredSnapshot {
                theme: seed.theme,
                fingerprint: terminal_output_fingerprint(&output),
                output,
                cursor: seed.cursor,
            });

            loop {
                let exiting_after = {
                    let Ok(mut guard) = coalescer_signal.0.lock() else {
                        return;
                    };
                    while !guard.dirty && !guard.exited && !guard.stop {
                        guard = match coalescer_signal.1.wait(guard) {
                            Ok(guard) => guard,
                            Err(_) => return,
                        };
                    }
                    if guard.stop || (!guard.dirty && guard.exited) {
                        return;
                    }
                    if !guard.exited {
                        let budget = if coalescer_focused.load(Ordering::Acquire) {
                            TERMINAL_STREAM_FRAME_BUDGET
                        } else {
                            TERMINAL_STREAM_UNFOCUSED_BUDGET
                        };
                        let delay = stream_coalesce_delay(last_capture_at, Instant::now(), budget);
                        if !delay.is_zero() {
                            guard =
                                match coalescer_signal
                                    .1
                                    .wait_timeout_while(guard, delay, |st| !st.stop && !st.exited)
                                {
                                    Ok((guard, _)) => guard,
                                    Err(_) => return,
                                };
                            if guard.stop {
                                return;
                            }
                        }
                    }
                    let exiting = guard.exited;
                    guard.dirty = false;
                    exiting
                };

                last_capture_at = Some(Instant::now());
                #[cfg(test)]
                coalescer_captures.fetch_add(1, Ordering::Relaxed);

                let Ok(capture) = tmux_capture_with_cursor(&coalescer_name) else {
                    if exiting_after {
                        return;
                    }
                    continue;
                };

                if coalescer_signal
                    .0
                    .lock()
                    .map(|state| state.stop)
                    .unwrap_or(true)
                {
                    return;
                }

                let theme = app_theme_from_code(coalescer_theme.load(Ordering::Acquire));
                if let Some(update) = classify_captured_snapshot(
                    session_id,
                    capture,
                    theme,
                    &mut worker_inc,
                    &mut last_delivered,
                ) {
                    if coalescer_sender.send(update).is_ok() {
                        #[cfg(test)]
                        coalescer_deliveries.fetch_add(1, Ordering::Relaxed);
                        wake_visible_session(&visible_sessions, &coalescer_repaint, session_id);
                    }
                }

                if exiting_after {
                    return;
                }
            }
        });

        self.entries.insert(
            session_id,
            SessionStreamHandle {
                tmux_name,
                signal,
                child,
                live,
                done,
                reader_join: Some(reader_join),
                coalescer_join: Some(coalescer_join),
            },
        );
    }
}

fn wake_visible_session(
    visible_sessions: &Arc<std::sync::RwLock<HashSet<Uuid>>>,
    repaint: &Arc<Mutex<Option<egui::Context>>>,
    session_id: Uuid,
) {
    if visible_sessions
        .read()
        .is_ok_and(|visible| visible.contains(&session_id))
    {
        if let Ok(guard) = repaint.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    }
}

impl OperonApp {
    /// Shows the panes that are ready, in turn with what was typed into their
    /// sessions while they were not.
    pub(crate) fn drain_ready_terminals(&mut self) {
        let queued = |app: &Self| -> Vec<Uuid> {
            let queues = app.terminal_input_queue.iter();
            queues
                .filter(|(_, input)| !input.is_empty())
                .map(|(id, _)| *id)
                .collect()
        };
        for session_id in queued(self) {
            self.flush_terminal_input(session_id);
        }
        let still_queued = queued(self).into_iter().collect();
        self.pty_terminals.set_queued_around(still_queued);
        self.pty_terminals.drain_ready();
    }

    pub(crate) fn sync_pty_terminals_with(&mut self, on_screen: &[Uuid]) {
        self.drain_ready_terminals();
        if self.is_layout_dragging() {
            return;
        }
        let visible: Vec<(Uuid, String, (u16, u16))> = if self.tools.tmux {
            on_screen
                .iter()
                .copied()
                .take(PANE_MAX)
                .filter_map(|id| {
                    let session = self.store.sessions.iter().find(|s| s.id == id)?;
                    (session.status == SessionStatus::Active
                        && is_safe_tmux_name(&session.tmux_name))
                    .then(|| {
                        let size = self
                            .terminal_resize_requested
                            .get(&id)
                            .copied()
                            .unwrap_or((80, 24));
                        (session.id, session.tmux_name.clone(), size)
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        let ctx = self.repaint.clone();
        for session_id in self.pty_terminals.sync_visible(&visible, ctx) {
            self.request_session_output(session_id);
        }
    }

    #[cfg(test)]
    pub(crate) fn sync_terminal_streams(&mut self, focused: bool) {
        let on_screen = self.terminals_on_screen();
        self.sync_terminal_streams_with(focused, &on_screen);
    }

    pub(crate) fn sync_terminal_streams_with(&mut self, focused: bool, on_screen: &[Uuid]) {
        self.terminal_streams
            .focused
            .store(focused, Ordering::Release);
        self.terminal_streams
            .theme_code
            .store(app_theme_code(self.store.theme), Ordering::Release);
        if self.repaint.is_some() {
            let needs_bind = self
                .terminal_streams
                .repaint
                .lock()
                .ok()
                .is_some_and(|mut slot| {
                    if slot.is_none() {
                        *slot = self.repaint.clone();
                        true
                    } else {
                        false
                    }
                });
            let _ = needs_bind;
        }

        let now = Instant::now();
        let desired: Vec<(Uuid, &str)> = if self.tools.tmux {
            on_screen
                .iter()
                .copied()
                .take(PANE_MAX)
                .filter_map(|id| {
                    if self.pty_terminals.is_managing(id) {
                        return None;
                    }
                    let session = self.store.sessions.iter().find(|s| s.id == id)?;
                    (session.status == SessionStatus::Active
                        && is_safe_tmux_name(&session.tmux_name))
                    .then_some((session.id, session.tmux_name.as_str()))
                })
                .collect()
        } else {
            Vec::new()
        };

        let stale_ids: Vec<(Uuid, bool)> = self
            .terminal_streams
            .entries
            .iter()
            .filter_map(|(id, entry)| {
                let worker_done = entry.done.load(Ordering::Acquire);
                let still_wanted = desired
                    .iter()
                    .any(|&(did, dname)| did == *id && dname == entry.tmux_name);
                if worker_done || !still_wanted {
                    Some((*id, worker_done))
                } else {
                    None
                }
            })
            .collect();

        for (id, record_cooldown) in stale_ids {
            if let Some(mut entry) = self.terminal_streams.entries.remove(&id) {
                let name = entry.tmux_name.clone();
                entry.stop(false);
                if record_cooldown {
                    self.terminal_streams.cooldowns.insert((id, name), now);
                }
            }
        }

        self.terminal_streams
            .cooldowns
            .retain(|_, started| now.saturating_duration_since(*started) < SESSION_POLL_INTERVAL);

        for (session_id, tmux_name) in desired {
            if self.pty_terminals.is_managing(session_id) {
                continue;
            }
            if self.terminal_streams.entries.contains_key(&session_id) {
                continue;
            }
            if self
                .terminal_streams
                .cooldowns
                .iter()
                .any(|((cid, cname), at)| {
                    *cid == session_id
                        && cname == tmux_name
                        && now.saturating_duration_since(*at) < SESSION_POLL_INTERVAL
                })
            {
                continue;
            }
            let has_current_rows = self.terminal_layouts.contains_key(&session_id);
            let seed = StreamSeed {
                theme: self.store.theme,
                output: has_current_rows
                    .then(|| self.session_output.get(&session_id).cloned())
                    .flatten(),
                cursor: self.terminal_cursors.get(&session_id).copied(),
                incremental: has_current_rows
                    .then(|| self.terminal_incremental_layouts.get(&session_id).cloned())
                    .flatten(),
            };
            let visible = Arc::clone(&self.visible_sessions);
            self.terminal_streams.spawn_watcher(
                session_id,
                tmux_name.to_owned(),
                seed,
                visible,
                now,
            );
        }
    }

    pub(crate) fn visible_sync_fingerprint(&self, focused: bool) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = FastHasher::new();
        focused.hash(&mut h);
        self.tools.tmux.hash(&mut h);
        app_theme_code(self.store.theme).hash(&mut h);
        self.repaint.is_some().hash(&mut h);
        self.is_layout_dragging().hash(&mut h);
        self.workspace_initialized.hash(&mut h);
        self.selected_session.hash(&mut h);
        self.terminal_streams.entries.len().hash(&mut h);
        let hash_session_id = |id: Uuid, h: &mut FastHasher| {
            id.hash(h);
            self.terminal_resize_requested.get(&id).hash(h);
            self.pty_terminals.is_managing(id).hash(h);
            self.terminal_streams.entries.contains_key(&id).hash(h);
            self.terminal_layouts.contains_key(&id).hash(h);
            if let Some(s) = self.store.sessions.iter().find(|s| s.id == id) {
                std::mem::discriminant(&s.status).hash(h);
                s.tmux_name.hash(h);
            } else {
                0xffu8.hash(h);
            }
        };
        if !self.workspace.groups.is_empty() || self.workspace_initialized {
            1u8.hash(&mut h);
            let layout_groups = self.workspace.layout.sessions();
            layout_groups.len().hash(&mut h);
            for group_id in layout_groups {
                group_id.hash(&mut h);
                if let Some(g) = self.workspace.groups.iter().find(|g| g.id == group_id) {
                    g.active.hash(&mut h);
                    if let Some(tab) = g.tabs.get(g.active) {
                        match tab {
                            WorkspaceTab::Session(id) => {
                                0u8.hash(&mut h);
                                hash_session_id(*id, &mut h);
                            }
                            WorkspaceTab::Document(doc) => {
                                1u8.hash(&mut h);
                                doc.hash(&mut h);
                            }
                            WorkspaceTab::Browser(id) => {
                                2u8.hash(&mut h);
                                id.hash(&mut h);
                            }
                            WorkspaceTab::VisualInspector(id) => {
                                3u8.hash(&mut h);
                                id.hash(&mut h);
                            }
                        }
                    }
                }
            }
        } else if let Some(id) = self.selected_session {
            2u8.hash(&mut h);
            hash_session_id(id, &mut h);
        } else {
            0u8.hash(&mut h);
        }
        h.finish()
    }

    pub(crate) fn sync_visible_sessions_and_streams_if_dirty_from_ui(&mut self, focused: bool) {
        let can_skip = self.visible_sync_after_logic.take().is_some_and(|prev| {
            prev == self.visible_sync_fingerprint(focused)
                && self.terminal_input_queue.values().all(|q| q.is_empty())
                && self.terminal_streams.cooldowns.is_empty()
                && !self
                    .terminal_streams
                    .entries
                    .values()
                    .any(|entry| entry.done.load(Ordering::Acquire))
        });
        if can_skip {
            return;
        }
        self.sync_visible_sessions_and_streams(focused);
        self.visible_sync_after_logic = None;
    }

    pub(crate) fn drain_terminal_streams(&mut self) {
        let mut folded: HashMap<Uuid, StreamedTerminalUpdate> = HashMap::new();
        while let Ok(update) = self.terminal_streams.receiver.try_recv() {
            let session_id = match &update {
                StreamedTerminalUpdate::CursorOnly { session_id, .. }
                | StreamedTerminalUpdate::Full { session_id, .. } => *session_id,
            };
            if !self.store.sessions.iter().any(|s| s.id == session_id) {
                continue;
            }
            match (folded.remove(&session_id), update) {
                (None, incoming) => {
                    folded.insert(session_id, incoming);
                }
                (
                    Some(StreamedTerminalUpdate::Full {
                        mut capture,
                        theme: prev_theme,
                        fingerprint: prev_fp,
                        incremental,
                        jobs,
                        line_ids,
                        dirty_lines,
                        ..
                    }),
                    StreamedTerminalUpdate::CursorOnly {
                        theme,
                        fingerprint,
                        cursor,
                        ..
                    },
                ) => {
                    if prev_theme == theme && prev_fp == fingerprint {
                        capture.cursor = cursor;
                    }
                    folded.insert(
                        session_id,
                        StreamedTerminalUpdate::Full {
                            session_id,
                            capture,
                            theme: prev_theme,
                            fingerprint: prev_fp,
                            incremental,
                            jobs,
                            line_ids,
                            dirty_lines,
                        },
                    );
                }
                (
                    Some(StreamedTerminalUpdate::Full { .. }),
                    StreamedTerminalUpdate::Full {
                        capture,
                        theme,
                        fingerprint,
                        incremental,
                        jobs,
                        line_ids,
                        ..
                    },
                ) => {
                    folded.insert(
                        session_id,
                        StreamedTerminalUpdate::Full {
                            session_id,
                            capture,
                            theme,
                            fingerprint,
                            incremental,
                            jobs,
                            line_ids,
                            dirty_lines: None,
                        },
                    );
                }
                (Some(StreamedTerminalUpdate::CursorOnly { .. }), incoming) => {
                    folded.insert(session_id, incoming);
                }
            }
        }
        for (_, update) in folded {
            match update {
                StreamedTerminalUpdate::CursorOnly {
                    session_id,
                    theme,
                    fingerprint,
                    cursor,
                } => {
                    let matches_held =
                        self.terminal_output_fingerprints.get(&session_id) == Some(&fingerprint)
                            || self.session_output.get(&session_id).is_some_and(|held| {
                                terminal_output_fingerprint(held) == fingerprint
                            });
                    if self.store.theme == theme
                        && matches_held
                        && self.terminal_layouts.contains_key(&session_id)
                    {
                        self.terminal_output_fingerprints
                            .insert(session_id, fingerprint);
                        if let Some(cursor) = cursor {
                            self.terminal_cursors.insert(session_id, cursor);
                        } else {
                            self.terminal_cursors.remove(&session_id);
                        }
                    } else if self.session_output.contains_key(&session_id)
                        && !self.terminal_layouts.contains_key(&session_id)
                    {
                        self.request_session_output(session_id);
                    }
                }
                StreamedTerminalUpdate::Full {
                    session_id,
                    capture,
                    theme,
                    fingerprint,
                    incremental,
                    jobs,
                    line_ids,
                    dirty_lines,
                } => {
                    if self.store.theme == theme {
                        self.terminal_prelaid.insert(
                            session_id,
                            LaidOutTerminal {
                                theme,
                                fingerprint,
                                layouts: Some(jobs),
                            },
                        );
                        self.terminal_prelaid_incremental.insert(
                            session_id,
                            PrelaidIncremental {
                                theme,
                                incremental,
                                line_ids,
                                dirty_lines,
                            },
                        );
                    }
                    self.set_session_output(session_id, capture.output, capture.cursor);
                    self.terminal_prelaid.remove(&session_id);
                    self.terminal_prelaid_incremental.remove(&session_id);
                }
            }
        }
    }

    pub(crate) fn session_eligible_for_initial_output(&self, session: &Session) -> bool {
        session.status != SessionStatus::Queued
            && !self.session_launch_running(session.id)
            && !self.terminal_capture_missing.contains(&session.id)
            && !self.lost_tabs_on_load.contains(&session.id)
            && !self.exited_tabs_on_load.contains(&session.id)
    }

    pub(crate) fn session_is_live_without_inflight_launch(&self, session_id: Uuid) -> bool {
        !self.session_launch_running(session_id)
            && self.store.sessions.iter().any(|session| {
                session.id == session_id
                    && matches!(
                        session.status,
                        SessionStatus::Active | SessionStatus::Starting | SessionStatus::Unknown
                    )
            })
    }

    pub(crate) fn record_terminal_capture_missing(&mut self, session_id: Uuid) {
        let sessions = &self.store.sessions;
        self.terminal_capture_missing
            .retain(|known| sessions.iter().any(|session| session.id == *known));
        if sessions.iter().any(|session| session.id == session_id) {
            self.terminal_capture_missing.insert(session_id);
        }
    }

    pub(crate) fn request_initial_pane_output_if_needed(&mut self, session: &Session) {
        let has_layouts = self.terminal_layouts.contains_key(&session.id);
        let has_fallback = self.terminal_fallback_layouts.contains_key(&session.id);
        let has_raw = self.session_output.contains_key(&session.id);
        if !has_layouts
            && !has_fallback
            && !has_raw
            && !self.pty_terminals.is_managing(session.id)
            && self.session_eligible_for_initial_output(session)
        {
            self.request_session_output(session.id);
        }
    }

    pub(crate) fn sync_session_output_now(&mut self, session_id: Uuid) {
        self.terminal_capture_missing.remove(&session_id);
        let sessions = &self.store.sessions;
        self.explicit_output_requests
            .retain(|known| sessions.iter().any(|session| session.id == *known));
        if sessions.iter().any(|session| session.id == session_id) {
            self.explicit_output_requests.insert(session_id);
        }
        self.request_session_output(session_id);
    }

    pub(crate) fn handle_session_output_result(
        &mut self,
        session_id: Uuid,
        result: UiResult<TerminalCapture>,
        laid_out: Option<LaidOutTerminal>,
    ) {
        self.background_tasks
            .remove(&BackgroundKey::SessionOutput(session_id));
        let explicit = self.explicit_output_requests.remove(&session_id);
        match result {
            Ok(capture) => {
                self.terminal_capture_missing.remove(&session_id);
                if let Some(laid_out) = laid_out {
                    self.terminal_prelaid.insert(session_id, laid_out);
                }
                self.set_session_output(session_id, capture.output, capture.cursor);
                self.terminal_prelaid.remove(&session_id);
            }
            Err(error) => {
                self.terminal_prelaid.remove(&session_id);
                let is_gone = tmux_error_state(&error) == TmuxState::Gone;
                if !explicit && is_gone && self.tools.tmux {
                    if self.session_launch_running(session_id) {
                        return;
                    }
                    self.record_terminal_capture_missing(session_id);
                    if self.session_is_live_without_inflight_launch(session_id) {
                        self.reconcile_observed_tmux_gone(session_id, Instant::now());
                    }
                } else {
                    if !self.session_output.contains_key(&session_id) {
                        self.record_terminal_capture_missing(session_id);
                    }
                    self.notice_failed(tf!(
                        "ターミナル出力を読み取れませんでした: {error}",
                        error = error
                    ));
                }
            }
        }
    }

    pub(crate) fn request_session_output(&mut self, session_id: Uuid) {
        let Some(session) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
        else {
            return;
        };
        if self
            .background_tasks
            .contains(&BackgroundKey::SessionOutput(session_id))
        {
            return;
        }
        let tmux_name = session.tmux_name.clone();
        let theme = self.store.theme;
        let known = self.terminal_output_fingerprints.get(&session_id).copied();
        self.spawn_background(BackgroundKey::SessionOutput(session_id), move || {
            let (result, laid_out) = capture_laid_out(&tmux_name, theme, known);
            BackgroundResult::SessionOutput {
                session_id,
                result,
                laid_out,
            }
        });
    }

    pub(crate) fn set_session_output(
        &mut self,
        session_id: Uuid,
        output: String,
        cursor: Option<TerminalCursor>,
    ) {
        self.terminal_capture_missing.remove(&session_id);
        let prelaid = self.terminal_prelaid.remove(&session_id);
        let prelaid_inc = self.terminal_prelaid_incremental.remove(&session_id);
        if let Some(cursor) = cursor {
            self.terminal_cursors.insert(session_id, cursor);
        } else {
            self.terminal_cursors.remove(&session_id);
        }
        let known_fp = self.terminal_output_fingerprints.get(&session_id).copied();
        let fp_differs = prelaid.as_ref().is_some_and(|laid_out| {
            laid_out.theme == self.store.theme
                && known_fp.is_some_and(|known| known != laid_out.fingerprint)
        });
        if !fp_differs
            && self
                .session_output
                .get(&session_id)
                .is_some_and(|existing| *existing == output)
            && self.terminal_layouts.contains_key(&session_id)
        {
            if let Some(laid_out) = prelaid.filter(|laid_out| laid_out.theme == self.store.theme) {
                self.terminal_output_fingerprints
                    .insert(session_id, laid_out.fingerprint);
            }
            return;
        }

        let theme = self.store.theme;
        let dirty_lines: Option<Vec<usize>>;
        let layouts = match prelaid {
            Some(LaidOutTerminal {
                theme: laid_out_under,
                fingerprint,
                layouts: Some(layouts),
            }) if laid_out_under == theme => {
                self.terminal_output_fingerprints
                    .insert(session_id, fingerprint);
                if let Some(inc) = prelaid_inc.filter(|inc| inc.theme == theme) {
                    self.terminal_incremental_layouts
                        .insert(session_id, inc.incremental);
                    self.terminal_line_ids.insert(session_id, inc.line_ids);
                    dirty_lines = inc.dirty_lines;
                } else {
                    self.terminal_incremental_layouts.remove(&session_id);
                    self.terminal_line_ids.remove(&session_id);
                    dirty_lines = None;
                }
                layouts
            }
            _ => {
                self.terminal_output_fingerprints.remove(&session_id);
                let prev = self
                    .terminal_incremental_layouts
                    .get(&session_id)
                    .map(Arc::as_ref);
                let (mut inc, jobs, line_ids) =
                    terminal_line_layouts_incremental(&output, theme, prev);
                let dirty = inc.take_dirty_lines();
                self.terminal_incremental_layouts
                    .insert(session_id, Arc::new(inc));
                self.terminal_line_ids.insert(session_id, line_ids);
                dirty_lines = Some(dirty);
                jobs
            }
        };

        self.terminal_fallback_layouts.remove(&session_id);
        self.session_output.insert(session_id, output);
        let gen = self
            .terminal_output_generations
            .entry(session_id)
            .or_insert(0);
        *gen = gen.saturating_add(1);

        let now = Instant::now();
        let is_selected = self.selected_session == Some(session_id);
        let retain_negative_path = |path: &String,
                                    probed_map: &HashMap<String, Instant>,
                                    layouts_ref: &[LayoutJob],
                                    dirty_opt: Option<&[usize]>|
         -> bool {
            if !is_selected {
                return false;
            }
            let Some(&probed_at) = probed_map.get(path) else {
                return false;
            };
            if now.saturating_duration_since(probed_at) >= TERMINAL_NEGATIVE_PATH_TTL {
                return false;
            }
            match dirty_opt {
                Some(indices) => !indices.iter().any(|&idx| {
                    layouts_ref
                        .get(idx)
                        .is_some_and(|job| job.text.contains(path.as_str()))
                }),
                None => false,
            }
        };

        let mut evicted_negative: Vec<String> = Vec::new();
        if let Some(cache) = self.terminal_path_caches.get_mut(&session_id) {
            let probed_ref = &self.negative_path_probed_at;
            let dirty_slice = dirty_lines.as_deref();
            cache.retain(|path, resolved| {
                if resolved.is_some()
                    || retain_negative_path(path, probed_ref, &layouts, dirty_slice)
                {
                    true
                } else {
                    evicted_negative.push(path.clone());
                    false
                }
            });
        }
        if self.resolved_paths_session == Some(session_id) {
            let probed_ref = &self.negative_path_probed_at;
            let dirty_slice = dirty_lines.as_deref();
            self.resolved_paths.retain(|path, resolved| {
                if resolved.is_some()
                    || retain_negative_path(path, probed_ref, &layouts, dirty_slice)
                {
                    true
                } else {
                    evicted_negative.push(path.clone());
                    false
                }
            });
            self.resolved_paths_generation += 1;
        }
        for path in evicted_negative {
            self.negative_path_probed_at.remove(&path);
        }

        self.terminal_layouts.insert(session_id, layouts);
        self.refresh_terminal_search(session_id);
        self.sync_prompt_turns_from_sources(session_id);
    }

    /// What the focused pane does each frame: poll for its echo, and stand
    /// as the target of files dropped on the window while its session is
    /// live (change 357).
    pub(crate) fn focused_terminal_pane_frame(&mut self, ctx: &egui::Context, session: &Session) {
        if session.status == SessionStatus::Active {
            self.terminal_drop_target = Some(session.id);
        }
        if let Some(wait) = self.poll_terminal_echo(session.id, Instant::now()) {
            ctx.request_repaint_after(wait);
        }
    }

    /// Re-read the pane while its echo may still be on the way, and say how
    /// long until the next look; `None` when a `tmux -C` watcher is live, once
    /// nobody has typed for `TERMINAL_ECHO_WINDOW`, or while a capture is in flight.
    pub(crate) fn poll_terminal_echo(
        &mut self,
        session_id: Uuid,
        now: Instant,
    ) -> Option<Duration> {
        let eligible = self.store.sessions.iter().any(|session| {
            session.id == session_id
                && matches!(
                    session.status,
                    SessionStatus::Active | SessionStatus::Starting | SessionStatus::Unknown
                )
                && self.session_eligible_for_initial_output(session)
        });
        if !eligible
            || self.terminal_streams.is_watching(session_id)
            || self.pty_terminals.has_live(session_id)
        {
            return None;
        }
        let last_poll = self
            .last_output_poll
            .filter(|(polled, _)| *polled == session_id)
            .map(|(_, at)| at);
        let wait = terminal_echo_poll_wait(self.last_terminal_input, last_poll, now)?;
        if !wait.is_zero() {
            return Some(wait);
        }
        if self
            .background_tasks
            .contains(&BackgroundKey::SessionOutput(session_id))
        {
            return None;
        }
        self.last_output_poll = Some((session_id, now));
        self.request_session_output(session_id);
        Some(TERMINAL_ECHO_POLL)
    }

    pub(crate) fn flush_terminal_input(&mut self, session_id: Uuid) {
        if self
            .background_tasks
            .contains(&BackgroundKey::TerminalInput(session_id))
        {
            return;
        }
        let session = self.store.sessions.iter().find(|s| s.id == session_id);
        if session.is_some_and(|session| self.pty_terminals.is_letting_go(&session.tmux_name)) {
            // What its last pane is still writing was typed before this.
            // `drain_ready_terminals` comes back for it.
            return;
        }
        let input = self
            .terminal_input_queue
            .get_mut(&session_id)
            .map(|queue| queue.drain(..).collect::<Vec<_>>())
            .unwrap_or_default();
        if input.is_empty() {
            return;
        }
        let Some(tmux_name) = session
            .filter(|session| session.status == SessionStatus::Active)
            .map(|session| session.tmux_name.clone())
        else {
            return;
        };
        let sending = self.pty_terminals.sending_around(session_id);
        self.spawn_background(BackgroundKey::TerminalInput(session_id), move || {
            let result = tmux_send_input_within(&tmux_name, &input, TMUX_PATIENCE)
                .map_err(|error| error.to_string());
            drop(sending);
            BackgroundResult::TerminalInputSent { session_id, result }
        });
    }

    pub(crate) fn is_layout_dragging(&self) -> bool {
        self.workspace_divider_drag || self.workspace_drag.is_some() || self.dock_resize_drag
    }

    pub(crate) fn is_any_drag_active(&self) -> bool {
        self.is_layout_dragging()
            || self.dock_drag.is_some()
            || self.column_drag.is_some()
            || self.workspace_column_drag.is_some()
            || self.browser_hub_rt.split_dragging
    }

    pub(crate) fn reset_inactive_page_drags(&mut self) {
        // A delayed history click belongs to the page where it was made.
        if !self.page.has_session_column() {
            self.pending_history_open = None;
            let workspace_drag_active = self.dock_resize_drag
                || self.workspace_divider_drag
                || self.workspace_drag.is_some()
                || self.dock_drag.is_some()
                || self.workspace_column_drag.is_some();
            if workspace_drag_active {
                self.dock_resize_drag = false;
                self.workspace_divider_drag = false;
                self.workspace_drag = None;
                self.dock_drag = None;
                self.workspace_column_drag = None;
                self.finish_layout_drag();
            }
        }
        if self.page != Page::Browser {
            self.browser_hub_rt.split_dragging = false;
        }
    }

    pub(crate) fn finish_layout_drag(&mut self) {
        for session_id in self.terminals_on_screen() {
            if let Some(&requested) = self.terminal_resize_requested.get(&session_id) {
                if self.terminal_resize_applied.get(&session_id) != Some(&requested) {
                    self.terminal_resize_changed_at.remove(&session_id);
                    self.flush_terminal_resize(session_id);
                } else if !self.terminal_streams.is_watching(session_id)
                    && !self.pty_terminals.has_live(session_id)
                {
                    self.refresh_session_output(session_id);
                }
            }
        }
    }

    pub(crate) fn request_terminal_resize(
        &mut self,
        session_id: Uuid,
        size: (u16, u16),
    ) -> Option<Duration> {
        if self.terminal_resize_requested.get(&session_id) != Some(&size) {
            self.terminal_resize_requested.insert(session_id, size);
            self.terminal_resize_changed_at
                .insert(session_id, Instant::now());
        }
        self.flush_terminal_resize(session_id)
    }

    pub(crate) fn flush_terminal_resize(&mut self, session_id: Uuid) -> Option<Duration> {
        if self.is_layout_dragging() {
            return None;
        }
        if self.session_launch_running(session_id)
            || self
                .background_tasks
                .contains(&BackgroundKey::TerminalResize(session_id))
        {
            return None;
        }
        let size = self.terminal_resize_requested.get(&session_id).copied()?;
        let applied = self.terminal_resize_applied.get(&session_id).copied();
        if applied == Some(size) {
            return None;
        }
        if applied.is_some() {
            if let Some(changed) = self.terminal_resize_changed_at.get(&session_id) {
                let held = changed.elapsed();
                if held < TERMINAL_RESIZE_SETTLE {
                    return Some(TERMINAL_RESIZE_SETTLE - held);
                }
            }
        }
        if self.pty_terminals.has_live(session_id) {
            if self.pty_terminals.resize(session_id, size) {
                self.terminal_resize_applied.insert(session_id, size);
            }
            return None;
        }
        let tmux_name = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id && session.status == SessionStatus::Active)
            .map(|session| session.tmux_name.clone())?;
        self.spawn_background(BackgroundKey::TerminalResize(session_id), move || {
            BackgroundResult::TerminalResized {
                session_id,
                size,
                result: tmux_resize(&tmux_name, size).map_err(|error| error.to_string()),
            }
        });
        None
    }

    /// With per-session path cache partitioning, switching focus preserves
    /// previously resolved paths in terminal_path_caches.
    pub(crate) fn switch_terminal_path_cache(&mut self, session_id: Uuid) {
        if self.resolved_paths_session == Some(session_id) {
            return;
        }
        if let Some(prev) = self.resolved_paths_session {
            if !self.resolved_paths.is_empty() {
                self.terminal_path_caches
                    .insert(prev, std::mem::take(&mut self.resolved_paths));
            }
        }
        self.resolved_paths = self
            .terminal_path_caches
            .get(&session_id)
            .cloned()
            .unwrap_or_default();
        self.negative_path_probed_at.clear();
        self.resolved_paths_session = Some(session_id);
        self.resolved_paths_generation += 1;
    }

    /// Hand the wheel over the pane to a CLI on the alternate screen, which
    /// keeps its own history; tmux has none for the pane's scroll area to show
    /// (change 355). The scroll is taken out of the frame's input so the scroll
    /// area underneath stays put, and the remainder of a notch carries into
    /// the next frame so a slow trackpad still scrolls.
    pub(crate) fn forward_terminal_wheel(
        &mut self,
        ui: &egui::Ui,
        session_id: Uuid,
        cursor: Option<TerminalCursor>,
        pane: egui::Vec2,
        cell: egui::Vec2,
    ) {
        let Some(cursor) = cursor.filter(|cursor| cursor.mouse.alternate) else {
            return;
        };
        let pane = egui::Rect::from_min_size(ui.cursor().min, pane);
        if !ui.rect_contains_pointer(pane) {
            return;
        }
        let delta = ui.input_mut(|input| std::mem::replace(&mut input.smooth_scroll_delta.y, 0.0));
        let carry_id = egui::Id::unique(("terminal-wheel-carry", session_id));
        let carried = ui
            .data(|data| data.get_temp::<f32>(carry_id))
            .unwrap_or(0.0)
            + delta;
        let notches = (carried / cell.y.max(1.0)).trunc();
        ui.data_mut(|data| data.insert_temp(carry_id, carried - notches * cell.y.max(1.0)));
        // The cell under the pointer, inside the frame's 8-point margin.
        let pointer = ui
            .input(|input| input.pointer.hover_pos())
            .unwrap_or(pane.min);
        let column = ((pointer.x - pane.min.x - 8.0) / cell.x).max(0.0) as u16;
        let row = (((pointer.y - pane.min.y - 8.0) / cell.y).max(0.0) as u16)
            .min(cursor.pane_rows.saturating_sub(1));
        let input = terminal_wheel_input(cursor.mouse, notches as i32, column, row);
        self.queue_terminal_input(session_id, input);
    }

    /// Asks the pane drawn from captured text to show its last line: the 「最新へ」
    /// button, and typing, which answers there and not where a reader scrolled to.
    pub(crate) fn show_newest_terminal_line(&mut self, session_id: Uuid) {
        let last = self.terminal_total_lines(session_id).saturating_sub(1);
        self.terminal_search
            .entry(session_id)
            .or_default()
            .scroll_to = Some(last);
    }

    pub(crate) fn queue_terminal_input(&mut self, session_id: Uuid, input: Vec<TerminalInput>) {
        if input.is_empty() {
            return;
        }
        let Some(session) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
        else {
            return;
        };
        if session.status != SessionStatus::Active {
            return;
        }
        self.terminal_input_queue
            .entry(session_id)
            .or_default()
            .extend(input);
        self.last_terminal_input = Some(Instant::now());
        self.record_session_activity(session_id, now());
        self.flush_terminal_input(session_id);
    }
}

/// Looking through what a session has already said.
impl OperonApp {
    /// Catch `⌘F` and `Esc` before the pane reads its events.
    ///
    /// `consume_key` removes the event, which is the whole of "the agent never
    /// receives it": the pane reads whatever is left, and this is not left.
    pub(crate) fn handle_terminal_search_keys(&mut self, ctx: &egui::Context) {
        let Some(session_id) = self.selected_session else {
            return;
        };
        if self.dialog_is_open()
            || self.page == Page::Settings
            || self.page == Page::Browser
            || (self.page == Page::Sessions
                && (self.session_library_open
                    || self
                        .workspace
                        .active()
                        .is_some_and(|tab| !matches!(tab, WorkspaceTab::Session(_)))))
        {
            // A dialog, non-terminal page, or active editor/browser tab owns
            // the keyboard rather than the terminal find bar.
            return;
        }
        if self.chord_consumed(ctx, "terminal.find") {
            self.pty_terminals.maybe_sync_history(session_id, true);
            let search = self.terminal_search.entry(session_id).or_default();
            search.open = true;
            search.needs_focus = true;
            // A closed bar is not searched when the buffer moves, so the
            // count it kept is the one from when it closed.
            self.refresh_terminal_search(session_id);
        }
        let (open, composing) = self
            .terminal_search
            .get(&session_id)
            .map_or((false, false), |search| (search.open, search.composing));
        // An Esc that cancels a conversion arrives beside the IME's own events
        // and is the IME's, not a request to close.
        let conversion_moved = ctx.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Ime(egui::ImeEvent::Preedit { .. } | egui::ImeEvent::Commit(_))
                )
            })
        });
        if !open {
            return;
        }
        if composing || conversion_moved {
            // egui takes the keyboard from a focused field on any Esc, before
            // this runs, so the field asks for it back.
            if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
                if let Some(search) = self.terminal_search.get_mut(&session_id) {
                    search.needs_focus = true;
                }
            }
        } else if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.close_terminal_search(session_id);
        }
    }

    /// Gives a pane the keyboard someone going to its session asked for, once,
    /// so that they can type straight away.
    ///
    /// The Enter or Space that pressed a tab or a row is still among this
    /// frame's events, and a pane with the keyboard reads them all as typing:
    /// it would answer whatever the agent is asking. The pane waits a frame
    /// then. Coming from another pane nothing was pressed, and what follows
    /// the chord in the same frame is typing.
    pub(crate) fn honour_terminal_focus_request(
        &mut self,
        session: &Session,
        pane: &egui::Response,
    ) {
        if self.terminal_focus_request != Some(session.id) {
            return;
        }
        let pressed_by_key = pane.ctx.input(|input| {
            input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space)
        }) && pane
            .ctx
            .memory(|memory| memory.focused())
            .is_some_and(|id| {
                !self
                    .store
                    .sessions
                    .iter()
                    .any(|session| id == egui::Id::unique(("terminal-pane", session.id)))
            });
        if pressed_by_key {
            pane.ctx.request_repaint();
            return;
        }
        self.terminal_focus_request = None;
        if session.status == SessionStatus::Active && !pane.has_focus() {
            pane.request_focus();
        }
    }

    /// Close the bar and give the keyboard back to the pane: the field that
    /// held it is no longer drawn.
    pub(crate) fn close_terminal_search(&mut self, session_id: Uuid) {
        if let Some(search) = self.terminal_search.get_mut(&session_id) {
            search.open = false;
            search.composing = false;
            search.scroll_to = None;
        }
        self.terminal_focus_request = Some(session_id);
    }

    /// Recompute where the query occurs.
    ///
    /// Called when the query changes and when the buffer does, never per frame:
    /// the pane holds fifty thousand lines and this walks all of them.
    pub(crate) fn refresh_terminal_search(&mut self, session_id: Uuid) {
        let Some(search) = self.terminal_search.get(&session_id) else {
            return;
        };
        if !search.open {
            return;
        }
        let query = search.query.clone();
        let matches = if let Some(found) = self.pty_terminals.search_matches(session_id, &query) {
            found
        } else {
            self.terminal_layouts
                .get(&session_id)
                .map(|lines| terminal_search_matches(lines, &query))
                .unwrap_or_default()
        };
        let Some(search) = self.terminal_search.get_mut(&session_id) else {
            return;
        };
        // The current match keeps its index rather than its line number. Output
        // arriving underneath a search moves every line; the third match is
        // still the third match.
        search.current = search.current.min(matches.len().saturating_sub(1));
        search.matches = matches;
    }

    pub(crate) fn step_terminal_search(&mut self, session_id: Uuid, forward: bool) {
        let Some(search) = self.terminal_search.get_mut(&session_id) else {
            return;
        };
        if search.matches.is_empty() {
            return;
        }
        let last = search.matches.len() - 1;
        search.current = if forward {
            if search.current >= last {
                0
            } else {
                search.current + 1
            }
        } else if search.current == 0 {
            last
        } else {
            search.current - 1
        };
        search.scroll_to = Some(search.matches[search.current].line);
    }
}

pub(crate) fn terminal_search_overlay_from<'a>(
    search: Option<&'a TerminalSearch>,
    palette: &'a Palette,
) -> TerminalSearchOverlay<'a> {
    let scroll_to = search.and_then(|search| search.scroll_to);
    match search {
        Some(search) if search.open && !search.matches.is_empty() => TerminalSearchOverlay {
            matches: &search.matches,
            current: Some(search.current),
            scroll_to,
            palette,
        },
        _ => TerminalSearchOverlay {
            matches: &[],
            current: None,
            scroll_to,
            palette,
        },
    }
}

impl OperonApp {
    /// Puts `text` into a session as a paste, after whatever is half typed in
    /// its pane.
    pub(crate) fn paste_into_terminal(&mut self, session_id: Uuid, text: &str) {
        self.send_what_is_half_typed();
        if self.pty_terminals.paste_text(session_id, text) {
            self.record_session_activity(session_id, now());
        } else {
            self.queue_terminal_input(session_id, vec![TerminalInput::Paste(text.to_owned())]);
        }
    }

    /// Whatever is pasted next was meant to come after it.
    fn send_what_is_half_typed(&mut self) {
        crate::text_input::with(crate::text_input::TextInput::interrupt_pane);
        self.send_abandoned_compositions();
    }

    /// Sends a composition a pane lost the keyboard with to that pane. A
    /// session closed in the meantime has nowhere to take it.
    pub(crate) fn send_abandoned_compositions(&mut self) {
        for (session_id, text) in crate::text_input::take_abandoned() {
            self.terminal_preedits.remove(&session_id);
            if self.pty_terminals.has_live(session_id) {
                self.pty_terminals.type_bytes(session_id, text.as_bytes());
                self.record_session_activity(session_id, now());
            } else if self
                .store
                .sessions
                .iter()
                .any(|s| s.id == session_id && s.status == SessionStatus::Active)
            {
                self.queue_terminal_input(session_id, vec![TerminalInput::Text(text)]);
            }
        }
    }

    /// A live pane's output never passes through the app, so an open find bar
    /// looks for itself: at most twice a second, and only when something was
    /// drawn. The rows on screen do not tell: scrolled back at the history's
    /// limit, they stay the same while every line number moves.
    pub(crate) fn follow_terminal_search(&mut self, ctx: &egui::Context, session_id: Uuid) {
        const EVERY: f64 = 0.5;
        if !self
            .terminal_search
            .get(&session_id)
            .is_some_and(|search| search.open && !search.query.is_empty())
        {
            return;
        }
        let id = egui::Id::unique(("terminal-search-stamp", session_id));
        let now = ctx.input(|input| input.time);
        let last = ctx.data(|data| data.get_temp::<((u64, u64), f64)>(id));
        let Some(stamp) = self.pty_terminals.with_engine(session_id, |engine| {
            (engine.id(), engine.content_generation())
        }) else {
            return;
        };
        if last.is_some_and(|(seen, _)| seen == stamp) {
            return;
        }
        if let Some(wait) = last.map(|(_, at)| at + EVERY - now).filter(|w| *w > 0.0) {
            // So that the last of a burst of output is still looked at.
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
            return;
        }
        ctx.data_mut(|data| data.insert_temp(id, (stamp, now)));
        self.refresh_terminal_search(session_id);
    }

    #[allow(dead_code)]
    pub(crate) fn terminal_search_overlay<'a>(
        &'a self,
        session_id: Uuid,
        palette: &'a Palette,
    ) -> TerminalSearchOverlay<'a> {
        terminal_search_overlay_from(self.terminal_search.get(&session_id), palette)
    }

    /// The room the find bar takes at the end of the pane, which the terminal
    /// above it leaves free.
    pub(crate) fn terminal_find_bar_height(&self, ui: &egui::Ui, session_id: Uuid) -> f32 {
        let open = self
            .terminal_search
            .get(&session_id)
            .is_some_and(|search| search.open);
        if open {
            2.0 * SPACE_XS + ui.spacing().item_spacing.y + CONTROL_HEIGHT_SMALL
        } else {
            0.0
        }
    }

    /// The bar: one row, under the pane, the way a browser does it.
    pub(crate) fn ui_terminal_search(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        session_id: Uuid,
    ) {
        let Some(search) = self.terminal_search.get(&session_id) else {
            return;
        };
        if !search.open {
            return;
        }
        let mut query = search.query.clone();
        let needs_focus = search.needs_focus;
        let mut composing = search.composing;
        let total = search.matches.len();
        let current = search.current;
        let count = if query.trim().is_empty() {
            String::new()
        } else if total == 0 {
            tr("一致しません").into()
        } else {
            tf!("{p0} / {p1}", p0 = current + 1, p1 = total)
        };
        let mut changed = false;
        let mut step = None;
        let mut close = false;

        ui.add_space(SPACE_XS);
        let row = egui::vec2(ui.available_width(), CONTROL_HEIGHT_SMALL);
        let across = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(row, across, |ui| {
            // In a narrow pane the field gives way, then the count: the steps
            // and the close button are always there.
            const FIELD_LEAST: f32 = 60.0;
            let gap = ui.spacing().item_spacing.x;
            let said = text_width(ui, &count, 12.0).max(text_width(ui, tr("一致しません"), 12.0));
            let icon = text_width(ui, ICON_SEARCH, 13.5) + gap;
            let left = ui.available_width() - icon - 3.0 * (CONTROL_HEIGHT_SMALL + gap);
            let counted = left - said - gap >= FIELD_LEAST;
            let field_width = if counted { left - said - gap } else { left };
            ui.label(
                RichText::new(ICON_SEARCH)
                    .size(13.5)
                    .color(palette.text_muted),
            );
            // No return key: a single-line field gives up the keyboard on
            // Enter by default, and here Enter means "next", again and again.
            let field = ui.add(
                egui::TextEdit::singleline(&mut query)
                    .desired_width(field_width.clamp(0.0, 240.0))
                    .hint_text(tr("スクロールバックを検索"))
                    .return_key(None),
            );
            if needs_focus {
                field.request_focus();
            }
            if field.changed() {
                changed = true;
            }
            // Enter only means "next" once the conversion is committed: a
            // preedit is not yet text (change 014), and the Enter that commits
            // it is the IME's (lesson 016).
            if field.has_focus() {
                let (stepped, still_composing) =
                    ui.input(|input| find_bar_step(&input.events, composing));
                step = stepped;
                composing = still_composing;
                ui.input_mut(|input| {
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                    input.consume_key(egui::Modifiers::SHIFT, egui::Key::Enter);
                });
            } else {
                composing = false;
            }
            if counted {
                ui.label(RichText::new(count).size(12.0).color(palette.text_muted));
            }
            if ui
                .add_enabled_ui(total > 0, |ui| {
                    small_icon_button(ui, palette, ICON_PREVIOUS, tr("前の一致"))
                })
                .inner
                .clicked()
            {
                step = Some(false);
            }
            if ui
                .add_enabled_ui(total > 0, |ui| {
                    small_icon_button(ui, palette, ICON_NEXT, tr("次の一致"))
                })
                .inner
                .clicked()
            {
                step = Some(true);
            }
            if small_icon_button(ui, palette, ICON_CLOSE, tr("検索を閉じる")).clicked() {
                close = true;
            }
        });

        if let Some(search) = self.terminal_search.get_mut(&session_id) {
            search.query = query;
            search.needs_focus = false;
            search.composing = composing;
        }
        if changed {
            if let Some(search) = self.terminal_search.get_mut(&session_id) {
                search.current = 0;
                search.scroll_to = None;
            }
            self.refresh_terminal_search(session_id);
            if let Some(search) = self.terminal_search.get_mut(&session_id) {
                search.scroll_to = search.matches.first().map(|found| found.line);
            }
        }
        if let Some(forward) = step {
            self.step_terminal_search(session_id, forward);
        }
        if close {
            self.close_terminal_search(session_id);
        }
    }

    pub(crate) fn send_recent_terminal_error_to_agent(&mut self, session_id: Uuid) {
        let pty_text = self.pty_terminals.plain_text(session_id);
        let err_block = pty_text
            .as_deref()
            .and_then(extract_recent_terminal_error)
            .or_else(|| {
                self.session_output
                    .get(&session_id)
                    .and_then(|out| extract_recent_terminal_error(out))
            });
        let Some(err_block) = err_block else {
            self.notice = Some(tr("直近のターミナル出力にエラーは見つかりませんでした。").into());
            return;
        };
        let Some(s) = self.store.sessions.iter().find(|s| s.id == session_id) else {
            return;
        };
        let tid = if self.has_an_agent(s) {
            s.id
        } else if let Some(t) = self.diff_comment_target(s.project_id) {
            t.id
        } else {
            self.notice = Some(
                tr("このプロジェクトで動いているエージェントのセッションがありません。").into(),
            );
            return;
        };
        if let Some(refusal) = self.agent_send_refusal(tid) {
            self.notice = Some(refusal.into());
            return;
        }
        let text = format!("```\n{err_block}\n```");
        self.send_to_agent(tid, AgentSend::TerminalError, move || text);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn try_ui_vt_terminal_pane(
        &mut self,
        ui: &mut egui::Ui,
        session: &Session,
        split: bool,
        focused: bool,
        terminal_id: egui::Id,
        terminal_w: f32,
        terminal_height: f32,
        cell: egui::Vec2,
        palette: &Palette,
    ) -> bool {
        let session_id = session.id;
        let is_live = self.pty_terminals.has_live(session_id);
        let use_static_vt = !is_live && session.status != SessionStatus::Active;
        if use_static_vt {
            if let Some(last) = self.session_observer.take_last_screen(session_id) {
                self.set_session_output(session_id, last.output, last.cursor);
            }
            if let Some(output) = self.session_output.get(&session_id) {
                let viewport = egui::vec2(
                    (terminal_w - 16.0).max(1.0),
                    (terminal_height - 18.0).max(1.0),
                );
                let grid_size = terminal_grid_size(viewport, cell);
                let revision = self
                    .terminal_output_generations
                    .get(&session_id)
                    .copied()
                    .unwrap_or_default();
                self.pty_terminals
                    .ensure_static(session_id, revision, output, grid_size);
            }
        }
        if !is_live && !(use_static_vt && self.session_output.contains_key(&session_id)) {
            return false;
        }
        self.ui_live_pty_terminal_pane(
            ui,
            session,
            split,
            focused,
            terminal_id,
            terminal_w,
            terminal_height,
            cell,
            palette,
        );
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ui_live_pty_terminal_pane(
        &mut self,
        ui: &mut egui::Ui,
        session: &Session,
        split: bool,
        focused: bool,
        terminal_id: egui::Id,
        terminal_w: f32,
        terminal_height: f32,
        cell: egui::Vec2,
        palette: &Palette,
    ) {
        let session_id = session.id;
        let is_active = session.status == SessionStatus::Active;
        let is_live = self.pty_terminals.has_live(session_id);
        // The grid is as large as without the find bar, which only covers it.
        let find_bar = self.terminal_find_bar_height(ui, session_id);
        let shown_height = terminal_height - find_bar;
        let grid_shown = (shown_height - 18.0).max(1.0);
        let pane = egui::vec2(terminal_w, shown_height);
        let mut pty_normal_scroll_notches: i32 = 0;
        let pane_rect = egui::Rect::from_min_size(ui.cursor().min, pane);
        if ui.rect_contains_pointer(pane_rect) {
            let delta =
                ui.input_mut(|input| std::mem::replace(&mut input.smooth_scroll_delta.y, 0.0));
            if delta.abs() > 0.0 {
                let carry_id = egui::Id::unique(("terminal-wheel-carry", session_id));
                let step_y = cell.y.max(1.0);
                let carried = ui
                    .data(|data| data.get_temp::<f32>(carry_id))
                    .unwrap_or(0.0)
                    + delta;
                let notches = (carried / step_y).trunc();
                ui.data_mut(|data| data.insert_temp(carry_id, carried - notches * step_y));
                let notch_i = notches as i32;
                if notch_i != 0 {
                    if is_live && is_active {
                        let mouse = self.pty_terminals.probe_inner_mouse(session_id);
                        if mouse.alternate {
                            let pointer = ui
                                .input(|input| input.pointer.hover_pos())
                                .unwrap_or(pane_rect.min);
                            let column =
                                ((pointer.x - pane_rect.min.x - 8.0) / cell.x).max(0.0) as u16;
                            let max_rows =
                                (terminal_height / cell.y.max(1.0)).floor().max(1.0) as u16;
                            let search = terminal_search_overlay_from(
                                self.terminal_search.get(&session_id),
                                palette,
                            );
                            let behind = self.pty_terminals.with_engine(session_id, |engine| {
                                rows_behind_find_bar(engine, &search, grid_shown, cell.y)
                            });
                            let behind = behind.filter(|_| find_bar > 0.0).unwrap_or_default();
                            let top = pane_rect.min.y + 8.0 - behind;
                            let row = (((pointer.y - top) / cell.y).max(0.0) as u16)
                                .min(max_rows.saturating_sub(1));
                            let bytes = terminal_vt_wheel_bytes(mouse, notch_i, column, row);
                            self.pty_terminals.write_bytes(session_id, &bytes);
                        } else {
                            pty_normal_scroll_notches = notch_i;
                        }
                    } else {
                        pty_normal_scroll_notches = notch_i;
                    }
                }
            }
        }
        if is_live && is_active {
            self.pty_terminals
                .maybe_sync_history(session_id, pty_normal_scroll_notches > 0);
        }
        if pty_normal_scroll_notches != 0 {
            self.pending_prompt_scroll.remove(&session_id);
        }
        if let Some(pending) = self.pending_prompt_scroll.get(&session_id).cloned() {
            if !is_live {
                self.pending_prompt_scroll.remove(&session_id);
            } else {
                let current_epoch = self.pty_terminals.history_sync_epoch(session_id);
                let epoch_advanced = current_epoch.output_epoch != pending.last_epoch.output_epoch
                    || current_epoch.history_sync_seq != pending.last_epoch.history_sync_seq;
                let timed_out = pending.requested_at.elapsed() >= Duration::from_secs(2);
                if epoch_advanced || timed_out {
                    let lines = self.pty_terminals.plain_lines(session_id);
                    let total_lines = lines.as_ref().map_or(0, Vec::len);
                    let found = lines.as_deref().and_then(|lines| pending.line_in(lines));
                    if let Some(line) = found {
                        let bounded = line.min(total_lines.saturating_sub(1));
                        let search = self.terminal_search.entry(session_id).or_default();
                        search.scroll_to = Some(bounded);
                        if !current_epoch.history_syncing || timed_out {
                            self.pending_prompt_scroll.remove(&session_id);
                        } else if let Some(slot) = self.pending_prompt_scroll.get_mut(&session_id) {
                            slot.last_epoch = current_epoch;
                            slot.already_matched = true;
                            ui.ctx().request_repaint_after(Duration::from_millis(50));
                        }
                    } else if !current_epoch.history_syncing || timed_out {
                        self.pending_prompt_scroll.remove(&session_id);
                        if !pending.already_matched {
                            if lines.as_deref().is_some_and(|l| !l.is_empty())
                                && pending.provider.is_some()
                            {
                                self.notice_lost_prompt();
                            } else {
                                let bounded =
                                    pending.recorded_line.min(total_lines.saturating_sub(1));
                                let search = self.terminal_search.entry(session_id).or_default();
                                search.scroll_to = Some(bounded);
                            }
                        }
                    } else if let Some(slot) = self.pending_prompt_scroll.get_mut(&session_id) {
                        slot.last_epoch = current_epoch;
                        ui.ctx().request_repaint_after(Duration::from_millis(50));
                    }
                } else if !current_epoch.history_syncing && pending.already_matched {
                    self.pending_prompt_scroll.remove(&session_id);
                } else {
                    ui.ctx().request_repaint_after(Duration::from_millis(50));
                }
            }
        }
        self.follow_terminal_search(ui.ctx(), session_id);

        let search_overlay =
            terminal_search_overlay_from(self.terminal_search.get(&session_id), palette);
        let search_scroll_to = search_overlay.scroll_to;
        let no_paths = HashMap::new();
        let resolved_paths_ref: &HashMap<String, Option<PathBuf>> = if focused {
            &self.resolved_paths
        } else if let Some(cache) = self.terminal_path_caches.get(&session_id) {
            cache
        } else {
            &no_paths
        };
        let theme = self.store.theme;
        // Read this frame's composition before painting it.
        let was_preediting = sync_terminal_preedit(
            ui.ctx(),
            terminal_id,
            &mut self.terminal_preedits,
            session_id,
        );
        let preedit_for_paint = if ui.ctx().memory(|m| m.has_focus(terminal_id)) {
            self.terminal_preedits
                .get(&session_id)
                .cloned()
                .unwrap_or_default()
        } else {
            String::new()
        };

        let border = if split {
            egui::Stroke::new(
                2.0_f32,
                if focused {
                    palette.accent
                } else {
                    palette.terminal_border
                },
            )
        } else {
            egui::Stroke::new(1.0_f32, palette.terminal_border)
        };
        let grid_cache = &mut self.terminal_grid_cache;
        let pane_focused_for_cursor =
            focused && is_active && ui.ctx().memory(|m| m.has_focus(terminal_id));
        let draw_cursor = is_active && is_live;
        let terminal = egui::Frame::default()
            .fill(palette.terminal_bg)
            .stroke(border)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                let viewport = egui::vec2(ui.available_width(), grid_shown);
                ui.set_min_size(viewport);
                let mut unresolved = Vec::new();
                let paint = self.pty_terminals.with_engine(session_id, |engine| {
                    if let Some(target_line) = search_scroll_to {
                        engine.scroll_to_absolute_line(target_line);
                    }
                    if pty_normal_scroll_notches != 0 {
                        engine.scroll_lines(pty_normal_scroll_notches);
                    }
                    // What is being composed is drawn at the cursor.
                    if !was_preediting && !preedit_for_paint.is_empty() {
                        engine.scroll_to_bottom();
                    }
                    let behind_find_bar = if find_bar > 0.0 {
                        rows_behind_find_bar(engine, &search_overlay, viewport.y, cell.y)
                    } else {
                        0.0
                    };
                    paint_terminal_grid(
                        ui,
                        engine,
                        viewport,
                        behind_find_bar,
                        cell,
                        pane_focused_for_cursor,
                        draw_cursor,
                        &preedit_for_paint,
                        search_overlay,
                        &mut TerminalLinkOverlay {
                            resolved: resolved_paths_ref,
                            unresolved: &mut unresolved,
                            palette,
                            raw_output: None,
                        },
                        theme,
                        grid_cache,
                        palette,
                    )
                });
                (paint, unresolved)
            });
        let terminal_rect = terminal.response.rect;
        let (live_paint, unresolved) = terminal.inner;
        let jump = egui::Rect::from_min_size(
            terminal_rect.right_bottom() - egui::vec2(106.0, 36.0),
            egui::vec2(84.0, CONTROL_HEIGHT_SMALL),
        );

        if live_paint.is_some() {
            if let Some(search) = self.terminal_search.get_mut(&session_id) {
                search.scroll_to = None;
            }
        }
        self.ui_terminal_search(ui, palette, session_id);
        if is_live {
            let whole = terminal_rect.size() + egui::vec2(0.0, find_bar);
            if let Some(wait) =
                self.request_terminal_resize(session_id, terminal_grid_size(whole, cell))
            {
                ui.ctx().request_repaint_after(wait);
            }
        }
        if focused {
            self.unresolved_paths.extend(unresolved.iter().cloned());
        }
        for path in unresolved {
            self.unresolved_pane_paths.push((session_id, path));
        }

        let terminal_response =
            ui.interact(terminal_rect, terminal_id, egui::Sense::click_and_drag());
        let modifiers = ui.input(|input| input.modifiers);
        let has_open_modifier = super::screens::is_terminal_open_modifier(&modifiers);
        if !focused && terminal_response.has_focus() {
            terminal_response.surrender_focus();
        }
        let has_focus = terminal_response.has_focus();

        if let Some(paint) = live_paint.as_ref() {
            // A click that closes a menu is meant for nothing else.
            let menu_open = self.terminal_context_menu.is_some() || self.terminal_link_menu_open();
            let program_tracks_mouse =
                is_active && !menu_open && self.pty_terminals.program_tracks_mouse(session_id);
            let tracker = self.terminal_click_trackers.entry(session_id).or_default();
            let outcome = self.pty_terminals.with_engine(session_id, |engine| {
                handle_terminal_grid_interaction(
                    ui,
                    &terminal_response,
                    terminal_id.with("scrollbar"),
                    paint,
                    cell,
                    engine,
                    tracker,
                    modifiers,
                    has_open_modifier,
                    has_focus,
                    Some(jump),
                    program_tracks_mouse,
                )
            });
            if let Some(outcome) = outcome {
                if !outcome.reports.is_empty() {
                    // The program may take a click as a move of its cursor.
                    if ui.input(|input| {
                        input.pointer.primary_pressed() || input.pointer.primary_released()
                    }) {
                        self.send_what_is_half_typed();
                    }
                    self.pty_terminals
                        .write_bytes(session_id, outcome.reports.as_bytes());
                }
                if !outcome.hover.is_empty() {
                    self.pty_terminals.write_hover(session_id, &outcome.hover);
                }
                if let Some(kind) = outcome.open_target {
                    self.open_clicked_terminal_target_for(session_id, &modifiers, kind);
                }
                if let Some((kind, pos)) = outcome.open_path_menu {
                    self.terminal_context_menu = None;
                    self.open_terminal_path_menu(session_id, &kind, Some(pos));
                }
                if let Some(pos) = outcome.open_context_menu {
                    self.clear_terminal_path_menu();
                    self.terminal_context_menu = Some((session_id, pos));
                }
                if outcome.should_focus && !has_focus {
                    terminal_response.request_focus();
                }
            }
            if !menu_open && paint.hovered_target.is_some() {
                terminal_response
                    .clone()
                    .on_hover_text(tr("クリックでメニュー / ⌘クリックで開く"));
            }
        }

        self.honour_terminal_focus_request(session, &terminal_response);
        self.ui_terminal_path_menu(ui, session_id);
        self.ui_terminal_context_menu(ui, session_id, session.status == SessionStatus::Active);

        let padded = egui::Rect::from_min_max(
            egui::pos2(terminal_rect.min.x + 8.0, terminal_rect.min.y + 8.0),
            egui::pos2(terminal_rect.max.x - 8.0, terminal_rect.max.y - 8.0),
        );
        let fallback = egui::Rect::from_min_size(padded.min, cell).intersect(padded);
        let anchor = live_paint
            .as_ref()
            .and_then(|paint| paint.caret_anchor)
            .unwrap_or(fallback);

        let preedit = self
            .terminal_preedits
            .get(&session_id)
            .cloned()
            .unwrap_or_default();

        if terminal_response.has_focus() {
            if is_active {
                crate::text_input::claim_pane(terminal_id, session_id);
                // The candidate window follows the clause being converted.
                let anchor = terminal_preedit_anchor(ui.ctx(), padded, anchor, cell, &preedit);
                ui.ctx().output_mut(|output| {
                    output.ime = Some(egui::output::IMEOutput {
                        purpose: egui::IMEPurpose::Normal,
                        rect: anchor,
                        cursor_rect: anchor,
                        should_interrupt_composition: false,
                    });
                });
                ui.memory_mut(|memory| {
                    memory.set_focus_lock_filter(
                        terminal_id,
                        egui::EventFilter {
                            tab: true,
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            escape: true,
                        },
                    );
                });
                let mode = self.pty_terminals.live_mode(session_id).unwrap_or_default();
                let prefixes = self.pty_terminals.prefixes(session_id);
                let vt_input = terminal_vt_events(ui.ctx(), was_preediting, mode, prefixes);
                if vt_input.copy_requested {
                    if let Some(selected) = self.pty_terminals.selected_text(session_id) {
                        if !selected.is_empty() {
                            ui.ctx().copy_text(selected);
                            self.notice_briefly(tr("選択範囲をコピーしました。"));
                        }
                    }
                }
                if !vt_input.typed.is_empty() {
                    self.record_session_activity(session_id, now());
                }
                self.pty_terminals.type_all(session_id, vt_input.typed);
            } else if ui.input(|input| {
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Copy))
            }) {
                if let Some(selected) = self.pty_terminals.selected_text(session_id) {
                    if !selected.is_empty() {
                        ui.ctx().copy_text(selected);
                        self.notice_briefly(tr("選択範囲をコピーしました。"));
                    }
                }
            }
        }

        if ui
            .put(
                jump,
                egui::Button::new(
                    RichText::new(format!("{ICON_NEXT} {}", tr("最新へ")))
                        .size(11.5)
                        .color(palette.text_muted),
                )
                .fill(palette.raised)
                .sense(egui::Sense::click_and_drag()),
            )
            .on_hover_text(tr("ターミナルの最新行へ移動"))
            .clicked()
        {
            let _ = self
                .pty_terminals
                .with_engine(session_id, |engine| engine.scroll_to_bottom());
            if is_live && is_active {
                let mouse = self.pty_terminals.probe_inner_mouse(session_id);
                let cli_goes = mouse.alternate && self.move_full_screen_cli(session_id, None, None);
                if mouse.alternate && mouse.tracking && !cli_goes {
                    let cols = ((terminal_rect.width() - 16.0) / cell.x.max(1.0))
                        .floor()
                        .max(1.0) as u16;
                    let rows = ((terminal_rect.height() - 16.0) / cell.y.max(1.0))
                        .floor()
                        .max(1.0) as u16;
                    let one_notch = terminal_vt_wheel_bytes(mouse, -1, cols / 2, rows / 2);
                    if !one_notch.is_empty() {
                        self.pty_terminals
                            .write_bytes(session_id, &one_notch.repeat(64));
                    }
                }
            }
            ui.ctx().request_repaint();
        }
    }

    pub(crate) fn ui_terminal_context_menu(
        &mut self,
        ui: &mut egui::Ui,
        session_id: Uuid,
        is_active: bool,
    ) {
        let Some((owner, pos)) = self.terminal_context_menu else {
            return;
        };
        if owner != session_id {
            return;
        }
        let selected = self
            .pty_terminals
            .selected_text(session_id)
            .filter(|text| !text.is_empty());
        let resolved_file_menu = selected.as_deref().and_then(|text| {
            let (candidate, line) = extract_selected_terminal_path(text)?;
            let cached = if self.resolved_paths_session == Some(session_id) {
                self.resolved_paths.get(&candidate).cloned()
            } else {
                self.terminal_path_caches
                    .get(&session_id)
                    .and_then(|cache| cache.get(&candidate))
                    .cloned()
            };
            match cached {
                Some(Some(resolved)) => {
                    let kind = terminal_file_kind(&resolved);
                    let in_project = self
                        .resolve_file_in_session_project(session_id, &resolved)
                        .is_some();
                    let actions =
                        super::terminal_paths::terminal_path_actions_for(&resolved, in_project);
                    Some((resolved, line, kind, actions))
                }
                Some(None) => None,
                None => {
                    if self.selected_session == Some(session_id)
                        && !self.unresolved_paths.iter().any(|p| p == &candidate)
                    {
                        self.unresolved_paths.push(candidate.clone());
                    }
                    if !self
                        .unresolved_pane_paths
                        .iter()
                        .any(|(sid, p)| *sid == session_id && p == &candidate)
                    {
                        self.unresolved_pane_paths.push((session_id, candidate));
                    }
                    ui.ctx().request_repaint();
                    None
                }
            }
        });

        let selected_url = if resolved_file_menu.is_none() {
            selected
                .as_deref()
                .and_then(extract_selected_terminal_url)
                .filter(|url| sys::is_allowed_external_url(url))
        } else {
            None
        };

        let screen = ui.ctx().content_rect();
        let file_count = resolved_file_menu
            .as_ref()
            .map_or(0, |(_, _, _, actions)| actions.len());
        let url_count = if selected_url.is_some() {
            super::terminal_paths::TERMINAL_URL_ACTIONS.len()
        } else {
            0
        };
        let can_paste = is_active && self.pty_terminals.has_live(session_id);
        let item_count =
            file_count + url_count + usize::from(selected.is_some()) + 1 + usize::from(can_paste);
        let menu_width = 248.0_f32.min((screen.width() - 2.0 * SPACE_SM).max(160.0));
        let est_height = (item_count as f32 * (CONTROL_HEIGHT + 2.0) + 24.0)
            .min((screen.height() - 2.0 * SPACE_SM).max(80.0));
        let max_x = (screen.right() - menu_width - SPACE_SM).max(screen.left() + SPACE_SM);
        let max_y = (screen.bottom() - est_height - SPACE_SM).max(screen.top() + SPACE_SM);
        let clamped_pos = egui::pos2(
            pos.x.clamp(screen.left() + SPACE_SM, max_x),
            pos.y.clamp(screen.top() + SPACE_SM, max_y),
        );

        let mut action_taken = false;
        let mut chosen_file_action = None;
        let mut chosen_url_action = None;
        let palette = self.store.theme.palette();
        let shown = egui::Window::new("terminal_context_menu")
            .id(egui::Id::unique(("terminal-context-menu", session_id)))
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .constrain_to(screen)
            .frame(egui::Frame::menu(ui.style()))
            .fixed_pos(clamped_pos)
            .show(ui.ctx(), |ui| {
                if let Some((_, _, kind, actions)) = &resolved_file_menu {
                    for action in actions.iter().copied() {
                        if menu_item(ui, palette, action.icon(), action.label(*kind), false)
                            .clicked()
                        {
                            chosen_file_action = Some(action);
                            action_taken = true;
                        }
                    }
                    ui.separator();
                } else if selected_url.is_some() {
                    for action in super::terminal_paths::TERMINAL_URL_ACTIONS {
                        if menu_item(ui, palette, action.icon(), action.label(), false).clicked() {
                            chosen_url_action = Some(action);
                            action_taken = true;
                        }
                    }
                    ui.separator();
                }
                if let Some(selected) = selected {
                    if menu_item(ui, palette, ICON_COPY, tr("コピー"), false).clicked() {
                        ui.ctx().copy_text(selected);
                        self.notice_briefly(tr("選択範囲をコピーしました。"));
                        action_taken = true;
                    }
                }
                let copy_all = tr("表示中のログをすべてコピー");
                if menu_item(ui, palette, ICON_COPY, copy_all, false).clicked() {
                    let text = self.pty_terminals.plain_text(session_id).or_else(|| {
                        self.terminal_layouts
                            .get(&session_id)
                            .map(|lines| terminal_plain_text(lines))
                    });
                    if let Some(text) = text {
                        ui.ctx().copy_text(text);
                        self.notice_briefly(tr("ターミナルのログをコピーしました。"));
                    }
                    action_taken = true;
                }
                if can_paste && menu_item(ui, palette, ICON_PASTE, tr("貼り付け"), false).clicked()
                {
                    self.send_what_is_half_typed();
                    self.pty_terminals.paste_clipboard(session_id);
                    self.record_session_activity(session_id, now());
                    action_taken = true;
                }
            });
        if let (Some(action), Some((resolved, line, _, _))) =
            (chosen_file_action, resolved_file_menu)
        {
            let prev_line = self.terminal_path_menu_line;
            self.terminal_path_menu_line = line;
            self.apply_terminal_path_action(ui.ctx(), session_id, &resolved, action);
            self.terminal_path_menu_line = prev_line;
        } else if let (Some(action), Some(url)) = (chosen_url_action, selected_url) {
            self.apply_terminal_url_action(ui.ctx(), session_id, &url, action);
        }
        let menu_rect = shown.map(|shown| shown.response.rect);
        let (escape_pressed, pressed_outside) = ui.input(|input| {
            let pressed_outside = input.pointer.primary_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|at| menu_rect.is_some_and(|rect| !rect.contains(at)));
            (input.key_pressed(egui::Key::Escape), pressed_outside)
        });
        if super::terminal_paths::terminal_path_menu_closes(
            action_taken,
            escape_pressed,
            pressed_outside,
        ) {
            self.terminal_context_menu = None;
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct PendingPromptScroll {
    pub(crate) prompt: String,
    /// The agent's message to go to, when it is not the prompt itself.
    pub(crate) reply: Option<String>,
    pub(crate) recorded_line: usize,
    pub(crate) provider: Option<CliProvider>,
    pub(crate) occurrence: Option<(usize, usize)>,
    pub(crate) requested_at: Instant,
    pub(crate) last_epoch: crate::terminal::manager::PtyEpoch,
    pub(crate) already_matched: bool,
}

impl PendingPromptScroll {
    /// The line to show: the reply's, or the prompt's where no line has that.
    fn line_in(&self, lines: &[String]) -> Option<usize> {
        let prompt = prompt_turn_line_for_provider(
            lines,
            &self.prompt,
            self.recorded_line,
            self.provider,
            self.occurrence,
        );
        let reply = self.reply.as_deref().zip(self.provider);
        reply
            .and_then(|(reply, provider)| reply_line(lines, reply, prompt, provider))
            .or(prompt)
    }
}

/// The last line that begins `reply`, between the prompt at `prompt` and the
/// next one. In all of `lines` when the prompt is no longer among them.
pub(crate) fn reply_line(
    lines: &[String],
    reply: &str,
    prompt: Option<usize>,
    provider: CliProvider,
) -> Option<usize> {
    let start = ReplyStart::new(reply)?;
    let next = prompt.and_then(|prompt| {
        let prompts = extract_prompt_turns_from_screen(lines, provider);
        let mut lines = prompts.into_iter().map(|(_, line)| line);
        lines.find(|line| *line > prompt)
    });
    (prompt.map_or(0, |prompt| prompt + 1)..next.unwrap_or(lines.len()))
        .rev()
        .find(|line| start.is_shown_in(&strip_ansi_codes(&lines[*line])))
}

/// One turn as a source has it, to be merged into the 会話 list.
#[derive(Debug, Clone, Default)]
pub(crate) struct HydratedTurn {
    pub(crate) prompt: String,
    pub(crate) reply: Option<String>,
    pub(crate) line: Option<usize>,
}

impl HydratedTurn {
    fn into_turn(self, line: usize, completed: bool) -> PromptTurn {
        PromptTurn {
            turn: 0,
            prompt: self.prompt.chars().take(PROMPT_TURN_CHARS).collect(),
            reply: self.reply,
            timestamp: Instant::now(),
            line: self.line.unwrap_or(line),
            completed,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PromptHydrationStamp {
    pub(crate) pty_output_epoch: u64,
    pub(crate) static_output_generation: u64,
    pub(crate) screen_hydrated: bool,
    pub(crate) native_identity: (Option<PathBuf>, Option<String>, Option<CliProvider>),
    pub(crate) last_transcript_output: (u64, u64),
    pub(crate) transcript_path: Option<PathBuf>,
    pub(crate) transcript_len: Option<u64>,
    pub(crate) transcript_modified: Option<std::time::SystemTime>,
    pub(crate) last_transcript_probe: Option<Instant>,
    /// What was read of the transcript, with the job that reads it meanwhile.
    pub(crate) spoken: SpokenTranscript,
}

impl OperonApp {
    pub(crate) fn terminal_total_lines(&self, session_id: Uuid) -> usize {
        self.pty_terminals
            .content_line_count(session_id)
            .or_else(|| self.terminal_layouts.get(&session_id).map(Vec::len))
            .or_else(|| {
                self.terminal_fallback_layouts
                    .get(&session_id)
                    .map(Vec::len)
            })
            .unwrap_or(0)
    }

    /// Records a user prompt turn and its starting line in terminal output for timeline navigation.
    pub(crate) fn record_prompt_turn(&mut self, session_id: Uuid, prompt: String) {
        let prompt = prompt.trim();
        if prompt.is_empty() {
            return;
        }
        self.pty_terminals.maybe_sync_history(session_id, true);
        let line = self.terminal_total_lines(session_id);
        let truncated: String = prompt.chars().take(PROMPT_TURN_CHARS).collect();
        let key = normalize_prompt_key(&truncated);
        let remote_match =
            self.pending_remote_prompt
                .get(&session_id)
                .is_some_and(|(pending_key, at)| {
                    at.elapsed() <= Duration::from_secs(10) && *pending_key == key
                });
        let turns = self.session_prompt_turns.entry(session_id).or_default();
        if let Some(last) = turns.last_mut() {
            let same_prompt = normalize_prompt_key(&last.prompt) == key;
            if remote_match && !last.completed && same_prompt {
                self.pending_remote_prompt.remove(&session_id);
                if line > last.line {
                    last.line = line;
                }
                return;
            }
            // Said twice of one request. A full-screen CLI never adds a line, so
            // there only the answer tells the same request sent again.
            if same_prompt && last.line == line && !last.completed {
                return;
            }
            last.completed = true;
        }
        self.pending_remote_prompt.remove(&session_id);
        let turn_number = turns.last().map(|t| t.turn + 1).unwrap_or(1);
        if turns.len() >= PROMPT_TURNS_KEPT {
            turns.remove(0);
        }
        turns.push(PromptTurn {
            turn: turn_number,
            prompt: truncated,
            reply: None,
            timestamp: Instant::now(),
            line,
            completed: false,
        });
        self.capture_checkpoint(session_id, prompt);
    }

    /// Records a prompt delivered from Remote (`BridgeEvent::PromptSent`) and
    /// arms short-lived deduplication against the CLI's own `UserPromptSubmit`.
    pub(crate) fn record_remote_prompt_turn(&mut self, session_id: Uuid, prompt: String) {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            return;
        }
        let truncated: String = trimmed.chars().take(PROMPT_TURN_CHARS).collect();
        let key = normalize_prompt_key(&truncated);
        self.record_prompt_turn(session_id, trimmed.to_owned());
        self.pending_remote_prompt
            .insert(session_id, (key, Instant::now()));
    }

    /// Marks the latest prompt turn for a session as completed when the agent finishes working.
    pub(crate) fn mark_prompt_turn_completed(&mut self, session_id: Uuid) {
        if let Some(turns) = self.session_prompt_turns.get_mut(&session_id) {
            if let Some(last) = turns.last_mut() {
                last.completed = true;
            }
        }
    }

    /// Seeds an initial prompt turn from the session's recorded goal if no turns have been captured yet.
    pub(crate) fn ensure_initial_prompt_turn(&mut self, session_id: Uuid) {
        if self
            .session_prompt_turns
            .get(&session_id)
            .is_some_and(|turns| !turns.is_empty())
        {
            return;
        }
        let Some((goal, is_active)) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .map(|session| {
                (
                    session.goal.clone(),
                    session.status == SessionStatus::Active,
                )
            })
        else {
            return;
        };
        let goal = goal.trim();
        if !goal.is_empty() {
            let line = self.terminal_total_lines(session_id);
            self.session_prompt_turns
                .entry(session_id)
                .or_default()
                .push(PromptTurn {
                    turn: 1,
                    prompt: goal.chars().take(PROMPT_TURN_CHARS).collect(),
                    reply: None,
                    timestamp: Instant::now(),
                    line,
                    completed: !is_active,
                });
        }
    }

    /// What a session's hooks last said, while that is still recent enough to
    /// outrank the screen. A stale reading is dropped here rather than aged
    /// forward: it is the poll that then re-baselines from what is visible.
    pub(crate) fn fresh_hook_status(&self, session_id: Uuid) -> Option<&HookStatus> {
        self.hook_status
            .get(&session_id)
            .filter(|status| hook_status_is_fresh(status, Instant::now()))
    }

    pub(crate) fn sync_selected_session_prompt_turns(&mut self) {
        if self.selected_session != self.last_hydrated_selected_session {
            self.last_hydrated_selected_session = self.selected_session;
            if let Some(id) = self.selected_session {
                if let Some(stamp) = self.prompt_hydration_stamps.get_mut(&id) {
                    stamp.last_transcript_probe = None;
                }
                self.sync_prompt_turns_from_sources(id);
            }
        } else if let Some(id) = self.selected_session {
            self.sync_prompt_turns_from_sources(id);
        }
    }

    pub(crate) fn finish_prompt_turns_hydrated(
        &mut self,
        session_id: Uuid,
        transcript_path: Option<PathBuf>,
        transcript_len: Option<u64>,
        transcript_modified: Option<std::time::SystemTime>,
        spoken: SpokenTranscript,
        has_news: bool,
    ) {
        self.background_tasks
            .remove(&BackgroundKey::PromptTurnsHydrate(session_id));
        if !self.store.sessions.iter().any(|s| s.id == session_id) {
            return;
        }
        let stamp = self.prompt_hydration_stamps.entry(session_id).or_default();
        stamp.transcript_path = transcript_path;
        stamp.transcript_len = transcript_len;
        stamp.transcript_modified = transcript_modified;
        stamp.spoken = spoken;
        if has_news {
            let turns = stamp.spoken.turns.iter().cloned();
            let incoming = turns.map(|SpokenTurn { prompt, reply }| HydratedTurn {
                prompt,
                reply,
                line: None,
            });
            let incoming = incoming.collect();
            self.merge_hydrated_prompt_turns(session_id, incoming, false);
        }
    }

    /// Hydrates `session_prompt_turns` from screen scrollback (in-memory) and
    /// native CLI transcripts (background thread via `spawn_background`).
    ///
    /// Steady frames where output generation/epoch and transcript identity
    /// have not changed do zero disk I/O and zero background work.
    pub(crate) fn sync_prompt_turns_from_sources(&mut self, session_id: Uuid) {
        let Some(session_idx) = self
            .store
            .sessions
            .iter()
            .position(|session| session.id == session_id)
        else {
            return;
        };
        let pty_epoch = self.pty_terminals.output_epoch(session_id);
        let static_gen = self
            .terminal_output_generations
            .get(&session_id)
            .copied()
            .unwrap_or(0);
        let has_screen_source = pty_epoch > 0
            || static_gen > 0
            || self.pty_terminals.has_live(session_id)
            || self.session_output.contains_key(&session_id);

        let provider;
        let output_changed;
        let needs_screen_hydrate;
        let tx_provider;
        {
            let session = &self.store.sessions[session_idx];
            provider = cli_provider_for_agent(&session.agent);
            tx_provider = provider.filter(|p| {
                matches!(
                    p,
                    CliProvider::Claude | CliProvider::Codex | CliProvider::Gemini
                )
            });
            if let Some(stamp) = self.prompt_hydration_stamps.get(&session_id) {
                output_changed = pty_epoch != stamp.pty_output_epoch
                    || static_gen != stamp.static_output_generation;
                needs_screen_hydrate =
                    output_changed || (!stamp.screen_hydrated && has_screen_source);
                if !needs_screen_hydrate {
                    let Some(tx_prov) = tx_provider else {
                        return;
                    };
                    if session.native_session_path.is_none() && session.native_session_id.is_none()
                    {
                        return;
                    }
                    let identity_changed = (
                        session.native_session_path.as_deref(),
                        session.native_session_id.as_deref(),
                        Some(tx_prov),
                    ) != (
                        stamp.native_identity.0.as_deref(),
                        stamp.native_identity.1.as_deref(),
                        stamp.native_identity.2,
                    );
                    let tx_output_changed = (pty_epoch, static_gen) != stamp.last_transcript_output;
                    let is_live_status = matches!(
                        session.status,
                        SessionStatus::Active | SessionStatus::Starting | SessionStatus::Unknown
                    );
                    let due = stamp.last_transcript_probe.is_none()
                        || identity_changed
                        || (is_live_status
                            && tx_output_changed
                            && stamp
                                .last_transcript_probe
                                .is_some_and(|at| at.elapsed() >= Duration::from_millis(500)))
                        || (is_live_status
                            && stamp
                                .last_transcript_probe
                                .is_some_and(|at| at.elapsed() >= Duration::from_secs(2)));
                    if !due
                        || self
                            .background_tasks
                            .contains(&BackgroundKey::PromptTurnsHydrate(session_id))
                    {
                        return;
                    }
                }
            } else {
                output_changed = pty_epoch != 0 || static_gen != 0;
                needs_screen_hydrate = output_changed || has_screen_source;
            }
        }

        let transcript_len = {
            let stamp = self.prompt_hydration_stamps.entry(session_id).or_default();
            stamp.transcript_len
        };

        if needs_screen_hydrate {
            if let Some(stamp) = self.prompt_hydration_stamps.get_mut(&session_id) {
                stamp.pty_output_epoch = pty_epoch;
                stamp.static_output_generation = static_gen;
                stamp.screen_hydrated = true;
            }
            if let Some(provider) = provider {
                let screen_lines = self.pty_terminals.plain_lines(session_id).or_else(|| {
                    self.session_output
                        .get(&session_id)
                        .map(|out| out.lines().map(strip_ansi_codes).collect())
                });
                if let Some(lines) = screen_lines {
                    let extracted = extract_prompt_turns_from_screen(&lines, provider);
                    if !extracted.is_empty() {
                        let is_screen_primary =
                            matches!(provider, CliProvider::OpenCode | CliProvider::Grok);
                        let no_native_meta = {
                            let session = &self.store.sessions[session_idx];
                            session.native_session_path.is_none()
                                && session.native_session_id.is_none()
                        };
                        let no_transcript = transcript_len.is_none() && no_native_meta;
                        let no_turns = self
                            .session_prompt_turns
                            .get(&session_id)
                            .is_none_or(Vec::is_empty);
                        let allow_screen_add = is_screen_primary || no_transcript || no_turns;
                        let is_alternate =
                            self.pty_terminals.probe_inner_mouse(session_id).alternate;
                        if allow_screen_add {
                            let incoming = extracted
                                .into_iter()
                                .map(|(prompt, line)| HydratedTurn {
                                    prompt,
                                    reply: None,
                                    line: (!is_alternate).then_some(line),
                                })
                                .collect();
                            self.merge_hydrated_prompt_turns(session_id, incoming, true);
                        } else if !is_alternate {
                            self.refresh_prompt_turn_lines_from_screen(session_id, &extracted);
                        }
                    }
                }
            }
        }

        // Transcript hydration (`Claude`, `Codex`, `Gemini`) runs off the draw path.
        let Some(provider) = tx_provider else {
            return;
        };
        let (
            has_native_meta,
            is_live_status,
            project_id,
            worktree_path,
            native_session_cwd,
            native_path,
            native_id,
        ) = {
            let session = &self.store.sessions[session_idx];
            if session.native_session_path.is_none() && session.native_session_id.is_none() {
                return;
            }
            let stamp = self.prompt_hydration_stamps.entry(session_id).or_default();
            let identity_changed = (
                session.native_session_path.as_deref(),
                session.native_session_id.as_deref(),
                Some(provider),
            ) != (
                stamp.native_identity.0.as_deref(),
                stamp.native_identity.1.as_deref(),
                stamp.native_identity.2,
            );
            let tx_output_changed = (pty_epoch, static_gen) != stamp.last_transcript_output;
            let is_live_status = matches!(
                session.status,
                SessionStatus::Active | SessionStatus::Starting | SessionStatus::Unknown
            );
            let due = stamp.last_transcript_probe.is_none()
                || identity_changed
                || (is_live_status
                    && tx_output_changed
                    && stamp
                        .last_transcript_probe
                        .is_some_and(|at| at.elapsed() >= Duration::from_millis(500)))
                || (is_live_status
                    && stamp
                        .last_transcript_probe
                        .is_some_and(|at| at.elapsed() >= Duration::from_secs(2)));
            if !due
                || self
                    .background_tasks
                    .contains(&BackgroundKey::PromptTurnsHydrate(session_id))
            {
                return;
            }
            (
                true,
                is_live_status,
                session.project_id,
                session.worktree_path.clone(),
                session.native_session_cwd.clone(),
                session.native_session_path.clone(),
                session.native_session_id.clone(),
            )
        };
        let _ = (has_native_meta, is_live_status);

        let (known_path, known_len, known_modified, spoken) = {
            let stamp = self.prompt_hydration_stamps.entry(session_id).or_default();
            stamp.last_transcript_probe = Some(Instant::now());
            stamp.native_identity = (native_path.clone(), native_id.clone(), Some(provider));
            stamp.last_transcript_output = (pty_epoch, static_gen);
            (
                stamp.transcript_path.clone(),
                stamp.transcript_len,
                stamp.transcript_modified,
                std::mem::take(&mut stamp.spoken),
            )
        };

        let mut workspaces: Vec<PathBuf> = session_launch_roots(&self.store.projects, project_id)
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        if let Some(ref wt) = worktree_path {
            if !workspaces.contains(wt) {
                workspaces.push(wt.clone());
            }
        }
        if let Some(ref cwd) = native_session_cwd {
            if !workspaces.contains(cwd) {
                workspaces.push(cwd.clone());
            }
        }

        self.spawn_background(BackgroundKey::PromptTurnsHydrate(session_id), move || {
            let resolved_path = match provider {
                CliProvider::Gemini => native_path
                    .filter(|p| is_antigravity_conversation_transcript(p))
                    .or_else(|| {
                        native_id
                            .as_deref()
                            .and_then(|id| antigravity_conversation_transcript_path(id).ok())
                    }),
                CliProvider::Claude | CliProvider::Codex => native_path.or_else(|| {
                    let id = native_id.as_deref()?;
                    native_session_path_for_workspaces(provider, &workspaces, id)
                }),
                CliProvider::OpenCode | CliProvider::Grok => None,
            };
            let stamp = resolved_path
                .as_deref()
                .and_then(prompt_transcript_file_stamp);
            let (modified, mut len) = stamp.unwrap_or_default();
            let is_known =
                known_path == resolved_path && known_len == len && known_modified == modified;
            let (spoken, has_news) = match resolved_path.as_deref() {
                Some(path) if len.is_some() && !is_known => {
                    match spoken.read_on(path, provider) {
                        Ok(spoken) => (spoken, true),
                        Err(_) => {
                            // Not known, so that it is tried again.
                            len = None;
                            (SpokenTranscript::default(), false)
                        }
                    }
                }
                _ => (spoken, false),
            };
            BackgroundResult::PromptTurnsHydrated {
                session_id,
                transcript_path: resolved_path,
                transcript_len: len,
                transcript_modified: modified,
                spoken,
                has_news,
            }
        });
    }

    fn refresh_prompt_turn_lines_from_screen(
        &mut self,
        session_id: Uuid,
        extracted: &[(String, usize)],
    ) {
        let Some(turns) = self.session_prompt_turns.get_mut(&session_id) else {
            return;
        };
        let existing_keys: Vec<String> = turns
            .iter()
            .map(|turn| normalize_prompt_key(&original_task_from_session_goal(&turn.prompt)))
            .collect();
        let mut cursor = turns.len();
        for (prompt, line) in extracted.iter().rev() {
            let h_key = normalize_prompt_key(prompt);
            if h_key.is_empty() {
                continue;
            }
            let h_len = h_key.chars().count();
            if let Some(pos) = existing_keys[..cursor]
                .iter()
                .rposition(|e_key| e_key == &h_key || (h_len >= 12 && e_key.starts_with(&h_key)))
            {
                turns[pos].line = *line;
                cursor = pos;
            }
        }
    }

    pub(crate) fn merge_hydrated_prompt_turns(
        &mut self,
        session_id: Uuid,
        mut incoming: Vec<HydratedTurn>,
        from_screen: bool,
    ) {
        if incoming.is_empty() {
            return;
        }
        let is_working = self
            .store
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .is_some_and(|s| s.status == SessionStatus::Active)
            && self.session_activity_for(session_id) == Some(AgentActivity::Working);
        let fallback_line = self.terminal_total_lines(session_id);

        incoming.drain(..incoming.len().saturating_sub(PROMPT_TURNS_KEPT));
        let existing = self
            .session_prompt_turns
            .remove(&session_id)
            .unwrap_or_default();

        if existing.is_empty() {
            let total = incoming.len();
            let merged: Vec<PromptTurn> = incoming
                .into_iter()
                .enumerate()
                .map(|(idx, turn)| PromptTurn {
                    turn: idx + 1,
                    ..turn.into_turn(0, idx + 1 < total || !is_working)
                })
                .collect();
            self.session_prompt_turns.insert(session_id, merged);
            return;
        }

        let existing_keys: Vec<String> = existing
            .iter()
            .map(|turn| normalize_prompt_key(&original_task_from_session_goal(&turn.prompt)))
            .collect();
        let incoming_keys: Vec<(String, usize)> = incoming
            .iter()
            .map(|turn| {
                let k = normalize_prompt_key(&turn.prompt);
                let len = if from_screen { k.chars().count() } else { 0 };
                (k, len)
            })
            .collect();
        let matches_turn = |j: usize, i: usize| -> bool {
            let e_key = &existing_keys[j];
            let (h_key, h_len) = &incoming_keys[i];
            if e_key.is_empty() || h_key.is_empty() {
                return false;
            }
            e_key == h_key || (from_screen && *h_len >= 12 && e_key.starts_with(h_key.as_str()))
        };

        let m = incoming.len();
        let n = existing.len();
        let mut dp = vec![vec![0usize; n + 1]; m + 1];
        for i in (0..m).rev() {
            for j in (0..n).rev() {
                dp[i][j] = if matches_turn(j, i) {
                    1 + dp[i + 1][j + 1]
                } else {
                    dp[i + 1][j].max(dp[i][j + 1])
                };
            }
        }

        let active_old_turn = self.active_prompt_turn.get(&session_id).copied();
        let mut new_active_turn = None;
        let mut merged: Vec<PromptTurn> = Vec::with_capacity(m.max(n));
        let mut existing_iter = existing.into_iter().map(Some).collect::<Vec<_>>();
        let mut i = 0;
        let mut j = 0;
        while i < m && j < n {
            let Some(_) = existing_iter[j].as_ref() else {
                j += 1;
                continue;
            };
            let is_match = matches_turn(j, i);
            if is_match && dp[i][j] == 1 + dp[i + 1][j + 1] && dp[i + 1][j] < dp[i][j] {
                if let Some(mut turn) = existing_iter[j].take() {
                    let has_scaffolding =
                        original_task_from_session_goal(&turn.prompt) != turn.prompt;
                    if !from_screen && has_scaffolding {
                        turn.prompt = std::mem::take(&mut incoming[i].prompt);
                    }
                    if let Some(reply) = incoming[i].reply.take() {
                        turn.reply = Some(reply);
                    }
                    if let Some(screen_line) = incoming[i].line {
                        turn.line = screen_line;
                    }
                    if active_old_turn == Some(turn.turn) {
                        new_active_turn = Some(merged.len() + 1);
                    }
                    merged.push(turn);
                }
                i += 1;
                j += 1;
            } else if dp[i + 1][j] > dp[i][j + 1] {
                merged.push(std::mem::take(&mut incoming[i]).into_turn(fallback_line, true));
                i += 1;
            } else {
                if let Some(turn) = existing_iter[j].take() {
                    if active_old_turn == Some(turn.turn) {
                        new_active_turn = Some(merged.len() + 1);
                    }
                    merged.push(turn);
                }
                j += 1;
            }
        }
        while i < m {
            merged.push(std::mem::take(&mut incoming[i]).into_turn(fallback_line, true));
            i += 1;
        }
        while j < n {
            if let Some(turn) = existing_iter[j].take() {
                if active_old_turn == Some(turn.turn) {
                    new_active_turn = Some(merged.len() + 1);
                }
                merged.push(turn);
            }
            j += 1;
        }

        let trimmed_front = merged.len().saturating_sub(PROMPT_TURNS_KEPT);
        if trimmed_front > 0 {
            merged.drain(..trimmed_front);
            new_active_turn = new_active_turn
                .and_then(|t| t.checked_sub(trimmed_front))
                .filter(|t| *t >= 1);
        }
        let total = merged.len();
        for (idx, turn) in merged.iter_mut().enumerate() {
            turn.turn = idx + 1;
            if idx + 1 < total || !is_working {
                turn.completed = true;
            }
        }
        if let Some(updated_active) = new_active_turn {
            self.active_prompt_turn.insert(session_id, updated_active);
        }
        self.session_prompt_turns.insert(session_id, merged);
    }

    /// Has the terminal show where the prompt `index` of the 会話 list was sent.
    ///
    /// A full-screen CLI keeps its conversation itself, so it is the CLI that
    /// goes there (change 402). Any other pane's history is here to scroll.
    pub(crate) fn show_prompt_turn(&mut self, session_id: Uuid, index: usize) {
        self.show_turn(session_id, index, false);
    }

    /// The same for the agent's reply to it.
    pub(crate) fn show_prompt_reply(&mut self, session_id: Uuid, index: usize) {
        self.show_turn(session_id, index, true);
    }

    fn show_turn(&mut self, session_id: Uuid, index: usize, to_reply: bool) {
        let (turn, occurrence) = {
            let Some(turns) = self.session_prompt_turns.get(&session_id) else {
                return;
            };
            let Some(turn) = turns.get(index).cloned() else {
                return;
            };
            let target_key = normalize_prompt_key(&turn.prompt);
            let mut total_same = 0usize;
            let mut nth_from_start = 0usize;
            for (i, candidate) in turns.iter().enumerate() {
                if normalize_prompt_key(&candidate.prompt) == target_key {
                    if i == index {
                        nth_from_start = total_same;
                    }
                    total_same += 1;
                }
            }
            let occurrence = (total_same > 1).then_some((nth_from_start, total_same));
            (turn, occurrence)
        };
        let reply = turn.reply.filter(|_| to_reply);
        self.active_prompt_turn.insert(session_id, turn.turn);
        if self.workspace_initialized
            && !self
                .workspace
                .visible()
                .contains(&WorkspaceTab::Session(session_id))
        {
            self.activate_workspace_tab(&WorkspaceTab::Session(session_id));
        }

        let mouse = self.pty_terminals.probe_inner_mouse(session_id);
        if mouse.alternate {
            self.pending_prompt_scroll.remove(&session_id);
            if !self.move_full_screen_cli(session_id, Some(index), reply.as_deref()) {
                if !mouse.tracking {
                    self.notice_briefly(tr(
                        "この CLI 画面はマウススクロールに対応していないため、履歴へ移動できません。",
                    ));
                } else {
                    self.notice_lost_prompt();
                }
            }
            return;
        }

        let provider = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .and_then(|session| cli_provider_for_agent(&session.agent));
        let is_live = self.pty_terminals.has_live(session_id);
        let epoch_before = if is_live {
            let epoch = self.pty_terminals.history_sync_epoch(session_id);
            self.pty_terminals.maybe_sync_history(session_id, true);
            Some(epoch)
        } else {
            None
        };

        let lines: Option<Vec<String>> = self.pty_terminals.plain_lines(session_id).or_else(|| {
            self.session_output
                .get(&session_id)
                .map(|out| out.lines().map(strip_ansi_codes).collect())
        });
        let total_lines = lines
            .as_ref()
            .map_or_else(|| self.terminal_total_lines(session_id), Vec::len);
        // The recorded line is only where the buffer ended at send time.
        // Scrollback trimmed at the cap, a tmux resync, or a reflow on resize
        // all move it, so the prompt's own text is looked for first.
        let mut pending = PendingPromptScroll {
            prompt: turn.prompt,
            reply,
            recorded_line: turn.line,
            provider,
            occurrence,
            requested_at: Instant::now(),
            last_epoch: epoch_before.unwrap_or_default(),
            already_matched: false,
        };
        let found = lines.as_deref().and_then(|lines| pending.line_in(lines));
        if let Some(line) = found {
            let bounded = line.min(total_lines.saturating_sub(1));
            self.terminal_search
                .entry(session_id)
                .or_default()
                .scroll_to = Some(bounded);
            if is_live {
                pending.already_matched = true;
                self.pending_prompt_scroll.insert(session_id, pending);
            } else {
                self.pending_prompt_scroll.remove(&session_id);
            }
        } else if is_live {
            self.pending_prompt_scroll.insert(session_id, pending);
        } else {
            self.pending_prompt_scroll.remove(&session_id);
            if lines.as_deref().is_none_or(<[String]>::is_empty) || provider.is_none() {
                let bounded = turn.line.min(total_lines.saturating_sub(1));
                self.terminal_search
                    .entry(session_id)
                    .or_default()
                    .scroll_to = Some(bounded);
            } else {
                self.notice_lost_prompt();
            }
        }
    }

    /// Has a CLI on the alternate screen go to a prompt of the 会話 list, to the
    /// `reply` to it, or to the end of its conversation. `false` for one that
    /// cannot be moved.
    pub(crate) fn move_full_screen_cli(
        &mut self,
        session_id: Uuid,
        to: Option<usize>,
        reply: Option<&str>,
    ) -> bool {
        let mut sessions = self.store.sessions.iter();
        let provider = sessions
            .find(|session| session.id == session_id)
            .and_then(|session| cli_provider_for_agent(&session.agent));
        let turns = self.session_prompt_turns.get(&session_id);
        let turns = turns.map(Vec::as_slice).unwrap_or_default();
        let prompts: Vec<&str> = turns.iter().map(|turn| turn.prompt.as_str()).collect();
        // Without the mouse, what is sent would reach it as keys.
        let mouse = self.pty_terminals.probe_inner_mouse(session_id);
        let jump = provider
            .filter(|_| mouse.tracking)
            .and_then(|provider| PromptJump::new(provider, &prompts, to))
            .map(|jump| jump.with_sgr(mouse.sgr))
            .map(|jump| match reply {
                Some(reply) => jump.with_reply(reply),
                None => jump,
            });
        jump.is_some_and(|jump| self.pty_terminals.jump(session_id, jump))
    }

    /// Says so when a CLI was asked for a prompt that it no longer shows.
    pub(crate) fn notice_lost_jump(&mut self) {
        if self.pty_terminals.take_lost_jump() {
            self.notice_lost_prompt();
        }
    }

    pub(crate) fn notice_lost_prompt(&mut self) {
        self.notice_briefly(tr(
            "このメッセージは、CLI の画面に残っている会話にありません。",
        ));
    }
}

pub(crate) fn normalize_prompt_key(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Extracts user prompt turns and their 0-based line indices from captured
/// terminal screen / scrollback lines for `provider`, stopping before the
/// bottom composer via `composer_start`.
pub(crate) fn extract_prompt_turns_from_screen(
    lines: &[String],
    provider: CliProvider,
) -> Vec<(String, usize)> {
    let grammar = screen_grammar(provider);
    let cleaned: Vec<String> = lines
        .iter()
        .map(|line| strip_ansi_codes(line).trim_end().to_owned())
        .collect();
    let box_trimmed: Vec<&str> = cleaned
        .iter()
        .map(|line| line.trim_start_matches([' ', '\t', '│']))
        .collect();
    let limit = composer_start(&box_trimmed, grammar).min(cleaned.len());
    let mut out: Vec<(String, usize)> = Vec::new();
    let mut open = false;
    for (idx, line) in cleaned[..limit].iter().enumerate() {
        let after_bar = box_trimmed[idx];
        if let Some(after_mark) = after_bar.strip_prefix(grammar.request) {
            let rest = after_mark.trim();
            let rest = rest.split_once("   ").map_or(rest, |(text, _)| text).trim();
            if rest.is_empty() || is_numbered_choice(rest) {
                open = false;
            } else {
                out.push((rest.to_owned(), idx));
                open = true;
            }
            continue;
        }
        let line_for_classify = if open {
            line.trim_start().strip_prefix('│').unwrap_or(line)
        } else {
            line.as_str()
        };
        match classify_screen_line(line_for_classify, grammar, open) {
            ScreenLine::Continues(fragment) if open => {
                let fragment = fragment
                    .split_once("   ")
                    .map_or(fragment, |(text, _)| text)
                    .trim_end();
                if let Some((body, _)) = out.last_mut() {
                    append_wrapped_fragment(body, fragment);
                }
            }
            _ => {
                open = false;
            }
        }
    }
    for (body, _) in &mut out {
        *body = body.trim().chars().take(PROMPT_TURN_CHARS).collect();
    }
    out.retain(|(body, _)| !body.is_empty());
    out
}

/// Provider-aware prompt turn locator with Tier 1 prompt-marker matching,
/// Tier 2 plain-substring fallback, and chronological occurrence disambiguation.
pub(crate) fn prompt_turn_line_for_provider(
    lines: &[String],
    prompt: &str,
    recorded: usize,
    provider: Option<CliProvider>,
    occurrence: Option<(usize, usize)>,
) -> Option<usize> {
    fn collapse(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }
    let first_line = prompt.lines().find(|line| !line.trim().is_empty())?;
    let collapsed_prompt = collapse(first_line);
    if collapsed_prompt.is_empty() {
        return None;
    }
    let needle48: String = collapsed_prompt.chars().take(48).collect();
    let needle48 = needle48.trim_end();
    let needle24: String = collapsed_prompt.chars().take(24).collect();
    let needle24 = needle24.trim_end();
    let plain_lines: Vec<String> = lines.iter().map(|line| strip_ansi_codes(line)).collect();

    let pick = |matches: Vec<usize>| -> Option<usize> {
        if matches.is_empty() {
            return None;
        }
        if let Some((nth_from_start, total_same)) = occurrence {
            if total_same > 0 && matches.len() >= total_same && nth_from_start < total_same {
                let offset = matches.len() - total_same + nth_from_start;
                return Some(matches[offset]);
            }
        }
        matches
            .into_iter()
            .min_by_key(|index| index.abs_diff(recorded))
    };

    if let Some(provider) = provider {
        let mark = screen_grammar(provider).request;
        let mut exact_matches = Vec::new();
        let mut prefix_matches = Vec::new();
        for (idx, plain) in plain_lines.iter().enumerate() {
            let trimmed = plain.trim_start();
            let after_bar = trimmed
                .strip_prefix('│')
                .map(str::trim_start)
                .unwrap_or(trimmed);
            let Some(after_mark) = after_bar.strip_prefix(mark) else {
                continue;
            };
            let rest = after_mark.trim();
            if rest.is_empty() || is_numbered_choice(rest) {
                continue;
            }
            let body = rest.split_once("   ").map_or(rest, |(left, _)| left);
            let rest_collapsed = collapse(body);
            let ellipsized = rest_collapsed
                .strip_suffix('…')
                .map(str::trim_end)
                .is_some_and(|prefix| !prefix.is_empty() && collapsed_prompt.starts_with(prefix));
            let wrapped = rest_collapsed.chars().count() >= 12
                && collapsed_prompt.starts_with(&rest_collapsed);
            if rest_collapsed == collapsed_prompt {
                exact_matches.push(idx);
            } else if rest_collapsed.starts_with(needle48)
                || rest_collapsed.starts_with(needle24)
                || ellipsized
                || wrapped
            {
                prefix_matches.push(idx);
            }
        }
        if !exact_matches.is_empty() {
            return pick(exact_matches);
        }
        if !prefix_matches.is_empty() {
            return pick(prefix_matches);
        }
    }

    let mut fallback: Vec<usize> = plain_lines
        .iter()
        .enumerate()
        .filter(|(_, line)| collapse(line).contains(needle48))
        .map(|(idx, _)| idx)
        .collect();
    if fallback.is_empty() && needle48 != needle24 {
        fallback = plain_lines
            .iter()
            .enumerate()
            .filter(|(_, line)| collapse(line).contains(needle24))
            .map(|(idx, _)| idx)
            .collect();
    }
    pick(fallback)
}
