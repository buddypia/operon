#!/usr/bin/env python3
"""Mutation sweep for change 446 (Usage-limit detection and handoff)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TESTS = [
    "usage_limit_446_detects_plan_exhaustion_and_respects_extra_usage_and_unlimited",
    "usage_limit_446_recommends_targets_respecting_locked_account_binding",
    "usage_limit_446_handoff_preserves_worktree_and_honors_locked_binding_and_no_orphan_on_unready_account",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

USAGE_LIMIT_RS = ROOT / "src/meter/usage_limit.rs"
APP_RS = ROOT / "src/app.rs"

MUTATIONS = {
    "extra-usage-not-bypassed": (
        USAGE_LIMIT_RS,
        "    facts.extra_usage == Some(true) || matches!(facts.credits, Some(CodexCredits::Unlimited))",
        "    false || matches!(facts.credits, Some(CodexCredits::Unlimited))",
        TESTS[0],
    ),
    "unlimited-credits-not-bypassed": (
        USAGE_LIMIT_RS,
        "    facts.extra_usage == Some(true) || matches!(facts.credits, Some(CodexCredits::Unlimited))",
        "    facts.extra_usage == Some(true) || false",
        TESTS[0],
    ),
    "locked-binding-ignored-in-recommendations": (
        USAGE_LIMIT_RS,
        "        let account_choices: Vec<Option<Uuid>> = if let Some(binding) = binding.filter(|b| b.locked)",
        "        let account_choices: Vec<Option<Uuid>> = if let Some(binding) = binding.filter(|b| false && b.locked)",
        TESTS[1],
    ),
    "handoff-drops-allowed-worktree": (
        APP_RS,
        "            .filter(|cwd| is_allowed_session_path(&project.path, cwd))",
        "            .filter(|cwd| false && is_allowed_session_path(&project.path, cwd))",
        TESTS[2],
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
