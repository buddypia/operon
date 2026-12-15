#!/usr/bin/env bash
# Remove linked worktrees whose work has all landed and that nobody has touched
# for a day, with their target/ (change 348).
#
#   bash scripts/prune-landed-worktrees.sh            remove
#   bash scripts/prune-landed-worktrees.sh --dry-run  say what would go, remove nothing
#
# The landing cleanup removes the worktree it shipped and nothing else. One
# worktree carried ten changes (335-344) by switching branches inside it, ended
# on a detached origin/main, and so was never the one being shipped: it sat for
# a week while its target/ grew to 54 GB. `make wt.new` and the landing cleanup
# run this, so such a tree goes the next time any work starts or lands.
#
# A worktree under <main checkout>/.worktrees/ is removed only when all hold:
#   - not the directory this runs from (the caller's own tree stays);
#   - clean: no modified or untracked file (ignored ones — target/, .tmp/ — go);
#   - landed: HEAD is in origin/<base>, and either HEAD is detached or the
#     branch tip is not on <base>'s first-parent line — the same rule as
#     prune-landed-branches.sh, which keeps a branch cut from main's tip whose
#     first commit is still to come;
#   - idle: no checkout, commit or index write in IDLE_SECONDS (default a day).
# Removal is `git worktree remove` without --force, so git refuses a tree that
# changed after the check. A landed branch is then deleted: its commits are in
# origin/<base>. Fail-open: anything unreadable is left alone.
set -uo pipefail

dry_run=0
case "$#:${1:-}" in
  0:) ;;
  1:--dry-run) dry_run=1 ;;
  *) echo "usage: $0 [--dry-run]" >&2; exit 2 ;;
esac

idle_seconds="${PRUNE_WORKTREE_IDLE_SECONDS:-86400}"
base="${PRUNE_BASE:-main}"
common=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || exit 0
main_root=$(cd "$(dirname "$common")" && pwd -P) || exit 0
here=$(pwd -P)
base_ref="refs/remotes/origin/$base"
git -C "$main_root" rev-parse -q --verify "$base_ref" >/dev/null || exit 0
mainline=$(git -C "$main_root" rev-list --first-parent "$base_ref")
now=$(date +%s)

mtime_of() {
  /usr/bin/stat -f "%m" "$1" 2>/dev/null || stat -c "%Y" "$1" 2>/dev/null || echo 0
}

# The newest of the tree's index, HEAD and HEAD reflog: every checkout, commit,
# merge or index refresh writes one of them; this script reads status with
# --no-optional-locks so its own look never counts as a touch.
last_touched() {
  local gitdir="$1" newest=0 file mtime
  for file in "$gitdir/index" "$gitdir/HEAD" "$gitdir/logs/HEAD"; do
    [ -e "$file" ] || continue
    mtime=$(mtime_of "$file")
    if [ "$mtime" -gt "$newest" ]; then newest="$mtime"; fi
  done
  echo "$newest"
}

removed=0
while IFS= read -r line; do
  case "$line" in
    "worktree "*) path="${line#worktree }" ;;
    *) continue ;;
  esac
  [ -d "$path" ] || continue
  real=$(cd "$path" && pwd -P) || continue
  case "$real" in
    "$main_root"/.worktrees/*) ;;
    *) continue ;;
  esac
  case "$here/" in
    "$real"/*) continue ;;
  esac
  gitdir=$(git -C "$real" rev-parse --path-format=absolute --git-dir 2>/dev/null) || continue
  touched=$(last_touched "$gitdir")
  [ $((now - touched)) -ge "$idle_seconds" ] || continue
  status=$(git --no-optional-locks -C "$real" status --porcelain --untracked-files=normal 2>/dev/null) || continue
  [ -z "$status" ] || continue
  head=$(git -C "$real" rev-parse HEAD 2>/dev/null) || continue
  git -C "$main_root" merge-base --is-ancestor "$head" "$base_ref" 2>/dev/null || continue
  branch=$(git -C "$real" symbolic-ref -q --short HEAD 2>/dev/null || true)
  if [ -n "$branch" ] && grep -qx "$head" <<<"$mainline"; then
    continue
  fi
  if [ "$dry_run" -eq 1 ]; then
    echo "would remove landed worktree $real${branch:+ ($branch)}"
    continue
  fi
  if git -C "$main_root" worktree remove "$real" 2>/dev/null; then
    removed=$((removed + 1))
    echo "removed landed worktree $real${branch:+ ($branch)}"
    if [ -n "$branch" ]; then
      git -C "$main_root" branch -D "$branch" >/dev/null 2>&1 || true
    fi
  fi
done < <(git -C "$main_root" worktree list --porcelain 2>/dev/null)

# Entries whose directory is already gone (`prunable`) are dropped as well.
[ "$dry_run" -eq 1 ] || git -C "$main_root" worktree prune 2>/dev/null || true
exit 0
