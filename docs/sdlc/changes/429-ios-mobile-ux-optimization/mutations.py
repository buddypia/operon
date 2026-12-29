#!/usr/bin/env python3
"""Mutation sweep for change 429. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["remote_429_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "refresh-models-drops-workspace-action": (
        ROOT / "src/remote/protocol.rs",
        "RemoteCommand::RefreshModels { .. } => Some(Self::RefreshModels),",
        "RemoteCommand::RefreshModels { .. } => None,",
    ),
    "terminal-output-loses-has-more-history": (
        ROOT / "src/remote/bridge.rs",
        "has_more_history: omitted > 0,",
        "has_more_history: false,",
    ),
    "digest-uses-truncated-output-instead-of-full-capture": (
        ROOT / "src/remote/bridge.rs",
        "                    digest_input_slice(&sanitized),",
        "                    &prepared.output,",
    ),
    "terminal-view-re-enables-directional-lock": (
        ROOT / "ios/OperonRemoteApp/Views/SelectableTextViews.swift",
        "isDirectionalLockEnabled = false",
        "isDirectionalLockEnabled = true",
    ),
    "radial-overlay-symbol-renamed": (
        ROOT / "ios/OperonRemoteApp/Views/RadialActionMenu.swift",
        "struct RadialActionOverlay: View {",
        "struct DisabledRadialOverlay: View {",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
