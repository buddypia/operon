#!/usr/bin/env python3
"""Change 340's mutation sweep: each condition on ending a hooked turn from the
screen is guarded. Undoing any one of them must turn the test red.
The runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

# A test build takes over twelve minutes on a loaded machine.
RUN_SECONDS = 2700

TESTS = ["hook_340_an_interrupted_turn_ends_on_the_screen"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

HOOKS = ROOT / "src/tmux/hooks.rs"
APP = ROOT / "src/app.rs"

MUTATIONS = {
    # The claim: a Working that has just arrived is not ended by the prompt.
    "no-grace": (
        HOOKS,
        "        >= Duration::from_secs(HOOK_WORKING_SCREEN_GRACE_SECONDS);\n",
        "        >= Duration::ZERO;\n",
    ),
    # The claim: one idle reading is not enough.
    "one-idle-reading-ends-it": (
        HOOKS,
        "    if seen < ACTIVITY_CONFIRMATIONS {\n",
        "    if seen < 1 {\n",
    ),
    # The claim: a working reading in between starts the count again.
    "the-count-survives-a-working-screen": (
        HOOKS,
        "        tracker.candidate = None;\n        return false;\n",
        "        return false;\n",
    ),
    # The claim: a reported question is not closed by the screen.
    "a-question-ends-too": (
        HOOKS,
        "    if status.activity != AgentActivity::Working || !quiet || screen != AgentActivity::Idle {\n",
        "    if !quiet || screen != AgentActivity::Idle {\n",
    ),
    # The claim: the row reads idle the moment the hook state goes.
    "left-unsettled": (
        HOOKS,
        "    tracker.settled = Some(AgentActivity::Idle);\n    true\n",
        "    true\n",
    ),
    # The claim: the app acts on the answer.
    "never-released": (
        APP,
        "                if hooked_turn_ended_on_screen(tracker, status, activity, now) {\n"
        "                    self.hook_status.remove(&id);\n",
        "                if hooked_turn_ended_on_screen(tracker, status, activity, now) {\n"
        "                    let _ = id;\n",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
