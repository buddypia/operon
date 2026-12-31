#!/usr/bin/env python3
"""Change 452's mutation sweep: each mutation undoes one fix or guard for
automatic release and removal of idle/abandoned sessions and must turn the
test it names red.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
ABANDONED = "auto_cleanup_452_stops_abandoned_unread_waiting_hidden_and_unowned_port_sessions"
PERSIST = "auto_cleanup_452_persists_last_active_and_resists_window_activity_noise"
REMOVE = "auto_cleanup_452_finish_auto_stop_removes_session_record_and_sidecars"
PROBE = "auto_cleanup_452_idle_shell_probe_allows_background_helpers_and_rejects_foreground_commands"
SETTINGS = "auto_cleanup_423_settings_ui_and_sidecar_round_trip"
TESTS = [ABANDONED, PERSIST, REMOVE, PROBE, SETTINGS]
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
TMUX = ROOT / "src/tmux.rs"
MUTATIONS = {
    "legacy-default-not-migrated": (
        AUTO,
        "    if !state.policy_customized && state.idle_stop_hours == 24 && state.prune_ended_days == 7 {\n",
        "    if false {\n",
        PERSIST,
    ),
    "policy-customized-not-saved": (
        AUTO,
        "        self.auto_cleanup.policy_customized = true;\n",
        "",
        SETTINGS,
    ),
    "unread-reblocked-from-auto-stop": (
        AUTO,
        "            && !self.is_session_pinned(session.id)\n",
        "            && !self.is_session_pinned(session.id)\n            && !self.is_session_unread(session.id)\n",
        ABANDONED,
    ),
    "waiting-and-running-cli-blocked": (
        AUTO,
        "                    SessionStatusKind::Idle\n                        | SessionStatusKind::NotStarted\n                        | SessionStatusKind::Waiting\n                        | SessionStatusKind::Running\n",
        "                    SessionStatusKind::Idle\n                        | SessionStatusKind::NotStarted\n",
        ABANDONED,
    ),
    "builtin-cli-without-native-id-skipped": (
        AUTO,
        "                let resumable_or_disposable = cli_provider_for_agent(&session.agent).is_some()\n                    || session.native_session_id.is_some()\n",
        "                let resumable_or_disposable = session.native_session_id.is_some()\n",
        ABANDONED,
    ),
    "other-session-port-blocks-auto-stop": (
        AUTO,
        "                Some(SessionTag::Found(tmux_name)) => tmux_name == &session.tmux_name,\n",
        "                Some(SessionTag::Found(_)) => true,\n",
        ABANDONED,
    ),
    "external-port-blocks-auto-stop": (
        AUTO,
        "                Some(SessionTag::Absent) => false,\n",
        "                Some(SessionTag::Absent) => true,\n",
        ABANDONED,
    ),
    "unread-port-not-protected": (
        AUTO,
        "                Some(SessionTag::Unread) | None => true,\n",
        "                Some(SessionTag::Unread) | None => false,\n",
        ABANDONED,
    ),
    "plain-last-active-overridden-by-window-activity": (
        AUTO,
        "            recorded.or(output).or(fallback)\n",
        "            output.or(recorded).or(fallback)\n",
        PERSIST,
    ),
    "finish-auto-stop-keeps-record": (
        AUTO,
        "            if queued_dependency_count(&self.store.sessions, id) == 0 {\n",
        "            if false {\n",
        REMOVE,
    ),
    "finish-auto-stop-removes-dependent": (
        AUTO,
        "            if queued_dependency_count(&self.store.sessions, id) == 0 {\n",
        "            if true {\n",
        REMOVE,
    ),
    "idle-shell-rejects-background-helper": (
        TMUX,
        "        if tpgid == 0 || pgid != tpgid || stat.starts_with('Z') {\n",
        "        if stat.starts_with('Z') {\n",
        PROBE,
    ),
    "idle-shell-allows-foreground-command": (
        TMUX,
        "            || !IDLE_SHELLS.contains(&shell_name(comm))\n",
        "",
        PROBE,
    ),
    "idle-shell-allows-stopped-shell": (
        TMUX,
        "        if stat.starts_with('T')\n",
        "        if false\n",
        PROBE,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
