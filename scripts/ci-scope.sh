#!/usr/bin/env bash
# Which parts of CI does this push need? Change 386.
#
#   bash scripts/ci-scope.sh branch [<main>]    what the branch changed against
#                                               main (default origin/main)
#   bash scripts/ci-scope.sh main [<before>]    what a push to main changed since
#                                               <before>, the push's old head
#
# Prints three lines for $GITHUB_OUTPUT and says why on stderr:
#
#   rust=true|false    clippy and the whole test suite
#   relay=true|false   the relay's typecheck and tests
#   ios=true|false     the iPhone package's tests
#
# Only `relay/` and `ios/` are known to be read by nothing in the Rust suite, so
# any other path — a document, a script — asks for it. On main a tree CI already
# passed is asked for nothing: a merge of an up-to-date branch has the branch's
# own tree (45 of 71 landings between 2026-12-08 and 12-22), and
# scripts/ci-verified.sh is the judge of that, as it is for the merge gate.
# Whatever cannot be answered is answered `true`.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

answer() { # <rust> <relay> <ios> <why>
  printf 'rust=%s\nrelay=%s\nios=%s\n' "$1" "$2" "$3"
  printf 'CI scope: %s\n' "$4" >&2
  exit 0
}

case "${1:-}" in
  branch) base=$(git merge-base "${2:-origin/main}" HEAD 2>/dev/null) || base="" ;;
  main)
    if verdict=$(bash "$here/ci-verified.sh" HEAD 2>&1); then
      answer false false false "$verdict, so nothing runs again"
    fi
    base=$(git rev-parse --verify --quiet "${2:-}^{commit}") || base=""
    ;;
  *) echo "usage: ci-scope.sh branch [<main>] | main [<before>]" >&2; exit 2 ;;
esac
[ -n "$base" ] || answer true true true "nothing to compare with, so everything runs"
changed=$(git -c core.quotePath=false diff --no-renames --name-only "$base" HEAD) ||
  answer true true true "the changed files could not be read, so everything runs"
[ -n "$changed" ] || answer true true true "no file changed since ${base:0:12}, so everything runs"

rust=false relay=false ios=false
while IFS= read -r path; do
  case "$path" in
    relay/*) relay=true ;;
    ios/*) ios=true ;;
    # The workflow decides how each part runs, so a change to it tries them all.
    .github/workflows/ci.yml | scripts/ci-scope.sh) rust=true relay=true ios=true ;;
    *) rust=true ;;
  esac
done <<<"$changed"
answer "$rust" "$relay" "$ios" "$(printf '%s\n' "$changed" | grep -c .) files changed since ${base:0:12}"
# operon: end of scripts/ci-scope.sh
