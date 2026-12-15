#!/usr/bin/env python3
"""The mutation sweep for change 348: each guard that reclaims build output or
a landed worktree, undone in turn, must turn a test red.
Runner: scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 600

TESTS = [
    "prune_target_removes_superseded_units_in_the_build_dir_layout",
    "seed_target_clones_a_build_dir_layout_cache_and_resets_its_cmake_caches",
    "landed_idle_worktrees_are_removed_and_nothing_else",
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

PRUNE = ROOT / "scripts/prune-target.sh"
SEED = ROOT / "scripts/seed-target.sh"
SWEEP = ROOT / "scripts/prune-landed-worktrees.sh"
MAKEFILE = ROOT / "Makefile"

MUTATIONS = {
    "prune-target.sh never prints a superseded unit": (
        PRUNE,
        "          if (built[unit] < cutoff && built[unit] < newest[owner[unit]] - 86400) print unit",
        "          if (0) print unit",
    ),
    "prune-target.sh drops the newer-sibling condition": (
        PRUNE,
        "          if (built[unit] < cutoff && built[unit] < newest[owner[unit]] - 86400) print unit",
        "          if (built[unit] < cutoff) print unit",
    ),
    "seed-target.sh seeds only a deps/ cache": (
        SEED,
        'has_units() { [ -d "$1/deps" ] || [ -d "$1/build" ]; }',
        'has_units() { [ -d "$1/deps" ]; }',
    ),
    "seed-target.sh resets only the old-layout CMake caches": (
        SEED,
        '               "$root_dir"/target/*/build/*/*/out/build/CMakeCache.txt; do',
        '               "$root_dir"/target/*/build/*/out/build/CMakeCache.none; do',
    ),
    "prune-landed-worktrees.sh ignores the idle window": (
        SWEEP,
        '  [ $((now - touched)) -ge "$idle_seconds" ] || continue',
        "  true",
    ),
    "prune-landed-worktrees.sh takes a branch on main's first-parent line": (
        SWEEP,
        '  if [ -n "$branch" ] && grep -qx "$head" <<<"$mainline"; then',
        "  if false; then",
    ),
    "prune-landed-worktrees.sh takes unlanded work": (
        SWEEP,
        '  git -C "$main_root" merge-base --is-ancestor "$head" "$base_ref" 2>/dev/null || continue',
        "  true",
    ),
    "make wt.new does not sweep": (
        MAKEFILE,
        "\t@$(if $(DRY),true,bash scripts/prune-landed-worktrees.sh)\n",
        "",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
