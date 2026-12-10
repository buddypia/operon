#!/usr/bin/env bash
# Record a task or environment anomaly during an unattended harness run
# (change 345): missing files, broken auth, silent tool failures, or setup
# issues that are harness defects rather than model failures.
#
#   bash scripts/report-harness-issue.sh <category> <summary>
#
# Categories: missing-file | auth | silent-tool-failure | env | other
# Writes one JSONL line to $HARNESS_ISSUE_LOG (default: target/harness-issues.jsonl).
set -uo pipefail

if [ "$#" -lt 2 ]; then
  echo "usage: report-harness-issue.sh <missing-file|auth|silent-tool-failure|env|other> <summary>" >&2
  exit 2
fi

category=$1
shift
summary=$*

case "$category" in
  missing-file | auth | silent-tool-failure | env | other) ;;
  *)
    echo "report-harness-issue: unknown category '$category' (expected missing-file|auth|silent-tool-failure|env|other)" >&2
    exit 2
    ;;
esac

if [ -z "$summary" ]; then
  echo "report-harness-issue: summary must not be empty" >&2
  exit 2
fi

log_path="${HARNESS_ISSUE_LOG:-target/harness-issues.jsonl}"
log_dir=$(dirname "$log_path")
mkdir -p "$log_dir" || exit 1

timestamp=$(date -u +%Y-%m-%dT%H:%M:%SZ)
if command -v jq >/dev/null 2>&1; then
  jq -cn \
    --arg timestamp "$timestamp" \
    --arg category "$category" \
    --arg summary "$summary" \
    --arg cwd "$PWD" \
    '{timestamp: $timestamp, category: $category, summary: $summary, cwd: $cwd}' >> "$log_path" || exit 1
else
  # Minimal JSON-escaped fallback when jq is absent.
  esc_summary=$(printf '%s' "$summary" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' | tr '\n' ' ')
  esc_cwd=$(printf '%s' "$PWD" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' | tr '\n' ' ')
  printf '{"timestamp":"%s","category":"%s","summary":"%s","cwd":"%s"}\n' \
    "$timestamp" "$category" "$esc_summary" "$esc_cwd" >> "$log_path" || exit 1
fi

printf 'recorded harness issue [%s] in %s\n' "$category" "$log_path"
exit 0
# operon: end of scripts/report-harness-issue.sh
