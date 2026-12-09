#!/usr/bin/env python3
"""Change 338's mutation sweep: undoing any one part of the landing check — the
merge it judges, main's copy of the gate, or a conflict counted as a refusal —
must turn a guard red. The runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

# Only scripts/check-landing.sh changes, so the test binary is not rebuilt; the
# fixture's git work takes a minute or two on a loaded machine.
RUN_SECONDS = 1800

TESTS = ["a_landing_is_judged_as_the_merge_it_makes"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

LANDING = ROOT / "scripts/check-landing.sh"

MUTATIONS = {
    # The claim: the merge is judged, not the branch's last commit — which is
    # what the commit gate already judged, and what let #20 through.
    "judges-the-branch-head": (
        LANDING,
        'bash "$gate" --commit "$merge" </dev/null\n',
        'bash "$gate" --commit "$head" </dev/null\n',
    ),
    # The claim: main's committed gate judges, never the branch's own copy.
    "the-branch-vouches-for-itself": (
        LANDING,
        'git show "$main:scripts/check-review.sh" >"$gate"',
        'git show "$head:scripts/check-review.sh" >"$gate"',
    ),
    # The claim: a branch that conflicts with main is refused, not passed.
    "a-conflict-passes": (
        LANDING,
        '    exit 1\n    ;;\n  *) echo "git merge-tree',
        '    exit 0\n    ;;\n  *) echo "git merge-tree',
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
