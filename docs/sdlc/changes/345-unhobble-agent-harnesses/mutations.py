#!/usr/bin/env python3
"""The mutation sweep for change 345: every unhobbling guard in code, prompts,
agents CLI telemetry, and repo harness scripts must turn red when violated.
Runner: scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

TESTS = [
    "unhobble_345_one_shot_commands_calibrate_effort_and_ephemerality",
    "unhobble_345_prompts_surface_budget_and_avoid_ritual_scaffolds",
    "unhobble_345_agents_list_json_surfaces_working_seconds_and_context_percent",
    "unhobble_345_report_harness_issue_and_eval_runner_budget",
    "unhobble_345_claude_review_workflow_configures_effort_budget_and_anomaly_reporting",
    "unhobble_345_live_hooks_and_configs_have_no_stale_change_332_references",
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
CONFIG = ROOT / "src/config.rs"
GIT = ROOT / "src/git.rs"
CONTROL = ROOT / "src/tmux/control.rs"
WORKFLOW = ROOT / ".github/workflows/claude-review.yml"
GUARD_STAGE = ROOT / ".claude/hooks/guard-stage.sh"

MUTATIONS = {
    "ai_diff_review_command drops medium effort calibration": (
        AGENTS,
        'read_only_helper_command(agent, "medium", prompt)',
        'read_only_helper_command(agent, "low", prompt)',
    ),
    "AI_REVIEW_TIMEOUT_SECONDS regresses to undersized 45s": (
        CONFIG,
        "pub(crate) const AI_REVIEW_TIMEOUT_SECONDS: u64 = 120;",
        "pub(crate) const AI_REVIEW_TIMEOUT_SECONDS: u64 = 45;",
    ),
    "ai_diff_review_prompt drops time budget signal": (
        GIT,
        "Time budget: {AI_REVIEW_TIMEOUT_SECONDS}s — prioritize the highest-severity risks first and answer concisely.",
        "Prioritize the highest-severity risks first and answer concisely.",
    ),
    "agents list --json stops computing working_seconds": (
        CONTROL,
        '.map(|since| now.saturating_sub(since));',
        '.map(|_| 0u64);',
    ),
    "claude-review.yml drops effort flag": (
        WORKFLOW,
        "claude_args: '--max-turns 40 --effort high'",
        "claude_args: '--max-turns 40'",
    ),
    "guard-stage.sh reintroduces deleted skill reference": (
        GUARD_STAGE,
        "approval in approvals.log (verified by scripts/check-approvals.sh)",
        "approval in .claude/skills/sdlc/references/approval.md",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
