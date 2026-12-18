#!/usr/bin/env python3
"""Change 365's mutation sweep: a session whose tab was closed is no longer
started again, and closing the tab of a plain terminal ends it only when the
terminal is provably a lone shell at its prompt. The second claim ends a
process tree, so the conditions that say "keep it running" are undone in turn
and a test must go red. None needs tmux: that a terminal somebody else's
client is attached to is kept is watched by
`closed_365_a_live_pane_is_idle_only_while_its_shell_waits`, which does.

NINE, NOT FIFTEEN. CI gives an obligation 900 seconds
(scripts/run-obligations.sh) and a mutation costs one build of the test binary,
about 55 seconds there: fifteen took 867 seconds on one run and timed out on
the next. Six were taken out so the sweep can be re-run where it is checked.
They were caught on this change's own machine, twice, before that (15 of 15):
a terminal others are queued behind being asked, the close asking nothing in
the shown project and in another one, a shell that is not its group's leader,
a stopped shell, and a client's parent read off the wrong column. Each still
has its assertion in the four tests below.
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
