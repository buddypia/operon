"""Change 423's mutation sweep: each mutation undoes one guard of automatic
session cleanup and must turn the test it names red.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
TARGETS = "auto_cleanup_423_stops_idle_cli_archived_and_plain_terminal_sessions"
PROTECT = "auto_cleanup_423_protects_active_pinned_port_dependent_and_open_custom"
FINISH = "auto_cleanup_423_finish_auto_stop_records_cancelled_closes_tab_and_ended_at"
PRUNE = "auto_cleanup_423_prunes_expired_ended_sessions_and_cleans_tabs_and_caches"
PRUNE_PROTECT = "auto_cleanup_423_prune_protects_pinned_selected_dependent_and_relaunching"
SETTINGS = "auto_cleanup_423_settings_ui_and_sidecar_round_trip"
OBSERVER = "auto_cleanup_423_observer_reports_window_activity_for_alive_panes"
TESTS = [TARGETS, PROTECT, FINISH, PRUNE, PRUNE_PROTECT, SETTINGS, OBSERVER]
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
OBS = ROOT / "src/tmux/observer.rs"
MUTATIONS = {
    "idle-stop-disabled-ignored": (
        AUTO,
        "        if self.auto_cleanup.idle_stop_hours == 0\n",
        "        if false\n",
        TARGETS,
    ),
    "plain-terminal-threshold-boundary": (
        AUTO,
        "                if now_epoch.saturating_sub(last) >= threshold {\n                    plain_targets.push((session.id, session.tmux_name.clone(), last));\n",
        "                if now_epoch.saturating_sub(last) > threshold {\n                    plain_targets.push((session.id, session.tmux_name.clone(), last));\n",
        TARGETS,
    ),
    "pinned-not-protected-from-auto-stop": (
        AUTO,
        "            && !self.is_session_pinned(session.id)\n",
        "",
        PROTECT,
    ),
    "unread-not-protected-from-auto-stop": (
        AUTO,
        "            && !self.is_session_unread(session.id)\n",
        "",
        PROTECT,
    ),
    "ports-not-protected-from-auto-stop": (
        AUTO,
        "            && self.session_ports(session).own.is_empty()\n",
        "            && true\n",
        PROTECT,
    ),
    "open-custom-stopped": (
        AUTO,
        "                    || self.is_session_archived(session.id);\n",
        "                    || true;\n",
        PROTECT,
    ),
    "auto-stop-skips-ended-at": (
        AUTO,
        "        for &id in &stopped {\n            self.record_session_ended_now(id, ended_at);\n        }\n",
        "",
        FINISH,
    ),
    "prune-disabled-ignored": (
        AUTO,
        "        if self.auto_cleanup.prune_ended_days == 0 {\n            return Vec::new();\n        }\n",
        "",
        PRUNE,
    ),
    "prune-ignores-pinned": (
        AUTO,
        "                    || self.is_session_pinned(session.id)\n",
        "",
        PRUNE_PROTECT,
    ),
    "prune-ignores-selected": (
        AUTO,
        "                    || self.selected_session == Some(session.id)\n",
        "",
        PRUNE_PROTECT,
    ),
    "prune-ignores-dependent": (
        AUTO,
        "                    || queued_dependency_count(&self.store.sessions, session.id) > 0\n",
        "",
        PRUNE_PROTECT,
    ),
    "settings-save-failure-not-reverted": (
        AUTO,
        "                self.auto_cleanup.idle_stop_hours = previous.0;\n",
        "",
        SETTINGS,
    ),
    "observer-drops-last-output": (
        OBS,
        "            if let Some(last_output) = reading.mark.last_output {\n                found.last_outputs.push((session.id, last_output));\n            }\n",
        "",
        OBSERVER,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
