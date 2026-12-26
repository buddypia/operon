"""Change 392's mutation sweep: the sheet lists the sessions unused for a day and
nothing a stop could lose or break, stops the ticked ones only, and writes every
cancellation before a terminal ends. Each mutation undoes one part and must turn
the test it names red.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
LISTS = "idle_392_lists_a_session_a_day_after_its_last_answer_longest_unused_first"
KEPT = "idle_392_leaves_out_whatever_a_stop_could_lose_or_break"
METERED = "idle_392_the_meter_reads_when_the_last_answer_was_written"
PALETTE = "idle_392_palette_opens_the_sheet_with_everyone_ticked"
SHEET = "idle_392_sheet_shows_who_stops_and_stops_only_the_ticked"
CLOSED = "idle_392_sheet_closes_without_stopping_and_says_when_nobody_is_idle"
WINDOW = "idle_392_a_long_list_keeps_its_buttons_inside_the_smallest_window"
SAVED = "idle_392_stops_the_terminals_after_every_cancellation_is_on_disk"
SETTLED = "idle_392_a_session_settled_or_unconfirmed_meanwhile_is_left_as_it_is"
TESTS = [LISTS, KEPT, METERED, PALETTE, SHEET, CLOSED, WINDOW, SAVED, SETTLED]
CHECKS = [
    [
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "--",
        *TESTS,
    ]
]
STOP = ROOT / "src/app/idle_stop.rs"
METER = ROOT / "src/meter.rs"
MUTATIONS = {
    "a-day-is-not-enough": (
        STOP,
        ">= IDLE_STOP_AFTER_SECONDS",
        "> IDLE_STOP_AFTER_SECONDS",
        LISTS,
    ),
    "newest-first": (
        STOP,
        "targets.sort_by_key(|(_, last)| *last);",
        "targets.sort_by_key(|(_, last)| std::cmp::Reverse(*last));",
        LISTS,
    ),
    "a-working-agent-listed": (
        STOP,
        "                    && self.session_status_kind_for(session).group()\n"
        "                        == Some(SessionStatusGroup::Free)\n",
        "",
        KEPT,
    ),
    "one-that-cannot-be-resumed-listed": (
        STOP,
        "                    && session.native_session_id.is_some()\n",
        "",
        KEPT,
    ),
    "a-pinned-one-listed": (
        STOP,
        "                    && !self.is_session_pinned(session.id)\n",
        "",
        KEPT,
    ),
    "one-another-waits-for-listed": (
        STOP,
        "                    && queued_dependency_count(&self.store.sessions, session.id) == 0\n",
        "",
        KEPT,
    ),
    "one-with-a-server-listed": (
        STOP,
        "                    && self.session_ports(session).own.is_empty())\n",
        "                    )\n",
        KEPT,
    ),
    "listed-before-the-ports-are-known": (
        STOP,
        "self.ports_scanned_at.is_none() || self.idle_stop_running()",
        "self.idle_stop_running()",
        KEPT,
    ),
    "claude-answer-not-dated": (
        METER,
        "        self.meter.last_turn_at = self.meter.last_turn_at.max(record_seconds(&value));\n",
        "",
        METERED,
    ),
    "a-copied-line-moves-the-time-back": (
        METER,
        "                meter.last_turn_at = meter.last_turn_at.max(record_seconds(&value));\n",
        "                meter.last_turn_at = record_seconds(&value);\n",
        METERED,
    ),
    "opened-with-nobody-ticked": (
        STOP,
        "            .map(|(id, _)| id)\n            .collect();\n",
        "            .map(|(id, _)| id)\n            .take(0)\n            .collect();\n",
        PALETTE,
    ),
    "shortcuts-reach-behind-the-sheet": (
        ROOT / "src/app/keymap.rs",
        "            || self.idle_stop_sheet.is_some()\n",
        "",
        PALETTE,
    ),
    "the-unticked-stop-too": (
        STOP,
        "        targets.retain(|(id, _)| chosen.contains(id));\n",
        "",
        SHEET,
    ),
    # The sentence a person decides on (rule 4), and the hours it names.
    "the-sheet-names-other-hours": (
        STOP,
        "u64 = 24 * 60 * 60;",
        "u64 = 12 * 60 * 60;",
        SHEET,
    ),
    "the-sheet-does-not-say-which-agents": (
        STOP,
        "以上たった Claude Code と Codex のセッションです。",
        "以上たったセッションです。",
        SHEET,
    ),
    "esc-does-not-close": (
        STOP,
        "egui::Key::Escape",
        "egui::Key::F20",
        CLOSED,
    ),
    "the-list-pushes-the-buttons-out": (
        STOP,
        "(screen.height() * 0.8 - 200.0)",
        "(screen.height() * 2.0)",
        WINDOW,
    ),
    "stopped-without-the-save": (
        STOP,
        "        if !self.persist_cancellation_intent_copies(previous_store) {\n"
        "            return 0;\n"
        "        }\n",
        "        self.persist_cancellation_intent_copies(previous_store);\n",
        SAVED,
    ),
    "its-own-stop-races-this-one": (
        ROOT / "src/app.rs",
        "            || (self.idle_stop_running() && self.cancellation_pending(session_id))\n",
        "",
        SAVED,
    ),
    "a-restarted-session-recorded-as-stopped": (
        STOP,
        "                settled += 1;\n                continue;\n",
        "                settled += 1;\n",
        SETTLED,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
