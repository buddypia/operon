#!/usr/bin/env python3
"""Mutation check for change 457: removing predeploy guard must fail relay_457 test."""
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[4]
TARGET = ROOT / "relay" / "package.json"
ORIGINAL = TARGET.read_bytes()
OLD = b'    "predeploy": "node scripts/check-deps.mjs",\n'

assert OLD in ORIGINAL, f"expected {OLD!r} in {TARGET}"
mutated = ORIGINAL.replace(OLD, b"", 1)

try:
    TARGET.write_bytes(mutated)
    proc = subprocess.run(
        ["cargo", "test", "--locked", "relay_457_guards_against_stale_node_modules"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
finally:
    TARGET.write_bytes(ORIGINAL)

if proc.returncode == 0:
    print("FAIL: mutant survived (relay_457_guards_against_stale_node_modules passed)")
    sys.exit(1)

print("PASS: mutant caught (relay_457_guards_against_stale_node_modules failed)")
