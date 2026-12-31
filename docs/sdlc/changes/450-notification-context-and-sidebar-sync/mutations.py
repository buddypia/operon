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
TESTS = ["notification_450_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
MUTATIONS = {
    "send-notification-ignores-title": (
        ROOT / "src/app.rs",
        "send_macos_notification(&title, &body, session)",
        "send_macos_notification(APP_NAME, &body, session)",
    ),
    "notification-title-omits-group": (
        ROOT / "src/app/session_order.rs",
        'Some(group_name) => format!("{group_name} › {project_name}"),',
        "Some(_) => project_name.to_owned(),",
    ),
    "notification-title-omits-project": (
        ROOT / "src/app/session_order.rs",
        "None => project_name.to_owned(),",
        "None => APP_NAME.to_owned(),",
    ),
    "notification-click-skips-sidebar-sync": (
        ROOT / "src/app/session_order.rs",
        "            self.reveal_session_in_column(session_id);\n",
        "",
    ),
    "sidebar-sync-keeps-hiding-filter": (
        ROOT / "src/app/session_order.rs",
        "        if hidden_by_filter {\n            self.clear_session_filters();\n        }",
        "        let _ = hidden_by_filter;",
    ),
    "sidebar-sync-skips-reveal-in-column": (
        ROOT / "src/app/session_order.rs",
        "        self.reveal_in_column(session_crumb::CrumbStep::Session {\n            project: project_id,\n            session: session_id,\n        });",
        "        let _ = (project_id, session_id);",
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
