#!/usr/bin/env bash
# Publish the app CI built on main as a GitHub release. Change 400.
#
#   bash scripts/publish-release.sh v0.2.0 [--dry-run]
#
# .github/workflows/release.yml runs it when a tag `v*` is pushed, which is all a
# release takes: a change that raises `version` in Cargo.toml and names it in
# CHANGELOG.md lands on main, then
#
#   git tag v0.2.0 origin/main && git push origin v0.2.0
#
# It builds nothing. ci.yml's `package` job has built this commit's app for Apple
# silicon and Intel, after the suite passed on it, so what people download is
# what CI judged. It refuses, and publishes nothing, unless
#
# - the tag is `v` and the version of Cargo.toml in the tagged commit;
# - CHANGELOG.md there has a section for that version: it becomes the notes;
# - the commit is on origin/main and CI passed on it there;
# - the app says it was built from that commit, as that version.
#
# A run's app is kept 30 days. For an older commit start CI on main by hand and
# tag that one: a tag names what is published, never the other way round.
#
# --dry-run asks all of it and stops before publishing.
#
# Exit 0 published (or would be), 1 refused with the reason, 2 not usable.
set -euo pipefail

workflow=ci.yml
artifact=Operon-macos

tag=""
dry_run=0
for argument in "$@"; do
  case "$argument" in
    --dry-run) dry_run=1 ;;
    v[0-9]*) tag=$argument ;;
    *) tag=""; break ;;
  esac
done
[ -n "$tag" ] || { sed -n '4p' "$0" | sed 's/^# *//' >&2; exit 2; }
refuse() { echo "$tag is not published: $1" >&2; exit 1; }

cd "$(dirname "${BASH_SOURCE[0]}")/.."
commit=$(git rev-parse --verify --quiet "refs/tags/$tag^{commit}") || refuse "there is no such tag here"

version=$(git show "$commit:Cargo.toml" | awk -F'"' '/^version = "/ { print $2; exit }')
[ "$tag" = "v$version" ] || refuse "Cargo.toml of ${commit:0:12} says version $version"
git merge-base --is-ancestor "$commit" refs/remotes/origin/main ||
  refuse "${commit:0:12} is not on origin/main"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git show "$commit:CHANGELOG.md" |
  awk -v heading="## [$version]" 'index($0, "## [") == 1 { ours = index($0, heading) == 1; next } ours' > "$work/notes.md"
grep '[^[:space:]]' "$work/notes.md" >/dev/null || refuse "CHANGELOG.md has nothing under \"## [$version]\""

run=$(gh run list --workflow "$workflow" --branch main --commit "$commit" --status success \
  --limit 1 --json databaseId --jq '.[0].databaseId // empty')
[ -n "$run" ] || refuse "CI has not passed on ${commit:0:12} on main; push the tag again, or rerun this, once it has"
gh run download "$run" --name "$artifact" --dir "$work" ||
  refuse "run $run no longer has its app; start CI on main (gh workflow run $workflow) and tag the commit it builds"

python3 -I - "$work/$artifact.zip" "$commit" "$version" <<'PY' || refuse "the app of run $run is not this commit's"
import plistlib, sys, zipfile
archive, commit, version = sys.argv[1:]
info = plistlib.loads(zipfile.ZipFile(archive).read("Operon.app/Contents/Info.plist"))
built = info.get("OperonSourceCommit"), info.get("CFBundleShortVersionString")
if built != (commit, version):
    sys.exit("it says it is %s of %s" % (built[1], built[0]))
PY

file="Operon-$version-macos-universal.zip"
mv "$work/$artifact.zip" "$work/$file"
if [ "$dry_run" -eq 1 ]; then
  echo "$tag could be published: $file from run $run, with these notes:"
  cat "$work/notes.md"
  exit 0
fi
options=(--verify-tag --title "Operon $version" --notes-file "$work/notes.md")
case "$version" in *-*) options+=(--prerelease) ;; esac
gh release create "$tag" "$work/$file" "${options[@]}"
# operon: end of scripts/publish-release.sh
