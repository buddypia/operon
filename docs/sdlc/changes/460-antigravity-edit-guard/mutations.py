#!/usr/bin/env python3
"""Mutation checks for change 460.

Verifies that antigravity_460_edit_and_write_file_are_matched_and_blocked_on_main fails when:
1. `|edit_file` is removed from `.claude/hooks.json`.
2. `|write_file` is removed from `.claude/hooks.json`.
3. `edit_file: 'Edit',` is removed from `.cli/lib/cli-adapter-utils.mjs`.
4. `'Path',` is removed from `ANTIGRAVITY_PATH_FIELD_CANDIDATES` in `.cli/lib/cli-adapter-utils.mjs`.
"""
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[4]
TEST_NAME = "antigravity_460_edit_and_write_file_are_matched_and_blocked_on_main"

MUTANTS = [
    (
        "remove |edit_file from .claude/hooks.json",
        ROOT / ".claude" / "hooks.json",
        b"|edit_file",
        b"",
    ),
    (
        "remove |write_file from .claude/hooks.json",
        ROOT / ".claude" / "hooks.json",
        b"|write_file",
        b"",
    ),
    (
        "remove edit_file mapping from ANTIGRAVITY_TOOL_MAP",
        ROOT / ".cli" / "lib" / "cli-adapter-utils.mjs",
        b"  edit_file: 'Edit',\n",
        b"",
    ),
    (
        "remove 'Path' from ANTIGRAVITY_PATH_FIELD_CANDIDATES",
        ROOT / ".cli" / "lib" / "cli-adapter-utils.mjs",
        "  'Path', // Measured — write_file / edit_file (agy 1.6.4+)\n".encode("utf-8"),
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
