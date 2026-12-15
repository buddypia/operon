# Plan: a worktree's build output is reclaimed

- **Spec**: n/a (`bugfix` route — the report is the intent)
- **Approved**: 2026-12-15 (the person's 「承認」, approvals.log)
- **Status**: approved

## The report

The person found 54 GB under one worktree, `.worktrees/chore/root-cause-audit`,
deleted it by hand, and asked why nothing cleaned it up and why it grew.

## The causes

1. **The target/ prune stopped finding anything at cargo 1.100.** Cargo now
   keeps each unit in `<profile>/build/<package>/<hash>/{fingerprint,out}` and
   writes no `<profile>/deps/`. `scripts/prune-target.sh` looked only in
   `deps/` and at `incremental/`, so every pass ended with "0 B reclaimed" —
   the weekly launchd run on 2026-12-14 says so in its log. A dependency bump, a
   toolchain update or a feature change gives every affected unit a new hash
   and leaves the old unit where it was.
2. **Seeding stopped too.** `scripts/seed-target.sh` checked for
   `target/debug/deps` before cloning main's cache, so each new worktree built
   all of Cargo.lock cold; its CMake cache reset globbed one level too shallow
   for the new layout.
3. **The worktree was never the one being shipped.** It carried ten changes
   (335-344) by switching branches inside it and ended on a detached
   origin/main. The landing cleanup removes the tree it shipped and the
   `agent-*` trees, so this one sat for a week while its target/ grew.

The exact split of the 54 GB cannot be measured: the directory is gone.

## The change

- `scripts/prune-target.sh` step 3: a unit in the build-dir layout goes when it
  was last built (newest file in its `fingerprint/`) over 7 days ago and its
  package has a unit built more than a day after it. A package nobody rebuilt
  keeps all of its units. One `find … -exec stat {} +` per profile: a stat per
  file took over a minute on a real target.
- `scripts/seed-target.sh`: a cache with `deps/` or `build/` is seeded; the
  CMake reset also looks at `build/*/*/out/build/CMakeCache.txt`.
- `scripts/prune-landed-worktrees.sh` (new): removes a `.worktrees/*` tree that
  is not the caller's own, is clean, has HEAD in origin/main (detached, or a
  branch tip off main's first-parent line), and had no index/HEAD write for a
  day. `git worktree remove` without `--force`; the landed branch is deleted;
  `git worktree prune` drops entries whose directory is gone.
- `Makefile` `wt.new` and `cmdCleanupWorktree` in
  `.claude/scripts/create-pr/ops.mjs` run it, fail-open.

## Files that change

- `scripts/prune-target.sh`, `scripts/seed-target.sh`,
  `scripts/prune-landed-worktrees.sh`, `Makefile`,
  `.claude/scripts/create-pr/ops.mjs`
- `src/tests.rs`, `CHANGELOG.md`, and this change's records

## Verification

- `prune_target_removes_superseded_units_in_the_build_dir_layout`: a week-old
  unit with a newer sibling goes; the newest unit and a package's only unit stay.
- `seed_target_clones_a_build_dir_layout_cache_and_resets_its_cmake_caches`.
- `landed_idle_worktrees_are_removed_and_nothing_else`: a landed branch tree
  and a detached tree on origin/main (with an ignored target/) go after the
  idle window and not before; unlanded work, a branch with no commit yet and a
  tree with an untracked file stay; both callers run the sweep.
- `mutations.py` undoes each guard in turn.
