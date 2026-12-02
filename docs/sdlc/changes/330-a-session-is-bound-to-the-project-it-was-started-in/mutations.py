#!/usr/bin/env python3
"""The mutation sweep for change 330: the 「未分類」 group heads the session
column and a session moves between projects by drag or menu.
Runner: scripts/mutation_sweep.py."""
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["unsorted_330_", "move_330_"]
# Incremental rebuilds keep the sweep inside the CI ceiling (change 270).
os.environ["CARGO_INCREMENTAL"] = "1"
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

APP = ROOT / "src/app.rs"
SCREENS = ROOT / "src/app/screens.rs"
ORDER = ROOT / "src/app/session_order.rs"
MENU = ROOT / "src/app/launch_menu.rs"
RELAUNCH = ROOT / "src/app/relaunch.rs"
TREE = ROOT / "src/ui/session_tree.rs"
GIT = ROOT / "src/git.rs"

MUTATIONS = {
    # R1: 「未分類」 sorts with the projects rather than first.
    "unsorted-not-first": (
        TREE,
        "projects.sort_by_key(|project| !project.borrow().is_unsorted());",
        "projects.sort_by_key(|_| false);",
    ),
    # R1: no group before its first session.
    "no-group-without-record": (
        ORDER,
        "if !filtering && !self.store.projects.iter().any(Project::is_unsorted) {",
        "if false {",
    ),
    # R1: a project can be dropped above 「未分類」.
    "unsorted-is-a-drop-target": (
        SCREENS,
        "if !project.unsorted {\n                        targets.push(",
        "if true {\n                        targets.push(",
    ),
    # R2: the group's + starts nothing.
    "unsorted-plus-starts-nothing": (
        MENU,
        "(Some(choice), LaunchPlace::Unsorted) => self.launch_unsorted(choice),",
        "(Some(_), LaunchPlace::Unsorted) => {}",
    ),
    # R2: the record is created somewhere other than the home folder.
    "unsorted-not-at-home": (
        ORDER,
        "            path: home,\n            name: tr(\"未分類\").into(),",
        "            path: home.join(\"elsewhere\"),\n            name: tr(\"未分類\").into(),",
    ),
    # R3: 「未分類」 counts as a registered project.
    "unsorted-is-registered": (
        ORDER,
        "projects.iter().filter(|project| !project.is_unsorted())",
        "projects.iter().filter(|_| true)",
    ),
    # R3: the project detail shows 「未分類」.
    "unsorted-detail": (
        SCREENS,
        "            .selected_project()\n            .filter(|project| !project.is_unsorted())",
        "            .selected_project()\n            .filter(|_| true)",
    ),
    # R4: the inspector offers files and changes of the home folder.
    "home-folder-scanned": (
        TREE,
        "        if session_runs_at_home(session, &self.store.projects) {\n            return None;",
        "        if false {\n            return None;",
    ),
    # R4: the folder-trust prompt is answered at the home folder.
    "home-folder-trusted": (
        APP,
        "        auto_approve && !at_unsorted_root,",
        "        auto_approve,",
    ),
    # R5: a release over another project does nothing.
    "drop-does-not-move": (
        SCREENS,
        "                                move_to = Some((session, project_id));",
        "                                let _ = (session, project_id);",
    ),
    # R5/R8: the folder it ran in is not written down.
    "move-forgets-folder": (
        ORDER,
        "            stored.worktree_path = directory;",
        "            let _ = directory;",
    ),
    # R5: the tab stays in the old project's workspace.
    "move-keeps-old-tab": (
        ORDER,
        "        if self.workspace_project == Some(from) {\n            self.workspace.close(&tab);",
        "        if false {\n            self.workspace.close(&tab);",
    ),
    # R6: the submenu's choice does nothing.
    "menu-does-not-move": (
        SCREENS,
        "move_to = Some((id, other.id));",
        "let _ = (id, other.id);",
    ),
    # F1: a move to 「未分類」 before its record exists does nothing.
    "move-to-unsorted-needs-record": (
        ORDER,
        "        if target == UNSORTED_PROJECT_ID && self.ensure_unsorted_project().is_none() {",
        "        if false {",
    ),
    # R7: a worktree session moves.
    "worktree-moves": (
        ORDER,
        "        if !session_can_move(session, &self.store.projects) {",
        "        if false {",
    ),
    # R7: a failed write keeps the move.
    "failed-write-kept": (
        ORDER,
        "        if !self.persist() {\n            self.store = previous;\n            return false;\n        }\n        let tab",
        "        if !self.persist() {\n            return false;\n        }\n        let tab",
    ),
    # R8: the gate asks only the session's own project.
    "gate-own-project-only": (
        APP,
        "        owner.map_or(fallback, Path::to_path_buf),",
        "        owner.filter(|_| false).map_or(fallback, Path::to_path_buf),",
    ),
    # R8: a worktree under the home folder is accepted.
    "home-worktree-accepted": (
        GIT,
        "                .filter(|(_, root_only)| !root_only)",
        "                .filter(|_| true)",
    ),
    # R9: a moved session counts as placed by its old tab.
    "relaunch-tab-lost": (
        RELAUNCH,
        "                    if !in_project(*id) {\n                        placed.remove(id);",
        "                    if false {\n                        placed.remove(id);",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
