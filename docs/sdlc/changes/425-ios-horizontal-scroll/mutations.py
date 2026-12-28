#!/usr/bin/env python3
"""Check horizontal scroll preservation and scroll-pause guards on iOS."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
KIT = ROOT / "ios/OperonRemoteKit"
TERMINAL_TEXT = KIT / "Sources/OperonRemoteKit/TerminalText.swift"
SELECTABLE_VIEWS = ROOT / "ios/OperonRemoteApp/Views/SelectableTextViews.swift"
RUN_SECONDS = 1800
RUST_TEST = "remote_425_ios_terminal_preserves_horizontal_scroll_offset"

CHECKS = [
    ["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", RUST_TEST],
    ["swift", "test", "--package-path", str(KIT), "--filter", "TerminalTextTests"],
]

MUTATIONS = {
    "reset-horizontal-offset-on-every-frame": (
        TERMINAL_TEXT,
        "            targetX = min(max(saved.x, minX), maxX)",
        "            targetX = minX",
    ),
    "skip-horizontal-offset-clamp": (
        TERMINAL_TEXT,
        "            targetX = min(max(saved.x, minX), maxX)",
        "            targetX = saved.x",
    ),
    "ignore-horizontal-drag-discrimination": (
        TERMINAL_TEXT,
        "        return dx > dy && dx > threshold",
        "        return false",
    ),
    "overwrite-during-active-scroll": (
        TERMINAL_TEXT,
        "    public var isPaused: Bool { isSelecting || isScrolling }",
        "    public var isPaused: Bool { isSelecting }",
    ),
    "drop-textstorage-update-wiring": (
        SELECTABLE_VIEWS,
        "            textView.textStorage.setAttributedString(built)",
        "            textView.attributedText = built",
        RUST_TEST,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
