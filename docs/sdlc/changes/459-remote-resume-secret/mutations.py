#!/usr/bin/env python3
"""The mutation sweep a change copies. Put it in the change directory as
`mutations.py` and fill in the blocks below. The runner is
scripts/mutation_sweep.py, and its header holds the seven rules every sweep
keeps — read it before writing a mutation. Rule 4 is the one a copy forgets:
mutate the claim, not only the counter. Its line in the change's
verification.yaml is `empirical-mutation`, and CI runs the sweep itself.
"""
import sys
from pathlib import Path

# 1. WHERE. This checkout, found from this file: docs/sdlc/changes/<change>/ is
#    four levels down, and the sweep runs from anywhere.
ROOT = Path(__file__).resolve().parents[4]

CRYPTO = ROOT / "src/remote/crypto.rs"
CONFIG = ROOT / "src/remote/config.rs"
BRIDGE = ROOT / "src/remote/bridge.rs"

# 2. HOW LONG one check may take before the sweep stops waiting for it. Two
#    orders of magnitude above a healthy run, because this bound is here to end
#    a hang and not to measure anything.
RUN_SECONDS = 1800

# 3. WHAT SAYS THE GUARDS ARE GREEN. One command per list; the first non-zero
#    exit ends the check. Name the guards rather than running the whole suite —
#    a sweep runs this once per mutation.
TESTS = [
    "remote_459_resume_vectors_match_the_other_clients",
    "remote_459_a_reconnect_needs_the_secret_from_pairing",
    "remote_459_a_relay_cannot_talk_either_side_down",
    "remote_459_the_saved_secret_survives_a_restart_and_never_prints",
    "remote_459_a_paired_phone_can_pair_again_and_a_stranger_cannot_be_it",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
MUTATIONS = {
    "resume-secret-forgets-the-pairing-code": (
        CRYPTO,
        "    ikm.extend_from_slice(pairing_code);\n",
        "",
        TESTS[0],
    ),
    "session-keys-ignore-the-secret": (
        CRYPTO,
        "pairing_code.as_ref().or(resume_mix.as_ref()),\n        )?;\n        resume_mix.zeroize();",
        "pairing_code.as_ref(),\n        )?;\n        resume_mix.zeroize();",
        TESTS[1],
    ),
    "session-falls-back-without-the-flag": (
        CRYPTO,
        """(Some(_), false) => {
                        return Err(anyhow!("client did not use its resume secret"));
                    }""",
        "(Some(_), false) => (None, None),",
        TESTS[2],
    ),
    "changed-offer-goes-unnoticed": (
        CRYPTO,
        "if finish.resume != self.resume_secret.is_some().then_some(true) {",
        "if false {",
        TESTS[2],
    ),
    "refusal-no-longer-says-what-to-do": (
        CRYPTO,
        "no resume secret for this client; pair again",
        "no resume secret for this client",
        TESTS[2],
    ),
    "debug-prints-the-secret": (
        CONFIG,
        'f.write_str("[REDACTED]")',
        "f.write_str(&self.0)",
        TESTS[3],
    ),
    "another-key-takes-over-a-client-id": (
        BRIDGE,
        "d.client_id == client_id && d.public_key_b64 != client_pub_b64",
        "false && d.public_key_b64 != client_pub_b64",
        TESTS[4],
    ),
    "a-paired-phone-cannot-pair-again": (
        BRIDGE,
        "d.client_id == client_id && d.public_key_b64 != client_pub_b64",
        "d.client_id == client_id",
        TESTS[4],
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
