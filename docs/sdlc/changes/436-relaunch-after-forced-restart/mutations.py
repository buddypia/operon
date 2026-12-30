#!/usr/bin/env python3
"""Mutation sweep for change 436. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

LIVE = "relaunch_436_a_cli_tab_with_no_conversation_comes_back_live"
LEFT = "relaunch_436_only_an_open_tab_with_nothing_to_show_starts_over"
MIDRUN = "relaunch_436_a_terminal_lost_midrun_starts_over_within_its_pause"
OPTIONS = "relaunch_436_a_new_conversation_keeps_the_launch_options"
REFUSED = "pane_303_f2_refused_relaunch_preserves_resumable_cli_metadata_instead_of_shell_fallback"
CUT = "resume_repairs_a_transcript_cut_inside_a_character"
TESTS = [LIVE, LEFT, MIDRUN, OPTIONS, REFUSED, CUT]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

RELAUNCH = ROOT / "src/app/relaunch.rs"

MUTATIONS = {
    "the-poll-does-not-notice-a-gone-terminal": (
        ROOT / "src/app.rs",
        "            if observation.state == TmuxState::Gone {\n                self.record_terminal_capture_missing(id);",
        "            if false {\n                self.record_terminal_capture_missing(id);",
        LIVE,
    ),
    "the-first-request-is-sent-again": (
        RELAUNCH,
        "        if self == Self::Withhold {",
        "        if false {",
        # LIVE sees the launch itself, but only where there is tmux, which CI lacks.
        OPTIONS,
    ),
    "the-toast-says-the-conversation-was-resumed": (
        RELAUNCH,
        "再開できる会話がなかったため、{count} 件を新しい会話で開き直しました。",
        "{count} 件の会話を再開しました。",
        LIVE,
    ),
    "a-dead-pane-with-its-last-words-starts-over": (
        RELAUNCH,
        "        self.terminal_capture_missing.contains(&session.id)\n            && self.session_is_open(session.id)",
        "        self.session_is_open(session.id)",
        LEFT,
    ),
    "a-hung-terminal-is-not-known-to-be-gone": (
        RELAUNCH,
        "            self.record_terminal_capture_missing(id);\n            self.record_session_ended_now(id, ended_at);",
        "            self.record_session_ended_now(id, ended_at);",
        MIDRUN,
    ),
    "the-old-conversation-id-is-used-again": (
        ROOT / "src/agents.rs",
        "launch_command.replace(&named, &allocated)",
        "launch_command.to_owned()",
        OPTIONS,
    ),
    "a-typed-antigravity-runs-by-its-kind": (
        ROOT / "src/tmux.rs",
        "        agent_binary(&session.agent)\n",
        "        session.agent.as_str()\n",
        OPTIONS,
    ),
    "a-conversation-that-cannot-be-told-apart-is-replaced": (
        RELAUNCH,
        "                    self.notice = Some(notice);\n                    return RelaunchAttempt::LaunchRefused;",
        "                    self.notice = Some(notice);\n                    return RelaunchAttempt::ConversationUnavailable;",
        REFUSED,
    ),
    "a-transcript-cut-inside-a-character-holds-nothing": (
        ROOT / "src/cli.rs",
        "Err(error) if error.error_len().is_none() => {",
        "Err(error) if error.valid_up_to() == usize::MAX => {",
        CUT,
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
