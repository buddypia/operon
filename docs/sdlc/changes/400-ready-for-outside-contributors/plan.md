# Plan: 外部の参加者が自分の環境だけでビルド・検査・配布でき、作者の個人環境が入り込まない

## Goal
1. A pull request from a fork gets the CI its template asks for. Until now `ci.yml` ran on pushes to this repository
   only, so an outside contribution had no run at all.
2. No tracked file names a person, their machine or their accounts, and none comes back. Change 105 took one user name
   out by hand; 46 later changes put it back, each with the absolute path of the worktree it was written in. CI, the
   commit gate and `change.py check` now ask.
3. Whoever opens the repository keeps their own language, answer style, Apple team and bundle ID: none is in a shared
   file, and each has a file git does not track.
4. A person can use Operon without a Rust toolchain. A pushed version tag publishes the app CI built for that commit,
   for Apple silicon and Intel; there were no releases, and the bundle said 0.1.0 whatever it held.
5. main does not stay red because GitHub had no runner. The twelve red runs of main looked at had ended that way with
   none of our lines executed; such a run is started again by itself.
6. The documents say what is so: what the hooks do, what CI does with a fork, how a maintainer lands an outside pull
   request and publishes a release, and what the opt-in relay changes about "no server" in the security policy.

## Files that change

| File | Role |
|---|---|
| `.github/workflows/outside-pr.yml`, `.github/workflows/ci.yml` | Call the same jobs for a fork's pull request; run the public check; build the universal app and keep it as an artifact |
| `scripts/check-public.py` | What a tracked file may not name, with this checkout's own private words from its git config |
| `.claude/hooks/gate-commit.sh`, `scripts/change.py`, `docs/sdlc/risk.yaml` | Ask it before the commit, since a push already publishes; the two new scripts join the gate row |
| `scripts/rerun-unstarted.py`, `.github/workflows/rerun-unstarted.yml`, `scripts/wait-ci.sh` | Start again a run that never had a runner, and go on waiting for it |
| `scripts/run-obligations.sh`, `scripts/test-landing-gates.sh` | A record that landed earlier runs its evidence again when the evidence changed, not when its words did |
| `scripts/publish-release.sh`, `.github/workflows/release.yml` | Publish the artifact of the tagged commit, or refuse |
| `scripts/package-macos.sh` | `--universal`, and the version of `Cargo.toml` |
| `Cargo.toml`, `Cargo.lock` | 0.2.0, the first version to be published; no dependency moves |
| `.claude/settings.json` | Without one person's language and output style |
| `ios/Config/App.xcconfig`, `ios/project.yml`, `ios/OperonRemote.xcodeproj/project.pbxproj`, `.gitignore` | Team and bundle ID come from an untracked `ios/Config/Local.xcconfig` |
| `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `docs/MANUAL.md` and their translations, `ios/README.md`, `CHANGELOG.md`, `.github/PULL_REQUEST_TEMPLATE.md` | Say so |
| `docs/sdlc/changes/` | The names go: 46 sweeps find the checkout from their own file, and the other records use a placeholder, as one comment in the knowledge map does |
| `src/tests.rs` | The tests of all of the above |

## Decisions
- An outside pull request runs `ci.yml` itself through `workflow_call`, over a second list of jobs that would fall
  behind. It is `pull_request` and never `pull_request_target`: a stranger's code gets a read-only token and no secret.
  Its landing judgement is advice, because the record it asks for is the maintainer's to write.
- The merge gate stays as it is and asks about CI on a branch of this repository. So a maintainer reads the diff and
  brings it into a branch here; the green run of a fork lands nothing by itself.
- CI ran the evidence of the eleven landed records this change takes a name out of, and it fails on today's code: a sweep
  looks for lines that are gone, one record names a test that is gone. Only their prose, state and log had changed. The
  rule that already spared a record whose state.yaml alone changed now spares these too, or no name could ever be taken
  out of a landed record. This loosens a gate, so the pull request says it. A changed verification.yaml, sweep, or any
  other file in the directory still runs all of its evidence.
- A release takes the app main's CI has built over building it again. What people download is then what was tested, a
  broken package turns main red at the landing and not at the release, and publishing needs no macOS runner.
- The version goes to 0.2.0 here, so that publishing the first release is a tag and nothing else. The tag is pushed only
  when the owner says so.
- No notarization: there is no Developer ID certificate to sign with. The documents say what the first launch asks.
  No checksum file either, since GitHub shows the digest of each asset.
- A run is started again only when every job that did not pass never had a runner, its commit is still the tip of its
  branch, and it was tried fewer than 20 times. A job that ran and failed is evidence.
- Private words live in `.git/config`, because a list of them in a public file is the leak it should prevent.
- What people said in `approvals.log` stays: it is the evidence of an approval. Two more records (315, 345) now differ
  from the digest their approval names, as 49 did after earlier scrubs. A digest is not typed by hand, so they stay so.
- The history of git keeps the old names. Taking them out would rewrite every commit of a public repository.
