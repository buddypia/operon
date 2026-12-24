#!/usr/bin/env python3
"""Mutation sweep for change 398 (plan usage refresh and detail popover)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
TESTS = [
    "plan_usage_statusline_posts_immediately_when_rate_limits_or_quota_change",
    "plan_usage_codex_scans_multiple_recent_rollouts_and_event_timestamp",
    "plan_usage_popover_opens_on_chip_click_and_wraps_user_statusline",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "claude-statusline-ignores-rate-limit-change": (
        ROOT / "src/tmux/hooks.rs",
        '    if [ "$wt_changed" -eq 0 ] && [ "$rl_changed" -eq 0 ] && [ "$now" -gt 0 ]',
        '    if [ "$wt_changed" -eq 0 ] && [ "$now" -gt 0 ]',
        "plan_usage_statusline_posts_immediately_when_rate_limits_or_quota_change",
    ),
    "codex-stops-at-first-empty-rollout": (
        ROOT / "src/meter/plan_usage.rs",
        "        if facts.limits.is_some() {\n            // Prefer the freshest rollout that actually carries percentage windows.\n            return Some(facts);\n        }",
        "        return Some(facts);",
        "plan_usage_codex_scans_multiple_recent_rollouts_and_event_timestamp",
    ),
    "popover-5h-window-heading-blanked": (
        ROOT / "src/app/account_usage.rs",
        '                    (tr("直近 5 時間"), &breakdown.last_5h),\n',
        '                    ("", &breakdown.last_5h),\n',
        "plan_usage_popover_opens_on_chip_click_and_wraps_user_statusline",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
