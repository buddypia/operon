# Plan: an advisory in what ships turns CI red

- **Spec**: n/a (`bugfix` route — the finding is below)
- **Approved**: 2026-12-09 (the person's 「333 承認。他も承認するから全て進めて」, approvals.log)
- **Status**: approved

## The finding

Dependency freshness has no owner in the merge gate. The only advisory check
is the weekly scan (`.github/workflows/scheduled-scan.yml`, Mondays). Its
result reaches a person only through the next `make wt.new`
(`scripts/scan-notice.sh`). CI, whose success on the branch head
`.claude/hooks/gate-merge.sh` waits for, runs no audit.

The scan failed on three Mondays in a row for crates the macOS app builds:

| Scan | Run | Built and advised |
|---|---|---|
| 2026-11-23 | 45164901390 | url 2.5.8 (RUSTSEC-2026-0592) |
| 2026-11-30 | 46419109874 | url 2.5.8 (RUSTSEC-2026-0592) |
| 2026-12-07 | 47818150008 | url 2.5.8, serde_json 1.0.154 (RUSTSEC-2026-0649, -0650) |

Every change merged in those two weeks merged green. Change 335 updated the
lock on 2026-12-09. It left open whether an advisory should block a merge, as
a decision for the person. The person's answer to the report that listed this
("CI に依存の監査がない。入れるかどうかは方針の判断が必要です") was to approve
it and proceed.

## The fix

A fourth job in `.github/workflows/ci.yml`, `audit` ("dependency audit"):

- it installs cargo-audit from source with `--locked`, as the scan does, so
  the only supply chain the job adds is the one it audits;
- it writes `cargo audit --json` and ends on `bash scripts/check-audit.sh
  audit.json`, the scan's own verdict (change 195). That verdict fails only on
  a vulnerability in a crate built for the two Apple targets, lists a
  Linux-only crate without failing, and treats a report that cannot be read,
  such as an advisory database that could not be fetched, as a failure;
- it runs on `ubuntu-latest`. cargo audit and cargo tree read `Cargo.lock` and
  build nothing, and a macOS job would take one of the account's five
  concurrent macOS jobs, which a branch push already fills.

`scripts/ci-verified.sh` reads the workflow's conclusion. A red audit therefore
holds the merge, and the change in flight meets the advisory instead of the
next person who reads the scan. The fix is usually `cargo update -p <crate>`,
as in 335.

The weekly scan stays. It still catches an advisory published while no branch
is in flight, and its full `cargo audit` listing (warnings included) stays
there.

## Files that change

- `.github/workflows/ci.yml`: the job, and a line in the header about runners
- `src/tests.rs`, `CHANGELOG.md`, and this change's records

## Verification

- `an_advisory_in_what_ships_turns_the_branch_red` reads `ci.yml` and checks
  the `audit` job:
  - it exists, on Linux;
  - it can neither fail quietly (`continue-on-error`) nor be skipped (`if:`);
  - it installs cargo-audit with `--locked` and writes the JSON report;
  - its last command is the verdict, with nothing appended that could turn
    it green.
- What the verdict decides is already pinned by
  `the_weekly_scan_fails_on_what_ships_and_says_so_to_the_next_change`: a
  Linux-only crate passes, a built crate fails, and an unreadable or empty
  report fails.
- Failing first: with main's `ci.yml` the test fails because there is no
  `audit` job.
- `mutations.py` removes the verdict, swallows it, ends on `exit 0` after it,
  lets the job fail, skips it on branches, and moves it to macOS. Each must
  turn the test red.
- The job's own run on this pull request is the evidence that it works on
  Linux against today's lock. It must be green, since 335 updated the lock.

## Risks

- An advisory published on a busy day turns every open branch red until
  someone updates the lock. That is the point of the change, and it is the
  cost the person accepted.
- If the advisory database cannot be fetched, the job is red too. Re-run the
  job. A scan that cannot tell is not a pass (change 195).
- The job installs cargo-audit on each run, about two minutes on Linux.
  Linux runners are not the scarce ones.

## What this change does not do

- It adds no Dependabot or Renovate. A bot that opens its own pull requests
  would start the macOS jobs and the review on each one. Whether to have one
  is a separate decision.
- It does not add `permissions:` to `ci.yml`, or `--all-targets` to clippy.
  The audit raised both, and both are separate changes.
