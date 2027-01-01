#!/usr/bin/env python3
"""Mutation checks for change 458.

Verifies that relay_458_trunk_sync_and_cleanup_worktree_auto_sync fails when:
1. `relay\\.sync` is removed from `.claude/config/worktree-policy.json`.
2. `syncRelayDepsBestEffort` call is removed from `cmdCleanupWorktree` in `.claude/scripts/create-pr/ops.mjs`.
3. `scripts/sync-relay-deps.sh` and `relay/scripts/check-deps.mjs` are removed from `gate-configuration` in `docs/sdlc/risk.yaml`.
"""
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[4]
TEST_NAME = "relay_458_trunk_sync_and_cleanup_worktree_auto_sync"

MUTANTS = [
    (
        "remove relay.sync from trunk_bash_allowlist",
        ROOT / ".claude" / "config" / "worktree-policy.json",
        b"|relay\\\\.sync",
        b"",
    ),
    (
        "remove syncRelayDepsBestEffort call from cmdCleanupWorktree",
        ROOT / ".claude" / "scripts" / "create-pr" / "ops.mjs",
        b"  warnings.push(...syncRelayDepsBestEffort(PROJECT_DIR));\n",
        b"",
    ),
    (
        "remove sync scripts from gate-configuration in risk.yaml",
        ROOT / "docs" / "sdlc" / "risk.yaml",
        b",scripts/sync-relay-deps.sh,relay/scripts/check-deps.mjs",
        b"",
    ),
]

for label, target, old, new in MUTANTS:
    original = target.read_bytes()
    assert old in original, f"expected {old!r} in {target} for mutant {label!r}"
    mutated = original.replace(old, new, 1)
    try:
        target.write_bytes(mutated)
        proc = subprocess.run(
            ["cargo", "test", "--locked", TEST_NAME],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
    finally:
        target.write_bytes(original)

    if proc.returncode == 0:
        print(f"FAIL: mutant survived ({label})")
        sys.exit(1)
    print(f"PASS: mutant caught ({label})")
