#!/usr/bin/env python3
"""Mutation sweep for change 385. Runner and rules: scripts/mutation_sweep.py.

The check is the script `hooks_385_…` runs, called directly: it needs node, not
a build of the test binary.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

CHECKS = [["node", str(ROOT / "scripts/test-bash-hooks.mjs")]]

MUTATIONS = {
    "one-guard-s-reason-is-dropped": (
        ROOT / ".cli/_run-guards.mjs",
        "permissionDecisionReason: reasons.join('\\n\\n'),",
        "permissionDecisionReason: reasons[0],",
    ),
    "a-git-spelled-with-quotes-skips-its-guards": (
        ROOT / ".cli/_run-guards.mjs",
        "MAY_RUN_GIT.test(bareText(command))",
        "/git/.test(command)",
    ),
    "a-guard-is-not-run": (
        ROOT / ".claude/settings.json",
        " .cli/hooks/worktree-session-owner-guard.mjs\"",
        "\"",
    ),
    "the-commit-gate-ends-too-early": (
        ROOT / ".claude/hooks/gate-commit.sh",
        "in *git* |",
        "in *'git commit'* |",
    ),
    "the-merge-gate-ends-too-early": (
        ROOT / ".claude/hooks/gate-merge.sh",
        "in *git* |",
        "in *'git merge '-* |",
    ),
    "a-quoted-push-passes-the-publishing-gate": (
        ROOT / ".claude/hooks/guard-bash.sh",
        "case \"$bare\" in *push*)",
        "case \"$command\" in *push*)",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
