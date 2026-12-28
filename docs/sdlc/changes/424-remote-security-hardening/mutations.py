#!/usr/bin/env python3
"""Mutation sweep for change 424 (remote security hardening)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = [
    "remote_424_hello_cannot_overwrite_established_peer",
    "remote_424_invalid_ciphertext_disconnects_even_when_rate_limited_and_rejects_oversized_plaintext",
    "remote_424_add_project_blocks_sensitive_system_and_credential_paths",
    "remote_424_secret_redaction_masks_aws_sts_modern_api_keys_and_url_passwords",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "hello-overwrites-established-peer": (
        ROOT / "src/remote/bridge.rs",
        'if matches!(rt.peers.get(peer_id), Some(PeerState::Established(_))) {',
        "if false {",
        "remote_424_hello_cannot_overwrite_established_peer",
    ),
    "oversized-decrypted-json-allowed": (
        ROOT / "src/remote/bridge.rs",
        "if plaintext.len() > MAX_DECRYPTED_JSON_BYTES {",
        "if false {",
        "remote_424_invalid_ciphertext_disconnects_even_when_rate_limited_and_rejects_oversized_plaintext",
    ),
    "sensitive-remote-project-path-allowed": (
        ROOT / "src/remote/ui.rs",
        "if is_blocked_remote_project_path(&path) {",
        "if false {",
        "remote_424_add_project_blocks_sensitive_system_and_credential_paths",
    ),
    "url-credential-redaction-disabled": (
        ROOT / "src/remote/agent_view.rs",
        "if let Some((pass_start, pass_end)) = match_url_credential_span(line, i) {",
        "if let Some((pass_start, pass_end)) = Option::<(usize, usize)>::None {",
        "remote_424_secret_redaction_masks_aws_sts_modern_api_keys_and_url_passwords",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
