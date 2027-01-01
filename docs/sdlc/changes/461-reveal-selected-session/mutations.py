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
TESTS = ["column_461_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
MUTATIONS = {
    "last-row-gets-no-room-below": (
        ROOT / "src/app/session_crumb.rs",
        "            *floor = rect.top() + ui.clip_rect().height();\n",
        "            let _ = &floor;\n",
    ),
    "row-is-centred-not-on-top": (
        ROOT / "src/app/session_crumb.rs",
        "ui.scroll_to_rect(rect, Some(egui::Align::TOP));",
        "ui.scroll_to_rect(rect, Some(egui::Align::Center));",
    ),
    "crumb-leaves-the-hiding-filter": (
        ROOT / "src/app/session_crumb.rs",
        "            Some(CrumbStep::Session { session, .. }) => self.reveal_session_in_column(session),\n",
        "",
    ),
    "tab-press-does-not-reveal": (
        ROOT / "src/app/screens.rs",
        "                self.reveal_tab_in_column(&tab);\n",
        "",
    ),
    "going-to-a-session-does-not-reveal": (
        ROOT / "src/app/session_order.rs",
        "        self.open_session_in_terminal(session_id);\n        self.reveal_session_in_column(session_id);\n",
        "        self.open_session_in_terminal(session_id);\n",
    ),
    "row-press-in-the-column-reveals": (
        ROOT / "src/app/screens.rs",
        "        if let Some(id) = open {\n            self.open_session_in_terminal(id);",
        "        if let Some(id) = open {\n            self.go_to_session(id);",
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
