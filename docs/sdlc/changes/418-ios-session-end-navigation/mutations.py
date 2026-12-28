#!/usr/bin/env python3
"""Check session-end navigation guards on iOS and the host snapshot contract."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
KIT = ROOT / "ios/OperonRemoteKit"
NAV = KIT / "Sources/OperonRemoteKit/SessionNavigation.swift"
CONTROL = ROOT / "src/tmux/control.rs"
RUN_SECONDS = 1800
HOST_TEST = "remote_418_stopped_session_leaves_snapshot_while_siblings_stay"

CHECKS = [
    ["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", HOST_TEST],
    ["swift", "test", "--package-path", str(KIT), "--filter", "SessionNavigationTests"],
]

MUTATIONS = {
    "end-an-unobserved-new-session": (
        NAV,
        "guard wasObservedInSnapshot, isOnline else { return false }",
        "guard isOnline else { return false }",
    ),
    "end-a-session-while-offline": (
        NAV,
        "guard wasObservedInSnapshot, isOnline else { return false }",
        "guard wasObservedInSnapshot else { return false }",
    ),
    "never-detect-a-disappeared-session": (
        NAV,
        "return !sessions.contains(where: { $0.id.caseInsensitiveCompare(sessionId) == .orderedSame })",
        "return false",
    ),
    "leave-the-navigation-path-unchanged": (
        NAV,
        "return Array(path[..<index])",
        "return path",
    ),
    "keep-stopped-sessions-in-the-snapshot": (
        CONTROL,
        "SessionStatusKind::Done | SessionStatusKind::Stopped => return None,",
        'SessionStatusKind::Done => return None,\n        SessionStatusKind::Stopped => "stopped",',
        HOST_TEST,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
