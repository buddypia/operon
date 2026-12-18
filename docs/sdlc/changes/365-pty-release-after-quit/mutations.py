#!/usr/bin/env python3
"""Change 365's mutation sweep: a session whose tab was closed is no longer
started again, and closing the tab of a plain terminal ends it only when the
terminal is provably a lone shell at its prompt. The second claim ends a
process tree, so every condition that says "keep it running" is undone in turn
and a test must go red. None needs tmux: that a terminal somebody else's
client is attached to is kept is watched by
`closed_365_a_live_pane_is_idle_only_while_its_shell_waits`, which does.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 2700

TESTS = [
    "closed_365_only_a_lone_shell_at_its_prompt_reads_as_idle",
    "closed_365_a_relaunch_restores_only_the_sessions_still_on_screen",
    "closed_365_a_session_whose_tab_was_closed_is_not_restored_midrun",
    "closed_365_closing_a_tab_ends_only_an_idle_plain_terminal",
]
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

APP = ROOT / "src/app.rs"
RELAUNCH = ROOT / "src/app/relaunch.rs"
SESSION_ORDER = ROOT / "src/app/session_order.rs"
TMUX = ROOT / "src/tmux.rs"

MUTATIONS = {
    # The restore: only a session that is on screen comes back.
    "closed-tab-session-is-restored": (
        RELAUNCH,
        "        self.session_is_open(session.id)\n            && (self.can_attempt_session_relaunch(session)",
        "        true\n            && (self.can_attempt_session_relaunch(session)",
    ),
    "closed-tab-cli-reopens-as-a-shell": (
        APP,
        "                && queued_dependency_count(&self.store.sessions, id) == 0\n                && self.session_is_open(id);",
        "                && queued_dependency_count(&self.store.sessions, id) == 0;",
    ),
    "unplaced-session-counts-as-closed": (
        SESSION_ORDER,
        "        self.session_has_a_tab(session_id) || !self.workspace_seen_sessions.contains(&session_id)",
        "        self.session_has_a_tab(session_id)",
    ),
    # The close: who is asked.
    "agent-tab-close-asks-too": (
        SESSION_ORDER,
        '                    && session.agent == "terminal"\n                    && terminal_provenance(session) == Some(SessionOrigin::PlainTerminal)\n',
        "",
    ),
    "terminal-others-wait-on-is-asked": (
        SESSION_ORDER,
        "        if queued_dependency_count(&self.store.sessions, id) != 0 {",
        "        if false {",
    ),
    "closing-in-the-shown-project-asks-nothing": (
        SESSION_ORDER,
        "                self.end_closed_terminal_if_idle(*id);",
        "                let _ = id;",
    ),
    "closing-in-another-project-asks-nothing": (
        SESSION_ORDER,
        "            self.remember_closed_tab(&tab);\n            self.end_closed_terminal_if_idle(id);",
        "            self.remember_closed_tab(&tab);",
    ),
    # The close: what the answer does.
    "busy-terminal-is-ended": (
        SESSION_ORDER,
        "        if idle && running && !self.session_has_a_tab(session_id) {",
        "        if running && !self.session_has_a_tab(session_id) {",
    ),
    "reopened-terminal-is-ended": (
        SESSION_ORDER,
        "        if idle && running && !self.session_has_a_tab(session_id) {",
        "        if idle && running {",
    ),
    # The reading: what counts as a shell waiting at its prompt.
    "second-process-on-the-device-ignored": (
        TMUX,
        "    let (Some(only), None) = (lines.next(), lines.next()) else {",
        "    let (Some(only), _) = (lines.next(), lines.next()) else {",
    ),
    "foreground-owner-ignored": (
        TMUX,
        "    pid == pgid && pgid == tpgid && !stat.starts_with(['T', 'Z'])",
        "    pid == pgid && tpgid > 0 && !stat.starts_with(['T', 'Z'])",
    ),
    "shell-under-another-command-accepted": (
        TMUX,
        "    pid == pgid && pgid == tpgid && !stat.starts_with(['T', 'Z'])",
        "    pid > 0 && pgid == tpgid && !stat.starts_with(['T', 'Z'])",
    ),
    "stopped-shell-accepted": (
        TMUX,
        "!stat.starts_with(['T', 'Z']) && IDLE_SHELLS.contains(&shell)",
        "!stat.is_empty() && IDLE_SHELLS.contains(&shell)",
    ),
    "client-read-off-the-wrong-column": (
        TMUX,
        "        .find(|row| row.0 == client)\n        .map(|row| row.1)",
        "        .find(|row| row.1 == client)\n        .map(|row| row.1)",
    ),
    "any-lone-process-accepted": (
        TMUX,
        "!stat.starts_with(['T', 'Z']) && IDLE_SHELLS.contains(&shell)",
        "!stat.starts_with(['T', 'Z']) && !shell.is_empty() && !IDLE_SHELLS.is_empty()",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
