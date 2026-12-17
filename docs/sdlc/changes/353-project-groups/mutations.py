#!/usr/bin/env python3
"""Mutation sweep for change 353: each guard of project groups turns a
change_353_* test red when it is removed. Runner: scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

CHECKS = [
    [
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "change_353_",
    ]
]

GROUPS = ROOT / "src/app/project_groups.rs"
ORDER = ROOT / "src/app/session_order.rs"

MUTATIONS = {
    "project_groups.rs a group can be dropped inside a group": (
        GROUPS,
        "            if is_group || before == Some(moved) {",
        "            if before == Some(moved) {",
    ),
    "project_groups.rs a project is claimed by two groups": (
        GROUPS,
        "            .filter(|id| ordered.contains(id) && claimed.insert(*id))",
        "            .filter(|id| ordered.contains(id))",
    ),
    "project_groups.rs the header's upper half files into the group": (
        GROUPS,
        "    if let Some(block) = inside.filter(|block| pos.y >= block.header.center().y) {",
        "    if let Some(block) = inside {",
    ),
    "session_order.rs folding a group does not redraw the column": (
        ORDER,
        "        self.session_arrangement.groups.hash(&mut h);\n",
        "",
    ),
    "session_order.rs a folded group still lists its projects": (
        ORDER,
        "                    let folded = group.folded && !filtering;",
        "                    let folded = false && !filtering;",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
