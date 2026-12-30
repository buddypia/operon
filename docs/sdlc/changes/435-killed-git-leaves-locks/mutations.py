#!/usr/bin/env python3
"""Mutation sweep for change 435. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = [
    "exec_435_a_stopped_git_leaves_no_lock_behind",
    "exec_435_every_stop_lets_the_whole_group_clean_up",
    "exec_435_a_group_that_will_not_end_is_killed",
    "git_435_asking_for_the_status_never_writes_the_index",
    "git_435_no_maintenance_runs_inside_a_commit_or_a_merge",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

EXEC = ROOT / "src/exec.rs"
GIT = ROOT / "src/git.rs"

MUTATIONS = {
    "killed-without-being-asked": (
        EXEC,
        "        signal_group(libc::SIGTERM);\n",
        "",
        "exec_435_a_stopped_git_leaves_no_lock_behind",
    ),
    "waits-for-the-child-and-not-its-group": (
        EXEC,
        "        while signal_group(0) {",
        "        while matches!(child.try_wait(), Ok(None)) {",
        "exec_435_every_stop_lets_the_whole_group_clean_up",
    ),
    "one-that-ignores-the-request-lives-on": (
        EXEC,
        "        signal_group(libc::SIGKILL);\n",
        "",
        "exec_435_a_group_that_will_not_end_is_killed",
    ),
    "status-writes-the-index": (
        GIT,
        """        .env("GIT_OPTIONAL_LOCKS", "0")\n""",
        "",
        "git_435_asking_for_the_status_never_writes_the_index",
    ),
    "commit-runs-maintenance": (
        GIT,
        """        .args(WITHOUT_AUTO_MAINTENANCE)
        .args(["commit", "-m", message]);""",
        """        .args(["commit", "-m", message]);""",
        "git_435_no_maintenance_runs_inside_a_commit_or_a_merge",
    ),
    "merge-runs-maintenance": (
        GIT,
        """        .args(WITHOUT_AUTO_MAINTENANCE)
        .args(["merge", "--no-ff", "--no-edit", "--", branch]);""",
        """        .args(["merge", "--no-ff", "--no-edit", "--", branch]);""",
        "git_435_no_maintenance_runs_inside_a_commit_or_a_merge",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
