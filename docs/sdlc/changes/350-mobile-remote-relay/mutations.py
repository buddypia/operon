#!/usr/bin/env python3
"""Mutation sweep for change 350: verify that key security, permission,
pairing, and replay invariants in src/remote/ turn remote_350_* tests red when removed.
Runner: scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

TESTS = [
    "remote_350_relay_url_validation_rules",
    "remote_350_pairing_uri_uses_fragment_and_single_use_ttl",
    "remote_350_e2ee_three_flight_handshake_and_session_roundtrip",
    "remote_350_e2ee_rejects_replay_tamper_wrong_dir_and_wrong_pair_proof",
    "remote_350_permission_matrix_read_only_chat_and_full_control",
]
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

CONFIG = ROOT / "src/remote/config.rs"
CRYPTO = ROOT / "src/remote/crypto.rs"

MUTATIONS = {
    "config.rs validate_relay_url permits non-loopback http": (
        CONFIG,
        '    if scheme == "http" && !is_loopback_host(&host) {',
        '    if false && scheme == "http" && !is_loopback_host(&host) {',
    ),
    "config.rs allows_chat_and_approve bypasses ReadOnly tier": (
        CONFIG,
        "    pub(crate) fn allows_chat_and_approve(self) -> bool {\n        matches!(self, Self::ChatAndApprove | Self::FullControl)\n    }",
        "    pub(crate) fn allows_chat_and_approve(self) -> bool {\n        true\n    }",
    ),
    "config.rs allows_full_control bypasses FullControl tier": (
        CONFIG,
        "    pub(crate) fn allows_full_control(self) -> bool {\n        matches!(self, Self::FullControl)\n    }",
        "    pub(crate) fn allows_full_control(self) -> bool {\n        true\n    }",
    ),
    "crypto.rs PairingOffer::consume skips single-use flag": (
        CRYPTO,
        "        self.consumed = true;\n        true",
        "        true",
    ),
    "crypto.rs E2eeSession skips replay sequence check": (
        CRYPTO,
        "        if env.seq < self.next_rx_seq {",
        "        if false && env.seq < self.next_rx_seq {",
    ),
    "crypto.rs pairing_uri uses query string instead of #pair= fragment": (
        CRYPTO,
        '        Ok(format!("{clean_relay}/#pair={encoded}"))',
        '        Ok(format!("{clean_relay}/?pair={encoded}"))',
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
