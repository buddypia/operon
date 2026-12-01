#!/usr/bin/env python3
"""The mutation sweep for change 329: a project's detail opens beside the
session column and the projects page goes. Runner: scripts/mutation_sweep.py."""
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["project_329_"]
# Incremental rebuilds keep the sweep inside the CI ceiling (change 270).
os.environ["CARGO_INCREMENTAL"] = "1"
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

APP = ROOT / "src/app.rs"
SCREENS = ROOT / "src/app/screens.rs"
ADD = ROOT / "src/app/column_add.rs"
KEYS = ROOT / "src/app/keymap.rs"
TOAST = ROOT / "src/app/toast.rs"
ORDER = ROOT / "src/app/session_order.rs"

MUTATIONS = {
    # R1: the toolbar draws a projects tab again.
    "toolbar-projects-tab": (
        SCREENS,
        "                        (Page::Sessions, ICON_SHOW, tr(\"セッション\")),\n                    ] {",
        "                        (Page::Sessions, ICON_SHOW, tr(\"セッション\")),\n                        (Page::Project, ICON_PROJECT, tr(\"プロジェクト\")),\n                    ] {",
    ),
    # R1, the claim "セッション reads as current beside the detail".
    "sessions-not-current-beside-detail": (
        SCREENS,
        "|| (page == Page::Sessions && self.page.has_session_column());",
        "|| false;",
    ),
    # R2: a name click only chooses.
    "name-click-does-not-open": (
        SCREENS,
        "                                                if response.clicked() {\n                                                    open_detail = Some(project_id);",
        "                                                if false {\n                                                    open_detail = Some(project_id);",
    ),
    # R3: 「ターミナルに戻る」 stays on the detail.
    "back-button-stays": (
        SCREENS,
        "        if quiet_button(ui, palette, tr(\"ターミナルに戻る\")).clicked() {\n            self.page = Page::Sessions;",
        "        if quiet_button(ui, palette, tr(\"ターミナルに戻る\")).clicked() {\n            self.page = Page::Project;",
    ),
    # R4: the one function sets the page but not the workspace's project.
    "detail-skips-workspace-project": (
        APP,
        "        self.select_workspace_project(project_id);\n        self.page = Page::Project;",
        "        self.page = Page::Project;",
    ),
    # R4: a re-added project does not open.
    "re-added-project-not-opened": (
        APP,
        "                self.open_project_detail(existing_id);\n                self.notice",
        "                self.notice",
    ),
    # R4: the worktree menu opens the detail on the wrong tab.
    "worktrees-tab-forgotten": (
        APP,
        "        self.open_project_detail(project_id);\n        self.project_tab = ProjectTab::Worktrees;",
        "        self.open_project_detail(project_id);",
    ),
    # R4: ⌘2 opens the first project rather than the chosen one.
    "chosen-project-ignored": (
        APP,
        "            .selected_project\n            .filter(known)\n            .or(self.workspace_project.filter(known))\n            .or_else(",
        "            .workspace_project\n            .filter(|_| false)\n            .or_else(",
    ),
    # R4: the keymap binding goes back to a bare page change.
    "keymap-bare-page": (
        KEYS,
        "                    if page == Page::Project {\n                        self.open_chosen_project_detail();",
        "                    if false {\n                        self.open_chosen_project_detail();",
    ),
    # R4: the column's picker lands on Sessions even beside a detail.
    "column-picker-ignores-detail": (
        ADD,
        "        if self.page == Page::Project {\n            self.open_project_detail(project_id);",
        "        if false {\n            self.open_project_detail(project_id);",
    ),
    # R4: a file opened from away does not set the detail's page.
    "file-from-away-stays": (
        APP,
        "        if self.page != Page::Sessions {\n            self.page = Page::Project;\n        }",
        "",
    ),
    # R4: the palette's file row does not set the page itself.
    "palette-file-row-no-page": (
        SCREENS,
        "                    self.select_project(Some(proj.id));\n                    self.page = Page::Project;\n",
        "                    self.select_project(Some(proj.id));\n",
    ),
    # R5: several folders land on the detail of the last one.
    "several-folders-stay-on-detail": (
        APP,
        "            // The column lists what was added; there is no list page to land on\n            // (change 329).\n            self.page = Page::Sessions;",
        "",
    ),
    # R5: a scan into an empty list stays on the first-launch page.
    "scan-stays-on-first-launch": (
        APP,
        "            // The column lists what was found (change 329).\n            self.page = Page::Sessions;",
        "",
    ),
    # R6: an empty store no longer starts on the first-launch block.
    "empty-store-starts-home": (
        APP,
        "    if store.projects.is_empty() {\n        Page::Project\n    } else {",
        "    if store.projects.is_empty() {\n        Page::Home\n    } else {",
    ),
    # R6: no project chosen shows nothing instead of choosing one.
    "no-chosen-project-not-chosen": (
        SCREENS,
        "                self.open_chosen_project_detail();\n                ui.ctx().request_repaint();",
        "                ui.ctx().request_repaint();",
    ),
    # R6: with no project the block is not drawn.
    "first-launch-block-not-drawn": (
        SCREENS,
        "                    .show(ui, |ui| self.ui_first_launch(ui));",
        "                    .show(ui, |_ui| {});",
    ),
    # R7: the scan is not offered.
    "scan-not-offered": (
        ADD,
        "[ColumnAdd::Session, ColumnAdd::Project, ColumnAdd::Scan];",
        "[ColumnAdd::Session, ColumnAdd::Project];",
    ),
    # R8: the heading menu offers no removal.
    "heading-removal-not-offered": (
        SCREENS,
        "                                                        remove_from = Some(project_id);",
        "                                                        let _ = project_id;",
    ),
    # R8: the removal opens the detail without the confirmation.
    "removal-without-confirmation": (
        SCREENS,
        "            self.open_project_detail(project);\n            self.pending_project_removal = Some(project);",
        "            self.open_project_detail(project);",
    ),
    # R8: a removed project leaves the detail for nowhere.
    "removal-stays-on-detail": (
        APP,
        "        if self.page == Page::Project && !self.store.projects.is_empty() {\n            self.page = Page::Sessions;",
        "        if false {\n            self.page = Page::Sessions;",
    ),
    # R8, the claim "while any project remains": the last one leaves too.
    "removal-leaves-first-launch": (
        APP,
        "        if self.page == Page::Project && !self.store.projects.is_empty() {",
        "        if self.page == Page::Project {",
    ),
    # R9: the drag reset reads Sessions only.
    "drag-reset-sessions-only": (
        APP,
        "        // A delayed history click belongs to the page where it was made.\n        if !self.page.has_session_column() {",
        "        // A delayed history click belongs to the page where it was made.\n        if self.page != Page::Sessions {",
    ),
    # R9: the notice takes a row beside the detail.
    "notice-in-flow-beside-detail": (
        TOAST,
        "let show_notice = self.notice.is_some() && (brief || self.page.has_session_column());",
        "let show_notice = self.notice.is_some() && (brief || self.page == Page::Sessions);",
    ),
    # R9: the durability warning takes a row beside the detail.
    "warning-in-flow-beside-detail": (
        TOAST,
        "let show_warning = self.page.has_session_column() && self.durability_warning.is_some();",
        "let show_warning = self.page == Page::Sessions && self.durability_warning.is_some();",
    ),
    # R9: the inspector shows beside the detail.
    "inspector-beside-detail": (
        SCREENS,
        "            && !self.session_library_open\n            && !project_detail\n            && selected.is_some())",
        "            && !self.session_library_open\n            && selected.is_some())",
    ),
    # R9, the claim "a session finishing beside the detail stays unread".
    "terminal-on-screen-beside-detail": (
        ORDER,
        "        self.page == Page::Sessions\n            && !self.session_library_open\n            && self.terminals_on_screen()",
        "        self.page.has_session_column()\n            && !self.session_library_open\n            && self.terminals_on_screen()",
    ),
    # R9: the tab chords act beside the detail.
    "tab-chords-beside-detail": (
        KEYS,
        "            if self.page == Page::Sessions && !self.session_library_open {\n                if self.chord_consumed(ctx, \"tab.close\")",
        "            if self.page.has_session_column() && !self.session_library_open {\n                if self.chord_consumed(ctx, \"tab.close\")",
    ),
    # R9: a document opens as a workspace tab beside the detail.
    "document-tab-beside-detail": (
        APP,
        "        if self.page == Page::Sessions {\n            self.switch_workspace_project(project.id);",
        "        if self.page.has_session_column() {\n            self.switch_workspace_project(project.id);",
    ),
    # R9: the Files tab loses its own document strip.
    "files-tab-no-document-strip": (
        SCREENS,
        "        if self.page != Page::Sessions {\n            self.ui_editor_tabs(ui, project, palette);",
        "        if false {\n            self.ui_editor_tabs(ui, project, palette);",
    ),
    # R9: the detail selects the active tab's session.
    "detail-selects-active-session": (
        SCREENS,
        "        if !self.session_library_open && !project_detail {\n            if let Some(WorkspaceTab::Session(id))",
        "        if !self.session_library_open {\n            if let Some(WorkspaceTab::Session(id))",
    ),
    # R10: the card list's id comes back.
    "project-card-back": (
        SCREENS,
        "    pub(crate) fn ui_project_centre(",
        "    pub(crate) fn project_row_stub() -> &'static str {\n        \"project-row\"\n    }\n\n    pub(crate) fn ui_project_centre(",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
