#!/usr/bin/env python3
"""Mutation sweep for change 428: hybrid prioritization and console decision board."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TESTS = [
    "backlog_428_hybrid_priority_moscow_wsjf_and_quadrant",
    "backlog_428_decide_updates_moscow_and_explicit_wont_is_skipped_by_auto_claim",
    "backlog_428_console_board_and_show_render_all_views_and_cjk_alignment",
    "backlog_428_change_map_carries_hybrid_priority_and_escapes_hostile_fields",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "priority-drops-impact-weight": (
        ROOT / "scripts/backlog.py",
        "WEIGHTS = (35, 30, 15, 20)",
        "WEIGHTS = (0, 30, 15, 20)",
        "backlog_428_hybrid_priority_moscow_wsjf_and_quadrant",
    ),
    "auto-moscow-must-threshold-unreachable": (
        ROOT / "scripts/backlog.py",
        "if priority >= 75 or (u_eff >= 8 and impact >= 7):",
        "if priority >= 101 or (u_eff >= 11 and impact >= 11):",
        "backlog_428_hybrid_priority_moscow_wsjf_and_quadrant",
    ),
    "claim-stops-skipping-explicit-wont": (
        ROOT / "scripts/backlog.py",
        "candidates = [item for item in items if item[\"score\"] is not None and not is_explicit_wont(item)]",
        "candidates = [item for item in items if item[\"score\"] is not None]",
        "backlog_428_decide_updates_moscow_and_explicit_wont_is_skipped_by_auto_claim",
    ),
    "decide-accepts-unknown-moscow": (
        ROOT / "scripts/backlog.py",
        "if raw not in allowed:\n        raise Refused(\"moscow は %s のいずれかです\" % \", \".join(allowed))",
        "if False:\n        raise Refused(\"moscow は %s のいずれかです\" % \", \".join(allowed))",
        "backlog_428_decide_updates_moscow_and_explicit_wont_is_skipped_by_auto_claim",
    ),
    "board-recommended-stops-skipping-held": (
        ROOT / "scripts/backlog.py",
        "if item[\"score\"] is not None and not item[\"held_by\"] and not is_explicit_wont(item):",
        "if item[\"score\"] is not None and not is_explicit_wont(item):",
        "backlog_428_console_board_and_show_render_all_views_and_cjk_alignment",
    ),
    "change-map-drops-moscow-allowlist": (
        ROOT / "scripts/change-map.py",
        'raw_moscow if raw_moscow in ("must", "should", "could", "wont") else ""',
        "str(raw_moscow or \"\")",
        "backlog_428_change_map_carries_hybrid_priority_and_escapes_hostile_fields",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
