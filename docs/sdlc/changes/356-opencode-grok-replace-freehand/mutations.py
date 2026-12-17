#!/usr/bin/env python3
"""Mutation sweep for change 356: each OpenCode / Grok Build invariant this
change adds turns its *_356_* test red when removed.
Runner: scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

CHECKS = [
    [
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "_356_",
    ],
    [
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "cli_session_ids_allow_underscores_and_nothing_a_shell_reads",
    ],
]

AGENTS = ROOT / "src/agents.rs"
CLI = ROOT / "src/cli.rs"
HOOKS = ROOT / "src/tmux/hooks.rs"

MUTATIONS = {
    "agents.rs OpenCode resumes by -s instead of --session": (
        AGENTS,
        '        "opencode" => flagged("--session"),',
        '        "opencode" => flagged("-s"),',
    ),
    "agents.rs Grok resume no longer read from --resume": (
        AGENTS,
        '        CliProvider::Grok => flagged("--session-id").or_else(|| flagged("--resume")),',
        '        CliProvider::Grok => flagged("--session-id"),',
    ),
    "agents.rs session ids admit any character": (
        AGENTS,
        "            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))",
        "            .all(|character| !character.is_control())",
    ),
    "hooks.rs Claude script no longer stands aside in a Grok pane": (
        HOOKS,
        "        CliProvider::Claude => format!(",
        "        CliProvider::Gemini => format!(",
    ),
    "hooks.rs Grok question tool reads as working": (
        HOOKS,
        '                if is_question_tool(tool.as_deref(), &["askuserquestion", "askquestion"]) {',
        "                if false {",
    ),
    "cli.rs OpenCode database lookup always finds the session": (
        CLI,
        "            .query_row(query, rusqlite::params![session_id], |_| Ok(()))\n            .is_ok()",
        "            .query_row(query, rusqlite::params![session_id], |_| Ok(()))\n            .is_ok()\n            || true",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
