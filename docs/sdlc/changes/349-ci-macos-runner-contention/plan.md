# Plan: Fix CI macOS arm64 runner acquisition timeouts

- **Spec**: n/a (`bugfix` route — the finding is below)
- **Approved**: 2026-12-16 (the person's 「(Recommended) macOS ジョブを同時 1 本に統合し、ランナーは macos-latest (arm64) のまま維持する」, approvals.log)
- **Status**: approved

## The finding

CI and the weekly scan failed across five recent runs because GitHub-hosted macOS arm64 runners (`macos-latest`, `macos-26-arm64`) could not be acquired within GitHub's 15-minute queue limit (`The job was not acquired by Runner of type hosted even after multiple attempts`, `Due to capacity constraints, jobs targeting macOS arm64 runners may experience longer queue times`):

| Run | Workflow | Branch / Trigger | Cancelled `macos-latest` job(s) |
|---|---|---|---|
| 49566550565 | CI | `main` (`push`) | `checks`, `test`, `verify` |
| 49558563884 | CI | `fix/348-worktree-build-output-is-reclaimed` (`push`) | `checks` |
| 49355505064 | Scheduled scan | `main` (`schedule`) | `audit` |
| 48858362988 | CI | `main` (`push`) | `checks` |
| 48831164582 | CI | `feature/346-resolve-backlog-items` (`push`) | `checks` |

Four workflow flaws amplified the contention:

1. `.github/workflows/ci.yml` triggered on both `push` (already covering `main` and every branch prefix in `KNOWN_BRANCH_PREFIXES`) and `pull_request`, firing two concurrent CI runs per PR push (6 concurrent `macos-latest` jobs, exceeding the account ceiling of 5).
2. `checks` (`cargo fmt --check`, hook executability, `bash -n`, `harness-metrics.sh`, `check-bands.sh`) ran on `macos-latest` even though it compiles no Rust or C++ code.
3. `test` and `verify` ran as separate `macos-latest` jobs with separate builds, and `verify` still started on `main` even though `origin/main..HEAD` is empty there; `package` on `main` also ran concurrently with them.
4. `.github/workflows/scheduled-scan.yml`'s `audit` job still ran on `macos-latest` even though `ci.yml`'s `audit` job already moved to `ubuntu-latest` (change 343).
5. All workflows still used `actions/checkout@v4`, emitting Node.js 20 deprecation warnings.

## The fix

1. **`.github/workflows/ci.yml`**:
   - Remove the duplicate `pull_request:` trigger (keep `push:` on `main` and all worktree branch prefixes, plus `workflow_dispatch:`).
   - Run `checks` (`check-landing.sh` on branches, `cargo fmt --check`, hook checks, `bash -n`, `harness-metrics.sh`, `check-bands.sh`) on `ubuntu-latest`.
   - Consolidate `cargo clippy --locked -- -D warnings`, `cargo test --locked`, and branch-only (`if: github.ref != 'refs/heads/main'`) Kani setup + `scripts/run-obligations.sh origin/main` into one `macos-latest` `test` job (`RUSTFLAGS: -D warnings`), sharing a single `target/`.
   - Keep `package` (`if: github.ref == 'refs/heads/main'`) on `macos-latest` with `needs: test`, capping concurrent macOS runner demand at 1 per CI run on both branches and `main`.
   - Upgrade `actions/checkout@v4` to `actions/checkout@v6`.
2. **`.github/workflows/scheduled-scan.yml`**:
   - Move `audit` to `ubuntu-latest` (and remove unused `Swatinem/rust-cache@v2`), capping weekly scan macOS demand at 1 (`bands` only).
   - Upgrade `actions/checkout@v4` to `actions/checkout@v6`.
3. **`.github/workflows/claude-review.yml`** and **`.github/workflows/prune-landed-branches.yml`**:
   - Upgrade `actions/checkout@v4` to `actions/checkout@v6`.

## Files that change

- `.github/workflows/ci.yml`, `.github/workflows/scheduled-scan.yml`, `.github/workflows/claude-review.yml`, `.github/workflows/prune-landed-branches.yml`
- `src/tests.rs`, `CHANGELOG.md`, and `docs/sdlc/changes/349-ci-macos-runner-contention/`

## Verification

- `ci_and_weekly_scan_minimize_macos_runner_demand` asserts: no `pull_request:` trigger in `ci.yml`; at most 2 `macos-` jobs in `ci.yml` with `package` serialized via `needs: test` and `if: github.ref == 'refs/heads/main'`; `checks` and `audit` in `ci.yml` on `ubuntu-latest`; `test`'s Kani and `run-obligations.sh` steps gated by `if: github.ref != 'refs/heads/main'`; `scheduled-scan.yml`'s `audit` on `ubuntu-latest`; and zero `actions/checkout@v4` references across `.github/workflows/*.yml`.
- Existing CI topology tests (`ci_runs_on_the_branches_the_merge_gate_asks_about`, `ci_caches_native_builds_per_runner_image_without_openssl_and_resets_restored_cmake`, `the_verify_job_installs_kani_before_it_runs_a_recorded_proof`, `an_advisory_in_what_ships_turns_the_branch_red`, `the_weekly_scan_fails_on_what_ships_and_says_so_to_the_next_change`, `every_toolchain_pin_names_one_version`) updated where job names changed and verified passing.
- `mutations.py` undoes each runner-contention guard in turn; all 6 must turn `ci_and_weekly_scan_minimize_macos_runner_demand` red.

## Risks

- Running `checks` (`harness-metrics.sh`, `check-bands.sh`, `check-landing.sh`) on `ubuntu-latest` relies on standard POSIX/GNU tools (`git`, `bash`, `awk`, `sed`, `jq`, `bc`, `shasum`). The branch's live CI run verifies this on GitHub's `ubuntu-latest` runner before merge.
- `macos-latest` (`macos-26-arm64`) capacity is controlled by GitHub; capping demand to 1 concurrent runner eliminates self-inflicted contention and duplicate runs, though extreme upstream outages could still queue a single job.
