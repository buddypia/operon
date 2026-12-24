#!/usr/bin/env bash
# Run again, on this tree, every piece of evidence the changes on this branch
# recorded. Change 242.
#
# A verification.yaml is a list of claims and the commands that check them. The
# commit gate (scripts/check-review.sh) binds the list to its diff and judges
# its shape; it does not run anything, because a ref update has seconds and a
# mutation sweep has minutes. This runs them, in CI, where
# .claude/hooks/gate-merge.sh waits for the result: a recorded obligation that
# does not hold is a red workflow, and a red workflow does not merge. That is
# what turns a record from something believed into something re-checked.
#
#   bash scripts/run-obligations.sh <base-ref> [<verified-commit>]
#                                                  every change dir the branch
#                                                  touches since <base-ref>
#   bash scripts/run-obligations.sh --dir <dir>    one change directory
#
# <verified-commit> is one this ran on before, on a branch, with every obligation
# holding: scripts/ci-reuse.py finds it (change 388). An obligation is not run a
# second time when nothing it is about has changed since: every file outside
# docs/sdlc/changes/, its own line, and its directory's mutations.py. Those took
# 91 % of the time here, and most pushes that repeated them had only added a
# review or an approval. Each one left out is listed with the commit that ran it.
#
# The commands it runs are only the ones `check-review.sh --obligations`
# validated — a method's literal prefix plus one plain name — so a record
# cannot make CI run anything else.
#
# Ceilings: OBLIGATION_SECONDS per obligation (900), JOB_SECONDS for the whole
# run (3600), and OUTPUT_TAIL lines (40) of a failing obligation's output in the
# log, each cut to OUTPUT_BYTES (64 KiB). The full output goes to a scratch file
# rather than through `head -c`, which would SIGPIPE a chatty command into a
# failure it did not have.
#
#   exit 0  every obligation held, or there were none to run
#   exit 1  an obligation failed, timed out, or proved nothing
#   exit 2  the records could not be read
set -uo pipefail
# What an earlier commit held is read from its objects, not through refs/replace or a graft.
export GIT_NO_REPLACE_OBJECTS=1 GIT_GRAFT_FILE=/dev/null GIT_ADVICE=0

OBLIGATION_SECONDS=${OBLIGATION_SECONDS:-900}
JOB_SECONDS=${JOB_SECONDS:-3600}
OUTPUT_TAIL=40
OUTPUT_BYTES=65536

repo_root=$(git rev-parse --show-toplevel 2>/dev/null) || { echo "not a git repository"; exit 2; }
cd "$repo_root" || exit 2

dirs=""
verified=${2:-}
case "${1:-}" in
  --dir) dirs=${2%/}; verified="" ;;
  "") echo "usage: run-obligations.sh <base-ref> [<verified-commit>] | --dir <change-dir>"; exit 2 ;;
  *)
    base_ref=$1
    base=$(git merge-base "$base_ref" HEAD 2>/dev/null) || { echo "cannot find a merge base with $base_ref"; exit 2; }
    dirs=$(git -c core.quotePath=false diff --name-only "$base" HEAD -- docs/sdlc/changes |
      sed -n 's|^\(docs/sdlc/changes/[^/]*\)/.*|\1|p' | sort -u)
    ;;
esac

started=$SECONDS
failed=0
ran=0
kept=0
scratch=$(mktemp -d) || exit 2
trap 'rm -r "$scratch"' EXIT

# Every file of a commit outside the change records, with its mode and content.
code_of() { git ls-tree -r --full-tree "$1" 2>/dev/null | grep -v $'\tdocs/sdlc/changes/'; }
if [ -n "$verified" ] && [ "$(code_of "$verified")" != "$(code_of HEAD)" ]; then
  echo "· ${verified} は docs/sdlc/changes/ の外が今の commit と違うので、その結果は使いません"
  verified=""
fi

# The obligations of directory $1 that held at $verified, as the lines check-review.sh prints.
# None when main ever held the directory: a run takes up only what its branch changed, so that one
# may have passed over this directory. None when a file in it that is neither a record nor prose is
# another one now: mutations.py and whatever it reads are part of the evidence.
held_before() {
  local ever changed lines
  [ -n "$verified" ] || return 0
  ever=$(git rev-list -1 --full-history "$base_ref" -- "$1") || return 0
  [ -z "$ever" ] || return 0
  changed=$(git -c core.quotePath=false diff --name-only --no-renames "$verified" HEAD -- "$1") || return 0
  # From a here-string: grep may stop at its first match, and a pipe it cut would read as none.
  if grep -vE '^(docs/sdlc/changes/[^/]+/([^/]+\.md|(state|review|verification)\.yaml|approvals\.log))?$' \
    <<<"$changed" >/dev/null; then
    return 0
  fi
  mkdir -p "$scratch/verified" || return 0
  git archive "$verified" -- "$1" 2>/dev/null | tar -xf - -C "$scratch/verified" 2>/dev/null || return 0
  lines=$(bash scripts/check-review.sh --obligations "$scratch/verified/$1" 2>/dev/null) || return 0
  printf '%s\n' "$lines"
}

# One directory a line: a name with a space in it is still one.
while IFS= read -r dir <&3; do
  [ -n "$dir" ] || continue
  [ -f "$dir/verification.yaml" ] || { echo "· ${dir}: 検証記録なし（旧方式の変更か、決定的な検査のみ）"; continue; }
  list=$(bash scripts/check-review.sh --obligations "$dir") || { echo "❌ ${dir}: 検証記録が読めません"; exit 1; }
  held=$(held_before "$dir")
  while IFS=$'\t' read -r id method command; do
    [ -n "$id" ] || continue
    if [ -n "$held" ] && grep -Fx -- "$id"$'\t'"$method"$'\t'"$command" <<<"$held" >/dev/null; then
      echo "· $(basename "$dir") ${id} ${method}: 実行しません。${verified:0:12} の CI で成立し、コードもこの検証も変わっていません"
      kept=$((kept + 1))
      continue
    fi
    left=$((JOB_SECONDS - (SECONDS - started)))
    if [ "$left" -le 0 ]; then
      echo "❌ 時間切れ: 全体の上限 ${JOB_SECONDS} 秒を超えました。${dir} ${id} 以降は実行していません"
      exit 1
    fi
    limit=$OBLIGATION_SECONDS
    [ "$left" -lt "$limit" ] && limit=$left
    out="$scratch/${id}.log"
    echo "▶ $(basename "$dir") ${id} ${method} :: ${command}"
    set -f
    # shellcheck disable=SC2086 # validated: a prefix and one plain name, no metacharacters
    bash scripts/run-bounded.sh "$limit" $command >"$out" 2>&1
    status=$?
    set +f
    ran=$((ran + 1))
    # `cargo test` with a filter that matched nothing exits 0. The gate already
    # asks that the name exists; this asks that it ran.
    if [ "$status" -eq 0 ]; then
      case "$command" in
        "cargo test "*)
          grep -E '^test .* \.\.\. ok$' "$out" >/dev/null || { status=3; echo "  実行されたテストが 0 件です。証拠になりません"; } ;;
      esac
    fi
    if [ "$status" -eq 0 ]; then
      echo "  ✓ ${id}"
      continue
    fi
    failed=1
    [ "$status" -eq 124 ] && echo "  ❌ ${id}: 時間切れ（${limit} 秒）" || echo "  ❌ ${id}: 終了コード ${status}"
    tail -n "$OUTPUT_TAIL" "$out" | tail -c "$OUTPUT_BYTES" | sed 's/^/    /'
  done <<<"$list"
done 3<<<"$dirs"

[ "$kept" -eq 0 ] || echo "検証 ${kept} 件は ${verified:0:12} の CI の結果を使いました"
echo "検証 ${ran} 件を実行、$([ "$failed" -eq 0 ] && echo すべて成立 || echo 不成立あり)（$((SECONDS - started)) 秒）"
exit "$failed"
# operon: end of scripts/run-obligations.sh
