#!/usr/bin/env python3
"""Mutation sweep for change 358. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = [
    "remote_350_raw_input_to_terminal_inputs_mapping",
    "remote_358_cursor_and_control_keys_reach_tmux_as_keys",
    "remote_358_workspace_actions_need_full_control",
    "remote_358_snapshot_carries_groups_and_column_order",
    "remote_358_window_carries_out_remote_workspace_actions",
    "remote_350_live_ws_loopback_e2e_pairing_snapshot_and_command",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

BRIDGE = ROOT / "src/remote/bridge.rs"
PROTOCOL = ROOT / "src/remote/protocol.rs"
UI = ROOT / "src/remote/ui.rs"

MUTATIONS = {
    "cursor-keys-arrive-as-escape-and-text": (
        BRIDGE,
        "('A', _) => Some(\"Up\"),",
        "('A', _) => None,",
    ),
    "modifiers-on-cursor-keys-are-dropped": (
        BRIDGE,
        "TerminalInput::Key(with_modifier(base, modifier))",
        "TerminalInput::Key(base.to_owned())",
    ),
    "ctrl-letters-are-dropped": (
        BRIDGE,
        "key(format!(\"C-{letter}\"), &mut text_buf, &mut out);",
        "let _ = letter;",
    ),
    "workspace-actions-allowed-below-full-control": (
        PROTOCOL,
        "            if mode.allows_full_control() {",
        "            if true {",
    ),
    "snapshot-ignores-column-order": (
        BRIDGE,
        ".position(|id| *id == project.id)",
        ".position(|id| *id == Uuid::nil())",
    ),
    "snapshot-drops-groups": (
        BRIDGE,
        "groups: layout.groups.clone(),",
        "groups: Vec::new(),",
    ),
    "window-never-asked-for-workspace-action": (
        BRIDGE,
        "let _ = event_tx.send(BridgeEvent::WorkspaceRequest(",
        "let _ = Some(BridgeEvent::WorkspaceRequest(",
    ),
    "reply-never-reaches-client": (
        BRIDGE,
        "send_encrypted_event(ws, &request.peer_id, &mut peer.session, &event);",
        "let _ = &event;",
    ),
    "project-not-moved-into-group": (
        UI,
        ".any(|existing| existing.id == *group)",
        ".any(|_| false)",
    ),
    "layout-omits-group-members": (
        UI,
        "projects: members.clone(),",
        "projects: Vec::new(),",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
