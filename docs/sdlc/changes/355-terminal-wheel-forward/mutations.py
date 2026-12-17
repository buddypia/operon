#!/usr/bin/env python3
"""Change 355's mutation sweep: each claim about handing the wheel to a CLI on
the alternate screen is guarded. Undoing any one of them must turn a test red.
None needs tmux. The runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

# A test build takes over twelve minutes on a loaded machine.
RUN_SECONDS = 2700

TESTS = ["wheel_355_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

TERMINAL = ROOT / "src/ui/terminal.rs"
TMUX = ROOT / "src/tmux.rs"

MUTATIONS = {
    # The claim: on the normal screen the wheel stays with the pane.
    "normal-screen-forwards": (
        TERMINAL,
        "    if !mouse.alternate || notches == 0 {\n",
        "    if notches == 0 {\n",
    ),
    # The claim: a fling is capped.
    "no-cap": (
        TERMINAL,
        "notches.unsigned_abs().min(TERMINAL_WHEEL_MAX_NOTCHES) as usize",
        "notches.unsigned_abs() as usize",
    ),
    # The claim: no mouse asked for is arrow keys.
    "no-arrow-keys": (
        TERMINAL,
        "    if !mouse.tracking {\n",
        "    if !mouse.tracking && notches == i32::MIN {\n",
    ),
    # The claim: reports are one-based.
    "zero-based-cells": (
        TERMINAL,
        "(column.saturating_add(1), row.saturating_add(1))",
        "(column, row)",
    ),
    # The claim: the marker's flags are read.
    "flags-ignored": (
        TMUX,
        "parts.next().is_some_and(|flag| flag.trim() == \"1\")",
        "parts.next().is_some_and(|flag| flag.trim() == \"x\")",
    ),
    # The claim: raw bytes go to tmux as hex, not as text.
    "bytes-as-text": (
        TMUX,
        "                arguments.push(\"-H\".to_owned());\n",
        "                arguments.push(\"-l\".to_owned());\n",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
