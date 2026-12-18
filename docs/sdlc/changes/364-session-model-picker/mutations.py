#!/usr/bin/env python3
"""Change 364's mutation sweep: each claim about dynamic model discovery,
MRU sanitization, launch model overrides, and remote model propagation is
guarded. Undoing any one of them must turn a test red.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 2700

TESTS = [
    "parse_codex_models_cache_filters_hidden_and_sorts_by_priority",
    "parse_antigravity_models_output_handles_tabs_spaces_and_spinner_cr",
    "parse_grok_models_output_extracts_list_and_default_marker",
    "merge_model_options_and_recent_models_mru_roundtrip",
    "workspace_agent_launch_with_model_overrides_and_validates",
    "remote_layout_and_create_session_carry_models",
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
SETTINGS = ROOT / "src/agents/settings.rs"
LAUNCH_MENU = ROOT / "src/app/launch_menu.rs"
REMOTE_UI = ROOT / "src/remote/ui.rs"

MUTATIONS = {
    "codex-cache-keeps-hidden-models": (
        MODELS,
        '        if entry.visibility.as_deref() == Some("hide") {\n            continue;\n        }',
        "        let _ = &entry.visibility;",
    ),
    "agy-parser-skips-tab-separator": (
        MODELS,
        "        let (id, label) = if let Some((left, right)) = line.split_once('\\t') {",
        "        let (id, label) = if let Some((left, right)) = line.split_once(\"\\0\") {",
    ),
    "grok-parser-drops-default-star": (
        MODELS,
        '            .or_else(|| trimmed.strip_prefix("* "))',
        '            .or_else(|| trimmed.strip_prefix("! "))',
    ),
    "recent-model-accepts-unsafe-option": (
        SETTINGS,
        "        || !is_safe_agent_option(trimmed)",
        "        || false",
    ),
    "launch-override-ignores-model": (
        LAUNCH_MENU,
        "            settings.model = trimmed.to_owned();",
        "            let _ = trimmed;",
    ),
    "remote-layout-omits-launch-models": (
        REMOTE_UI,
        "                    layout.launch_models.insert(choice.clone(), options);",
        "                    let _ = (choice, options);",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
