#!/usr/bin/env python3
"""Mutation check for change 431: reverting cf pin must fail relay_431 test."""
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[4]
TARGET = ROOT / "relay" / "package.json"
ORIGINAL = TARGET.read_bytes()
OLD = b'"cf": "1.4.0"'
NEW = b'"cf": "^1.0.0-beta.21"'

assert OLD in ORIGINAL, f"expected {OLD!r} in {TARGET}"
mutated = ORIGINAL.replace(OLD, NEW, 1)

try:
    TARGET.write_bytes(mutated)
    proc = subprocess.run(
        ["cargo", "test", "--locked", "relay_431_cf_version_is_pinned_and_locked"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
finally:
    TARGET.write_bytes(ORIGINAL)

if proc.returncode == 0:
    print("FAIL: mutant survived (relay_431_cf_version_is_pinned_and_locked passed)")
    sys.exit(1)

print("PASS: mutant caught (relay_431_cf_version_is_pinned_and_locked failed)")
