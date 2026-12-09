#!/usr/bin/env python3
"""Change 336's mutation sweep: undoing any one part of the fix — the child's
own process group, the group kill, the deadline on the streams after an exit,
the panic catch, the key it gives back, or what the notice says — must turn a
guard red. The runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

# A cold test build takes over twelve minutes on a loaded machine; a caught
# mutation's test then waits out a two-minute sleeper.
RUN_SECONDS = 2700

TESTS = [
    "a_timeout_reaches_what_the_command_started",
    "a_command_that_exits_while_its_output_is_held_still_answers",
    "a_job_that_panics_gives_its_key_back",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

EXEC = ROOT / "src/exec.rs"
APP = ROOT / "src/app.rs"

MUTATIONS = {
    # The claim: a kill reaches what the child started, because the child
    # leads a group of its own.
    "child-stays-in-operons-group": (
        EXEC,
        "    std::os::unix::process::CommandExt::process_group(command, 0);\n",
        "",
    ),
    # The claim: the kill is sent to the group, not only to the child.
    "kill-reaches-only-the-child": (
        EXEC,
        "            libc::killpg(group, libc::SIGKILL);",
        "            let _ = (group, libc::SIGKILL);",
    ),
    # The claim: after an exit, the streams are read until the caller's
    # deadline, not until the last holder closes them.
    "exit-waits-for-every-holder": (
        EXEC,
        "        deadline.max(Instant::now() + KILLED_OUTPUT_GRACE)",
        "        Instant::now() + Duration::from_secs(3600)",
    ),
    # The claim: a panicking job still sends a result.
    "panic-escapes-the-job": (
        APP,
        "std::panic::catch_unwind(std::panic::AssertUnwindSafe(job))",
        "Ok::<_, Box<dyn std::any::Any + Send>>(job())",
    ),
    # The claim: that result gives the key back.
    "panicked-key-is-kept": (
        APP,
        "                BackgroundResult::JobPanicked { key, message } => {\n"
        "                    self.background_tasks.remove(&key);\n",
        "                BackgroundResult::JobPanicked { key, message } => {\n"
        "                    let _ = key;\n",
    ),
    # The words: the notice says what stopped.
    "notice-hides-the-panic": (
        APP,
        "                        error = message\n",
        "                        error = { let _ = message; \"\" }\n",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
