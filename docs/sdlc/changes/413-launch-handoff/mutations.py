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

# 2. HOW LONG one check may take before the sweep stops waiting for it. Two
#    orders of magnitude above a healthy run, because this bound is here to end
#    a hang and not to measure anything.
RUN_SECONDS = 1800

# 3. WHAT SAYS THE GUARDS ARE GREEN. One command per list; the first non-zero
#    exit ends the check. Name the guards rather than running the whole suite —
#    a sweep runs this once per mutation.
TESTS = [
    "handoff_413_the_lock_records_its_holders_pid",
    "handoff_413_a_second_launch_delivers_its_click",
    "handoff_413_garbage_is_refused",
    "handoff_413_a_handed_off_click_opens_the_session",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
MUTATIONS = {
    "the-lock-skips-recording-its-pid": (
        ROOT / "src/store.rs",
        "    record_instance_holder(&mut file);\n",
        "    let _ = &mut file;\n",
        "handoff_413_the_lock_records_its_holders_pid",
    ),
    "a-negative-pid-is-accepted": (
        ROOT / "src/handoff.rs",
        ".filter(|pid| *pid > 0)",
        ".filter(|pid| *pid != 0)",
        "handoff_413_the_lock_records_its_holders_pid",
    ),
    "show-is-not-parsed": (
        ROOT / "src/handoff.rs",
        'if trimmed == "show" {',
        'if trimmed == "never" {',
        "handoff_413_a_second_launch_delivers_its_click",
    ),
    "open-is-not-parsed": (
        ROOT / "src/handoff.rs",
        'let id = trimmed.strip_prefix("open ")?;',
        'let id = trimmed.strip_prefix("show ")?;',
        "handoff_413_a_second_launch_delivers_its_click",
    ),
    "garbage-gets-an-ok-reply": (
        ROOT / "src/handoff.rs",
        'None => b"error\\n".as_slice(),',
        'None => b"ok\\n".as_slice(),',
        "handoff_413_garbage_is_refused",
    ),
    "handoffs-are-ignored-without-a-direct-click": (
        ROOT / "src/app/session_order.rs",
        "if notification.is_none() && handoffs.is_empty() {",
        "if notification.is_none() {",
        "handoff_413_a_handed_off_click_opens_the_session",
    ),
    "earliest-handoff-wins-instead-of-last": (
        ROOT / "src/app/session_order.rs",
        "                .rev()\n                .find_map(|handoff| match handoff {",
        "                .find_map(|handoff| match handoff {",
        "handoff_413_a_handed_off_click_opens_the_session",
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
