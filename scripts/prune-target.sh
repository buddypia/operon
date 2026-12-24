#!/usr/bin/env bash
# Usage: bash scripts/prune-target.sh [--dry-run] [--all-worktrees] [--if-idle]
#                                     [--target-dir <path>]...
# Prunes obsolete test binaries and stale incremental cache under target/.
#
# Cargo never garbage-collects old binaries with past hash fingerprints, which
# causes target/ to grow to tens or hundreds of gigabytes over frequent test runs.
# This script identifies and purges obsolete build artifacts while keeping the
# latest build artifacts and dependencies intact.
# Dependency units are never removed: nothing on disk says which one no later
# build will use. `cargo clean` frees those of old versions and toolchains.
#
# With no flag it trims one directory (--target-dir, else CARGO_TARGET_DIR, else
# <repo>/target). --all-worktrees trims the target/ of every worktree
# `git worktree list` reports; `make wt.new` runs that, and so does the weekly
# launchd agent from scripts/install-prune-schedule.sh. --if-idle stops without
# deleting anything further once a cargo or rustc process is seen. Change 220.
#
# With any flags, a profile that cargo is building is left alone, and nothing
# outside the target directories given is deleted. Change 388.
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

# Deletes the paths in $2, one a line, and reports each as $1 with its size. One du
# and one rm for all of them: a cargo that wants the profile waits meanwhile, and in
# an AI CLI's shell rm is a wrapper script that takes seconds to start (change 388).
prune_listed() {
  local sizes kilobytes path verb="[dry-run] Would prune"
  [ -n "$2" ] || return 0
  sizes=$(printf '%s\n' "$2" | tr '\n' '\0' | xargs -0 du -sk || true)
  if [ "$dry_run" -eq 0 ]; then
    printf '%s\n' "$2" | tr '\n' '\0' | xargs -0 rm -rf
    verb="Pruned"
  fi
  while IFS=$'\t' read -r kilobytes path; do
    total_bytes=$((total_bytes + kilobytes * 1024))
    pruned_count=$((pruned_count + 1))
    echo "$verb $1: $path ($(format_bytes $((kilobytes * 1024))))"
  done <<< "$sizes"
}

# Whether $1/$2 is a directory inside $1, and not a link that leads out of it.
is_inside() {
  [ -d "$1/$2" ] && [ "$(cd "$1/$2" && pwd -P)" = "$(cd "$1" && pwd -P)/$2" ]
}

# cargo holds <profile>/.cargo-build-lock for as long as it writes to that profile.
# This takes the same lock, on descriptor $2, and never waits for it: a profile in
# use is skipped, and a build that starts meanwhile waits until the pass is over.
# Once it has the lock it holds it shared, so that a seed-target.sh that starts
# meanwhile need not take a poorer source: that script notices when something it
# copies is deleted.
lock_profile() {
  local lock="$1/.cargo-build-lock"
  [ -f "$lock" ] || return 0
  if [ "$2" -eq 8 ]; then exec 8<"$lock"; else exec 9<"$lock"; fi || return 1
  perl -MFcntl=:flock -e 'open(my $lock, "<&=", shift) or exit 1; exit(flock($lock, LOCK_EX | LOCK_NB) && flock($lock, LOCK_SH) ? 0 : 1)' "$2"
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
  local dsym dsz dfile inc_dir

  # The profiles this pass may change. A dry run changes nothing and takes no lock.
  local profiles=() descriptor=8
  for profile in debug release; do
    if [ ! -d "$target_dir/$profile" ]; then
      :
    elif ! is_inside "$target_dir" "$profile"; then
      echo "prune-target: $target_dir/$profile leads out of the target directory, skipped"
    elif [ "$dry_run" -eq 0 ] && ! lock_profile "$target_dir/$profile" "$descriptor"; then
      echo "prune-target: $target_dir/$profile is in use, skipped"
    else
      profiles+=("$profile")
    fi
    descriptor=9
  done
  [ "${#profiles[@]}" -gt 0 ] || return 0

  # 1. Prune obsolete test executables and dSYM directories under deps/
  # Find test executables matching `operon-*` (excluding .d, .rmeta, .rlib)
  for profile in "${profiles[@]}"; do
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
            [ "$dry_run" -eq 1 ] || rm -f "$dfile" 2>/dev/null || true
          fi
        fi
      done <<< "$test_binaries"
    fi
  done

  # 2. Prune old incremental compilation directories older than 7 days
  for profile in "${profiles[@]}"; do
    inc_dir="$target_dir/$profile/incremental"
    [ -d "$inc_dir" ] || continue

    # Find sessions inside incremental directory older than 7 days
    prune_listed "old incremental session" \
      "$(find "$inc_dir" -mindepth 2 -maxdepth 2 -type d -mtime +7 2>/dev/null)"
  done

  # 3. Object files of replaced builds (change 388). On macOS a debug build's
  # line tables stay in the object files beside the program, and since rustc 1.88
  # their names carry an id of the run that wrote them. Rebuilding the crate so
  # leaves the previous 256 behind every time (rust-lang/rust#161824):
  # 3,584 files beside one test program.
  local out stale count
  for profile in "${profiles[@]}"; do
    is_inside "$target_dir" "$profile/build/operon" || continue
    while IFS= read -r out; do
      stale=$(stale_objects "$out" || true)
      [ -n "$stale" ] || continue
      sz=$(printf '%s\n' "$stale" | sed -n 1p)
      stale=$(printf '%s\n' "$stale" | sed 1d)
      count=$(printf '%s\n' "$stale" | wc -l | tr -d ' ')
      total_bytes=$((total_bytes + sz))
      pruned_count=$((pruned_count + count))
      if [ "$dry_run" -eq 1 ]; then
        echo "[dry-run] Would prune $count object file(s) of replaced builds: $out ($(format_bytes "$sz"))"
      else
        printf '%s\n' "$stale" | tr '\n' '\0' | xargs -0 rm -f
        echo "Pruned $count object file(s) of replaced builds: $out ($(format_bytes "$sz"))"
      fi
    done < <(find "$target_dir/$profile/build/operon" -mindepth 2 -maxdepth 2 -type d -name out)
  done
  exec 8<&- 9<&-
}

# Prints the object files in $1 that belong to no run the program there was linked
# from: first the bytes their removal frees, then one path a line. The program's
# own map (the OSO entries) names the files a backtrace reads. Prints nothing when
# there is one run only, or when the map names none of the files that are there.
# An object that did not change is a hard link to the last run's, and to rustc's
# incremental cache, so its bytes count only once every link to them goes.
stale_objects() {
  local objects
  objects=$(find "$1" -maxdepth 1 -type f -name 'operon*.rcgu.o' -exec /usr/bin/stat -f '%i %l %z %N' {} +)
  [ -n "$objects" ] || return 0
  [ "$(printf '%s\n' "$objects" | awk -F. '{ print $(NF - 2) }' | sort -u | wc -l)" -gt 1 ] || return 0
  {
    find "$1" -maxdepth 1 -type f -perm +111 ! -name '*.*' -exec nm -pa {} \; 2>/dev/null | grep -F ' OSO '
    printf '%s\n' "$objects" | sed 's/^/object /'
  } | awk -F. '
    !/\.rcgu\.o$/ { next }
    { run = $(NF - 2); split($0, field, " ") }
    field[1] != "object" { linked[run] = 1; next }
    run in linked { named = 1; next }
    {
      stale[++count] = substr($0, length(field[1] field[2] field[3] field[4]) + 5)
      gone[field[2]]++; links[field[2]] = field[3]; bytes[field[2]] = field[4]
    }
    END {
      if (!named || !count) exit
      for (inode in gone) if (gone[inode] == links[inode]) freed += bytes[inode]
      printf "%.0f\n", freed
      for (i = 1; i <= count; i++) print stale[i]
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
