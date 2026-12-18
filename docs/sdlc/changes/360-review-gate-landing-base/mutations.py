#!/usr/bin/env python3
"""Mutation sweep for change 360. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = [
    "the_review_gate_lets_a_record_land_after_its_branch_took_main_in_again",
    "the_review_gate_is_wired_into_the_commit_gate",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "the-gate-ignores-where-main-is-going": (
        ROOT / "scripts/check-review.sh",
        '[ -n "$landing_main" ] && main_tip=$landing_main',
        ":",
    ),
    "the-hook-does-not-say-where-main-is-going": (
        ROOT / ".githooks/reference-transaction",
        'judge "$sha" "$landing_main"',
        'judge "$sha"',
    ),
    "an-update-of-main-is-not-a-landing": (
        ROOT / ".githooks/reference-transaction",
        '[ "$ref" = refs/heads/main ] && landing_main=$target',
        ":",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
