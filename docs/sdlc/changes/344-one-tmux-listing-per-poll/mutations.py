#!/usr/bin/env python3
"""Change 344's mutation sweep: each claim about the poll's one tmux listing is
guarded. Undoing any one of them must turn the test red. None needs tmux.
The runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

# A test build takes over twelve minutes on a loaded machine.
RUN_SECONDS = 2700

TESTS = ["poll_344_one_listing_reads_every_session"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

TMUX = ROOT / "src/tmux.rs"
APP = ROOT / "src/app.rs"

MUTATIONS = {
    # The claim: only the current window counts, as list-panes -t lists.
    "every-window": (
        TMUX,
        "        if active != \"1\" {\n            continue;\n        }\n",
        "        let _ = active;\n",
    ),
    # The claim: a session the listing does not name is gone.
    "missing-is-unknown": (
        TMUX,
        "            None => TmuxObservation {\n                state: TmuxState::Gone,\n",
        "            None => TmuxObservation {\n                state: TmuxState::Unknown,\n",
    ),
    # The claim: a refused listing reads for every session as for one.
    "refusal-ignored": (
        TMUX,
        "        if let Some(state) = self.failed {\n",
        "        if let Some(state) = self.failed.filter(|_| false) {\n",
    ),
    # The claim: a name holding a tab stays whole.
    "name-cut-at-tab": (
        TMUX,
        "        let mut fields = line.trim_end_matches('\\r').splitn(5, '\\t');\n",
        "        let mut fields = line.trim_end_matches('\\r').split('\\t');\n",
    ),
    # The claim: the poll asks the listing, not tmux per session.
    "a-call-per-session": (
        APP,
        "let observation = panes.observation(name.as_str());\n",
        "let observation = tmux_observation(name.as_str());\n",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
