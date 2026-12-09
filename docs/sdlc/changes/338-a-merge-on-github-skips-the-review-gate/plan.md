# Plan: a merge on GitHub skips the review gate

- **Spec**: n/a (`bugfix` route — the finding is below)
- **Approved**: 2026-12-09 (the person's 「333 承認。他も承認するから全て進めて」, approvals.log)
- **Status**: approved

## The finding

Pull request #20 (change 337) was merged on GitHub as 07cfa20 with CI green.
The review gate refused it only afterwards, when the main checkout pulled it:

    ❌ BLOCK — 337-an-unreadable-file-is-not-an-empty-one · 検証記録が古い diff のものです
    記録は diff 5de1314d5928ae2e のもの、現在の diff は 061ebedb0721a6cc。

The record names the diff of the branch's last commit against its first parent.
A landed change is judged by its merge commit, whose diff against main is the
whole branch. The convention that a branch ends with a record-only commit
carrying that whole diff's digest was missed, and nothing between the push and
the merge checked it:

- `.githooks/reference-transaction` judges the commits git makes on this
  machine. A merge GitHub makes first reaches the machine on the pull, when it
  is already on origin/main and a refusal can no longer stop it.
- CI's `--obligations` entry skips the digest because "the commit gate already
  bound the record to its diff" (scripts/check-review.sh, the comment above
  `--obligations`). That holds for the branch's own commits, but not for the
  merge commit, whose diff is the one the record has to name.
- `.claude/hooks/gate-merge.sh` judges only `git merge --no-ff` run in the main
  checkout. `gh pr merge` and the merge button pass it.

What it costs: 07cfa20 can never pass. Main was moved past it by hand with the
hook off (the person's own command, 2026-12-09). `.claude/hooks/gate-stop.sh`
re-judges every commit since `refs/operon/audited/main` (8bccb9f), so it names
07cfa20 at stops on every branch made from main, and that branch's mark stops
short of it. The 22 other unaudited commits on main pass the gate; 07cfa20 is
the only one that fails. A record-only commit cannot repair it, for two reasons:
a commit is judged by its own tree, and a record-only commit's code diff against
main is empty, so a record naming 061ebedb would itself be refused.

## The fix

`scripts/check-landing.sh <branch-commit> [<main>]` builds the commit that
landing would make and judges it. It runs `git merge-tree --write-tree` and
`git commit-tree` with main as the first parent and the branch as the second,
which is the shape of both `git merge --no-ff` and GitHub's merge. It checks
nothing out and moves no ref. It then asks main's committed
`scripts/check-review.sh --commit` about that commit, the same copy and the same
call the git hook and the stop gate use.

- Exit 0: the gate takes it, or the branch is already on main.
- Exit 1: the gate refuses it, or the branch conflicts with main.
- Exit 2: it could not run.

CI's `verify` job runs it first, before the toolchain, on every ref except main.
It runs on the pushed head, or on the pull request's head. `verify` already
fetches the whole history. A stale record, a merge that touches several change
directories, or a conflict with main therefore turns CI red before the merge.
Two places see that: `scripts/ci-verified.sh`, which the merge gate asks, and a
person looking at the pull request.

## Files that change

- `scripts/check-landing.sh`: new, about 40 lines.
- `.github/workflows/ci.yml`: one step in `verify`.
- `docs/sdlc/risk.yaml`: `scripts/check-landing.sh` added to
  `gate-configuration`, because it decides a CI verdict like `ci-verified.sh`
  does.
- `scripts/check-review.sh`: the `--obligations` comment says where the merge
  commit's digest is checked. This edits the comment only.
- `src/tests.rs`: one test on `ReviewGateFixture`. It covers four cases:
  - a branch whose record names its last commit's diff is refused;
  - the same branch is taken once a record-only commit carries the digest
    against main;
  - a branch that conflicts with main is refused;
  - a branch already on main is taken.
- `CHANGELOG.md`, and this change's records.

## Verification

- Replays against history:
  - `bash scripts/check-landing.sh ec130c2 8119325` (#20) fails, naming
    5de1314d against 061ebedb.
  - The heads of #18 and #19 on their mains pass.
- The new test fails with main's tree, because `scripts/check-landing.sh` is
  missing. It passes with this change.
- `mutations.py` has three mutations, and each is caught by a failing test:
  - judging the branch head instead of the merge;
  - main's gate replaced by the branch's;
  - a conflict passed as success.

## Risks

- If main moves after the run, GitHub's merge can differ from the one judged
  here, because a push to main does not re-run a branch's CI. The merge gate's
  existing rule, that the branch must contain main, has the same window.
- `git merge-tree --write-tree` needs git 2.38. The runners have a newer
  version, and so does this machine (2.56).
- `commit-tree` leaves one unreferenced commit object per run, which
  `git gc` removes.

## What this change does not do

- It does not repair 07cfa20 and does not touch any audit mark.
  `refs/operon/audited/main` is local state, and whether to move it past
  07cfa20 is the person's decision.
- It does not make this check required on GitHub. Branch protection is a
  repository setting, also the person's.
- It does not intercept `gh pr merge` in `gate-merge.sh`. With CI judging the
  landing, the red check is what stops it.
