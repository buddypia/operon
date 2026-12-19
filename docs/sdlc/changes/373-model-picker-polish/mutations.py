#!/usr/bin/env python3
"""Change 373's mutation sweep: each claim about the model picker is guarded.
Claude's aliases are named by their newest version; the list is sectioned,
searched and led by recent models; what is typed can be an ID only when it is
not already listed; the sheet's model is chosen beside the agent and the
choice is written. Undoing any one of them must turn a test red.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 2700

TESTS = [
    "picker_373_claude_aliases_are_named_by_their_newest_version",
    "picker_373_rows_are_sectioned_searched_and_led_by_recent_models",
    "picker_373_what_is_typed_can_be_used_as_an_id",
    "picker_373_the_launch_sheet_chooses_a_model_beside_the_agent",
    "picker_373_a_typed_id_is_chosen_from_the_keyboard",
    "picker_373_the_plus_menu_lists_models_and_starts_the_one_chosen",
    "parse_grok_models_output_extracts_list_and_default_marker",
    "session_273_dangerous_options_open_the_sheet",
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

MODELS = ROOT / "src/agents/models.rs"
PICKER = ROOT / "src/app/model_picker.rs"
LAUNCH_MENU = ROOT / "src/app/launch_menu.rs"
SCREENS = ROOT / "src/app/screens.rs"

MUTATIONS = {
    "claude-alias-shown-as-its-bare-word": (
        MODELS,
        "        latest.push(AgentModelOption::new(family, label).group(MODEL_GROUP_LATEST));",
        "        let _ = label;\n        latest.push(AgentModelOption::new(family, family).group(MODEL_GROUP_LATEST));",
    ),
    "recent-models-shown-while-searching": (
        MODELS,
        "    if query.trim().is_empty() && options.len() > MODEL_PICKER_SHORT_LIST {",
        "    if options.len() > MODEL_PICKER_SHORT_LIST {",
    ),
    "sections-left-in-first-seen-order": (
        MODELS,
        "    groups.sort_by_key(|group| rank(group));",
        "    let _ = &mut groups;",
    ),
    "typed-id-offered-for-a-listed-model": (
        MODELS,
        "        && options.iter().all(|option| option.id != typed))",
        "        && !options.is_empty())",
    ),
    "grok-default-marker-dropped": (
        MODELS,
        "            (None, Some(rest)) => (rest, true),",
        "            (None, Some(rest)) => (rest, false),",
    ),
    "picker-choice-not-written": (
        PICKER,
        "        *value = model.clone();",
        "        let _ = (model, &value);",
    ),
    "sheet-model-row-not-drawn": (
        SCREENS,
        "        self.ui_launch_model_row(ui, palette);\n        ui.add_space(SPACE_MD);",
        "        ui.add_space(SPACE_MD);",
    ),
    "menu-names-no-model-for-a-plain-press": (
        LAUNCH_MENU,
        "    if remembered.is_empty() {\n        tr(\"既定\")",
        "    if !remembered.is_empty() {\n        tr(\"既定\")",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
