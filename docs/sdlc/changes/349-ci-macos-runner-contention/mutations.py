#!/usr/bin/env python3
"""Change 349's mutation sweep: each guard preventing macOS runner contention
and duplicate CI triggers is undone in turn and must turn the test red.
The runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 2700

TESTS = ["ci_and_weekly_scan_minimize_macos_runner_demand"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

CI = ROOT / ".github/workflows/ci.yml"
SCAN = ROOT / ".github/workflows/scheduled-scan.yml"

MUTATIONS = {
    "duplicate-pr-trigger": (
        CI,
        "  workflow_dispatch:\n",
        "  pull_request:\n  workflow_dispatch:\n",
    ),
    "checks-on-macos": (
        CI,
        "  checks:\n    name: fmt / hooks / bands / landing\n    runs-on: ubuntu-latest\n",
        "  checks:\n    name: fmt / hooks / bands / landing\n    runs-on: macos-latest\n",
    ),
    "package-parallel": (
        CI,
        "  package:\n    name: macos app bundle packaging\n    if: github.ref == 'refs/heads/main'\n    needs: test\n",
        "  package:\n    name: macos app bundle packaging\n    if: github.ref == 'refs/heads/main'\n",
    ),
    "obligations-on-main": (
        CI,
        "      - name: Re-run every recorded obligation\n        if: github.ref != 'refs/heads/main'\n",
        "      - name: Re-run every recorded obligation\n",
    ),
    "weekly-audit-on-macos": (
        SCAN,
        "  audit:\n    name: dependency audit\n    runs-on: ubuntu-latest\n",
        "  audit:\n    name: dependency audit\n    runs-on: macos-latest\n",
    ),
    "checkout-v4": (
        CI,
        "      - uses: actions/checkout@v6\n",
        "      - uses: actions/checkout@v4\n",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
