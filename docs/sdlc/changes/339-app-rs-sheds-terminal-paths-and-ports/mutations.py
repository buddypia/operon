#!/usr/bin/env python3
"""Change 339's mutation sweep: the code that moved out of src/app.rs is still
guarded where it now lives. Breaking it in its new home must turn a test red.
The runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

# A test build takes over twelve minutes on a loaded machine.
RUN_SECONDS = 2700

TESTS = [
    "ports_262_session_splits_own_from_elsewhere",
    "test_open_terminal_target_external_in_worktree_falls_back_to_project_root",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

PORTS = ROOT / "src/app/ports_view.rs"
PATHS = ROOT / "src/app/terminal_paths.rs"

MUTATIONS = {
    # The claim: a session's own ports are still told from the project's others.
    "ports-split-lost": (
        PORTS,
        "            if worktree.is_some_and(|worktree| root.spellings.contains(worktree)) {\n",
        "            if false {\n",
    ),
    # The claim: a resolved name is still remembered for the pane to draw.
    "resolution-forgotten": (
        PATHS,
        "            self.resolved_paths\n                .insert(candidate.clone(), resolved.clone());\n",
        "            self.resolved_paths\n                .insert(candidate.clone(), None);\n",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
