#!/usr/bin/env python3
"""Mutation sweep for change 410 (pathless projects + later folder linking)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = [
    "pathless_project_creation_persists_and_rejects_blank_names",
    "pathless_project_targets_route_column_group_and_launch_sheet",
    "pathless_project_sheet_respects_ime_enter_and_escape",
    "pathless_project_home_isolation_and_move_semantics",
    "pathless_project_link_folder_validates_clears_caches_and_keeps_relaunch",
    "pathless_project_ui_menus_and_detail_placeholders",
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

MUTATIONS = {
    "allow-blank-pathless-project-name": (
        ROOT / "src/app/pathless_project.rs",
        "        if trimmed.is_empty() {\n            self.notice = Some(tr(\"プロジェクト名を入力してください。\").into());\n            return Err(ProjectAddition::Declined);\n        }",
        "        if false {\n            self.notice = Some(tr(\"プロジェクト名を入力してください。\").into());\n            return Err(ProjectAddition::Declined);\n        }",
        "pathless_project_creation_persists_and_rejects_blank_names",
    ),
    "ime-enter-submits-pathless-sheet": (
        ROOT / "src/app/pathless_project.rs",
        "        let conversion = sheet.composing\n            || composing\n            || ctx.input(|input| {\n                input\n                    .events\n                    .iter()\n                    .any(|event| matches!(event, egui::Event::Ime(_)))\n            });",
        "        let conversion = false;",
        "pathless_project_sheet_respects_ime_enter_and_escape",
    ),
    "home-fallback-missing-after-folder-link": (
        ROOT / "src/app/relaunch.rs",
        "    if let Some(home) = home {\n        if !out.iter().any(|(path, _)| path == &home) {\n            out.push((home, true));\n        }\n    }",
        "    let _ = home;",
        "pathless_project_link_folder_validates_clears_caches_and_keeps_relaunch",
    ),
    "link-folder-skips-duplicate-check": (
        ROOT / "src/app/launch_projects.rs",
        "        if folder_projects(&self.store.projects)\n            .any(|project| project.id != project_id && project.path == path)\n        {\n            self.notice =\n                Some(tr(\"そのフォルダは別のプロジェクトとして既に登録されています。\").into());\n            return false;\n        }",
        "        if false {\n            self.notice =\n                Some(tr(\"そのフォルダは別のプロジェクトとして既に登録されています。\").into());\n            return false;\n        }",
        "pathless_project_link_folder_validates_clears_caches_and_keeps_relaunch",
    ),
    "claim-heading-menu-link-label-wrong": (
        ROOT / "src/app/project_rename.rs",
        "    if !has_folder\n        && menu_item(\n            ui,\n            palette,\n            ICON_FOLDER_OPEN,\n            tr(\"フォルダを関連付け…\"),\n            false,\n        )\n        .clicked()",
        "    if !has_folder\n        && menu_item(\n            ui,\n            palette,\n            ICON_FOLDER_OPEN,\n            tr(\"フォルダを開く\"),\n            false,\n        )\n        .clicked()",
        "pathless_project_ui_menus_and_detail_placeholders",
    ),
    "checkpoint-runs-on-home-session": (
        ROOT / "src/app.rs",
        "    pub(crate) fn capture_checkpoint(&mut self, session_id: Uuid, summary: &str) {\n        let Some(session) = self.store.sessions.iter().find(|s| s.id == session_id) else {\n            return;\n        };\n        if session_runs_at_home(session, &self.store.projects) {\n            return;\n        }",
        "    pub(crate) fn capture_checkpoint(&mut self, session_id: Uuid, summary: &str) {\n        let Some(session) = self.store.sessions.iter().find(|s| s.id == session_id) else {\n            return;\n        };\n        if false {\n            return;\n        }",
        "pathless_project_home_isolation_and_move_semantics",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
