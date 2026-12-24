#!/usr/bin/env python3
"""Mutation sweep for change 394. Runner and rules: scripts/mutation_sweep.py.

The `cf` commands are judged by relay/tests/docs.test.mjs, which CI's `checks`
job runs and this job cannot: it has no relay/node_modules. That test carries a
refused command of its own, so it goes red if a dry run stops judging.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

LABELS = "docs_394_the_guides_name_the_remote_controls_operon_draws"
GATES = "docs_394_the_manuals_say_which_gates_packaging_runs"
TESTS = [LABELS, GATES]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "the-iphone-app-names-a-button-operon-does-not-have": (
        ROOT / "ios/OperonRemoteApp/Views/PairingView.swift",
        "**ペアリング QR を表示** を押して",
        "**ペアリング開始** を押して",
        LABELS,
    ),
    "the-relay-guide-names-a-field-operon-does-not-have": (
        ROOT / "relay/README.md",
        "**Deploy token (optional)**",
        "**Relay deploy token**",
        LABELS,
    ),
    "operon-renames-the-button-and-the-guides-stay": (
        ROOT / "src/remote/ui.rs",
        'tr("ペアリング QR を表示")',
        'tr("端末のペアリング")',
        LABELS,
    ),
    "the-manual-says-every-packaging-runs-the-suite": (
        ROOT / "docs/MANUAL.md",
        "With `--full` it also runs\n`cargo test --locked` before building.",
        "It also runs\n`cargo test --locked` before building.",
        GATES,
    ),
    "packaging-runs-the-suite-every-time": (
        ROOT / "scripts/package-macos.sh",
        'if [[ "$full_mode" -eq 1 ]]; then\n  cargo test --locked 9>&-\nfi',
        "cargo test --locked 9>&-",
        GATES,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
