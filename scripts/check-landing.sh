#!/usr/bin/env bash
# Would main's review gate take this branch's landing? Change 338.
#
# The review gate judges a landed change by its merge commit, whose diff against
# main is the whole branch, so a branch's record has to name that diff and not
# its last commit's. .githooks/reference-transaction can only ask when git makes
# the merge on this machine. A pull request merged on GitHub reaches the machine
# on the next pull, already on origin/main, where a refusal stops nothing: #20
# landed as 07cfa20 with a record naming its last commit's diff (5de1314d, not
# 061ebedb), and no commit can make 07cfa20 pass now.
#
# So this makes that merge commit before anyone merges: the tree `git merge`
# would write, main as first parent and the branch as second — the shape of both
# `git merge --no-ff` and GitHub's merge — in the object store only, with nothing
# checked out and no ref moved. It then asks main's committed
# scripts/check-review.sh about it with `--commit`, the copy and the call the git
# hook and the stop gate use, never this checkout's, which the branch could edit.
#
#   bash scripts/check-landing.sh <branch-commit> [<main>]   main: origin/main
#
#   exit 0  the gate takes the merge, or the branch is already on main
#   exit 1  the gate refuses it, or the branch conflicts with main
#   exit 2  it could not be asked
set -uo pipefail
export GIT_NO_REPLACE_OBJECTS=1

[ "$#" -ge 1 ] && [ "$#" -le 2 ] || {
  echo "usage: bash scripts/check-landing.sh <branch-commit> [<main>]" >&2
  exit 2
}
top=$(git rev-parse --show-toplevel 2>/dev/null) || { echo "not inside a git repository" >&2; exit 2; }
cd "$top" || exit 2
head=$(git rev-parse --verify --quiet "$1^{commit}") || { echo "$1: not a commit" >&2; exit 2; }
main_name=${2:-origin/main}
main=$(git rev-parse --verify --quiet "$main_name^{commit}") || { echo "$main_name: not a commit" >&2; exit 2; }

if git merge-base --is-ancestor "$head" "$main"; then
  echo "nothing to land: ${head:0:12} is already on $main_name"
  exit 0
fi

# Exit 1 is a conflict and prints the tree then the conflicted paths; anything
# else is git failing, which must not read as either verdict.
merged=$(git merge-tree --write-tree --name-only "$main" "$head")
case $? in
  0) tree=$merged ;;
  1)
    echo "❌ BLOCK — ${head:0:12} conflicts with $main_name, so it cannot land as it is
merge $main_name into the branch, resolve, and record the digest of the result:
$(printf '%s\n' "$merged" | sed -n '2,/^$/p' | sed '/^$/d; s/^/  /' | head -20)"
    exit 1
    ;;
  *) echo "git merge-tree could not merge ${head:0:12} into $main_name" >&2; exit 2 ;;
esac
merge=$(GIT_AUTHOR_NAME=operon-landing GIT_AUTHOR_EMAIL=landing@operon.invalid \
  GIT_COMMITTER_NAME=operon-landing GIT_COMMITTER_EMAIL=landing@operon.invalid \
  git commit-tree "$tree" -p "$main" -p "$head" -m "landing of ${head:0:12} on $main_name") ||
  { echo "the landing merge could not be written" >&2; exit 2; }

gate=$(mktemp "${TMPDIR:-/tmp}/operon-check-landing.XXXXXX") || { echo "no temporary file for the gate" >&2; exit 2; }
trap 'rm -f "$gate"' EXIT
git show "$main:scripts/check-review.sh" >"$gate" 2>/dev/null ||
  { echo "$main_name carries no scripts/check-review.sh" >&2; exit 2; }
# Whole, as .claude/hooks/gate-stop.sh asks: a copy cut at a statement boundary
# still parses and exits 0 on everything.
[ "$(tail -n 1 "$gate")" = '# operon: end of scripts/check-review.sh' ] ||
  { echo "$main_name's scripts/check-review.sh is cut short" >&2; exit 2; }

echo "landing of ${head:0:12} on $main_name (${main:0:12}), as the merge commit ${merge:0:12}:"
bash "$gate" --commit "$merge" </dev/null
status=$?
# The gate's own 2 is "could not be run"; any other failure is a refusal.
case "$status" in
  0 | 1 | 2) exit "$status" ;;
  *) exit 1 ;;
esac
# operon: end of scripts/check-landing.sh
