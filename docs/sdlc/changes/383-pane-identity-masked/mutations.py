#!/usr/bin/env python3
"""Mutation sweep for change 383. Runner and rules: scripts/mutation_sweep.py.

CI has no tmux. There the guard that runs a server of its own returns early, and
a mutation only it catches would read as uncaught, so those are swept where tmux
exists; the two the step list itself shows are swept everywhere.
"""
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = [
    "pane_288_f5_dead_pane_respawn_unsets_removed_hook_and_account_vars",
    "pane_identity_383_a_server_started_in_another_pane_lends_no_identity",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "a-reopen-lets-the-global-identity-through": (
        ROOT / "src/tmux.rs",
        """            let removal = if PANE_IDENTITY_ENV_KEYS.contains(&managed) {
                "-r"
            } else {""",
        """            let removal = if PANE_IDENTITY_ENV_KEYS.contains(&managed) {
                "-u"
            } else {""",
    ),
    "a-reopen-hides-the-persons-account": (
        ROOT / "src/tmux.rs",
        """            } else {
                "-u"
            };""",
        """            } else {
                "-r"
            };""",
    ),
}
if shutil.which("tmux"):
    MUTATIONS["an-agent-lets-the-global-identity-through"] = (
        ROOT / "src/tmux.rs",
        """.map(|key| ["set-environment", "-r", "-t", name, key]))""",
        """.map(|key| ["set-environment", "-u", "-t", name, key]))""",
    )
    MUTATIONS["a-fresh-terminal-lets-the-global-identity-through"] = (
        ROOT / "src/tmux.rs",
        """    if left_out.is_empty() {
        PLAIN_TERMINAL_COMMAND.to_owned()""",
        """    if true {
        PLAIN_TERMINAL_COMMAND.to_owned()""",
    )

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
