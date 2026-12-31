#!/usr/bin/env python3
"""The mutation sweep a change copies. Put it in the change directory as
`mutations.py` and fill in the blocks below. The runner is
scripts/mutation_sweep.py, and its header holds the seven rules every sweep
keeps — read it before writing a mutation. Rule 4 is the one a copy forgets:
mutate the claim, not only the counter. Its line in the change's
verification.yaml is `empirical-mutation`, and CI runs the sweep itself.
"""
import sys
from pathlib import Path

# 1. WHERE. This checkout, found from this file: docs/sdlc/changes/<change>/ is
#    four levels down, and the sweep runs from anywhere.
ROOT = Path(__file__).resolve().parents[4]

# 2. HOW LONG one check may take before the sweep stops waiting for it. Two
#    orders of magnitude above a healthy run, because this bound is here to end
#    a hang and not to measure anything.
RUN_SECONDS = 1800

# 3. WHAT SAYS THE GUARDS ARE GREEN. One command per list; the first non-zero
#    exit ends the check. Name the guards rather than running the whole suite —
#    a sweep runs this once per mutation.
TESTS = [
    "plan_usage_antigravity_heals_duplicate_5h_cache_and_unblocks_updates",
    "plan_usage_antigravity_dedups_colliding_payload_keys",
    "usage_topbar_shows_exact_5h_and_7d_reset_clocks_without_clicking",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
MUTATIONS = {
    "load-plan-usage-cache-skips-sanitize": (
        ROOT / "src/meter/plan_usage.rs",
        "sanitize_rate_limits(&mut entry.limits);",
        "// skipped sanitize",
        "plan_usage_antigravity_heals_duplicate_5h_cache_and_unblocks_updates",
    ),
    "parse-antigravity-quota-skips-sanitize": (
        ROOT / "src/tmux/hooks.rs",
        "sanitize_rate_limits(&mut limits);",
        "// skipped sanitize",
        "plan_usage_antigravity_dedups_colliding_payload_keys",
    ),
    "bucket-priority-ignores-canonical-key": (
        ROOT / "src/tmux/hooks.rs",
        "is_canonical_bucket_key(&a.key)\n        .cmp(&is_canonical_bucket_key(&b.key))",
        "false.cmp(&false)",
        "plan_usage_antigravity_dedups_colliding_payload_keys",
    ),
    "record-statusline-limits-uses-unsanitized-prev": (
        ROOT / "src/app/account_usage.rs",
        "let mut clean = prev.clone();\n            sanitize_rate_limits(&mut clean);\n            clean",
        "prev.clone()",
        "plan_usage_antigravity_heals_duplicate_5h_cache_and_unblocks_updates",
    ),
    "five-hour-chip-uses-relative-duration": (
        ROOT / "src/util.rs",
        "format_five_hour_reset_clock_offsets(resets_at, current, current_offset, reset_offset)",
        "time_until_compact_from(resets_at, current)",
        "usage_topbar_shows_exact_5h_and_7d_reset_clocks_without_clicking",
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
