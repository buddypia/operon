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
TESTS = ["notification_409_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
MUTATIONS = {
    "the-refusal-is-dropped": (
        ROOT / "src/sys.rs",
        "    NOTIFICATION_PERMISSION.store(answer, Ordering::SeqCst);\n",
        "    let _ = answer;\n",
    ),
    "the-rest-of-the-register-is-an-answer": (
        ROOT / "src/sys.rs",
        "if granted & 0xff == 0 {",
        "if granted == 0 {",
    ),
    "a-refusal-is-said-every-frame": (
        ROOT / "src/app/session_order.rs",
        "            self.notification_refusal_told = true;\n",
        "",
    ),
    "a-refusal-is-said-with-the-switch-off": (
        ROOT / "src/app/session_order.rs",
        "} else if self.store.notifications_enabled\n            && !self.notification_refusal_told",
        "} else if !self.notification_refusal_told",
    ),
    "a-refusal-takes-another-notice-away": (
        ROOT / "src/app/session_order.rs",
        "            && !self.notification_refusal_told\n            && self.notice.is_none()\n",
        "            && !self.notification_refusal_told\n",
    ),
    "the-frame-does-not-read-the-answer": (
        ROOT / "src/app.rs",
        "        self.track_notification_permission(notification_permission());\n",
        "",
    ),
    "settings-do-not-show-the-refusal": (
        ROOT / "src/app/screens.rs",
        "if self.notification_permission == Some(false) {",
        "if self.notification_permission.is_some() && self.page != Page::Settings {",
    ),
    "the-button-opens-the-other-installs-page": (
        ROOT / "src/app/screens.rs",
        'Channel::Dev => "local.operon.dev",',
        'Channel::Dev => "local.operon",',
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
