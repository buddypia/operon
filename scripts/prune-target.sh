#!/usr/bin/env bash
# Usage: bash scripts/prune-target.sh [--dry-run] [--all-worktrees] [--if-idle]
#                                     [--target-dir <path>]...
# Prunes obsolete test binaries and stale incremental cache under target/.
#
# Cargo never garbage-collects old binaries with past hash fingerprints, which
# causes target/ to grow to tens or hundreds of gigabytes over frequent test runs.
# This script identifies and purges obsolete build artifacts while keeping the
# latest build artifacts and dependencies intact.
#
# With no flag it trims one directory (--target-dir, else CARGO_TARGET_DIR, else
# <repo>/target); scripts/seed-target.sh relies on that. --all-worktrees trims
# the target/ of every worktree `git worktree list` reports, and is what the
# weekly launchd agent from scripts/install-prune-schedule.sh runs. --if-idle
# stops without deleting anything further once a cargo or rustc process is seen.
# Change 220.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
dry_run=0
all_worktrees=0
if_idle=0
explicit_dirs=()
# The command that answers "is this process running": exit status 0 is a match.
# A single command with no arguments, so a test can stand in a stub for it.
pgrep_command="${PRUNE_PGREP:-pgrep}"

while [ "$#" -gt 0 ]; do
  case "$1" in
    --dry-run)
      dry_run=1
      ;;
    --all-worktrees)
      all_worktrees=1
      ;;
    --if-idle)
      if_idle=1
      ;;
    --target-dir)
      shift
      explicit_dirs+=("${1:-}")
      ;;
    -h|--help)
      echo "Usage: bash scripts/prune-target.sh [--dry-run] [--all-worktrees] [--if-idle] [--target-dir <dir>]..."
      echo "  --dry-run          Preview files to delete and calculated space without deleting"
      echo "  --target-dir <dir> Trim <dir> (repeatable; default: target/ or CARGO_TARGET_DIR)"
      echo "  --all-worktrees    Trim the target/ of every git worktree of this repository"
      echo "  --if-idle          Skip, deleting nothing further, while cargo or rustc is running"
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
  shift
done

if [ "$all_worktrees" -eq 1 ] && [ "${#explicit_dirs[@]}" -gt 0 ]; then
  echo "--all-worktrees and --target-dir cannot be combined" >&2
  exit 1
fi

target_dirs=()
if [ "$all_worktrees" -eq 1 ]; then
  # --porcelain prints `worktree <path>`; cutting the prefix keeps spaces in a path.
  while IFS= read -r line; do
    case "$line" in
      "worktree "*) target_dirs+=("${line#worktree }/target") ;;
    esac
  done < <(git -C "$repo_root" worktree list --porcelain 2>/dev/null || true)
elif [ "${#explicit_dirs[@]}" -gt 0 ]; then
  target_dirs=("${explicit_dirs[@]}")
else
  target_dirs=("${CARGO_TARGET_DIR:-$repo_root/target}")
fi

total_bytes=0
pruned_count=0

format_bytes() {
  local b="$1"
  if [ "$b" -ge 1073741824 ]; then
    awk "BEGIN {printf \"%.2f GB\", $b/1073741824}"
  elif [ "$b" -ge 1048576 ]; then
    awk "BEGIN {printf \"%.2f MB\", $b/1048576}"
  elif [ "$b" -ge 1024 ]; then
    awk "BEGIN {printf \"%.2f KB\", $b/1024}"
  else
    printf "%d B" "$b"
  fi
}

get_size_bytes() {
  local p="$1"
  if [ -f "$p" ]; then
    /usr/bin/stat -f "%z" "$p" 2>/dev/null || stat -c "%s" "$p" 2>/dev/null || echo 0
  elif [ -d "$p" ]; then
    du -sk "$p" 2>/dev/null | awk '{print $1 * 1024}' || echo 0
  else
    echo 0
  fi
}

build_is_running() {
  "$pgrep_command" -x cargo >/dev/null 2>&1 || "$pgrep_command" -x rustc >/dev/null 2>&1
}

# Trims one target directory. A directory that is not there is skipped with
# `return`, never `exit`: one worktree without a target/ must not end a pass
# over the rest.
prune_one() {
  local target_dir="$1"

  if [ "$if_idle" -eq 1 ] && build_is_running; then
    echo "prune-target: build in progress, skipped"
    [ "$pruned_count" -eq 0 ] || finish
    exit 0
  fi

  if [ ! -d "$target_dir" ]; then
    echo "Target directory does not exist: $target_dir"
    echo "Nothing to prune."
    return 0
  fi

  local profile deps_dir test_binaries newest_binary newest_mtime bin mtime sz
  local dsym dsz dfile inc_dir old_sessions session_dir

  # 1. Prune obsolete test executables and dSYM directories under deps/
  # Find test executables matching `operon-*` (excluding .d, .rmeta, .rlib)
  for profile in debug release; do
    deps_dir="$target_dir/$profile/deps"
    [ -d "$deps_dir" ] || continue

    # List test binaries sorted by modification time (newest first)
    # We keep the newest test binary for each test group and prune older ones.
    # Operon tests typically produce binaries named operon-<hash> or similar.
    test_binaries=$(find "$deps_dir" -maxdepth 1 -type f -perm +111 -name "operon-*" ! -name "*.d" ! -name "*.rmeta" ! -name "*.rlib" 2>/dev/null || true)
    if [ -n "$test_binaries" ]; then
      newest_binary=""
      newest_mtime=0
      while IFS= read -r bin; do
        [ -n "$bin" ] || continue
        mtime=$(/usr/bin/stat -f "%m" "$bin" 2>/dev/null || stat -c "%Y" "$bin" 2>/dev/null || echo 0)
        if [ "$mtime" -gt "$newest_mtime" ]; then
          newest_mtime="$mtime"
          newest_binary="$bin"
        fi
      done <<< "$test_binaries"

      while IFS= read -r bin; do
        [ -n "$bin" ] || continue
        if [ "$bin" != "$newest_binary" ]; then
          sz=$(get_size_bytes "$bin")
          total_bytes=$((total_bytes + sz))
          pruned_count=$((pruned_count + 1))
          if [ "$dry_run" -eq 1 ]; then
            echo "[dry-run] Would prune stale test binary: $bin ($(format_bytes "$sz"))"
          else
            rm -f "$bin"
            echo "Pruned stale test binary: $bin ($(format_bytes "$sz"))"
          fi

          # Associated dSYM directory if present
          dsym="${bin}.dSYM"
          if [ -d "$dsym" ]; then
            dsz=$(get_size_bytes "$dsym")
            total_bytes=$((total_bytes + dsz))
            pruned_count=$((pruned_count + 1))
            if [ "$dry_run" -eq 1 ]; then
              echo "[dry-run] Would prune test dSYM: $dsym ($(format_bytes "$dsz"))"
            else
              rm -rf "$dsym"
              echo "Pruned test dSYM: $dsym ($(format_bytes "$dsz"))"
            fi
          fi

          # Associated .d file if present
          dfile="${bin}.d"
          if [ -f "$dfile" ]; then
            rm -f "$dfile" 2>/dev/null || true
          fi
        fi
      done <<< "$test_binaries"
    fi
  done

  # 2. Prune old incremental compilation directories older than 7 days
  for profile in debug release; do
    inc_dir="$target_dir/$profile/incremental"
    [ -d "$inc_dir" ] || continue

    # Find sessions inside incremental directory older than 7 days
    old_sessions=$(find "$inc_dir" -mindepth 2 -maxdepth 2 -type d -mtime +7 2>/dev/null || true)
    if [ -n "$old_sessions" ]; then
      while IFS= read -r session_dir; do
        [ -n "$session_dir" ] || continue
        sz=$(get_size_bytes "$session_dir")
        total_bytes=$((total_bytes + sz))
        pruned_count=$((pruned_count + 1))
        if [ "$dry_run" -eq 1 ]; then
          echo "[dry-run] Would prune old incremental session: $session_dir ($(format_bytes "$sz"))"
        else
          rm -rf "$session_dir"
          echo "Pruned old incremental session: $session_dir ($(format_bytes "$sz"))"
        fi
      done <<< "$old_sessions"
    fi
  done

  # 3. Superseded units in Cargo's build-dir layout (change 348). Since cargo
  # 1.100 a unit lives in <profile>/build/<package>/<hash>/{fingerprint,out}
  # and <profile>/deps/ is gone, so steps 1-2 found nothing while one worktree's
  # target/ reached 54 GB. A dependency bump, a toolchain update or a feature
  # change gives every affected unit a new hash and never removes the old one.
  # A unit goes when it was last built over 7 days ago AND its package has a
  # unit built more than a day after it: a package nobody rebuilt keeps all of
  # its units, so a stable dependency is never taken from a build that uses it.
  # A unit's build time is the newest file in its fingerprint/, which cargo
  # rewrites on every build of the unit and leaves alone while it is fresh. One
  # find and one stat batch per profile: a stat per file took over a minute.
  local build_dir unit cutoff
  cutoff=$(( $(date +%s) - 7 * 86400 ))
  for profile in debug release; do
    build_dir="$target_dir/$profile/build"
    [ -d "$build_dir" ] || continue
    while IFS= read -r unit; do
      [ -n "$unit" ] || continue
      sz=$(get_size_bytes "$unit")
      total_bytes=$((total_bytes + sz))
      pruned_count=$((pruned_count + 1))
      if [ "$dry_run" -eq 1 ]; then
        echo "[dry-run] Would prune superseded unit: $unit ($(format_bytes "$sz"))"
      else
        rm -rf "$unit"
        echo "Pruned superseded unit: $unit ($(format_bytes "$sz"))"
      fi
    done < <(superseded_units "$build_dir" "$cutoff")
  done
}

# Prints each <build>/<package>/<hash> unit last built before $2 whose package
# has a unit built more than a day after it.
superseded_units() {
  local stat_format=(-f '%m %N') stat_command=/usr/bin/stat
  [ -x "$stat_command" ] || { stat_command=stat; stat_format=(-c '%Y %n'); }
  find "$1" -mindepth 4 -maxdepth 4 -type f -path '*/fingerprint/*' \
      -exec "$stat_command" "${stat_format[@]}" {} + 2>/dev/null |
    awk -v cutoff="$2" '
      {
        mtime = $1 + 0
        unit = substr($0, length($1) + 2)
        sub(/\/fingerprint\/[^\/]*$/, "", unit)
        package = unit
        sub(/\/[^\/]*$/, "", package)
        if (mtime > built[unit]) built[unit] = mtime
        if (mtime > newest[package]) newest[package] = mtime
        owner[unit] = package
      }
      END {
        for (unit in built)
          if (built[unit] < cutoff && built[unit] < newest[owner[unit]] - 86400) print unit
      }'
}

finish() {
  local formatted_total
  formatted_total=$(format_bytes "$total_bytes")
  if [ "$dry_run" -eq 1 ]; then
    echo "Dry-run complete: $pruned_count item(s) would be pruned, reclaiming approximately $formatted_total."
  else
    if [ "$pruned_count" -gt 0 ]; then
      echo "Prune complete: $pruned_count item(s) pruned, reclaimed approximately $formatted_total."
    else
      echo "Target directory is clean. No obsolete artifacts found (0 B reclaimed)."
    fi
  fi
}

echo "prune-target: $(date '+%Y-%m-%d %H:%M:%S')"
for target_dir in "${target_dirs[@]}"; do
  prune_one "$target_dir"
done
finish

# operon: end of scripts/prune-target.sh
