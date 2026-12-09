#!/usr/bin/env python3
"""Change 335's mutation sweep: putting either advised release back into the
lock — the whole package entry, version and checksum, so the lock stays one
cargo accepts and the guard is what answers — must turn the guard red. The
runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["the_lock_holds_no_release_an_advisory_names"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

LOCK = ROOT / "Cargo.lock"

MUTATIONS = {
    # The claim: serde_json is past RUSTSEC-2026-0649 and RUSTSEC-2026-0650.
    "serde-json-back-to-1-0-154": (
        LOCK,
        'name = "serde_json"\n'
        'version = "1.0.157"\n'
        'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
        'checksum = "debc07d7854b58dfc9e9b75c1ed833dbc8fa7e5a1458fc0c7e33d217567eb9cc"',
        'name = "serde_json"\n'
        'version = "1.0.154"\n'
        'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
        'checksum = "e7e9cc8b1b85264074fbcc02a88680c4096b1e47df8f739dceb03bf482f04bd6"',
    ),
    # The claim: url is past RUSTSEC-2026-0592.
    "url-back-to-2-5-8": (
        LOCK,
        'name = "url"\n'
        'version = "2.5.9"\n'
        'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
        'checksum = "f00cd2407bb42c0ef17be88d4cf020f5cceffd121665bac9b8b9493a369b3b1a"',
        'name = "url"\n'
        'version = "2.5.8"\n'
        'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
        'checksum = "ff67a8a4397373c3ef660812acab3268222035010ab8680ec4215f38ba3d0eed"',
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
