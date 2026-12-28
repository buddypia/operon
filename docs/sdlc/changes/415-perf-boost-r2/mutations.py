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
    "perf_414_file_tree_virtualization_and_fp_invalidation",
    "perf_414_r2_sgr_huge_number_does_not_overflow",
    "perf_414_r3_knowledge_map_extreme_coords_and_coincident_points",
    "perf_414_r3_markdown_single_accesskit_and_wrapped_link_hover",
    "perf_414_r2_knowledge_search_cache_invalidates_on_mutations",
    "perf_414_r2_parallel_terminal_and_syntax_equivalence_across_multiline_state",
    "chal2_b6_tmux_panes_and_extended_ps_edge_cases",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
MUTATIONS = {
    "file-tree-subtree-hash-omitted": (
        ROOT / "src/files.rs",
        "node.subtree_hash = h.finish();",
        "node.subtree_hash = 0;",
        "perf_414_file_tree_virtualization_and_fp_invalidation",
    ),
    "sgr-overflow-guard-removed": (
        ROOT / "src/ui/terminal.rs",
        "if val > u32::from(u16::MAX) {",
        "if val > u32::MAX {",
        "perf_414_r2_sgr_huge_number_does_not_overflow",
    ),
    "map-fallback-grid-unchecked-add": (
        ROOT / "src/knowledge/map.rs",
        "let (Some(nx), Some(ny)) = (cx.checked_add(dx), cy.checked_add(dy)) else {",
        "let (Some(nx), Some(ny)) = (Some(cx + dx), Some(cy + dy)) else {",
        "perf_414_r3_knowledge_map_extreme_coords_and_coincident_points",
    ),
    "markdown-wrapped-link-uses-row-left": (
        ROOT / "src/ui/markdown_view.rs",
        "let min_x = row.glyphs.first().map_or(rr.left(), |g| g.pos.x);",
        "let min_x = rr.left();",
        "perf_414_r3_markdown_single_accesskit_and_wrapped_link_hover",
    ),
    "knowledge-vector-cache-never-invalidates": (
        ROOT / "src/knowledge.rs",
        "let needs_reload = slot.as_ref().is_none_or(|cached| cached.version != version);",
        "let needs_reload = slot.is_none();",
        "perf_414_r2_knowledge_search_cache_invalidates_on_mutations",
    ),
    "syntax-parallel-carry-state-ignored": (
        ROOT / "src/ui/syntax.rs",
        "if idx > 0 && carry_state != steady_state {",
        "if false {",
        "perf_414_r2_parallel_terminal_and_syntax_equivalence_across_multiline_state",
    ),
    "tmux-ps-cpu-centis-drops-second-digit": (
        ROOT / "src/tmux.rs",
        "u64::from(v1) * 10 + u64::from(v2)",
        "u64::from(v1) * 10",
        "chal2_b6_tmux_panes_and_extended_ps_edge_cases",
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
