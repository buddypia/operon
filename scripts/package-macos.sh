#!/usr/bin/env bash
set -euo pipefail

# Usage: bash scripts/package-macos.sh [--full] [--dev] [--universal]
# Produces a self-contained .app bundle under dist/.
# --full or OPERON_FULL_PACKAGE=1 also runs cargo test --locked, which otherwise
# runs in CI before the merge into main (change 128).
# --dev produces dist/Operon Dev.app instead: the development install, which
# keeps its own data and its own tmux server and runs beside the stable one
# (change 362).
# --universal builds for Apple silicon and Intel in one binary, for every macOS
# the bundle says it runs on, instead of for this Mac alone. CI builds what a
# release publishes with it (change 400).

full_mode=0
dev_mode=0
universal_mode=0
for arg in "$@"; do
  if [[ "$arg" == "--full" ]]; then
    full_mode=1
  fi
  if [[ "$arg" == "--dev" ]]; then
    dev_mode=1
  fi
  if [[ "$arg" == "--universal" ]]; then
    universal_mode=1
  fi
done
if [[ "${OPERON_FULL_PACKAGE:-0}" == "1" ]]; then
  full_mode=1
fi

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
dist_dir="${OPERON_DIST_DIR:-$repo_root/dist}"
# What tells the two installs apart (change 362). The same binary goes into
# both; it reads which one it is off its own file name, so `dev_executable_name`
# is `DEV_EXECUTABLE_NAME` in src/config.rs and
# `the_development_bundle_is_named_as_the_app_reads_it` holds the two together.
# The name also keeps `pgrep -x Operon` and `tell application "Operon"`, which
# the release and channel scripts quit the stable install with, off this one.
dev_executable_name="OperonDev"
app_name="Operon"
executable_name="Operon"
bundle_identifier="local.operon"
icon_master="$repo_root/assets/operon-icon-1024.png"
if [[ "$dev_mode" -eq 1 ]]; then
  app_name="Operon Dev"
  executable_name="$dev_executable_name"
  bundle_identifier="local.operon.dev"
  icon_master="$repo_root/assets/operon-dev-icon-1024.png"
fi
bundle="$dist_dir/$app_name.app"
binary="$repo_root/target/release/operon"
# The oldest macOS the bundle opens on. README.md names it, and --universal
# compiles for it.
minimum_macos="12.0"
universal_targets=(aarch64-apple-darwin x86_64-apple-darwin)
lock_file="$dist_dir/.operon-package.lockfile"

cd "$repo_root"
mkdir -p "$dist_dir"
# Keep one stable inode and hold its BSD advisory lock for this shell's entire
# lifetime. Unlike PID-directory recovery, the kernel releases this lock on
# crash and cannot admit two simultaneous stale-lock reclaimers.
exec 9>"$lock_file"
if ! /usr/bin/lockf -s -t 0 9; then
  echo "Another Operon packaging operation is already running." >&2
  exit 1
fi
staging_root=""
cleanup() {
  status=$?
  if [[ -n "$staging_root" && -e "$staging_root" ]]; then
    rm -rf "$staging_root"
  fi
  exec 9>&-
  return "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# The installed application is what a person runs, so it passes the gates over
# the tree it is built from — which may hold work no commit has gated (sdlc 096).
# The three are `cargo fmt --check`, `cargo test --locked`, and
# `cargo clippy --locked -- -D warnings`; the suite runs here only with --full. A
# tree on main already passed it in CI (.claude/hooks/gate-merge.sh), and the
# swap into /Applications re-establishes that through
# scripts/check-release-preconditions.sh, which runs the suite locally when the
# tree is not one CI ran. Inside the lock, so two packagers do not both run the
# gates — but with fd 9 closed for each child (`9>&-`): the suite starts
# processes that can outlive it (a tmux server, a background sleep), and one
# that inherited the lock would hold it after this script exits, refusing every
# later packager with nothing running.
cargo fmt --check 9>&-
if [[ "$full_mode" -eq 1 ]]; then
  cargo test --locked 9>&-
fi
cargo clippy --locked -- -D warnings 9>&-
staging_root="$(mktemp -d "$dist_dir/.operon-package.XXXXXX")"
if [[ "$universal_mode" -eq 1 ]]; then
  # Both name their target, so they build in target/<target>/ and the setting
  # below leaves this Mac's own target/release as it is.
  export MACOSX_DEPLOYMENT_TARGET="$minimum_macos"
  # Compiled for an older macOS than its SDK, llama.cpp asks at run time which
  # one it is on, and the function it asks is in clang's own runtime. rustc
  # links without that, so the link names it.
  clang_runtime="$(cc --print-resource-dir)/lib/darwin/libclang_rt.osx.a"
  if [[ ! -f "$clang_runtime" ]]; then
    echo "clang's runtime is not at $clang_runtime" >&2
    exit 1
  fi
  slices=()
  for target in "${universal_targets[@]}"; do
    cargo rustc --release --locked --target "$target" -- -C "link-arg=$clang_runtime" 9>&-
    slices+=("$repo_root/target/$target/release/operon")
  done
  binary="$staging_root/operon"
  lipo -create -output "$binary" "${slices[@]}"
else
  cargo build --release --locked 9>&-
fi
staged_bundle="$staging_root/$app_name.app"
mkdir -p "$staged_bundle/Contents/MacOS" "$staged_bundle/Contents/Resources"
cp "$binary" "$staged_bundle/Contents/MacOS/$executable_name"
# The resources keep one name in both bundles: the app asks its bundle for
# `operon-icon-1024` by that name. The development install's icon is built here
# from its master rather than kept as a second 1.7 MB .icns.
if [[ "$dev_mode" -eq 1 ]]; then
  bash "$repo_root/scripts/make-icns.sh" "$icon_master" "$staged_bundle/Contents/Resources/Operon.icns" 9>&-
else
  cp "$repo_root/assets/Operon.icns" "$staged_bundle/Contents/Resources/Operon.icns"
fi
cp "$icon_master" "$staged_bundle/Contents/Resources/operon-icon-1024.png"
plist="$staged_bundle/Contents/Info.plist"
plutil -create xml1 "$plist"
plutil -insert CFBundleDisplayName -string "$app_name" "$plist"
plutil -insert CFBundleExecutable -string "$executable_name" "$plist"
plutil -insert CFBundleIdentifier -string "$bundle_identifier" "$plist"
plutil -insert CFBundleIconFile -string "Operon" "$plist"
plutil -insert CFBundleName -string "$app_name" "$plist"
plutil -insert CFBundlePackageType -string "APPL" "$plist"
# The version is Cargo.toml's: a second copy here would have said 0.1.0 for ever
# (change 400). scripts/publish-release.sh holds the tag to it.
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$repo_root/Cargo.toml" | head -n 1)"
plutil -insert CFBundleShortVersionString -string "${version:?Cargo.toml has no version line}" "$plist"
plutil -insert CFBundleVersion -string "1" "$plist"
plutil -insert LSMinimumSystemVersion -string "$minimum_macos" "$plist"
plutil -insert NSHighResolutionCapable -bool true "$plist"

# What macOS shows under its own question when something asks for these
# folders in Operon's name. Every process under the tmux server Operon started
# is Operon's to macOS, so the request is usually an agent's command; without a
# reason the dialog read as Operon reaching for the person's files (change 265).
# One reason, spelled here once; `protected_folders_265_bundle_explains_folder_prompts`
# checks that every folder in PROTECTED_HOME_FOLDERS and both volume kinds get it.
folder_access_reason="多くの場合、Operon のターミナルで動いているエージェントやコマンドがこのフォルダを使おうとしています（macOS は Operon が起動したプロセスの操作を Operon の名前で尋ねます）。心当たりがなければ「許可しない」を選んでください。このフォルダにプロジェクトを置いていなければ、Operon の動作には影響しません。"
plutil -insert NSDesktopFolderUsageDescription -string "$folder_access_reason" "$plist"
plutil -insert NSDocumentsFolderUsageDescription -string "$folder_access_reason" "$plist"
plutil -insert NSDownloadsFolderUsageDescription -string "$folder_access_reason" "$plist"
plutil -insert NSRemovableVolumesUsageDescription -string "$folder_access_reason" "$plist"
plutil -insert NSNetworkVolumesUsageDescription -string "$folder_access_reason" "$plist"

# Which commit this bundle was built from, so the installed application can be
# compared against the repository instead of guessed at from a diff.
# `CFBundleShortVersionString` cannot answer that: it moves only with a release,
# and a stamp that does not move cannot say whether one is behind.
#
# This key is spelled HERE and nowhere else. scripts/check-installed-build.sh
# reads the name out of the line below rather than repeating it, and
# `the_installed_build_check_reads_its_stamp_key_out_of_the_packager` fails if
# the two ever drift apart.
source_commit_key="OperonSourceCommit"
# No stamp at all when the commit cannot be determined — an unstamped bundle
# reads as "unknown", while a stamp of the word `unknown` would read as a commit
# from some other repository. The tree may hold uncommitted work on top; the
# stamp says the bundle is at least this commit, which is what staleness asks.
source_commit="$(git -C "$repo_root" rev-parse HEAD 2>/dev/null || true)"
if [ -n "$source_commit" ]; then
  plutil -insert "$source_commit_key" -string "$source_commit" "$plist"
fi

# Ad-hoc signing makes a locally-built bundle launchable on macOS without an
# Apple Developer certificate. Distribution outside this Mac requires proper
# Developer ID signing and notarization.
codesign --force --deep --sign - "$staged_bundle"
plutil -lint "$plist"
codesign --verify --deep --strict "$staged_bundle"

bash "$repo_root/scripts/replace-macos-bundle.sh" \
  "$staged_bundle" \
  "$bundle" \
  "$dist_dir/$app_name.previous.app"

echo "Created: $bundle"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$bundle" 2>/dev/null || true
