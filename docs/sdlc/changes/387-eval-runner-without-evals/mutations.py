#!/usr/bin/env python3
"""Mutation sweep for change 387. Runner and rules: scripts/mutation_sweep.py.

The check asks what `harness_387_…` asks, in Python, so that it needs no build
of the test binary: every script the two allowlists name exists.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
POLICY = ROOT / ".claude/config/worktree-policy.json"
SETTINGS = ROOT / ".claude/settings.json"


def check():
    named = [f"{name}.sh" for group in re.findall(r"scripts/\(\?:([^)]*)\)\\\\\.sh", POLICY.read_text())
             for name in group.split("|")]
    named += re.findall(r"Bash\(bash scripts/([^ :)]+)", SETTINGS.read_text())
    missing = [name for name in named if not (ROOT / "scripts" / name).is_file()]
    print(f"guard: {len(named)} scripts named, missing: {missing}")
    sys.exit(1 if missing or len(named) < 10 else 0)


if sys.argv[1:] == ["check"]:
    check()

RUN_SECONDS = 60

CHECKS = [[sys.executable, str(Path(__file__).resolve()), "check"]]

MUTATIONS = {
    "the-trunk-allowlist-names-a-script-that-is-gone": (
        POLICY,
        "|harness-metrics|check-review|",
        "|harness-metrics|run-evals|check-review|",
    ),
    "the-permission-list-names-a-script-that-is-gone": (
        SETTINGS,
        "\"Bash(bash scripts/check-bands.sh:*)\"",
        "\"Bash(bash scripts/check-bands.sh:*)\", \"Bash(bash scripts/run-evals.sh --list)\"",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
