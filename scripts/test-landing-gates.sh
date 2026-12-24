#!/usr/bin/env bash
# What a branch has to close before it lands. Change 386. Run by `landing_386_…`
# in src/tests.rs.
#
#   bash scripts/test-landing-gates.sh
#
# Asks scripts/check-records.sh and .claude/hooks/gate-merge.sh about a
# throwaway repository. Needs git and jq.
#
#   exit 0  every answer is the one wanted
#   exit 1  one is not
set -uo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY GIT_COMMON_DIR GIT_PREFIX
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1

repo=$(mktemp -d) || exit 1
repo=$(cd "$repo" && pwd -P)
trap 'rm -rf "$repo"' EXIT
failures=0
checks=0

# expect <name> <wanted status> <wanted text> <unwanted text or ''> <command…>
expect() {
  local name=$1 want=$2 text=$3 unwanted=$4 out status
  shift 4
  out=$("$@" 2>&1)
  status=$?
  checks=$((checks + 1))
  if [ "$status" -ne "$want" ] || ! printf '%s' "$out" | grep -F -- "$text" >/dev/null ||
    { [ -n "$unwanted" ] && printf '%s' "$out" | grep -F -- "$unwanted" >/dev/null; }; then
    failures=$((failures + 1))
    printf 'NOT AS WANTED %s: exit %s (wanted %s), wanted "%s"%s\n%s\n\n' \
      "$name" "$status" "$want" "$text" "${unwanted:+, not \"$unwanted\"}" "$out"
  fi
}
commit() { git add -A && git commit -q -m "$1"; }
state() { # <dir> <status> [extra state lines]
  mkdir -p "docs/sdlc/changes/$1"
  printf 'state:\n  route: "bugfix"\n  status: "%s"\n  screen: "n/a"\n%s' "$2" "${3:-}" \
    >"docs/sdlc/changes/$1/state.yaml"
}
closed='  remaining: "none"
'

cd "$repo" || exit 1
git init -q --initial-branch=main
git config user.name operon-test
git config user.email test@operon.invalid
mkdir -p docs/sdlc src
cp "$root"/docs/sdlc/routes.yaml docs/sdlc/
state 390-left-open reviewing
commit base

# --- a branch lands with its own records closed --------------------------------

records() { bash "$root/scripts/check-records.sh" "$1" main; }
merge() { # asked from the main checkout, as a landing is
  jq -n --arg cwd "$repo" --arg command "git merge --no-ff --no-edit $1" \
    '{tool_name: "Bash", cwd: $cwd, tool_input: {command: $command}}' |
    bash "$root/.claude/hooks/gate-merge.sh"
}
# branch <name> <wanted by check-records> <text in both refusals> — commits the
# working tree on a branch of its own and asks both; a branch whose records are
# closed gets as far as CI, which this repository has none of.
branch() {
  git checkout -q -b "$1" && commit "$1" && git checkout -q main
  if [ "$2" = 0 ]; then
    expect "records of $1" 0 "is closed" "" records "$1"
    expect "merge of $1" 2 "CI could not be asked" "390-left-open" merge "$1"
  else
    expect "records of $1" "$2" "$3" "" records "$1"
    expect "merge of $1" 2 "$3" "CI could not be asked" merge "$1"
  fi
}

echo a >src/a.txt
branch no-record 0
state 391-done done "$closed"
branch closed 0
state 391-archived archived
branch archived 0
state 391-open reviewing
branch open 1 '391-open/state.yaml has status `reviewing`'
state 391-unquoted 'done"x'
branch unreadable 1 '391-unquoted/state.yaml has status'
state 391-contract done "${closed}
contract:
  bands: \"machine pending bash scripts/check-bands.sh\"
"
branch pending-contract 1 'a `machine pending` contract'
state 391-remaining done
branch no-remaining 1 '`remaining: "missing"`'
state 391-screen done "$closed" && sed -i.bak 's/"n\/a"/"pending"/' docs/sdlc/changes/391-screen/state.yaml &&
  rm docs/sdlc/changes/391-screen/state.yaml.bak
branch pending-screen 1 '`screen: "pending"`'
state 391-feature done "$closed" && sed -i.bak 's/bugfix/feature/' docs/sdlc/changes/391-feature/state.yaml &&
  rm docs/sdlc/changes/391-feature/state.yaml.bak
branch no-readiness 1 'with `readiness: ""`'
echo note >docs/sdlc/changes/390-left-open/notes.md
branch touches-an-open-record 1 '390-left-open/state.yaml has status `reviewing`'
expect "a commit that is not one" 2 "not a commit" "" records nowhere

echo "$checks checks, $failures not as wanted"
[ "$failures" -eq 0 ]
# operon: end of scripts/test-landing-gates.sh
