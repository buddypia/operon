#!/usr/bin/env python3
"""Change 343's mutation sweep: each way CI's dependency audit could stop
holding the merge is guarded. Undoing any one of them must turn the test red.
The runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

# A test build takes over twelve minutes on a loaded machine.
RUN_SECONDS = 2700

TESTS = ["an_advisory_in_what_ships_turns_the_branch_red"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

CI = ROOT / ".github/workflows/ci.yml"
VERDICT = "          bash scripts/check-audit.sh audit.json\n"
RUNNER = "    name: dependency audit\n    runs-on: ubuntu-latest\n"

MUTATIONS = {
    # The claim: the job judges the report.
    "no-verdict": (CI, VERDICT, ""),
    # The claim: the verdict's failure is the job's failure.
    "verdict-swallowed": (CI, VERDICT, "          bash scripts/check-audit.sh audit.json || true\n"),
    # The claim: nothing after the verdict turns it green.
    "exit-zero-after": (CI, VERDICT, VERDICT + "          exit 0\n"),
    # The claim: a red audit is a red workflow.
    "allowed-to-fail": (CI, RUNNER, RUNNER + "    continue-on-error: true\n"),
    # The claim: branches are audited, not only main.
    "skipped-on-branches": (CI, RUNNER, RUNNER + "    if: github.ref == 'refs/heads/main'\n"),
    # The claim: the audit takes none of the five macOS runners.
    "on-macos": (
        CI,
        RUNNER,
        "    name: dependency audit\n    runs-on: macos-latest\n",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
