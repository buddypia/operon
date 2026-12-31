#!/usr/bin/env python3
"""Mutation sweep for change 443: Antigravity PreToolUse hook passes through with allow."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 600

HOOKS = ROOT / "src/tmux/hooks.rs"
TEST = "status_443_antigravity_pre_tool_use_passes_through_without_forcing_ask"
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", TEST]]

MUTATIONS = {
    "antigravity-pretooluse-forces-ask": (
        HOOKS,
        '        (CliProvider::Gemini, "PreToolUse") => Some("{\\"decision\\":\\"allow\\"}"),\n',
        '        (CliProvider::Gemini, "PreToolUse") => Some("{\\"decision\\":\\"ask\\"}"),\n',
        TEST,
    ),
    "antigravity-pretooluse-auto-approves": (
        HOOKS,
        '        (CliProvider::Gemini, "PreToolUse") => Some("{\\"decision\\":\\"allow\\"}"),\n',
        '        (CliProvider::Gemini, "PreToolUse") => Some("{\\"decision\\":\\"auto_approve\\"}"),\n',
        TEST,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
