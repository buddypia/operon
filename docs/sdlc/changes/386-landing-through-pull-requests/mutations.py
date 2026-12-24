#!/usr/bin/env python3
"""Mutation sweep for change 386. Runner and rules: scripts/mutation_sweep.py.

The check is the script `landing_386_…` runs, called directly: it needs git and
jq, not a build of the test binary.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

CHECKS = [["bash", str(ROOT / "scripts/test-landing-gates.sh")]]

MUTATIONS = {
    "an-open-record-passes": (
        ROOT / "scripts/check-records.sh",
        "    archived) ;;\n    done)",
        "    archived | reviewing) ;;\n    done)",
    ),
    "the-merge-gate-does-not-ask": (
        ROOT / ".claude/hooks/gate-merge.sh",
        'main "$branch") ||',
        'main "$branch") || true ||',
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
