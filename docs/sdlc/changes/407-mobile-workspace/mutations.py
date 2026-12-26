#!/usr/bin/env python3
"""Check the host snapshot and the iOS column against changes in their behaviour."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
KIT = ROOT / "ios/OperonRemoteKit"
COLUMN = KIT / "Sources/OperonRemoteKit/WorkspaceColumn.swift"
RUN_SECONDS = 1800
ORDER = "remote_407_mac_column_reaches_the_phone_in_tab_order"
ICONS = "remote_407_icons_never_send_local_names_or_unvalidated_bytes"
BUDGET = "remote_407_icons_cannot_crowd_out_sessions"
CHECKS = [
    ["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--",
     ORDER, ICONS, BUDGET],
    ["swift", "test", "--package-path", str(KIT), "--filter", "WorkspaceColumnTests"],
]

MUTATIONS = {
    "lose-the-pin": (
        ROOT / "src/remote/bridge.rs",
        "session.pinned = layout.pinned.contains(&session.id)",
        "session.pinned = false",
        ORDER,
    ),
    "pass-through-an-unknown-art-name": (
        ROOT / "src/remote/ui.rs",
        "appearance.art = find_art_icon(key).map(|icon| icon.id.to_owned());",
        "appearance.art = Some(key.clone());",
        ICONS,
    ),
    "send-a-preview-that-does-not-fit": (
        ROOT / "src/remote/bridge.rs",
        "if reserve_bytes(room, size) {",
        "if reserve_bytes(room, size) || style.thumbnail.is_some() {",
        BUDGET,
    ),
    "hide-idle-unread-replies-under-needs-you": (
        COLUMN,
        "session.unread || bucket == .waiting",
        "bucket == .waiting",
    ),
    "label-whole-hours-as-minutes": (
        COLUMN,
        r'"\(minutes / 60)時間"',
        r'"\(minutes / 60)分"',
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
