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
#   bash scripts/run-obligations.sh <base-ref>     every change dir the branch
#                                                  touches since <base-ref>
#   bash scripts/run-obligations.sh --dir <dir>    one change directory
#
# The commands it runs are only the ones `check-review.sh --obligations`
# validated — a method's literal prefix plus one plain name — so a record
# cannot make CI run anything else.
#
# Three things are not run again (change 386). Each says so in the output:
#
#   - `cargo test --locked <name>`, when SUITE_LOG names the output of a whole
#     `cargo test --locked` that passed on this tree a step earlier. The tests
#     the name selects are read there: at least one, every one `ok`. A name the
#     log does not settle is run as before.
#   - a mutation sweep, while the change is open, when DEFER_SWEEPS=1. A sweep
#     rebuilds the suite once per mutation, 55-69 seconds each on CI, and ran on
#     every push. It runs on the push that closes the change (`status: "done"`),
#     which is the last one before the merge. Set it only where a branch with an
#     open record is red anyway, as the `checks` job makes it with
#     scripts/check-records.sh: otherwise a green run would hide a sweep nobody
#     ran.
#   - a record that landed earlier, when the branch edits only its state.yaml.
#     Closing it is not new evidence, and its tests ran when it landed.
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

OBLIGATION_SECONDS=${OBLIGATION_SECONDS:-900}
JOB_SECONDS=${JOB_SECONDS:-3600}
OUTPUT_TAIL=40
OUTPUT_BYTES=65536
SUITE_LOG=${SUITE_LOG:-}
DEFER_SWEEPS=${DEFER_SWEEPS:-0}

repo_root=$(git rev-parse --show-toplevel 2>/dev/null) || { echo "not a git repository"; exit 2; }
cd "$repo_root" || exit 2

# A log vouches for a test only when the whole run it holds passed.
if [ -n "$SUITE_LOG" ]; then
  { [ -f "$SUITE_LOG" ] && grep -E '^test result: ok\.' "$SUITE_LOG" >/dev/null &&
    ! grep -E '^test result: FAILED|^test .* \.\.\. FAILED$' "$SUITE_LOG" >/dev/null; } ||
    { echo "· SUITE_LOG に成功した全体テストの結果がないので使いません"; SUITE_LOG=""; }
fi

# Did every test the obligation's filter selects pass in the suite log? The
# filter is a plain name (check-review.sh validated it) and cargo matches it
# anywhere in the test's path, as `index` does here.
passed_in_suite() {
  [ -n "$SUITE_LOG" ] || return 1
  case "$1" in "cargo test --locked "*) ;; *) return 1 ;; esac
  LC_ALL=C awk -v filter="${1#cargo test --locked }" '
    /^test / && / \.\.\. / {
      name = $0; sub(/^test /, "", name); sub(/ \.\.\. .*$/, "", name)
      if (index(name, filter) == 0) next
      if ($0 ~ / \.\.\. ok$/) ok++; else other++
    }
    END { exit !(ok > 0 && other == 0) }' "$SUITE_LOG"
}

base=""
dirs=""
case "${1:-}" in
  --dir) dirs=${2%/} ;;
  "") echo "usage: run-obligations.sh <base-ref> | --dir <change-dir>"; exit 2 ;;
  *)
    base=$(git merge-base "$1" HEAD 2>/dev/null) || { echo "cannot find a merge base with $1"; exit 2; }
    dirs=$(git -c core.quotePath=false diff --name-only "$base" HEAD -- docs/sdlc/changes |
      sed -n 's|^\(docs/sdlc/changes/[^/]*\)/.*|\1|p' | sort -u)
    ;;
esac

started=$SECONDS
failed=0
ran=0
suite=0
deferred=0
scratch=$(mktemp -d) || exit 2
trap 'rm -r "$scratch"' EXIT

for dir in $dirs; do
  [ -f "$dir/verification.yaml" ] || { echo "· ${dir}: 検証記録なし（旧方式の変更か、決定的な検査のみ）"; continue; }
  if [ -n "$base" ] && git cat-file -e "$base:$dir/state.yaml" 2>/dev/null &&
    [ "$(git -c core.quotePath=false diff --name-only "$base" HEAD -- "$dir")" = "$dir/state.yaml" ]; then
    echo "· ${dir}: 以前に着地した記録の state.yaml だけの変更なので、検証は再実行しません"
    continue
  fi
  status_now=$(sed -n 's/^  status: "\(.*\)"$/\1/p' "$dir/state.yaml" 2>/dev/null | head -n 1)
  list=$(bash scripts/check-review.sh --obligations "$dir") || { echo "❌ ${dir}: 検証記録が読めません"; exit 1; }
  while IFS=$'\t' read -r id method command; do
    [ -n "$id" ] || continue
    if passed_in_suite "$command"; then
      suite=$((suite + 1))
      echo "✓ $(basename "$dir") ${id} ${method} :: ${command}（全体テストの結果で成立）"
      continue
    fi
    if [ "$DEFER_SWEEPS" = 1 ] && [ "$method" = empirical-mutation ] &&
      [ "$status_now" != done ] && [ "$status_now" != archived ]; then
      deferred=$((deferred + 1))
      echo "· $(basename "$dir") ${id} ${method}: 記録が ${status_now:-読めない状態} なので後回し。done にした push で実行します"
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
done

echo "検証 ${ran} 件を実行、${suite} 件は全体テストの結果で成立、変異の掃引 ${deferred} 件は後回し、$([ "$failed" -eq 0 ] && echo 不成立なし || echo 不成立あり)（$((SECONDS - started)) 秒）"
exit "$failed"
# operon: end of scripts/run-obligations.sh
