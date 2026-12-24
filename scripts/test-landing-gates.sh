#!/usr/bin/env bash
# What a branch has to close before it lands, and what CI may leave out of a run
# or a re-run. Change 386. Run by `landing_386_…` in src/tests.rs.
#
#   bash scripts/test-landing-gates.sh [--first]
#       --first  stop at the first answer that is not the one wanted: a mutation
#                sweep asks no more than whether there is one
#
# Asks scripts/check-records.sh, .claude/hooks/gate-merge.sh,
# scripts/run-obligations.sh, scripts/ci-scope.sh and scripts/run-logged.sh
# about a throwaway repository. A stand-in `cargo` leaves a trace when it is
# called, so "not run again" is seen, not believed, and a stand-in `gh` says
# which commits CI passed.
# Needs git, jq and python3.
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
first=${1:-}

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
    [ "$first" != --first ] || exit 1
  fi
}
commit() { git add -A && git commit -q -m "$1"; }
state() { # <dir> <status> [extra state lines]
  mkdir -p "docs/sdlc/changes/$1"
  printf 'state:\n  route: "bugfix"\n  status: "%s"\n  screen: "n/a"\n%s' "$2" "${3:-}" \
    >"docs/sdlc/changes/$1/state.yaml"
}
edit() { # <dir> <sed script> — changes its state.yaml
  sed -i.bak "$2" "docs/sdlc/changes/$1/state.yaml" && rm "docs/sdlc/changes/$1/state.yaml.bak"
}
closed='  remaining: "none"
'

cd "$repo" || exit 1
git init -q --initial-branch=main
git config user.name operon-test
git config user.email test@operon.invalid
mkdir -p docs/sdlc src scripts bin
cp "$root"/docs/sdlc/{routes,risk,review-rounds,verification-methods}.yaml docs/sdlc/
cp "$root"/scripts/{check-review,run-bounded,run-obligations}.sh "$root/scripts/mutation_sweep.py" scripts/
printf 'fn holds_one() {}\nfn holds_two() {}\nfn breaks() {}\n' >src/tests.rs
printf '#!/bin/sh\necho called >>"%s/bin/calls"\necho "test tests::$4 ... ok"\n' "$repo" >bin/cargo
chmod +x bin/cargo
printf '/bin/\n' >.gitignore
state 390-left-open reviewing
printf 'digest: "0000000000000000"\nobligations:\n  - I1 empirical-test :: cargo test --locked holds_one\n' \
  >docs/sdlc/changes/390-left-open/verification.yaml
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
state 391-screen done "$closed" && edit 391-screen 's/"n\/a"/"pending"/'
branch pending-screen 1 '`screen: "pending"`'
state 391-feature done "$closed" && edit 391-feature 's/bugfix/feature/'
branch no-readiness 1 'with `readiness: ""`'
echo note >docs/sdlc/changes/390-left-open/notes.md
branch touches-an-open-record 1 '390-left-open/state.yaml has status `reviewing`'
expect "a commit that is not one" 2 "not a commit" "" records nowhere

# --- evidence is run once -----------------------------------------------------

change=docs/sdlc/changes/392-evidence
calls="$repo/bin/calls"
log="$repo/bin/suite.log"
suite_log() { printf 'test %s\n' "$@" >"$log"; }
verified='' # a commit CI is said to have passed before
obligations() { # [VAR=value…]; `called` counts what reached cargo
  rm -f "$calls"
  env PATH="$repo/bin:$PATH" "$@" bash scripts/run-obligations.sh main "$verified"
  local status=$?
  [ -f "$calls" ] && echo "cargo called $(grep -c . "$calls")" || echo "cargo called 0"
  return "$status"
}
passed='result: ok. 3 passed; 0 failed'
git checkout -q -b evidence
state 392-evidence reviewing
printf 'digest: "0000000000000000"\nobligations:\n  - I1 empirical-test :: cargo test --locked holds_\n  - I2 empirical-mutation :: python3 %s/mutations.py\n' \
  "$change" >"$change/verification.yaml"
printf 'print("SWEEP RAN")\nraise SystemExit(1)\n' >"$change/mutations.py"
commit evidence

suite_log 'tests::holds_one ... ok' 'tests::holds_two ... ok' "$passed"
expect "no log, nothing deferred: both are run" 1 "cargo called 1" "後回し。" obligations
expect "a passed suite is not run again" 1 "cargo called 0" "" obligations SUITE_LOG="$log"
expect "an open record's sweep waits" 0 "後回し。done にした push" "SWEEP RAN" obligations SUITE_LOG="$log" DEFER_SWEEPS=1
suite_log 'tests::holds_one ... ok' 'tests::holds_two ... ignored' "$passed"
expect "a selected test the suite did not pass is run" 0 "cargo called 1" "" obligations SUITE_LOG="$log" DEFER_SWEEPS=1
suite_log 'tests::breaks ... ok' "$passed"
expect "a test the log does not name is run" 0 "cargo called 1" "" obligations SUITE_LOG="$log" DEFER_SWEEPS=1
# One binary's tests passed and the next one's did not: cargo prints a result each.
suite_log 'tests::holds_one ... ok' "$passed" 'tests::breaks ... FAILED' 'result: FAILED. 0 passed; 1 failed'
expect "a failed suite vouches for nothing" 0 "cargo called 1" "" obligations SUITE_LOG="$log" DEFER_SWEEPS=1
expect "a missing log vouches for nothing" 0 "cargo called 1" "" obligations SUITE_LOG="$repo/none" DEFER_SWEEPS=1

state 392-evidence done "$closed"
commit "close it"
suite_log 'tests::holds_one ... ok' "$passed"
expect "the closing push runs the sweep" 1 "SWEEP RAN" "後回し。" obligations SUITE_LOG="$log" DEFER_SWEEPS=1
# The push before was green with the sweep put off (changes 386 and 388 together).
verified=$(git rev-parse HEAD~1)
expect "a sweep put off there did not hold there" 1 "SWEEP RAN" "I2 empirical-mutation: 実行しません" obligations DEFER_SWEEPS=1
expect "what did hold there is not run again" 1 "I1 empirical-test: 実行しません" "cargo called 1" obligations DEFER_SWEEPS=1
expect "nor a sweep, where none is put off" 0 "I2 empirical-mutation: 実行しません" "SWEEP RAN" obligations
verified=''

git checkout -q main
git checkout -q -b closes-an-old-record
state 390-left-open done "$closed"
commit "close what landed earlier"
expect "closing a landed record runs nothing" 0 "state.yaml だけの変更" "" obligations
expect "and calls no test" 0 "cargo called 0" "" obligations

# --- CI runs what a push needs -------------------------------------------------

# gh answers `completed/success` for the commits in bin/passed, as
# scripts/ci-verified.sh asks it; with no such file, GitHub cannot be asked.
cat >bin/gh <<GH
#!/bin/sh
[ -f "$repo/bin/passed" ] || { echo offline; exit 1; }
while [ "\$#" -gt 0 ]; do [ "\$1" = --commit ] && sha=\$2; shift; done
grep -x "\$sha" "$repo/bin/passed" >/dev/null && echo completed/success
exit 0
GH
chmod +x bin/gh
scope() { PATH="$repo/bin:$PATH" bash "$root/scripts/ci-scope.sh" "$@" 2>/dev/null | tr '\n' ' '; }
everything='rust=true relay=true ios=true'
nothing='rust=false relay=false ios=false'
only() { # <branch> <file> — a branch off main that adds that one file
  git checkout -q main && git checkout -q -b "$1" && mkdir -p "$(dirname "$2")" && echo x >"$2" && commit "$1"
}
only ios-only ios/App.swift
expect "an iPhone change" 0 "rust=false relay=false ios=true" "" scope branch main
only relay-only relay/src/auth.ts
expect "a relay change" 0 "rust=false relay=true ios=false" "" scope branch main
echo x >src/b.rs && commit "and the app"
expect "a relay change with the app's" 0 "rust=true relay=true ios=false" "" scope branch main
only a-document docs/note.txt
expect "a document is read by the suite" 0 "rust=true relay=false ios=false" "" scope branch main
only the-workflow .github/workflows/ci.yml
expect "a change to the workflow" 0 "$everything" "" scope branch main
expect "a main that is not there" 0 "$everything" "" scope branch nowhere
git checkout -q main
expect "a branch with nothing in it" 0 "$everything" "" scope branch main

before=$(git rev-parse main)
git merge -q --no-ff --no-edit ios-only
expect "main, when CI cannot be asked" 0 "rust=false relay=false ios=true" "" scope main "$before"
git rev-parse ios-only >bin/passed
expect "main at the tree a branch passed with" 0 "$nothing" "" scope main "$before"
before=$(git rev-parse main)
git merge -q --no-ff --no-edit a-document
git rev-parse a-document >bin/passed
expect "main at a tree no branch had" 0 "rust=true relay=false ios=false" "" scope main "$before"
expect "main with no old head" 0 "$everything" "" scope main 0000000000000000000000000000000000000000

logged() { SUITE_LOG="$repo/bin/kept.log" bash "$root/scripts/run-logged.sh" "$repo/bin/step.sh"; }
echo 'echo one; echo two >&2' >bin/step.sh
expect "a logged step" 0 "two" "" logged
expect "its output is kept" 0 "one" "" cat bin/kept.log
printf 'echo before\nfalse\necho after\n' >bin/step.sh
expect "a logged step that fails" 1 "before" "after" logged
printf 'echo piped\nfalse | cat\n' >bin/step.sh
expect "a logged pipe that fails" 1 "piped" "" logged

echo "$checks checks, $failures not as wanted"
[ "$failures" -eq 0 ]
# operon: end of scripts/test-landing-gates.sh
