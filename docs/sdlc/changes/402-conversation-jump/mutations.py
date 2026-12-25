#!/usr/bin/env python3
"""The mutation sweep a change copies. Put it in the change directory as
`mutations.py` and fill in the blocks below. The runner is
scripts/mutation_sweep.py, and its header holds the seven rules every sweep
keeps — read it before writing a mutation. Rule 4 is the one a copy forgets:
mutate the claim, not only the counter. Its line in the change's
verification.yaml is `empirical-mutation`, and CI runs the sweep itself.

CI has no tmux. There the two guards that move a CLI in a real pane return early,
and a mutation only they catch would read as uncaught, so those three are swept
where tmux exists; the other four are swept everywhere.
"""
import shutil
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
    "jump_402_every_prompt_is_found_where_it_was_sent",
    "jump_402_a_request_the_list_lacks_does_not_end_the_search",
    "jump_402_a_cli_that_slips_is_followed_again",
    "jump_402_the_same_request_again_is_listed_again",
    "jump_402_a_card_moves_the_cli_in_its_pane",
    "jump_402_typing_ends_a_jump",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
MUTATIONS = {
    "first-of-the-same-requests-instead-of-the-last": (
        ROOT / "src/terminal/jump.rs",
        """        (0..end)
            .rev()
""",
        """        (0..end)
""",
        "jump_402_every_prompt_is_found_where_it_was_sent",
    ),
    "a-request-the-list-lacks-ends-the-search": (
        ROOT / "src/terminal/jump.rs",
        "if turn == last || turn >= self.target {",
        "if turn.is_some() {",
        "jump_402_a_request_the_list_lacks_does_not_end_the_search",
    ),
    "a-slip-is-guessed-over": (
        ROOT / "src/terminal/jump.rs",
        "const JUMP_RETRIES: usize = 2;",
        "const JUMP_RETRIES: usize = 0;",
        "jump_402_a_cli_that_slips_is_followed_again",
    ),
    "the-same-request-again-is-dropped": (
        ROOT / "src/app.rs",
        "last.line == line && !last.completed",
        "last.line == line",
        "jump_402_the_same_request_again_is_listed_again",
    ),
}
if shutil.which("tmux"):
    MUTATIONS |= {
        "two-clicks-on-one-cell": (
            ROOT / "src/terminal/jump.rs",
            "CLICKS.fetch_add(1, Ordering::Relaxed)",
            "CLICKS.load(Ordering::Relaxed)",
            "jump_402_a_card_moves_the_cli_in_its_pane",
        ),
        "typing-does-not-end-a-jump": (
            ROOT / "src/terminal/manager.rs",
            """            pane.link.jumps.fetch_add(1, Ordering::AcqRel);
            pane.input.send(input).is_ok()
""",
            """            pane.input.send(input).is_ok()
""",
            "jump_402_typing_ends_a_jump",
        ),
        "the-report-says-the-prompt-is-there": (
            ROOT / "src/app/screens.rs",
            "この入力は、CLI の画面に残っている会話にありません。",
            "この入力は、CLI の画面に残っている会話にあります。",
            "jump_402_a_card_moves_the_cli_in_its_pane",
        ),
    }

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
