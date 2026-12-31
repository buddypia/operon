//! What the session poll reads, away from the frame (change 381).
//!
//! The poll used to ask for everything about every session every two seconds:
//! its whole screen, and a `ps` of its own for its terminal device. Twenty
//! sessions were twenty screens and twenty processes a tick whether or not
//! anything had happened in them. tmux already says when a window last wrote
//! anything, in the one listing the poll starts with, so a session is read
//! again only when that answer moved — and a session nobody is typing into
//! costs one line of the listing.

use crate::*;
use std::sync::Mutex;

/// How long an unchanged reading stands before it is taken again anyway. tmux
/// dates a window's last output to the second, by a clock that can be set; this
/// bounds what a wrong answer there could leave on screen.
const READING_LIFETIME_SECONDS: u64 = 30;

/// How many screens are asked for at once.
const SCREENS_AT_ONCE: usize = 16;

/// One session the poll looks at.
pub(crate) struct PolledSession {
    pub(crate) id: Uuid,
    pub(crate) tmux_name: String,
    pub(crate) agent: String,
    /// Opened as a plain terminal, so a CLI started in it by hand is adopted.
    pub(crate) from_terminal: bool,
    /// The process its hooks speak for, when that is known.
    pub(crate) cli_pid: Option<u32>,
    pub(crate) transcript: Option<PathBuf>,
    /// Believed to be in the middle of a turn, so its processes are asked for
    /// on every poll: whether they are still using the CPU is what tells a long
    /// turn from a frozen one.
    pub(crate) working: bool,
}

impl PolledSession {
    /// Whether its screen is an agent's: a plain terminal and a script have no
    /// turn to finish and no conversation to quote.
    fn shows_an_agent(&self) -> bool {
        !is_plain_terminal(&self.agent) && self.agent != RUN_SCRIPT_AGENT
    }
}

/// The pane a session's agent is in: the person can split its window, or open
/// another one beside it (change 433). The CLI its hooks speak for comes first,
/// then one of the session's own kind, then any. Where there is none, it is a
/// pane with something running in it, or the first, which is the one the
/// session was started with. A CLI asked for a single answer is no more than
/// something running.
pub(crate) fn agents_pane<'a>(
    session: &PolledSession,
    panes: &'a TmuxPanes,
    processes: &HashMap<String, String>,
) -> Option<&'a LivePane> {
    let live = panes.live(&session.tmux_name);
    if let [only] = live {
        return Some(only);
    }
    let rank = |pane: &&LivePane| {
        let listing = processes.get(&pane.device).map_or("", String::as_str);
        let (front, own) = pane_front(session, listing);
        let kind = parse_foreground_cli_pid_from_extended(listing)
            .is_some_and(|(provider, _)| provider.agent() == session.agent);
        (front, own, kind)
    };
    // Of equals, `max_by_key` takes the last.
    live.iter().rev().max_by_key(rank)
}

/// What a pane has in front, and whether the CLI its session's hooks speak for
/// is in it.
fn pane_front(session: &PolledSession, listing: &str) -> (Option<TerminalFront>, bool) {
    let mut rows = parse_extended_ps_rows(listing);
    let own = rows.any(|(pid, ..)| session.cli_pid == Some(pid));
    let once = parse_foreground_cli_pid_from_extended(listing)
        .is_some_and(|(provider, pid)| asked_for_one_answer(provider, pid));
    let front = if once && !own {
        Some(TerminalFront::Command)
    } else {
        terminal_front(listing, session.cli_pid)
    };
    (front, own)
}

/// How a pane of a session is named to tmux. Asked for with its session, one
/// that has gone or is another session's is an error, and nothing is read or
/// typed in its place.
pub(crate) fn pane_target(tmux_name: &str, pane: &str) -> String {
    format!("{tmux_name}:.{pane}")
}

/// One terminal on screen.
pub(crate) struct ShownTerminal {
    pub(crate) id: Uuid,
    pub(crate) tmux_name: String,
    /// The capture already laid out, so an unchanged one is not laid out again.
    pub(crate) known: Option<u64>,
    /// Streamed over a PTY. Its screen is read only once its program is gone,
    /// which leaves the last thing it said to show.
    pub(crate) streamed: bool,
}

/// What one screen said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScreenReading {
    pub(crate) state: ScreenState,
    pub(crate) preview: ConversationPreview,
    pub(crate) hash: u64,
}

impl ScreenReading {
    fn of(agent: &str, screen: &str) -> Self {
        Self {
            state: read_screen_state(agent, screen),
            preview: read_conversation_preview(agent, screen),
            hash: screen_content_hash(screen),
        }
    }
}

/// The last reading of one session.
#[derive(Debug, Clone)]
pub(crate) struct SessionReading {
    /// The CLI whose screen it was read as.
    pub(crate) agent: String,
    pub(crate) mark: PaneMark,
    /// The second the reading began in.
    pub(crate) at: u64,
    pub(crate) screen: Option<ScreenReading>,
    pub(crate) cli: Option<CliProvider>,
    pub(crate) cli_pid: Option<u32>,
    pub(crate) adopted_cli: Option<AdoptedCliObservation>,
    pub(crate) front: Option<TerminalFront>,
    pub(crate) pane_cwd: Option<PathBuf>,
    pub(crate) process: Option<PaneProcessHealth>,
    /// The pane its agent is in, while there is more than one.
    pub(crate) pane: Option<String>,
    /// The first process of every pane, as of the last poll.
    pub(crate) pids: Vec<u32>,
    /// Has had more than one pane since it was launched, so that the one its
    /// agent was in can end and leave another.
    pub(crate) split: bool,
    /// The agent of a split session has been seen to be gone.
    pub(crate) left: bool,
}

impl SessionReading {
    /// Whether the session has more than one pane, or had: one that is launched
    /// again has none of the processes it had.
    fn was_split(&self, pids: &[u32]) -> bool {
        self.split && self.pids.iter().any(|pid| pids.contains(pid))
    }

    /// Whether nothing can have changed since. Output in the very second the
    /// reading began may have come after it, so that second does not count.
    pub(crate) fn stands(&self, agent: &str, mark: &PaneMark, now: u64) -> bool {
        self.agent == agent
            && self.mark == *mark
            && mark.last_output.is_some_and(|at| at < self.at)
            && now
                .checked_sub(self.at)
                .is_some_and(|age| age < READING_LIFETIME_SECONDS)
    }
}

/// The processes one poll found in a session's panes (change 433).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PaneReading {
    /// When the poll began: what happened after that, it may not have seen.
    pub(crate) at: Instant,
    /// The first process of every pane.
    pub(crate) pids: Vec<u32>,
    /// The CLI in front of a terminal, and its process.
    pub(crate) cli: Option<(CliProvider, u32)>,
    /// What a terminal has in front, in whichever pane that says the most, when
    /// its processes could be listed. Of an agent's session, only once its agent
    /// has gone and left another pane behind.
    pub(crate) front: Option<TerminalFront>,
    /// The pane the agent is in, where that is not the only one.
    pub(crate) pane: Option<String>,
}

/// Everything one poll found.
#[derive(Debug, Default)]
pub(crate) struct SessionReadings {
    pub(crate) states: Vec<(Uuid, TmuxObservation)>,
    pub(crate) activities: Vec<(Uuid, ScreenState)>,
    pub(crate) previews: Vec<(Uuid, ConversationPreview)>,
    pub(crate) clis: Vec<(Uuid, AdoptedCliObservation)>,
    pub(crate) panes: Vec<(Uuid, PaneReading)>,
    pub(crate) pane_cwds: Vec<(Uuid, PathBuf)>,
    pub(crate) live_cwds: Vec<(Uuid, PathBuf)>,
    pub(crate) last_outputs: Vec<(Uuid, u64)>,
    pub(crate) hang_samples: Vec<(Uuid, HangSample)>,
    /// How many screens were actually read for this answer.
    pub(crate) screens_read: usize,
}

/// Remembers each session's last reading between polls.
#[derive(Default)]
pub(crate) struct SessionObserver {
    readings: Mutex<HashMap<Uuid, SessionReading>>,
    last_screens: Mutex<HashMap<Uuid, LastScreen>>,
}

/// What a streamed terminal showed when its session was last seen running.
struct LastScreen {
    mark: PaneMark,
    at: u64,
    capture: TerminalCapture,
}

impl SessionObserver {
    /// Reads `sessions` against one listing of every pane (change 344). Every
    /// session gets a full answer each time, remembered or new: callers count
    /// agreeing readings, and drop what a poll stops mentioning.
    pub(crate) fn observe(&self, sessions: &[PolledSession], panes: &TmuxPanes) -> SessionReadings {
        self.observe_by(sessions, panes, devices_processes, read_screens)
    }

    /// `observe`, with what runs on each device and what each screen shows as
    /// `list` and `read` say.
    pub(crate) fn observe_by(
        &self,
        sessions: &[PolledSession],
        panes: &TmuxPanes,
        list: impl FnOnce(&[&str]) -> HashMap<String, String>,
        read: impl FnOnce(&[(&PolledSession, &str)]) -> HashMap<Uuid, ScreenReading>,
    ) -> SessionReadings {
        let started = now();
        let began = Instant::now();
        let mut remembered = std::mem::take(&mut *self.lock());
        let mut found = SessionReadings::default();
        let mut alive: Vec<(&PolledSession, PaneMark, Option<SessionReading>)> = Vec::new();
        for session in sessions {
            let observation = panes.observation(&session.tmux_name);
            found.states.push((session.id, observation));
            if observation.state == TmuxState::Alive {
                let mark = panes.mark(&session.tmux_name);
                alive.push((session, mark, remembered.remove(&session.id)));
            }
        }
        let stands = |session: &PolledSession, mark: &PaneMark, last: &Option<SessionReading>| {
            last.as_ref()
                .is_some_and(|last| last.stands(&session.agent, mark, started))
        };

        // Both the CLI a person started by hand (change 271) and whether a CLI
        // has frozen (change 346, #10) are read off the processes on a device.
        let devices: Vec<&str> = alive
            .iter()
            .filter(|(session, mark, last)| {
                let is_cli = cli_provider_for_agent(&session.agent).is_some();
                let frozen = last.as_ref().is_some_and(|last| {
                    last.process
                        .is_some_and(|process| process.state != PaneProcessState::Normal)
                });
                (session.from_terminal || is_cli)
                    && (session.working || frozen || !stands(session, mark, last))
            })
            .flat_map(|(session, ..)| panes.live(&session.tmux_name))
            .map(|pane| pane.device.as_str())
            .collect();
        let processes = list(&devices);

        // Every managed agent's screen is read, whether or not notifications
        // are on: the session list shows both readings, and a status nobody can
        // see is a status that cannot be trusted.
        let unread: Vec<(&PolledSession, &str)> = alive
            .iter()
            .filter(|(session, mark, last)| {
                session.shows_an_agent() && !stands(session, mark, last)
            })
            .map(|(session, ..)| {
                let pane = agents_pane(session, panes, &processes);
                let target = pane.map_or(&session.tmux_name, |pane| &pane.id);
                (*session, target.as_str())
            })
            .collect();
        let mut screens = read(&unread);
        found.screens_read = screens.len();

        let mut kept = HashMap::with_capacity(alive.len());
        for (session, mark, last) in alive {
            let mut reading = if stands(session, &mark, &last) {
                last.clone()
            } else {
                None
            }
            .unwrap_or_else(|| SessionReading {
                agent: session.agent.clone(),
                mark,
                at: started,
                screen: screens.remove(&session.id),
                cli: None,
                cli_pid: None,
                adopted_cli: None,
                front: None,
                pane_cwd: None,
                process: None,
                pane: None,
                pids: Vec::new(),
                split: false,
                left: false,
            });
            let live = panes.live(&session.tmux_name);
            reading.pids = live.iter().map(|pane| pane.pid).collect();
            let before = last
                .as_ref()
                .filter(|last| last.was_split(&reading.pids))
                .map(|last| (last.pane.clone(), last.left));
            reading.split = live.len() > 1 || before.is_some();
            let (pane_before, left_before) = before.unwrap_or_default();
            let pane_cwd = panes.cwd(&session.tmux_name);
            let prev_pane_cwd = last.as_ref().and_then(|r| r.pane_cwd.as_deref());
            let pane_cwd_changed = prev_pane_cwd != pane_cwd;
            reading.pane_cwd = pane_cwd.map(Path::to_path_buf);
            if pane_cwd_changed {
                if let Some(cwd) = pane_cwd {
                    found.live_cwds.push((session.id, cwd.to_path_buf()));
                    if is_plain_terminal(&session.agent) {
                        found.pane_cwds.push((session.id, cwd.to_path_buf()));
                    }
                }
            }
            let pane = agents_pane(session, panes, &processes);
            let listed = pane.and_then(|pane| Some((pane, processes.get(&pane.device)?)));
            // Not asked for, or not answered: what was known of it stands.
            if listed.is_none() {
                let still = |id: &String| live.len() > 1 && live.iter().any(|pane| pane.id == *id);
                reading.pane = pane_before.filter(still);
                reading.left = left_before;
            }
            if let Some((pane, listing)) = listed {
                let detected = session
                    .from_terminal
                    .then(|| parse_foreground_cli_pid_from_extended(listing))
                    .flatten();
                match detected {
                    Some((provider, pid)) => {
                        if reading.cli != Some(provider)
                            || reading.cli_pid != Some(pid)
                            || reading.adopted_cli.is_none()
                        {
                            let obs = inspect_foreground_cli_process(provider, pid, pane_cwd);
                            reading.cli = Some(provider);
                            reading.cli_pid = Some(pid);
                            reading.adopted_cli = Some(obs);
                        }
                    }
                    None => {
                        reading.cli = None;
                        reading.cli_pid = None;
                        reading.adopted_cli = None;
                    }
                }
                let (front, _) = pane_front(session, listing);
                reading.pane = match front {
                    Some(TerminalFront::Cli) => true,
                    // An agent whose program is not known for one.
                    Some(TerminalFront::Command) => session.shows_an_agent(),
                    _ => false,
                }
                .then(|| pane.id.clone())
                .filter(|_| live.len() > 1);
                reading.front = if session.from_terminal {
                    terminal_front(listing, session.cli_pid)
                } else {
                    // A shell is what an agent leaves in the other half of a
                    // split. A command may be the agent itself, unless it has
                    // been seen to go.
                    let told =
                        |front: &TerminalFront| *front != TerminalFront::Command || left_before;
                    front.filter(told).filter(|_| reading.split)
                };
                reading.left = !session.from_terminal
                    && matches!(
                        reading.front,
                        Some(TerminalFront::Shell | TerminalFront::Command)
                    );
                reading.process = parse_pane_process_health(listing);
            }
            let answered = reading.screen.is_some();
            if !answered && session.shows_an_agent() {
                // tmux did not answer for this screen. What it said last is
                // still the best answer to show, and it is asked again next
                // time. It is not a second reading that agrees with the first.
                reading.at = 0;
                reading.screen = last
                    .filter(|last| last.agent == session.agent)
                    .and_then(|last| last.screen);
            }
            // One started for a single answer is a command like any other,
            // unless its own hooks have already spoken for the terminal.
            let mut front = reading.front;
            let adopted = reading
                .adopted_cli
                .as_ref()
                .filter(|cli| !cli.runs_once || cli.pid == session.cli_pid);
            match adopted {
                Some(cli) => found.clis.push((session.id, cli.clone())),
                None if reading.adopted_cli.is_some() => front = Some(TerminalFront::Command),
                None => {}
            }
            found.panes.push((
                session.id,
                PaneReading {
                    at: began,
                    pids: reading.pids.clone(),
                    cli: reading.cli.zip(reading.cli_pid),
                    front,
                    pane: reading.pane.clone(),
                },
            ));
            // What is on screen says nothing about the session's own CLI while
            // something else is in front.
            let own = !matches!(front, Some(TerminalFront::Shell | TerminalFront::Command))
                && adopted.is_none_or(|cli| cli.provider.agent() == session.agent);
            if let Some(screen) = &reading.screen {
                found.previews.push((session.id, screen.preview.clone()));
                if own {
                    let state = if answered {
                        screen.state
                    } else {
                        ScreenState::Hidden
                    };
                    found.activities.push((session.id, state));
                }
                if own && cli_provider_for_agent(&session.agent).is_some() {
                    found.hang_samples.push((
                        session.id,
                        HangSample {
                            screen_hash: screen.hash,
                            process: reading.process,
                            transcript_stamp: session
                                .transcript
                                .as_deref()
                                .and_then(transcript_file_stamp),
                        },
                    ));
                }
            }
            if let Some(last_output) = reading.mark.last_output {
                found.last_outputs.push((session.id, last_output));
            }
            kept.insert(session.id, reading);
        }
        *self.lock() = kept;
        found
    }

    /// Keeps what the streamed terminals show, and hands back what it kept for
    /// the ones that are streamed no longer. The stream clears its screen on
    /// the way out, and a session that is gone cannot be asked any more, so
    /// without this a terminal that ended on screen would go back to what it
    /// showed before it was opened.
    fn keep_last_screens(
        &self,
        shown: &[ShownTerminal],
        panes: &TmuxPanes,
    ) -> Vec<(Uuid, TerminalCapture)> {
        let streamed: Vec<&ShownTerminal> = shown
            .iter()
            .filter(|terminal| {
                terminal.streamed
                    && panes.observation(&terminal.tmux_name).state == TmuxState::Alive
            })
            .collect();
        for terminal in &streamed {
            let mark = panes.mark(&terminal.tmux_name);
            let at = now();
            let stands = self.last_screens().get(&terminal.id).is_some_and(|last| {
                last.mark == mark && mark.last_output.is_some_and(|output| output < last.at)
            });
            if stands {
                continue;
            }
            if let Ok(capture) = tmux_capture_with_cursor(&terminal.tmux_name) {
                let last = LastScreen { mark, at, capture };
                self.last_screens().insert(terminal.id, last);
            }
        }
        let mut last_screens = self.last_screens();
        let over: Vec<Uuid> = last_screens
            .keys()
            .filter(|id| !streamed.iter().any(|terminal| terminal.id == **id))
            .copied()
            .collect();
        over.into_iter()
            .filter_map(|id| Some((id, last_screens.remove(&id)?.capture)))
            .collect()
    }

    /// The screen kept for a session, once.
    pub(crate) fn take_last_screen(&self, id: Uuid) -> Option<TerminalCapture> {
        self.last_screens().remove(&id).map(|last| last.capture)
    }

    #[cfg(test)]
    pub(crate) fn keeps_last_screen(&self, id: Uuid) -> bool {
        self.last_screens().contains_key(&id)
    }

    /// As a poll that read `id` and kept its screen leaves it.
    #[cfg(test)]
    pub(crate) fn remember_for_test(
        &self,
        id: Uuid,
        reading: SessionReading,
        capture: TerminalCapture,
    ) {
        let last = LastScreen {
            mark: reading.mark.clone(),
            at: reading.at,
            capture,
        };
        self.last_screens().insert(id, last);
        self.lock().insert(id, reading);
    }

    fn last_screens(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, LastScreen>> {
        self.last_screens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, SessionReading>> {
        self.readings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The visible screen of each session, in the pane named beside it, read as its
/// own CLI draws it.
fn read_screens(sessions: &[(&PolledSession, &str)]) -> HashMap<Uuid, ScreenReading> {
    let read = |&(session, pane): &(&PolledSession, &str)| {
        let screen = tmux_capture_screen(pane).ok()?;
        Some((session.id, ScreenReading::of(&session.agent, &screen)))
    };
    let mut screens = HashMap::with_capacity(sessions.len());
    for batch in sessions.chunks(SCREENS_AT_ONCE) {
        if let [only] = batch {
            screens.extend(read(only));
            continue;
        }
        thread::scope(|scope| {
            let workers: Vec<_> = batch
                .iter()
                .map(|session| scope.spawn(|| read(session)))
                .collect();
            for worker in workers {
                screens.extend(worker.join().ok().flatten());
            }
        });
    }
    screens
}

/// One poll: what every session is doing, and the screens on show that no PTY
/// is streaming.
pub(crate) fn poll_sessions(
    observer: &SessionObserver,
    sessions: &[PolledSession],
    shown: &[ShownTerminal],
    theme: AppTheme,
) -> BackgroundResult {
    // One listing answers for every session's liveness, device and last output.
    poll_against(&tmux_panes(), observer, sessions, shown, theme)
}

/// One poll against a listing already taken.
pub(crate) fn poll_against(
    panes: &TmuxPanes,
    observer: &SessionObserver,
    sessions: &[PolledSession],
    shown: &[ShownTerminal],
    theme: AppTheme,
) -> BackgroundResult {
    if panes.is_no_answer() {
        return BackgroundResult::SessionPollUnanswered;
    }
    let readings = observer.observe(sessions, panes);
    let mut output: Vec<(Uuid, UiResult<TerminalCapture>)> = Vec::new();
    let mut laid_out = Vec::new();
    for terminal in shown {
        if terminal.streamed && panes.observation(&terminal.tmux_name).state != TmuxState::Dead {
            continue;
        }
        let (capture, rows) =
            terminal_output::capture_laid_out(&terminal.tmux_name, theme, terminal.known);
        output.push((terminal.id, capture));
        laid_out.extend(rows.map(|rows| (terminal.id, rows)));
    }
    for (id, capture) in observer.keep_last_screens(shown, panes) {
        if output
            .iter()
            .any(|(read, result)| *read == id && result.is_ok())
        {
            continue;
        }
        laid_out.push((
            id,
            terminal_output::lay_out_capture(&capture.output, theme, None),
        ));
        output.push((id, Ok(capture)));
    }
    BackgroundResult::SessionPoll {
        readings,
        output,
        laid_out,
    }
}
