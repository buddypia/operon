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
TESTS = ["tab_412_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
MUTATIONS = {
    "a-click-on-a-tab-only-shows-it": (
        ROOT / "src/app/screens.rs",
        "                self.workspace.select(*group, &tab);\n                self.go_to_workspace_tab(&tab);\n",
        "                self.workspace.select(*group, &tab);\n                self.activate_workspace_tab(&tab);\n",
    ),
    "a-tab-chord-only-shows-it": (
        ROOT / "src/app/session_order.rs",
        "        self.workspace.select(id, &tab);\n        self.go_to_workspace_tab(&tab);\n",
        "        self.workspace.select(id, &tab);\n        self.activate_workspace_tab(&tab);\n",
    ),
    "opening-a-session-only-shows-it": (
        ROOT / "src/app/session_order.rs",
        "        self.refresh_session_output(session_id);\n        self.focus_shown_terminal();\n",
        "        self.refresh_session_output(session_id);\n",
    ),
    "the-key-that-pressed-the-tab-is-typed": (
        ROOT / "src/app/terminal_output.rs",
        "        if pressed_by_key {\n",
        "        if false && pressed_by_key {\n",
    ),
    "typing-after-a-chord-is-lost": (
        ROOT / "src/app/terminal_output.rs",
        "            .is_some_and(|id| {\n                !self\n",
        "            .is_some_and(|id| {\n                true || !self\n",
    ),
    "a-tab-that-closed-itself-moves-the-keyboard": (
        ROOT / "src/app/session_order.rs",
        "                    self.activate_workspace_tab(&next);\n",
        "                    self.go_to_workspace_tab(&next);\n",
    ),
    "a-terminal-off-the-screen-is-asked-for": (
        ROOT / "src/app/session_order.rs",
        "            self.is_session_on_screen(*id)\n                && self\n",
        "            true\n                && self\n",
    ),
    "an-ended-terminal-is-asked-for": (
        ROOT / "src/app/session_order.rs",
        "                    .any(|session| session.id == *id && session.status == SessionStatus::Active)\n",
        "                    .any(|session| session.id == *id)\n",
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
