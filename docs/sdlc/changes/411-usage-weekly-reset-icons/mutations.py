#!/usr/bin/env python3
"""Mutation sweep for change 411 (weekly reset schedules and usage icons)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
TESTS = [
    "usage_weekly_reset_tzif_parser_and_clock_formatting",
    "usage_merge_rate_limits_keeps_unexpired_weekly_and_parses_extra_claude_buckets",
    "usage_topbar_shows_both_5h_and_weekly_reset_with_icons_and_falls_back_cleanly",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "merge-drops-unexpired-seven-day": (
        ROOT / "src/app/account_usage.rs",
        "    let seven_day = incoming\n        .seven_day\n        .or_else(|| existing.and_then(|e| e.seven_day).filter(|w| unexpired(*w)));",
        "    let seven_day = incoming.seven_day;",
        "usage_merge_rate_limits_keeps_unexpired_weekly_and_parses_extra_claude_buckets",
    ),
    "tzif-ignores-v2-magic": (
        ROOT / "src/util.rs",
        "        b'2' | b'3' | b'4' => {",
        "        b'9' => {",
        "usage_weekly_reset_tzif_parser_and_clock_formatting",
    ),
    "codex-weekly-primary-stays-5h": (
        ROOT / "src/meter/plan_usage.rs",
        "    let (five_hour, seven_day) = if primary_is_weekly {\n        (None, primary_win)\n    } else {",
        "    let (five_hour, seven_day) = if false {\n        (None, primary_win)\n    } else {",
        "usage_merge_rate_limits_keeps_unexpired_weekly_and_parses_extra_claude_buckets",
    ),
    "full-chip-omits-weekly-window": (
        ROOT / "src/app/account_usage.rs",
        "                    push_window(&mut parts, 0, w5, true, 14.0, false, true);\n                    parts.push(ChipPart::Divider);\n                    push_window(&mut parts, 1, w7, true, 14.0, false, true);",
        "                    push_window(&mut parts, 0, w5, true, 14.0, false, true);",
        "usage_topbar_shows_both_5h_and_weekly_reset_with_icons_and_falls_back_cleanly",
    ),
    "merge-leaves-stale-bucket-window": (
        ROOT / "src/app/account_usage.rs",
        "        if bucket.key == \"five_hour\" {",
        "        if false {",
        "usage_merge_rate_limits_keeps_unexpired_weekly_and_parses_extra_claude_buckets",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
