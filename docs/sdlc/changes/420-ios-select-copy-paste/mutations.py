#!/usr/bin/env python3
"""The mutation sweep a change copies. Put it in the change directory as
`mutations.py` and fill in the blocks below. The runner is
scripts/mutation_sweep.py, and its header holds the seven rules every sweep
keeps — read it before writing a mutation. Rule 4 is the one a copy forgets:
mutate the claim, not only the counter. Its line in the change's
verification.yaml is `empirical-mutation`, and CI runs the sweep itself.
"""
import sys
from pathlib import Path

# 1. WHERE. This checkout, found from this file: docs/sdlc/changes/<change>/ is
#    four levels down, and the sweep runs from anywhere.
ROOT = Path(__file__).resolve().parents[4]
KIT = ROOT / "ios/OperonRemoteKit"
TERMINAL_TEXT = KIT / "Sources/OperonRemoteKit/TerminalText.swift"
RUN_SECONDS = 1800

RUST_TEST = "remote_420_paste_reaches_tmux_as_bracketed_paste_and_strips_paste_end"
CHECKS = [
    ["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", RUST_TEST],
    ["swift", "test", "--package-path", str(KIT), "--filter", "TerminalTextTests"],
]

MUTATIONS = {
    "treat-paste-as-raw-keystrokes": (
        ROOT / "src/remote/bridge.rs",
        "            if *paste {",
        "            if false {",
        RUST_TEST,
    ),
    "skip-strip-paste-end": (
        ROOT / "src/remote/bridge.rs",
        "                let cleaned = crate::terminal::engine::strip_paste_end(data);",
        "                let cleaned = data.to_owned();",
        RUST_TEST,
    ),
    "overwrite-active-selection": (
        TERMINAL_TEXT,
        "        if isSelecting {\n            pending = content\n            return nil\n        }",
        "        if false {\n            pending = content\n            return nil\n        }",
    ),
    "keep-crlf-in-paste-chunks": (
        TERMINAL_TEXT,
        '            .replacingOccurrences(of: "\\r\\n", with: "\\n")',
        '            .replacingOccurrences(of: "\\r\\n", with: "\\r\\n")',
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
