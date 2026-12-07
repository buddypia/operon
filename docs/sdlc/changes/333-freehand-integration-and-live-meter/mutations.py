#!/usr/bin/env python3
"""The mutation sweep for change 333: Freehand integration and live local
runtime meter guards must turn red when broken.
Runner: scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

TESTS = [
    "freehand_333_launch_and_resume_preserve_all_options",
    "freehand_333_hooks_install_remove_and_report_activity",
    "freehand_333_session_discovery_transcript_and_handoff",
    "freehand_333_runtime_meter_reads_freehand_codex_and_claude_and_aggregates",
    "freehand_333_ui_renders_session_meter_and_home_efficiency_card",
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

AGENTS = ROOT / "src/agents.rs"
HOOKS = ROOT / "src/tmux/hooks.rs"
HISTORY = ROOT / "src/history.rs"
METER = ROOT / "src/meter.rs"
METER_VIEW = ROOT / "src/app/meter_view.rs"

MUTATIONS = {
    "freehand resume drops --provider option": (
        AGENTS,
        '                name: "--provider",\n                takes_value: true,\n                role: LaunchOptionRole::Mode,',
        '                name: "--provider",\n                takes_value: true,\n                role: LaunchOptionRole::RefusedByResume,',
    ),
    "freehand hook uninstall wipes foreign user hooks": (
        HOOKS,
        "        entries.retain(|entry| !freehand_hook_entry_is_managed(entry, &marker));",
        "        entries.clear();",
    ),
    "freehand transcript reader fails to strip <context> wrapper": (
        HISTORY,
        '    text.rsplit_once("</context>")\n        .map(|(_, rest)| rest.trim())\n        .unwrap_or_else(|| text.trim())',
        "    text.trim()",
    ),
    "claude meter skips duplicate requestId deduplication": (
        METER,
        "        if !seen.insert(key) {\n            continue;\n        }",
        "        let _ = seen.insert(key);",
    ),
    "session header omits live runtime meter": (
        METER_VIEW,
        "        let response = ui.label(RichText::new(label).size(11.5).color(ink));",
        "        let response = ui.label(RichText::new(\"\").size(11.5).color(ink));",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
