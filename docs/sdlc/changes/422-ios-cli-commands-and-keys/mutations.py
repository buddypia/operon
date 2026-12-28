#!/usr/bin/env python3
"""Mutation sweep for change 422. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["remote_422_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "space-approval-sends-enter-instead-of-space": (
        ROOT / "src/remote/protocol.rs",
        'Self::Space => vec![TerminalInput::Key("Space".to_owned())]',
        'Self::Space => vec![TerminalInput::Key("Enter".to_owned())]',
    ),
    "shift-enter-stops-mapping-to-ctrl-j": (
        ROOT / "src/remote/bridge.rs",
        'return (end + 1, TerminalInput::Key("C-j".to_owned()));',
        'return (end + 1, TerminalInput::Key("Enter".to_owned()));',
    ),
    "agy-catalog-loses-swarm-command": (
        ROOT / "ios/OperonRemoteKit/Sources/OperonRemoteKit/SlashCommands.swift",
        '"/swarm", "スウォーム"',
        '"/other", "スウォーム"',
    ),
    "terminal-keybar-loses-space-key": (
        ROOT / "ios/OperonRemoteApp/Views/SessionView.swift",
        'key("Space", TerminalKeys.space, tint: OperonPalette.accent)',
        'key("Esc", TerminalKeys.escape, tint: OperonPalette.accent)',
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
