#!/usr/bin/env python3
"""Mutation sweep for change 437. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["consent_437_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MENU = ROOT / "src/app/launch_menu.rs"
SETTINGS = ROOT / "src/agents/settings.rs"

MUTATIONS = {
    "only-the-pin-carries-consent-again": (
        MENU,
        "self.recent_agent_settings.acknowledged.iter().any(|ack| {",
        "self.recent_agent_settings.acknowledged.iter().take(0).any(|ack| {",
    ),
    "consent-for-one-cli-covers-another": (
        SETTINGS,
        "        self.agent == agent\n",
        "        (self.agent == agent || !agent.is_empty())\n",
    ),
    "consent-outlives-another-mode": (
        SETTINGS,
        "            && self.mode.trim() == mode.trim()\n",
        "            && (self.mode.trim() == mode.trim() || self.mode.is_empty())\n",
    ),
    "consent-outlives-another-switch": (
        SETTINGS,
        "            && flags_match_ignoring_order(&self.flags, flags)\n",
        "            && self.flags.iter().all(|flag| flags.contains(flag))\n",
    ),
    "consent-outlives-typed-arguments": (
        SETTINGS,
        "            && self.extra_args.trim() == extra_args.trim()\n",
        "            && (self.extra_args.trim() == extra_args.trim() || self.extra_args.is_empty())\n",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
