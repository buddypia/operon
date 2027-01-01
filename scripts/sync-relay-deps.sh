#!/usr/bin/env bash
# Sync relay/node_modules with relay/package-lock.json when it drifts behind.
#
#   bash scripts/sync-relay-deps.sh                strict sync if node_modules exists
#   bash scripts/sync-relay-deps.sh --install      install/sync even if node_modules is absent
#   bash scripts/sync-relay-deps.sh --best-effort  warn and exit 0 on offline/missing toolchain
#   bash scripts/sync-relay-deps.sh --dir <path>   target an explicit relay directory
#
# `make wt.new`, `ops.mjs cleanup-worktree` (and `finalize`), and `make relay.sync`
# run this so the main checkout's existing relay/node_modules stays aligned after
# merges that bump relay/package-lock.json.
# All output goes to stderr so JSON stdout callers stay clean.
set -uo pipefail
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY GIT_COMMON_DIR GIT_PREFIX

here=$(cd "$(dirname "$0")" && pwd)
install=0
best_effort=0
relay=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --install) install=1 ;;
    --best-effort) best_effort=1 ;;
    --dir)
      shift
      if [ "$#" -eq 0 ] || [ -z "$1" ]; then
        echo "sync-relay-deps: --dir requires a path" >&2
        exit 2
      fi
      relay="$1"
      ;;
    *)
      echo "sync-relay-deps: unknown option: $1" >&2
      echo "usage: sync-relay-deps.sh [--install] [--best-effort] [--dir <path>]" >&2
      exit 2
      ;;
  esac
  shift
done

warn_or_fail() {
  local message="$1"
  echo "sync-relay-deps: ${message}" >&2
  if [ "$best_effort" -eq 1 ]; then
    exit 0
  fi
  exit 1
}

if [ -z "$relay" ]; then
  common=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || common=""
  if [ -z "$common" ]; then
    warn_or_fail "git common-dir を解決できません。"
  fi
  main_root=$(dirname "$common")
  relay="$main_root/relay"
fi

if [ "$install" -eq 0 ] && [ ! -d "$relay/node_modules" ]; then
  exit 0
fi

is_synced() {
  command -v node >/dev/null 2>&1 || return 1
  node "$relay/scripts/check-deps.mjs" --dir "$relay" >/dev/null 2>&1
}

if is_synced; then
  exit 0
fi

if [ ! -d "$relay" ]; then
  warn_or_fail "$relay が見つかりません。"
fi

exec 7<"$relay" || warn_or_fail "$relay のロックを開けません。npm --prefix relay ci --ignore-scripts を実行してください。"
if ! perl -MFcntl=:flock -e 'open(my $lock, "<&=", 7) or exit 1; exit(flock($lock, LOCK_EX | LOCK_NB) ? 0 : 1)'; then
  warn_or_fail "別の同期処理が実行中です ($relay)。"
fi

if is_synced; then
  exit 0
fi

if ! command -v node >/dev/null 2>&1 || ! command -v npm >/dev/null 2>&1; then
  warn_or_fail "node または npm が見つからないため古い relay/node_modules を同期できません。npm --prefix relay ci --ignore-scripts を実行してください。"
fi

echo "sync-relay-deps: relay/node_modules を package-lock.json に合わせて同期します ($relay)..." >&2
if ! bash "$here/run-bounded.sh" 120 npm --prefix "$relay" ci --ignore-scripts --no-audit --no-fund >&2; then
  warn_or_fail "npm ci に失敗したため relay/node_modules が古いままです。npm --prefix relay ci --ignore-scripts を実行してください。"
fi

if ! node "$relay/scripts/check-deps.mjs" --dir "$relay" >&2; then
  warn_or_fail "同期後も relay/node_modules が package-lock.json と一致しません。npm --prefix relay ci --ignore-scripts を実行してください。"
fi

echo "sync-relay-deps: relay/node_modules を同期しました。" >&2
exit 0
# operon: end of scripts/sync-relay-deps.sh
