#!/usr/bin/env python3
"""Change 455's mutation sweep: each mutation undoes one guard or persistence
rule for excluding open left-pane sessions from automatic idle termination by
default and must turn the test it names red.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
OPEN_EXCLUDE = "auto_cleanup_455_excludes_open_left_pane_sessions_by_default_and_includes_when_checked"
SETTINGS_CHECKBOX = "auto_cleanup_455_settings_checkbox_persists_and_rolls_back_include_open_sessions"
TESTS = [OPEN_EXCLUDE, SETTINGS_CHECKBOX]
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
AUTO = ROOT / "src/app/auto_cleanup.rs"
SCREENS = ROOT / "src/app/screens.rs"
MUTATIONS = {
    "open-session-guard-removed": (
        AUTO,
        "            && (self.auto_cleanup.include_open_sessions || !self.session_is_open(session.id))\n",
        "            && true\n",
        OPEN_EXCLUDE,
    ),
    "include-open-sessions-ignored": (
        AUTO,
        "            && (self.auto_cleanup.include_open_sessions || !self.session_is_open(session.id))\n",
        "            && !self.session_is_open(session.id)\n",
        OPEN_EXCLUDE,
    ),
    "default-include-open-true": (
        AUTO,
        "            include_open_sessions: false,\n",
        "            include_open_sessions: true,\n",
        SETTINGS_CHECKBOX,
    ),
    "rollback-drops-include-open": (
        AUTO,
        "                self.auto_cleanup.include_open_sessions = previous.3;\n",
        "",
        SETTINGS_CHECKBOX,
    ),
    "checkbox-change-not-saved": (
        SCREENS,
        "                || next_include_open != self.auto_cleanup.include_open_sessions\n",
        "",
        SETTINGS_CHECKBOX,
    ),
    "checkbox-enabled-when-auto-stop-off": (
        SCREENS,
        "            ui.add_enabled_ui(next_idle_hours > 0, |ui| {\n",
        "            ui.add_enabled_ui(true, |ui| {\n",
        SETTINGS_CHECKBOX,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
