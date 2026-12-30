//! How long each agent has been working on its current turn (change 278).
//! A waiting session says how long it has waited; this is the same reading
//! for the state where a stuck agent and a busy one otherwise look alike.
//! Nothing is stored: it is measured from when this run first saw the turn.

use crate::*;

/// The time as a row says it, in the waiting time's units. Nothing under a
/// minute: a count that has not moved yet is not worth a row's width.
pub(crate) fn working_time_label(worked: Duration) -> Option<String> {
    let minutes = worked.as_secs() / 60;
    match minutes {
        0 => None,
        1..=59 => Some(tf!("{p0} 分", p0 = minutes)),
        _ => Some(tf!("{p0} 時間", p0 = minutes / 60)),
    }
}

/// Keeps a deadline that has just passed from asking for frames back to back.
const NEXT_WAKE_FLOOR: Duration = Duration::from_millis(100);

impl OperonApp {
    /// Keeps the working clocks in step with the sessions, once per frame
    /// before anything draws, in the shape of `track_attention`: the map is
    /// moved out for the pass, and nothing is allocated when nothing changed.
    pub(crate) fn track_working(&mut self, now: Instant) {
        let mut since = std::mem::take(&mut self.working_since);
        let mut since_epoch = std::mem::take(&mut self.working_since_epoch);
        let mut seen = 0;
        for session in &self.store.sessions {
            if self.session_status_kind_for(session) == SessionStatusKind::Working {
                since.entry(session.id).or_insert(now);
                since_epoch.entry(session.id).or_insert_with(crate::now);
                seen += 1;
            } else {
                since.remove(&session.id);
                since_epoch.remove(&session.id);
            }
        }
        // Only a session that is gone can be left over.
        if since.len() != seen {
            since.retain(|id, _| self.store.sessions.iter().any(|session| session.id == *id));
        }
        if since_epoch.len() != seen {
            since_epoch.retain(|id, _| self.store.sessions.iter().any(|session| session.id == *id));
        }
        self.working_since = since;
        self.working_since_epoch = since_epoch;
    }

    /// How long `logic` may wait for its next frame when nothing happens: the
    /// nearest thing that only time brings due. Meter, plan usage, port and
    /// knowledge intervals are all longer than the session reading's, so its
    /// wake covers them; a toast asks for its own.
    pub(crate) fn next_wake(&self, focused: bool, now: Instant) -> Duration {
        // In front the sessions are read this often anyway. A store retry
        // keeps its cadence behind other windows, and the remote bridge's
        // requests are only taken in by a frame.
        if focused || self.store_retry_pending || self.remote_bridge.is_some() {
            return SESSION_POLL_INTERVAL;
        }
        let until = |at: Instant| at.saturating_duration_since(now);
        let mut wake = until(self.last_session_poll + SESSION_POLL_INTERVAL_UNFOCUSED);
        // A restore already due is waiting on a launch, whose end wakes a frame.
        if let Some(at) = self
            .scheduled_auto_restore
            .values()
            .filter(|at| **at > now)
            .min()
        {
            wake = wake.min(until(*at));
        }
        // A frame that came too soon for the agent snapshot leaves its change
        // to the next one, or to the end of a drag.
        if let Some(at) = self
            .agent_snapshot_checked
            .filter(|_| self.agent_snapshot_held && !self.is_any_drag_active())
        {
            wake = wake.min(until(
                at + Duration::from_secs(AGENTS_SNAPSHOT_CHECK_SECONDS),
            ));
        }
        wake.max(NEXT_WAKE_FLOOR)
    }

    pub(crate) fn working_time(&self, session_id: Uuid, now: Instant) -> Option<Duration> {
        self.working_since
            .get(&session_id)
            .map(|began| now.saturating_duration_since(*began))
    }

    pub(crate) fn working_time_text(&self, session_id: Uuid, now: Instant) -> Option<String> {
        self.working_time(session_id, now)
            .and_then(working_time_label)
    }

    /// `text` with the session's working time after it, when there is one.
    pub(crate) fn with_working_time(&self, text: &str, session_id: Uuid, now: Instant) -> String {
        match self.working_time_text(session_id, now) {
            Some(time) => tf!("{p0} · {p1}", p0 = text, p1 = time),
            None => text.to_owned(),
        }
    }
}
