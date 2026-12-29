#!/usr/bin/env python3
"""Mutation sweep for change 432. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["remote_432_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

VIEWS = ROOT / "ios/OperonRemoteApp/Views/SelectableTextViews.swift"

MUTATIONS = {
    "text-view-scrolls-itself-again": (
        VIEWS,
        "        isScrollEnabled = false\n        backgroundColor = UIColor(OperonPalette.bgTerminal)",
        "        isScrollEnabled = true\n        backgroundColor = UIColor(OperonPalette.bgTerminal)",
    ),
    "text-view-stays-as-wide-as-the-screen": (
        VIEWS,
        "        textView.frame = CGRect(origin: .zero, size: size)",
        "        textView.frame = CGRect(origin: .zero, size: bounds.size)",
    ),
    "new-text-is-not-laid-out": (
        VIEWS,
        "            scrollView.layoutText()\n",
        "",
    ),
    "rotation-keeps-the-old-layout": (
        VIEWS,
        "        if bounds.size != laidOutViewport {",
        "        if false {",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
