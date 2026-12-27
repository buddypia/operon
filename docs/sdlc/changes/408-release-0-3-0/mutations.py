#!/usr/bin/env python3
"""Keep the Mac download, lockfile and notes in sync for v0.3.0."""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
MANIFEST = ROOT / "Cargo.toml"
LOCK = ROOT / "Cargo.lock"
LOG = ROOT / "CHANGELOG.md"
CURRENT = 'name = "operon"\nversion = "0.3.0"'
PREVIOUS = 'name = "operon"\nversion = "0.2.0"'
MAC_ONLY = "The ZIP contains only the Mac app."


def check():
    for path in (MANIFEST, LOCK):
        if CURRENT not in path.read_text(encoding="utf-8"):
            sys.exit(f"{path.name} does not name Operon 0.3.0")
    # publish-release.sh takes the section starting at the version heading.
    sections = re.split(r"^## \[", LOG.read_text(encoding="utf-8"), flags=re.M)
    notes = [s for s in sections if s.startswith("0.3.0]")]
    if len(notes) != 1 or "Operon-0.3.0-macos-universal.zip" not in notes[0]:
        sys.exit("Expected one 0.3.0 section naming the universal download")
    if MAC_ONLY not in notes[0] or "separately in Xcode" not in notes[0]:
        sys.exit("The mobile app needs a separate build")


if __name__ == "__main__":
    if sys.argv[1:] == ["--check"]:
        check()
    else:
        sys.dont_write_bytecode = True
        sys.path.insert(0, str(ROOT / "scripts"))
        import mutation_sweep

        mutation_sweep.main(120, [[sys.executable, str(Path(__file__).resolve()), "--check"]], {
            "old-app-version": (MANIFEST, CURRENT, PREVIOUS),
            "old-lock-version": (LOCK, CURRENT, PREVIOUS),
            "notes-for-another-tag": (LOG, "## [0.3.0]", "## [0.3.1]"),
            "promise-an-ios-download": (LOG, MAC_ONLY, "The ZIP also contains the iOS app."),
        })
