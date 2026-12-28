#!/usr/bin/env bash
# Wait for the CI workflow on a pushed commit, and say how it ended. Change 298.
#
# `gh run watch` straight after `git push` finds no run: GitHub registers the
# run a few seconds after the push, and until then `gh run watch` and
# `gh run list --commit` answer "no runs". A session that met that answer
# polled by hand instead, one tool call each time, and change 297's landing
# spent 219 turns there. This script waits for the run to appear, then watches
# that one run to its end, in one call.
#
#   bash scripts/wait-ci.sh [commit]     default HEAD; run it in the background
#
#   exit 0  the CI workflow completed with success on this commit
#   exit 1  it completed otherwise, or no run appeared in time (was the branch
#           pushed? is the commit on it?) — the reason is printed
#   exit 2  CI could not be asked: gh missing, not logged in, no network
#
# The workflow is the one scripts/ci-verified.sh and the merge gate ask about.
#
# A run that failed only because GitHub had no runner for a job is started again
# and watched on (change 400); scripts/rerun-unstarted.py says which those are.
#
#   OPERON_CI_APPEAR_SECONDS  how long a run may take to appear (default 180)
#   OPERON_CI_POLL_SECONDS    pause between asks while it has not (default 5)
#   OPERON_CI_WATCH_SECONDS   how long one attempt of the run may take once it has
#                             (default 3600)
set -uo pipefail

workflow=ci.yml
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
appear=${OPERON_CI_APPEAR_SECONDS:-180}
poll=${OPERON_CI_POLL_SECONDS:-5}
watch=${OPERON_CI_WATCH_SECONDS:-3600}

commit=${1:-HEAD}
sha=$(git rev-parse --verify --quiet "$commit^{commit}") ||
  { echo "$commit is not a commit"; exit 1; }
command -v gh >/dev/null 2>&1 || { echo "gh is not on PATH"; exit 2; }

# The newest run of the workflow on this commit: a re-run is listed first.
latest_run() {
  bash "$here/run-bounded.sh" 20 \
    gh run list --workflow "$workflow" --commit "$sha" --limit 1 \
    --json databaseId --jq '.[0].databaseId // empty'
}

deadline=$((SECONDS + appear))
while :; do
  if ! run=$(latest_run 2>&1); then
    echo "CI could not be asked: $(printf '%s\n' "$run" | tail -n 3 | tr '\n' ' ')"
    exit 2
  fi
  [ -n "$run" ] && break
  if [ "$SECONDS" -ge "$deadline" ]; then
    echo "no $workflow run appeared for ${sha:0:12} in ${appear}s: push the branch holding it (git push -u origin <branch>)"
    exit 1
  fi
  sleep "$poll"
done

event_sub_id=""
cleanup_event_sub() {
  if [ -n "${event_sub_id:-}" ]; then
    bash "$here/run-bounded.sh" 15 gh event subscription delete "$event_sub_id" >/dev/null 2>&1 || true
    event_sub_id=""
  fi
}
trap cleanup_event_sub EXIT

# Wait for a run using gh event listen when an open PR matches this exact commit.
# Returns 0 (success), 1 (non-success completion), 124 (watch timeout), or
# 2 (event wait unavailable — caller falls back to gh run watch).
wait_run_with_events() {
  local run_id=$1
  local pr_url
  pr_url=$(bash "$here/run-bounded.sh" 15 \
    gh pr list --search "$sha" --state open --json url,headRefOid \
    --jq ".[] | select(.headRefOid == \"$sha\") | .url" 2>/dev/null | head -n 1 || true)
  case "$pr_url" in
    https://github.com/*/*/pull/*) ;;
    *) return 2 ;;
  esac
  event_sub_id=$(bash "$here/run-bounded.sh" 30 \
    gh event subscription create --resource "$pr_url" \
    --event com.github.pull_request.check_suite.status.changed.v1 \
    --json id --jq .id 2>/dev/null | head -n 1 || true)
  [ -n "$event_sub_id" ] || return 2
  local run_deadline=$((SECONDS + watch))
  while :; do
    local status_line run_status run_conclusion
    if ! status_line=$(bash "$here/run-bounded.sh" 20 \
      gh run view "$run_id" --json status,conclusion \
      --jq '[.status, (.conclusion // "")] | @tsv' 2>/dev/null); then
      cleanup_event_sub
      return 2
    fi
    IFS=$'\t' read -r run_status run_conclusion <<< "$status_line"
    if [ "$run_status" = "completed" ]; then
      cleanup_event_sub
      [ "$run_conclusion" = "success" ] && return 0 || return 1
    fi
    local remaining=$((run_deadline - SECONDS))
    if [ "$remaining" -le 0 ]; then
      cleanup_event_sub
      return 124
    fi
    local step=$remaining
    [ "$step" -gt 60 ] && step=60
    [ "$step" -lt 1 ] && step=1
    bash "$here/run-bounded.sh" "$((step + 30))" \
      gh event listen --subscription "$event_sub_id" --count 1 --timeout "${step}s" >/dev/null 2>&1
    case "$?" in
      0|8) ;;
      *) cleanup_event_sub; return 2 ;;
    esac
  done
}

echo "watching $workflow run $run on ${sha:0:12}"
while :; do
  wait_run_with_events "$run"
  watch_rc=$?
  if [ "$watch_rc" -eq 2 ]; then
    bash "$here/run-bounded.sh" "$watch" gh run watch "$run" --exit-status >/dev/null 2>&1
    watch_rc=$?
  fi
  case "$watch_rc" in
    0) echo "CI passed on ${sha:0:12} (run $run)"; exit 0 ;;
    124) echo "CI run $run did not finish in ${watch}s"; exit 1 ;;
  esac
  # Ends: the script stops starting a run again after a number of attempts.
  why=$(bash "$here/run-bounded.sh" 120 python3 "$here/rerun-unstarted.py" --run "$run" 2>&1)
  again=$?
  [ -z "$why" ] || printf '%s\n' "$why" | tail -n 3
  [ "$again" -eq 0 ] && { sleep "$poll"; continue; }
  echo "CI failed on ${sha:0:12} (run $run): gh run view $run --log-failed"
  exit 1
done
# operon: end of scripts/wait-ci.sh
