#!/usr/bin/env python3
"""Mutation sweep for change 380. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = [
    "backlog_380_a_late_move_here_loses_to_a_rival_already_posted",
    "backlog_346_concurrent_move_here_has_exactly_one_winner",
    "gate_runner_380_the_suite_runner_is_gate_configuration",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "a-claim-read-first-is-not-a-contender": (
        ROOT / "scripts/backlog.py",
        'contenders = [held for held in after if held["by"] != main]',
        'contenders = [held for held in after if held["id"] not in {c["id"] for c in claims}]',
    ),
    "the-runner-is-not-gate-configuration": (
        ROOT / "docs/sdlc/risk.yaml",
        "scripts/backlog.py,scripts/suite-tmux.sh,.cargo/config.toml",
        "scripts/backlog.py,.cargo/config.toml",
    ),
    "the-runner-config-is-not-gate-configuration": (
        ROOT / "docs/sdlc/risk.yaml",
        "scripts/backlog.py,scripts/suite-tmux.sh,.cargo/config.toml",
        "scripts/backlog.py,scripts/suite-tmux.sh",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
