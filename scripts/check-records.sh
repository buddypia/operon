#!/usr/bin/env bash
# Is every change record this branch touches closed? Change 386.
#
#   bash scripts/check-records.sh <commit> [<main>] [<name>]
#       <main>  what the branch lands on, default origin/main
#       <name>  what to call the branch in a refusal, default the short commit
#
# A change lands with its record at `done` (or `archived`), and a `done` record
# has no `machine pending` contract left, a settled screen, a readiness where its
# route has a design stage, and its remaining work filed. This rule lived in
# .claude/hooks/gate-merge.sh, which sees only a `git merge` typed on this
# machine. Since 2026-12-08 most landings are pull requests merged on GitHub, and
# seven records reached main at `reviewing`. So both ask here: the hook for a
# local merge, and the `checks` job of .github/workflows/ci.yml for a branch.
#
# A branch stays red there until its record is closed, which is the point: a
# green branch is one that may be merged. The `test` job still says whether the
# code holds while the record is open.
#
#   exit 0  every record the branch touches is closed, or it touches none
#   exit 1  one is not: its name on the first line, what to do on the next
#   exit 2  it could not be asked
set -uo pipefail
export GIT_NO_REPLACE_OBJECTS=1
export GIT_GRAFT_FILE=/dev/null
export GIT_ADVICE=0

[ "$#" -ge 1 ] && [ "$#" -le 3 ] ||
  { echo "usage: bash scripts/check-records.sh <commit> [<main>] [<name>]"; exit 2; }
top=$(git rev-parse --show-toplevel 2>/dev/null) || { echo "not inside a git repository"; exit 2; }
cd -- "$top" || exit 2
sha=$(git rev-parse --verify --quiet "$1^{commit}") || { echo "$1 is not a commit"; exit 2; }
base=$(git merge-base "${2:-origin/main}" "$sha" 2>/dev/null) ||
  { echo "no merge base with ${2:-origin/main}"; exit 2; }
branch=${3:-${sha:0:12}}

block() {
  printf '%s\n%s\n' "$1" "$2"
  exit 1
}

touched_changes=$(git diff --no-renames --name-only "$base" "$sha" -- 'docs/sdlc/changes/' |
  sed -n 's|^docs/sdlc/changes/\([^/]*\)/.*|\1|p' | sort -u) ||
  { echo "the change directories of $branch could not be read"; exit 2; }
routes_blob=$(git show "$sha:docs/sdlc/routes.yaml" 2>/dev/null || cat docs/sdlc/routes.yaml 2>/dev/null || true)
for change_dir in $touched_changes; do
  [ -n "$(git ls-tree --name-only "$sha" "docs/sdlc/changes/$change_dir/" 2>/dev/null)" ] || continue
  changed_state="docs/sdlc/changes/$change_dir/state.yaml"
  state_blob=$(git show "$sha:$changed_state" 2>/dev/null) ||
    block "$changed_state is missing on $branch" \
"Every change directory under docs/sdlc/changes/ must carry a state.yaml file."
  state_status=$(printf '%s\n' "$state_blob" | sed -n 's/^  status: "\(.*\)"$/\1/p' | head -1)
  case "$state_status" in
    archived) ;;
    done)
      pending_contract=$(printf '%s\n' "$state_blob" | awk '
        /^contract:/ { inside = 1; next }
        inside && /^[a-z]/ { inside = 0 }
        inside && /"machine pending / { print $1 }')
      if [ -n "$pending_contract" ]; then
        block "$changed_state is \`done\` with a \`machine pending\` contract on $branch" \
"Run each pending contract command and record \`machine passed\` (or \`machine waived <reason>\`)
in $changed_state on $branch before merging."
      fi
      state_screen=$(printf '%s\n' "$state_blob" | sed -n 's/^  screen: "\(.*\)"$/\1/p' | head -1)
      if [ "$state_screen" = pending ]; then
        block "$changed_state is \`done\` with \`screen: \"pending\"\` on $branch" \
"Settle screen approval (\`approved\` or \`n/a\`) in $changed_state on $branch before merging."
      fi
      state_route=$(printf '%s\n' "$state_blob" | sed -n 's/^  route: "\(.*\)"$/\1/p' | head -1)
      state_readiness=$(printf '%s\n' "$state_blob" | sed -n 's/^  readiness: "\(.*\)"$/\1/p' | head -1)
      route_stages=""
      if [ -n "$routes_blob" ] && [ -n "$state_route" ]; then
        route_stages=$(printf '%s\n' "$routes_blob" | sed -n "s/^  $state_route: \"\([^ ]*\).*\"$/\1/p" | head -1)
      fi
      case ",${route_stages:-design}," in
        *,design,*)
          case "$state_readiness" in
            go | conditional) ;;
            *)
              block "$changed_state is \`done\` with \`readiness: \"$state_readiness\"\` on $branch" \
"Route \`$state_route\` includes the design stage; pass scripts/check-readiness.sh and record \`readiness: \"go\"\` (or \`\"conditional\"\`) in $changed_state on $branch before merging."
              ;;
          esac
          ;;
      esac
      change_number=$(printf '%s' "$change_dir" | sed -n 's/^\([0-9][0-9]*\)-.*/\1/p')
      if [ -n "$change_number" ] && [ "$((10#$change_number))" -ge 346 ]; then
        state_remaining=$(printf '%s\n' "$state_blob" | sed -n 's/^  remaining: "\(.*\)"$/\1/p' | head -1)
        case "$state_remaining" in
          none | filed) ;;
          *)
            block "$changed_state is \`done\` with \`remaining: \"${state_remaining:-missing}\"\` on $branch" \
"Record whether follow-up work was filed to the backlog (\`remaining: \"filed\"\` or \`\"none\"\`) in $changed_state on $branch before merging."
            ;;
        esac
      fi
      ;;
    *)
      block "$changed_state has status \`$state_status\` on $branch" \
"A change that lands on main must record its terminal status (\`done\` or \`archived\`)
in $changed_state on $branch before merging — main itself refuses direct edits."
      ;;
  esac
done

echo "every change record on $branch is closed: $(printf '%s ' $touched_changes)"
# operon: end of scripts/check-records.sh
