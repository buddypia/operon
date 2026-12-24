#!/usr/bin/env bash
# Seed a new worktree's cargo target/ from a checkout that has built the same
# dependencies. Change 191.
#
#   bash scripts/seed-target.sh <branch>
#
# `make wt.new` runs this after the worktree exists. Each worktree has its own
# target/, so the first clippy in a new one compiled all of Cargo.lock from
# nothing, llama.cpp's C++ included: 16m29s measured under the load several
# agents put on this machine, past the commit gate's 600-second hook timeout,
# which skips the gate rather than failing it. From a clone of main's
# target/debug the same clippy checked only `operon`: 15s to clone, 64s to check.
#
# `cp -c` is an APFS clone, copy-on-write: no bytes are copied until one side
# writes, and the worktree's target/ is its own from then on, so concurrent
# worktrees never contend for one build lock. Cargo relocates its own metadata,
# but native CMake caches contain absolute build and dependency paths. Keep a
# recovery copy of each cloned cache and let CMake configure the new location.
#
# The source is chosen among all worktrees (change 388). It was main whenever main
# had built anything, and main runs only clippy: the first `cargo test` in a new
# worktree still compiled everything, 12m29s. rank_sources says which one is best.
# A source is only read, and one that cargo is building in is passed over.
#
# Both ends are found from git, not from the working directory: worktree-new.mjs
# puts the worktree at <main checkout>/.worktrees/<branch> wherever `make wt.new`
# was run from.
#
# Messages go to stderr: stdout of `make wt.new` is worktree-new.mjs's JSON.
# Fail-open: anything missing, an existing target, or a failed clone leaves the
# worktree to build cold, as it did before this script.
set -uo pipefail

reset_seeded_cmake_caches() {
  local root_dir="$1"
  local root_real
  root_real=$(cd -- "$root_dir" && pwd -P) || exit 1
  local cache parent backup
  # build/<package>-<hash>/ before cargo 1.100, build/<package>/<hash>/ since.
  for cache in "$root_dir"/target/*/build/*/out/build/CMakeCache.txt \
               "$root_dir"/target/*/build/*/*/out/build/CMakeCache.txt; do
    [ -f "$cache" ] || continue
    # A copied or restored build directory (or the file itself) may be a symlink
    # into another tree. Reset only configuration physically inside this tree.
    if [ -L "$cache" ]; then
      echo "seed-target: 共有ネイティブ構成は変更しません: $cache" >&2
      continue
    fi
    parent=$(cd -- "$(dirname -- "$cache")" && pwd -P) || exit 1
    case "$parent" in
      "$root_real"/target/*/build/*) ;;
      *) echo "seed-target: 共有ネイティブ構成は変更しません: $cache" >&2; continue ;;
    esac
    backup=$(mktemp "${cache}.operon-seeded.XXXXXX") || exit 1
    if ! mv -- "$cache" "$backup"; then
      rm -f -- "$backup"
      exit 1
    fi
  done
}

if [ "${1:-}" = "--reset-only" ]; then
  target_root="${2:-.}"
  [ -d "$target_root" ] || exit 0
  reset_seeded_cmake_caches "$target_root"
  exit 0
fi

branch="${1:-}"
[ -n "$branch" ] || { echo "usage: seed-target.sh <branch>" >&2; exit 2; }
common=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || exit 0
main_root=$(dirname "$common")
worktree="$main_root/.worktrees/$branch"

[ -d "$worktree" ] || exit 0
# One seed a worktree: the lock is on its directory and ends with the processes that hold it.
exec 7<"$worktree" || exit 0
perl -MFcntl=:flock -e 'open(my $lock, "<&=", 7) or exit 1; exit(flock($lock, LOCK_EX | LOCK_NB) ? 0 : 1)' || {
  echo "seed-target: この worktree では別の seed が動いているため、何もしません。" >&2
  exit 0
}
# What a seed that was killed left, which would otherwise count as a target/ for good.
if [ -e "$worktree/target/debug.seeding" ]; then
  rm -rf "$worktree/target/debug.seeding"
  rmdir "$worktree/target" 2>/dev/null
fi
[ -e "$worktree/target" ] && exit 0

# The profile tables target/debug is built with, without blank lines and comments.
debug_profiles() {
  awk '/^\[/ { on = /^\[profile\.(dev|test)[].]/ } on && /^[^#]/' "$1/Cargo.toml" 2>/dev/null
}

# What $1 has built since its Cargo.toml and Cargo.lock last changed: 2 for a
# program (`cargo test`, `cargo build`), 1 for clippy, 3 for both, 0 for nothing,
# then the time of the last one. Cargo compiles operon after everything it depends
# on, so operon's own output says that the rest is there, and that those two files
# are what it was built from.
built_from_cargo_files() {
  find "$1/target/debug/build/operon" -type f \
      \( -path '*/out/operon' -o -path '*/out/operon-????????????????' -o -path '*/out/liboperon-*.rmeta' \) \
      -newer "$1/Cargo.toml" -newer "$1/Cargo.lock" -exec /usr/bin/stat -f '%m %N' {} + 2>/dev/null |
    awk '
      /\.rmeta$/ { check = 1 }
      !/\.rmeta$/ { program = 2 }
      $1 > last { last = $1 }
      END { print program + check, last + 0 }'
}

# Prints `<rank> <built> <time> <checkout>` for every checkout with build output,
# the best source first. rustc and the debug profiles are part of every unit's
# hash, so a checkout where they differ has nothing to give and is left out. An
# equal Cargo.lock comes first (rank 3). Another one is next (rank 2): over the
# last five changes to it 79-97% of the units stayed good, llama.cpp always. Last
# is a checkout whose output does not say what it was built from (rank 1).
rank_sources() {
  local rustc profiles root rank built
  rustc=$(cd "$worktree" && RUSTUP_AUTO_INSTALL=0 rustc -vV 2>/dev/null | awk '{ printf "%s\\n", $0 }')
  profiles=$(debug_profiles "$worktree")
  git -C "$worktree" worktree list --porcelain | sed -n 's/^worktree //p' |
    while IFS= read -r root; do
      [ -d "$root/target/debug/build" ] || [ -d "$root/target/debug/deps" ] || continue
      # Cargo keeps what `rustc -vV` printed, as one JSON string.
      [ ! -f "$root/target/.rustc_info.json" ] ||
        grep -F -- "$rustc" "$root/target/.rustc_info.json" >/dev/null || continue
      [ "$(debug_profiles "$root")" = "$profiles" ] || continue
      built=$(built_from_cargo_files "$root")
      rank=3
      cmp -s "$root/Cargo.lock" "$worktree/Cargo.lock" || rank=2
      [ "${built% *}" -gt 0 ] || rank=1
      printf '%s %s %s\n' "$rank" "$built" "$root"
    done | sort -s -k1,1nr -k2,2nr -k3,3nr
}

# Clones what a new worktree can use of $1/target/debug. Not operon's own units and
# the incremental cache, 49-64% of a source's bytes: the sources here are newer, and
# rustc ignores an incremental cache made in another directory. Fails with 2 when
# cargo is building there, with 3 when the worktree got a target/debug meanwhile,
# and with 1 when the source changed or could not be read.
clone_from() (
  from="$1/target/debug"
  # Cargo holds this lock while it writes. Taking it shared, without waiting, keeps
  # a build that starts meanwhile from changing the source for the seconds this takes.
  if [ -f "$from/.cargo-build-lock" ]; then
    exec 9<"$from/.cargo-build-lock" || exit 1
    perl -MFcntl=:flock -e 'open(my $lock, "<&=", 9) or exit 1; exit(flock($lock, LOCK_SH | LOCK_NB) ? 0 : 1)' || exit 2
  fi
  # The copy gets the name cargo looks for only once it is whole.
  # .seeded-from says when the copy began, and stays to say where the units came from.
  copy="$worktree/target/debug.seeding"
  mkdir -p "$copy/build" && printf '%s\n' "$1" >"$copy/.seeded-from" || exit 1
  units=()
  for unit in "$from"/build/*; do
    [ ! -d "$unit" ] || [ "${unit##*/}" = operon ] || units+=("$unit")
  done
  [ "${#units[@]}" -eq 0 ] || cp -c -R -p "${units[@]}" "$copy/build/" 2>/dev/null || exit 1
  # Where cargo kept the libraries before 1.100.
  [ ! -d "$from/deps" ] || cp -c -R -p "$from/deps" "$copy/" 2>/dev/null || exit 1
  # Something that does not ask for the lock may have deleted files before cp got to them.
  [ -z "$(find "$from" \( -path "$from/build/operon" -o -path "$from/incremental" \) -prune \
    -o -newer "$copy/.seeded-from" -print -quit 2>&1)" ] || exit 1
  # Never into a target/debug made meanwhile: mv would nest the copy in it, rename(2) does not.
  [ ! -e "$worktree/target/debug" ] || exit 3
  reset_seeded_cmake_caches "$worktree"
  perl -e 'exit(rename($ARGV[0], $ARGV[1]) ? 0 : 1)' "$copy" "$worktree/target/debug" || exit 3
)

while read -r rank built _ source; do
  clone_from "$source"
  case $? in
    0)
      echo "seed-target: $source/target/debug の依存ビルドを複製しました。ネイティブ構成は必要に応じて再生成されます。" >&2
      [ "$rank" -ne 2 ] || echo "seed-target: 複製元は Cargo.lock が違うため、違う依存は初回にコンパイルします。" >&2
      [ "$rank" -ne 1 ] || echo "seed-target: 複製元が今の Cargo.lock でビルドされたか確かめられないため、足りない依存は初回にコンパイルします。" >&2
      [ "$built" -ne 1 ] || echo "seed-target: 複製元は clippy の分だけのため、初回の cargo test は依存をコンパイルします。" >&2
      exit 0
      ;;
    2) echo "seed-target: $source は cargo がビルド中のため使いません。" >&2 ;;
    3)
      rm -rf "$worktree/target/debug.seeding"
      echo "seed-target: 複製中に $worktree/target/debug ができたため、複製は捨てました。" >&2
      exit 0
      ;;
    *) echo "seed-target: $source/target/debug は複製中に変わったか、読めませんでした。" >&2 ;;
  esac
  [ ! -e "$worktree/target/debug.seeding" ] || rm -rf "$worktree/target/debug.seeding"
done < <(rank_sources)
rmdir "$worktree/target" 2>/dev/null
echo "seed-target: 複製できる target/debug がないため、初回ビルドは全依存をコンパイルします。" >&2
exit 0
