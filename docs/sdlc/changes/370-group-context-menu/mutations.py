#!/usr/bin/env python3
"""Change 370's mutation sweep: a group heading's menu creates sessions and
projects, and the column's menus read create, edit, move, then close or
delete. Undoing any one must turn a test red.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 2700

TESTS = [
    "change_370_a_group_menu_creates_sessions_and_projects",
    "change_370_a_project_added_from_a_group_joins_it",
    "change_370_column_menus_read_create_edit_move_then_remove",
]
CHECKS = [
    [
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "--",
        *TESTS,
    ]
]

GROUPS = ROOT / "src/app/project_groups.rs"
ADD = ROOT / "src/app/column_add.rs"
RENAME = ROOT / "src/app/project_rename.rs"
SCREENS = ROOT / "src/app/screens.rs"

MUTATIONS = {
    "group-menu-offers-nothing-to-create": (
        GROUPS,
        "                                    add = Some(choice);",
        "                                    let _ = choice;",
    ),
    "empty-group-offers-a-session": (
        ADD,
        "        if holds_projects\n            && menu_item(",
        "        if true\n            && menu_item(",
    ),
    "group-project-not-filed": (
        ADD,
        "        if !holds {",
        "        if false {",
    ),
    "group-stays-folded": (
        ADD,
        "        if folded {\n            self.toggle_group_fold(group);",
        "        if false {\n            self.toggle_group_fold(group);",
    ),
    "group-session-ignores-current": (
        ADD,
        "                if let Some(project) = current.or_else(|| members.first().copied()) {",
        "                if let Some(project) = members.first().copied() {",
    ),
    "project-add-below-rename": (
        RENAME,
        "    if OperonApp::ui_column_add_project_item(ui, palette) {\n        action = Some(ProjectHeadingMenuAction::AddProject);\n    }\n    ui.separator();\n    if menu_item(ui, palette, ICON_EDIT, tr(\"名前を変更\"), false).clicked() {\n        action = Some(ProjectHeadingMenuAction::Rename);\n        ui.close();\n    }\n",
        "    ui.separator();\n    if menu_item(ui, palette, ICON_EDIT, tr(\"名前を変更\"), false).clicked() {\n        action = Some(ProjectHeadingMenuAction::Rename);\n        ui.close();\n    }\n    if OperonApp::ui_column_add_project_item(ui, palette) {\n        action = Some(ProjectHeadingMenuAction::AddProject);\n    }\n",
    ),
    "row-close-before-move": (
        SCREENS,
        "                                    if menu_close_item(ui, palette, pinned) {\n                                        close_row = true;\n                                    }\n                                });",
        "                                });",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
