#!/usr/bin/env python3
"""Mutation sweep for change 395. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["ios_395_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

SCRIPT = ROOT / "scripts/ios-clear-stuck.py"

MUTATIONS = {
    "the-debugserver-that-holds-it-is-not-found": (
        SCRIPT,
        "found[ended] = number",
        "found[ended] = None",
    ),
    "an-app-that-runs-counts-as-ended": (
        SCRIPT,
        "if not executable:",
        'if not executable or executable.endswith("/OperonRemote"):',
    ),
    "an-app-on-its-way-out-counts-as-stuck": (
        SCRIPT,
        "time.sleep(SETTLE_SECONDS)\n    now = held(device)",
        "now = before",
    ),
    "another-apps-debugserver-is-stopped": (
        SCRIPT,
        "elif APPS in executable:",
        "elif False:",
    ),
    "every-device-is-asked": (
        SCRIPT,
        '.get("reality") == "physical"',
        '.get("reality") != "none"',
    ),
    "a-simulator-run-asks-the-iphone": (
        SCRIPT,
        'os.environ.get("PLATFORM_NAME", "iphoneos") != "iphoneos"',
        "False",
    ),
    "what-stays-is-not-said": (
        SCRIPT,
        'say(f"{device}: {ended} が残っています。',
        'str(f"{device}: {ended} が残っています。',
    ),
    "xcode-does-not-run-it-after-a-run": (
        ROOT / "ios/OperonRemote.xcodeproj/xcshareddata/xcschemes/OperonRemote.xcscheme",
        "<PostActions>",
        "<NoActions>",
    ),
    "xcodegen-would-drop-it": (
        ROOT / "ios/project.yml",
        "      postActions: *clear-stuck\n",
        "",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
