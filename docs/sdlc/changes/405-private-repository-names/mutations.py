#!/usr/bin/env python3
"""Change 405's sweep: the palette's test, whose project was renamed, still
judges the code it is about. The runner is scripts/mutation_sweep.py.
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
PALETTE = "the_palette_finds_a_session_by_its_request_and_its_project"
TESTS = [PALETTE]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
MUTATIONS = {
    "a-session-is-not-found-by-its-project": (
        ROOT / "src/app/screens.rs",
        '"{title} {} {agent} {branch} {project_name} {last_words}"',
        '"{title} {} {agent} {branch} {last_words}"', PALETTE),
    "a-session-row-does-not-name-its-project": (
        ROOT / "src/app/screens.rs",
        'detail: format!("{} · {agent} · {project_name}", status.label),',
        'detail: format!("{} · {agent}", status.label),', PALETTE),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
