#!/usr/bin/env python3
"""Mutation sweep for change 386. Runner and rules: scripts/mutation_sweep.py.

The check is the script `landing_386_…` runs, called directly: it needs git, jq
and python3, not a build of the test binary.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

CHECKS = [["bash", str(ROOT / "scripts/test-landing-gates.sh"), "--first"]]

RUNNER = ROOT / "scripts/run-obligations.sh"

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
    "a-log-without-the-test-vouches-for-it": (
        RUNNER,
        "END { exit !(ok > 0 && other == 0) }",
        "END { exit !(other == 0) }",
    ),
    "an-ignored-test-counts-as-passed": (
        RUNNER,
        "END { exit !(ok > 0 && other == 0) }",
        "END { exit !(ok > 0) }",
    ),
    "a-failed-suite-vouches": (
        RUNNER,
        "! grep -E '^test result: FAILED|^test .* \\.\\.\\. FAILED$' \"$SUITE_LOG\" >/dev/null; }",
        "true; }",
    ),
    "a-closed-record-s-sweep-is-deferred-too": (
        RUNNER,
        '[ "$status_now" != done ] && [ "$status_now" != archived ]',
        "true",
    ),
    "sweeps-are-deferred-unasked": (
        RUNNER,
        "DEFER_SWEEPS=${DEFER_SWEEPS:-0}",
        "DEFER_SWEEPS=1",
    ),
    "a-sweep-put-off-before-counts-as-held": (
        RUNNER,
        'if [ "$DEFER_SWEEPS" = 1 ]; then',
        "if false; then",
    ),
    "an-iphone-change-asks-for-no-test": (
        ROOT / "scripts/ci-scope.sh",
        "ios/*) ios=true ;;",
        "ios/*) ;;",
    ),
    "a-document-skips-the-suite": (
        ROOT / "scripts/ci-scope.sh",
        "    *) rust=true ;;",
        "    docs/*) ;;\n    *) rust=true ;;",
    ),
    "a-step-s-failure-is-lost-in-the-log": (
        ROOT / "scripts/run-logged.sh",
        "set -uo pipefail",
        "set -u",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
