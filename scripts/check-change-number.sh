#!/usr/bin/env bash
# Refuse a change number another change already holds. Change 162.
#
#   bash scripts/check-change-number.sh <branch>
#   bash scripts/check-change-number.sh --next      print the next free number
#
# Exit 0 when the branch carries no number, or its number is free, or the only
# holder is the same change (the same slug, under `fix/` or `feature/` alike).
# Exit 1, naming the holders and the next free number, when the number is held
# under another slug. `make wt.new` runs this before creating anything, and
# scripts/change.py before it creates a change directory.
#
# not-wired: no hook or workflow calls this, and none should — a number is
# chosen once, when a worktree or a change directory is opened, and those two
# are that moment.
#
# Why: a session picks the next number from what `docs/sdlc/changes/` on main
# holds, and a parallel session's change is not on main until it lands. Four
# numbers on main already name two changes each (059, 060, 098, 128), and 161
# was taken twice in one afternoon. The branches are where an in-flight change
# shows: local ones (every worktree shares them) and the ones other clones
# pushed, so origin is fetched first. Offline, the check goes on with the refs
# it has rather than blocking the work.
set -uo pipefail

branch="${1:-}"
[ -n "$branch" ] || { echo "usage: check-change-number.sh <branch> | --next" >&2; exit 2; }
if [ "$branch" != --next ]; then
  [[ "$branch" =~ ^[a-z]+/([0-9]{3})-(.+)$ ]] || exit 0
  number=${BASH_REMATCH[1]}
  slug=${BASH_REMATCH[2]}
fi
here=$(cd "$(dirname "$0")" && pwd)

# Two questions over the network, asked at once so the slower one is the cost.
# A fetch took 20 s with several sessions building; offline, both fail at once.
pull_requests=$(mktemp "${TMPDIR:-/tmp}/operon-change-number.XXXXXX") || exit 2
trap 'rm -f "$pull_requests"' EXIT
origin=$(git remote get-url origin 2>/dev/null)
case "$origin" in
  *github.com*)
    command -v gh >/dev/null 2>&1 &&
      bash "$here/run-bounded.sh" 60 gh pr list --state open --limit 100 --json number,headRefName,files --jq '
        .[] | "PR #\(.number)" as $pr
        | (.headRefName | sub("^[a-z]+/"; "")), (.files[].path | select(startswith("docs/sdlc/changes/")) | split("/")[3])
        | select(test("^[0-9]{3}-")) | "\(.)\t\($pr)"' >"$pull_requests" 2>/dev/null </dev/null &
    ;;
esac
if [ -n "$origin" ]; then
  bash "$here/run-bounded.sh" 60 git fetch --quiet --prune origin >/dev/null 2>&1 \
    || echo "⚠ origin を取得できませんでした。手元の情報だけで番号を確かめます。" >&2
fi
wait

# Every `NNN-slug` in use, one per line, a tab, and where it was seen: the
# change directories at the tip of every local and origin branch, and the
# branch names. Main alone missed a branch with no number in its name holding a
# directory (change 201: chore/update-dependencies-latest held 199 while 199
# was opened again). And, since change 388, the two places no branch shows: a
# directory another worktree has not committed yet, and an open pull request
# whose head is not on origin.
in_use() {
  local ref tree
  for ref in $(git for-each-ref --format='%(refname:short)' refs/heads refs/remotes/origin 2>/dev/null); do
    git ls-tree --name-only "$ref:docs/sdlc/changes" 2>/dev/null |
      grep -E '^[0-9]{3}-' | awk -v ref="$ref" '{ print $0 "\tdocs/sdlc/changes/" $0 " (" ref ")" }'
  done
  git for-each-ref --format='%(refname:lstrip=2)' refs/heads refs/remotes 2>/dev/null |
    sed 's|^origin/||' | grep -E '^[a-z]+/[0-9]{3}-' |
    sed -E 's|^([a-z]+/)([0-9]{3}-.*)$|\2	\1\2|'
  git worktree list --porcelain 2>/dev/null | sed -n 's/^worktree //p' | while IFS= read -r tree; do
    ls "$tree/docs/sdlc/changes" 2>/dev/null |
      grep -E '^[0-9]{3}-' | awk -v tree="$(basename "$tree")" '{ print $0 "\tdocs/sdlc/changes/" $0 " (worktree " tree ")" }'
  done
  cat "$pull_requests"
}

records=$(in_use | sort -u)
highest=$(printf '%s\n' "$records" | cut -c1-3 | grep -E '^[0-9]{3}$' | sort -n | tail -1)
next=$(printf '%03d' $((10#${highest:-0} + 1)))
[ "$branch" = --next ] && { echo "$next"; exit 0; }

# A directory on main is in every branch cut from it, so main alone is named
# when it is there, and three places otherwise.
holders=$(printf '%s\n' "$records" | awk -F'\t' -v n="$number" -v s="$slug" '
  substr($1, 1, 3) == n && substr($1, 5) != s {
    if ($2 ~ / \(main\)$/) landed = $2
    if (++count <= 3) places = places (count > 1 ? ", " : "") $2
  }
  END { print (landed != "" ? landed : places (count > 3 ? " ほか " count - 3 " 件" : "")) }')
[ -z "$holders" ] && exit 0

echo "❌ 変更番号 ${number} は使用中です: ${holders}。"
echo "次の空き番号は ${next} です。"
exit 1
