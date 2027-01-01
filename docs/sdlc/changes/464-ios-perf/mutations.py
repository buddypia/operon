#!/usr/bin/env python3
"""Mutation sweep for change 464. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["remote_464_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MANAGER = ROOT / "ios/OperonRemoteApp/RemoteConnectionManager.swift"
TEXT_VIEWS = ROOT / "ios/OperonRemoteApp/Views/SelectableTextViews.swift"

MUTATIONS = {
    "pairing-forgets-the-resume-secret": (
        MANAGER,
        "            host.resumeSecretB64 = resumeSecret?.base64UrlEncodedString()\n",
        "",
    ),
    "welcome-saves-the-record-from-before-pairing": (
        MANAGER,
        "                    (session, workingHost) = opened\n",
        "                    session = opened.0\n",
    ),
    "frames-are-read-on-the-main-thread": (
        MANAGER,
        "receiveLoopTask = Task.detached(priority: .userInitiated)",
        "receiveLoopTask = Task(priority: .userInitiated)",
    ),
    "a-context-meter-redraws-the-lists": (
        MANAGER,
        "set(\\.listed, sessions.map(\\.withoutMeters))",
        "set(\\.listed, sessions)",
    ),
    "a-session-depends-on-the-whole-list": (
        MANAGER,
        "let slot = SessionSlot(Self.find(id, in: _sessions))",
        "let slot = SessionSlot(Self.find(id, in: sessions))",
    ),
    "a-new-frame-lays-out-every-line": (
        TEXT_VIEWS,
        "        get { super.size }\n        set {}\n",
        "        get { super.size }\n        set { super.size = newValue }\n",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
