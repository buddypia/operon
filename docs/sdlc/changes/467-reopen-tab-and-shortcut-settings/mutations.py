#!/usr/bin/env python3
"""Mutation sweep for change 467: closed session tab restore and Settings shortcut editor."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

REOPEN = "reopen_467_restores_closed_tab_group_skips_other_project_open_and_revives_idle_terminal"
KEYMAP = "keymap_467_settings_records_rebinds_clears_resets_and_persists"

TESTS = [REOPEN, KEYMAP]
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

APP = ROOT / "src/app.rs"
KEYMAP_RS = ROOT / "src/app/keymap.rs"
SESSION_ORDER = ROOT / "src/app/session_order.rs"

MUTATIONS = {
    "skip-remembered-split-group-on-reopen": (
        SESSION_ORDER,
        "                    self.switch_workspace_project(project);\n"
        "                    if let Some(group_id) = remembered_group {\n"
        "                        if self\n"
        "                            .workspace\n"
        "                            .groups\n"
        "                            .iter()\n"
        "                            .any(|group| group.id == group_id)\n"
        "                        {\n"
        "                            self.workspace.focused = Some(group_id);\n"
        "                        }\n"
        "                    }\n",
        "                    self.switch_workspace_project(project);\n",
        REOPEN,
    ),
    "ignore-project-workspaces-in-workspace-tab-is-open": (
        SESSION_ORDER,
        "        self.workspace\n"
        "            .groups\n"
        "            .iter()\n"
        "            .any(|group| group.tabs.contains(tab))\n"
        "            || self\n"
        "                .project_workspaces\n"
        "                .values()\n"
        "                .any(|(tabs, _)| tabs.groups.iter().any(|group| group.tabs.contains(tab)))\n",
        "        self.workspace\n"
        "            .groups\n"
        "            .iter()\n"
        "            .any(|group| group.tabs.contains(tab))\n",
        REOPEN,
    ),
    "skip-reopen-after-stop-preservation": (
        SESSION_ORDER,
        "        if reopen_requested && self.session_has_a_tab(session_id) {\n",
        "        if false && reopen_requested && self.session_has_a_tab(session_id) {\n",
        REOPEN,
    ),
    "omit-handle-keymap-recording-before-shortcuts": (
        APP,
        "        self.handle_keymap_recording(ctx);\n",
        "",
        KEYMAP,
    ),
    "skip-reserved-chord-check": (
        KEYMAP_RS,
        "                if is_reserved_chord(chord) {\n",
        "                if false && is_reserved_chord(chord) {\n",
        KEYMAP,
    ),
    "skip-conflict-detection-in-set-keymap-binding": (
        KEYMAP_RS,
        "        let chord = chord.map(normalize_chord);\n"
        "        if let Some(chord) = chord {\n"
        "            if let Some(other) = self.keymap.owner_of(chord, id) {\n",
        "        let chord = chord.map(normalize_chord);\n"
        "        if let Some(chord) = chord {\n"
        "            if let Some(other) = Option::<&'static str>::None {\n",
        KEYMAP,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
