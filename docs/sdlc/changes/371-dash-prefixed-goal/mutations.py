"""Change 371's mutation sweep: a first request that starts with `-` reaches
each agent CLI as the prompt, not as an option. Undoing either separator must
turn a test red. None needs tmux.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
TESTS = [
    "passes_a_dash_prefixed_request_as_the_prompt_not_an_option",
    "builds_codex_goal_command",
    "builds_an_interactive_claude_goal_command",
    "opencode_356_launch_allocate_and_resume",
]
CHECKS = [
    [
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "--",
        *TESTS,
    ]
]
AGENTS = ROOT / "src/agents.rs"
MUTATIONS = {
    "positional-prompt-without-separator": (
        AGENTS,
        '        "claude" | "codex" | "grok" => format!("{launched} -- {quoted}"),\n',
        "",
    ),
    "opencode-prompt-as-separate-token": (
        AGENTS,
        '        "opencode" => format!("{launched} --prompt={quoted}"),',
        '        "opencode" => format!("{launched} --prompt {quoted}"),',
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
