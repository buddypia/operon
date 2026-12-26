#!/usr/bin/env python3
"""Mutation sweep for change 406 (left-pane project/group icons and colours)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = [
    "project_appearance_art_catalog_has_144_decodable_128px_webps",
    "project_appearance_glyph_catalog_has_168_bundled_unshadowed_icons",
    "project_appearance_random_assignment_prefers_unused_and_falls_back",
    "project_appearance_custom_icon_upload_normalizes_validates_and_cleans_up",
    "project_appearance_sidecar_roundtrip_and_lenient_unknown_values",
    "project_appearance_sidebar_and_picker_ui_flow",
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
    "unsorted-opens-picker": (
        ROOT / "src/app/project_appearance.rs",
        "        if id == UNSORTED_PROJECT_ID {\n            return;\n        }\n        let draft = self.item_appearance(id);",
        "        let draft = self.item_appearance(id);",
        "project_appearance_sidebar_and_picker_ui_flow",
    ),
    "cancel-deletes-saved-custom-icon": (
        ROOT / "src/app/project_appearance.rs",
        "        if esc || scrim.inner.clicked() {\n            self.cleanup_staged_uploads(state.staged_uploads);\n            return;\n        }",
        "        if esc || scrim.inner.clicked() {\n            self.cleanup_staged_uploads(state.staged_uploads);\n            self.remove_item_appearance(state.target_id);\n            return;\n        }",
        "project_appearance_custom_icon_upload_normalizes_validates_and_cleans_up",
    ),
    "allow-hidden-custom-icon-filename": (
        ROOT / "src/util.rs",
        "        && !name.starts_with('.')\n        && name.len() <= 80",
        "        && name.len() <= 80",
        "project_appearance_custom_icon_upload_normalizes_validates_and_cleans_up",
    ),
    "random-skips-unused-colors": (
        ROOT / "src/app/project_appearance.rs",
        "    let min_color = ProjectColor::PRESETS\n        .iter()\n        .map(|c| color_counts.get(c).copied().unwrap_or(0))\n        .min()\n        .unwrap_or(0);\n    let color_pool: Vec<ProjectColor> = ProjectColor::PRESETS\n        .iter()\n        .copied()\n        .filter(|c| color_counts.get(c).copied().unwrap_or(0) == min_color)\n        .collect();",
        "    let _ = color_counts;\n    let color_pool: Vec<ProjectColor> = ProjectColor::PRESETS.to_vec();",
        "project_appearance_random_assignment_prefers_unused_and_falls_back",
    ),
    "claim-project-menu-appearance-wording-wrong": (
        ROOT / "src/app/project_rename.rs",
        "    if menu_item(\n        ui,\n        palette,\n        ICON_APPEARANCE,\n        tr(\"アイコンと色を変更…\"),\n        false,\n    )",
        "    if menu_item(\n        ui,\n        palette,\n        ICON_APPEARANCE,\n        tr(\"カラー\"),\n        false,\n    )",
        "project_appearance_sidebar_and_picker_ui_flow",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
