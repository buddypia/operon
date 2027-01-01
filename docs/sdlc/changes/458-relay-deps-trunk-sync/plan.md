# Plan: Allow make relay.sync on main and auto-sync relay deps in ops cleanup

## Goal
1. Allow the exact `make relay.sync` target on `main` via `.claude/config/worktree-policy.json#trunk_bash_allowlist` so the documented remediation (`relay/README.md`) is runnable from the repository root checkout where `relay/node_modules` lives.
2. Automatically resync an already-installed stale `relay/node_modules` on the main checkout in best-effort mode right after `main` advances in `.claude/scripts/create-pr/ops.mjs` (`cmdCleanupWorktree` after `syncMainAfterCleanup`, and `cmdFinalize` after fast-forward merge).
3. Protect the trust boundary by isolating inherited `GIT_*` environment variables in `scripts/sync-relay-deps.sh` and adding `scripts/sync-relay-deps.sh` and `relay/scripts/check-deps.mjs` to `gate-configuration` in `docs/sdlc/risk.yaml`.

## Root-Cause Analysis
Change 457 (`#200`) intentionally avoided editing high-risk `gate-configuration` files, leaving three structural gaps:
1. **Documented remediation blocked on `main`**: `relay/README.md` directs users to run `make relay.sync` from the repo root, but `trunk_bash_allowlist` only permits `make wt.new|q.check|q.fast`. On `main`, `worktree-policy-guard.mjs` rejects `make relay.sync`.
2. **Drift occurs at landing, not at the next `make wt.new`**: When a PR bumping `relay/package-lock.json` lands, `main` advances during `ops.mjs cleanup-worktree` (and `ops.mjs finalize` in staged mode). Without best-effort sync after `main` advances, `main`'s `relay/node_modules` stays stale until the next `make wt.new`, breaking immediate post-landing `relay/` commands.
3. **Trust-boundary and `GIT_*` pointer hygiene**:
   - `scripts/sync-relay-deps.sh` and `relay/scripts/check-deps.mjs` run on the protected `main` checkout via `make relay.sync`, `make wt.new`, and `ops.mjs cleanup-worktree`. Following Operon's invariant for `scripts/backlog.py` (change 323) and `scripts/suite-tmux.sh` (change 380), both files belong on the `gate-configuration` row of `docs/sdlc/risk.yaml`.
   - `scripts/sync-relay-deps.sh` resolves `git rev-parse --git-common-dir` without unsetting inherited `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_OBJECT_DIRECTORY`, `GIT_COMMON_DIR`, or `GIT_PREFIX`.
   - `scripts/sync-relay-deps.sh --best-effort` emits notices and warnings on `stderr` and exits `0`, so `ops.mjs` must invoke it with `spawnSync` (not `execFileSync`) to capture `stderr` into `warnings` while preserving the single-line JSON `stdout` contract.

## Files that change

| File | Role |
|---|---|
| `.claude/config/worktree-policy.json` | Permit exact `make relay.sync` (no variable overrides, extra args, or file redirects) in `trunk_bash_allowlist` and update summary/description |
| `.claude/scripts/create-pr/ops.mjs` | Add `syncRelayDepsBestEffort` using `spawnSync` and call it after `main` advances in `cmdCleanupWorktree` and `cmdFinalize` |
| `docs/sdlc/risk.yaml` | Add `scripts/sync-relay-deps.sh` and `relay/scripts/check-deps.mjs` to `gate-configuration` |
| `scripts/sync-relay-deps.sh` | Unset inherited `GIT_*` pointers and update header comment to document `ops.mjs cleanup-worktree` and `make relay.sync` |
| `src/tests.rs` | Add `relay_458_trunk_sync_and_cleanup_worktree_auto_sync` covering allowlist decisions, `risk.yaml`, `cleanup-worktree` auto-sync cases, and `GIT_DIR` isolation |

## Decisions
- Added `relay\\.sync` inside the existing strict `make` target regex (same fence as `q.check` and `q.fast`), denying `SHELL=`, `--eval=`, `BR=`, file redirects, and chained commands.
- Kept auto-sync strictly best-effort and skipped when `relay/node_modules` is absent, when `syncMainAfterCleanup` fails (for example `local_changes`, `fetch_failed`, or `ff_failed`), or when already in sync.
- Rejected adding a git `post-merge` hook because synchronous network I/O (`npm ci`, up to 120 s) inside `git merge` or `git pull` would stall git operations and test fixtures without solving the `make relay.sync` allowlist gap.

## What gets looser
- `.claude/config/worktree-policy.json#trunk_bash_allowlist` now permits `make relay.sync` on `main` (previously denied), which runs `scripts/sync-relay-deps.sh --install` and `relay/scripts/check-deps.mjs`. Compensated by promoting both scripts into `gate-configuration` in `docs/sdlc/risk.yaml` so any future edit to them requires human approval and mutation evidence.

## Proof of completion
- `cargo fmt --check` and `cargo clippy --locked -- -D warnings` pass.
- `cargo test --locked relay_458_trunk_sync_and_cleanup_worktree_auto_sync` passes, covering allowlist allow/deny cases, `gate-configuration` membership, `cleanup-worktree` sync on `synced` and `no_remote`, no-op when synced or absent, best-effort warning when `npm` is missing, skipping on `local_changes`, and `GIT_DIR` isolation.
- Existing guard tests pass: `the_trunk_allowlist_and_the_ownership_check_are_switched_on_here`, `cleanup_removes`, `every_risk_surface_names_paths_that_exist`, `every_hook_an_agent_cli_runs_is_gate_configuration`, `harness_387_allowlists_name_only_scripts_that_exist`, `hooks_385_shortcuts_decide_what_the_long_way_decides`, and `relay_457_guards_against_stale_node_modules`.
- `python3 docs/sdlc/changes/458-relay-deps-trunk-sync/mutations.py` kills mutants removing `relay.sync` from `worktree-policy.json`, removing `syncRelayDepsBestEffort` from `cmdCleanupWorktree`, and removing the two scripts from `docs/sdlc/risk.yaml`.
