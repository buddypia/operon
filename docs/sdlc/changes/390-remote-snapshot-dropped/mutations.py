#!/usr/bin/env python3
"""Mutation sweep for change 390. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["remote_390_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

BRIDGE = ROOT / "src/remote/bridge.rs"

MUTATIONS = {
    "the-snapshot-is-sent-at-any-size": (
        BRIDGE,
        "let room = REMOTE_MAX_SNAPSHOT_BYTES.saturating_sub(json_len(&event));",
        "let room = usize::MAX;",
    ),
    "running-sessions-do-not-go-first": (
        BRIDGE,
        "(ended, session.archived)",
        "(ended && false, session.archived)",
    ),
    "archived-sessions-do-not-go-last": (
        BRIDGE,
        "(ended, session.archived)",
        "(ended, session.archived && false)",
    ),
    "the-oldest-ended-sessions-are-kept": (
        BRIDGE,
        "(0..sessions.len()).rev().collect()",
        "(0..sessions.len()).collect()",
    ),
    "an-event-that-was-not-sent-is-not-reported": (
        BRIDGE,
        "*last_error = Some(err.to_string());",
        "let _ = (&last_error, err);",
    ),
    "the-audit-log-has-no-time": (
        ROOT / "src/remote/ui.rs",
        "RichText::new(relative_time(entry.timestamp))",
        'RichText::new("")',
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
