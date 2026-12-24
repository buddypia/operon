#!/usr/bin/env python3
"""Mutation sweep for change 396. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["remote_396_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

VIEW = ROOT / "src/remote/agent_view.rs"
BRIDGE = ROOT / "src/remote/bridge.rs"
SCREEN = ROOT / "ios/OperonRemoteApp/Views/SessionView.swift"

MUTATIONS = {
    "a-choice-has-a-name-no-client-sends": (
        ROOT / "src/remote/protocol.rs",
        '    #[serde(rename = "digit_2")]\n',
        "",
    ),
    "the-screen-is-not-read-before-the-keys": (
        BRIDGE,
        "approval_inputs(&screen.output, &entry.state, *action)",
        "Ok::<_, &str>(screen).map(|_| action.to_terminal_inputs())",
    ),
    "the-cursor-only-moves-down": (
        VIEW,
        'if target >= cursor { "Down" } else { "Up" }',
        'if target < 9 { "Down" } else { "Up" }',
    ),
    "a-request-that-was-sent-reads-as-a-list": (
        VIEW,
        "(!composer_below).then_some(menu)",
        "Some(menu).filter(|_| composer_below || !composer_below)",
    ),
    "a-late-choice-presses-enter-in-the-composer": (
        VIEW,
        "choice.is_some() && awaits_answer(state)",
        "choice.is_some() || awaits_answer(state)",
    ),
    "approve-also-stops-the-asking": (
        VIEW,
        '"always" => Some(MenuAnswer::AllowMore)',
        '"always" => Some(MenuAnswer::Allow)',
    ),
    "deny-presses-enter-on-a-list-it-cannot-read": (
        VIEW,
        "Ok(ApprovalAction::Escape.to_terminal_inputs())",
        "Ok(action.to_terminal_inputs())",
    ),
    "an-unreadable-command-is-dropped-again": (
        BRIDGE,
        "refuse_unreadable_command(&plaintext",
        "refuse_unreadable_command(&[]",
    ),
    "enter-scrolls-away-with-the-other-keys": (
        SCREEN,
        'key("Esc", TerminalKeys.escape)',
        'key("⏎", TerminalKeys.enter)',
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
