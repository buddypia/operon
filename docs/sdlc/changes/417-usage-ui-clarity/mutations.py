#!/usr/bin/env python3
"""Mutation sweep for change 417 (AI plan usage UI clarity and alignment)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
TESTS = [
    "format_compact_tokens_scales_billions_and_format_usd_adds_commas",
    "usage_topbar_shows_both_5h_and_weekly_reset_with_icons_and_falls_back_cleanly",
    "usage_popover_has_no_overlapping_text_and_supports_account_tabs",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "compact-tokens-drops-billion-scale": (
        ROOT / "src/meter.rs",
        "    if tokens >= 100_000_000_000 {",
        "    if false {",
        "format_compact_tokens_scales_billions_and_format_usd_adds_commas",
    ),
    "format-usd-drops-commas": (
        ROOT / "src/meter.rs",
        "    if int_part.len() > 3 {",
        "    if false {",
        "format_compact_tokens_scales_billions_and_format_usd_adds_commas",
    ),
    "popover-ignores-account-filter": (
        ROOT / "src/app/account_usage.rs",
        "                                    Some(focus) => entries\n                                        .iter()\n                                        .filter(|entry| &entry.owner == focus)",
        "                                    Some(_focus) => entries\n                                        .iter()\n                                        .filter(|_| true)",
        "usage_popover_has_no_overlapping_text_and_supports_account_tabs",
    ),
    "header-pill-never-shown": (
        ROOT / "src/app/account_usage.rs",
        "            if header.mode != HeaderMode::Hidden {",
        "            if false {",
        "usage_topbar_shows_both_5h_and_weekly_reset_with_icons_and_falls_back_cleanly",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
