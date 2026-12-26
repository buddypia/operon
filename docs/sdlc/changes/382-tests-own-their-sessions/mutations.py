#!/usr/bin/env python3
"""Mutation sweep for change 382. Runner and rules: scripts/mutation_sweep.py.

CI has no tmux and no agent CLI. There the guard that runs the launch tests on
a server of its own returns early, and a mutation only it catches would read as
uncaught, so those are swept where tmux exists (and, for the launch rule, where
an agent CLI is installed); the two that need neither are swept everywhere.
"""
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = [
    "suite_382_a_launch_never_finds_a_cli_the_suite_inherited",
    "suite_382_the_launch_tests_leave_no_session_and_run_no_cli",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "an-inherited-folder-is-searched": (
        ROOT / "src/tmux.rs",
        "|| !inherited.contains(&found)",
        "|| true",
    ),
    "a-wrapper-ahead-of-a-system-command-blocks-it": (
        ROOT / "src/tmux.rs",
        ".any(|system| is_executable_file(&Path::new(system).join(executable)))",
        ".any(|system| found == Path::new(system))",
    ),
}
if shutil.which("tmux"):
    MUTATIONS["a-test-leaves-its-terminals"] = (
        ROOT / "src/tests.rs",
        "        kill_tmux_session(&session.tmux_name);\n    }\n}",
        "        let _ = &session.tmux_name;\n    }\n}",
    )
    if shutil.which("claude") or shutil.which("codex"):
        MUTATIONS["the-launch-finds-whatever-the-path-says"] = (
            ROOT / "src/tmux.rs",
            "if !launch_may_run(executable) {",
            "if !tool_available(executable) {",
        )

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
