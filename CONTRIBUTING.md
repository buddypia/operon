English | [日本語](CONTRIBUTING.ja.md) | [한국어](CONTRIBUTING.ko.md)

# Contributing to Operon

Thank you for considering a contribution. Issues, pull requests, and
translations are all welcome. You can write in English, 한국어, or 日本語 —
any of the three is fine everywhere.

## Development setup

- macOS (Apple Silicon or Intel)
- Rust via [rustup](https://rustup.rs/)
- Xcode Command Line Tools and CMake (`xcode-select --install`, `brew install cmake`):
  the on-device embedding library is compiled from source
- `tmux` (needed to launch sessions; some tests exercise tmux-related logic)
- At least one agent CLI (`claude`, `codex`, `agy`, `opencode`, `grok`) if you
  want to exercise launch paths manually

```sh
git clone https://github.com/buddypia/operon.git
cd operon
cargo run --release
```

Only one instance may hold the local session index at a time. Quit any
installed build before running from source, and vice versa.

## Before you open a PR

Run the same checks CI runs:

```sh
cargo fmt --check
cargo clippy --locked -- -D warnings
cargo test --locked
```

Six tests are `#[ignore]`d because they need an authenticated `codex`, `claude`,
or `agy` plus `tmux` on the machine. They are the only end-to-end coverage of
the cross-CLI restore, and CI cannot run them. If your change touches restore or
the shared-session archive, run them locally and say so in the PR:

```sh
cargo test --locked -- --ignored
```

If you changed `relay/` or `ios/`, CI also runs these (Node 22.18 or later; Xcode):

```sh
(cd relay && npm ci --ignore-scripts && npm run typecheck && npm test)
swift test --package-path ios/OperonRemoteKit
```

Please keep `Cargo.lock` changes intentional and separate from unrelated
edits when possible.

This repository is public, so CI also refuses a tracked file that names a person's
home folder, machine, mail address, relay, or Apple team. Ask before you push with
`python3 scripts/check-public.py`. To keep a private word of your own out as well,
run `git config --add operon.privateWord <word>`; it stays in your clone.

## What runs on its own

- **CI on your pull request.** A pull request from a fork runs the same jobs as a
  push here, with a token that only reads. GitHub holds your first run until a
  maintainer allows it. The step *Judge the landing merge* is only advice there: a
  maintainer writes the change record it asks for. A run that failed because GitHub
  had no runner for it is started again by itself.
- **Hooks, if you use Claude Code or Codex.** Opening this folder in Claude Code
  loads `.claude/settings.json`, and Codex loads `.codex/hooks.json`. The hooks need
  `node`, `jq`, and `python3`. They ask for work in a git worktree
  (`make wt.new BR=feature/<task>`) and refuse writes to generated files. In Claude
  Code they also run checks before a commit, and put a review gate in
  `.git/hooks/reference-transaction`. That gate refuses a larger commit without a
  change record (`python3 scripts/change.py new`); delete the file to be rid of it.
- **Nothing else.** With an editor and git alone, none of this runs on your machine.
  Settings that are only yours, such as a language, go in
  `.claude/settings.local.json`, which git ignores.

## Pull request process

1. Create a branch for your change; do not commit to `main`.
2. Make the change, and run the checks in the previous section.
3. Open a PR and fill in the
   [PR template](.github/PULL_REQUEST_TEMPLATE.md): link the pipeline artifacts
   (or say why they were skipped), tick the checklist, and attach screenshots
   for UI changes.
4. Respond to review and make sure all automated checks (`cargo fmt --check`,
   `cargo clippy --locked -- -D warnings`, `cargo test --locked`) pass. A person
   approves the merge.
5. If the change touches user-facing documentation, the three language versions
   are updated together (see Conventions).

## Commit messages

Use a short Conventional-Commits-style subject, as in the existing history:
`type(scope): what changed and why`, for example
`fix(tmux): the suite runs tmux on a server of its own` or
`docs: package-macos.sh builds dist/Operon.app`. Common types are `feat`, `fix`,
`docs`, `chore`, and `test`. If a change skipped the pipeline below, say so in
the commit message.

## How changes are shaped

Larger changes follow the routes in `docs/sdlc/routes.yaml` and verification
methods in `docs/sdlc/verification-methods.yaml`, with artifacts under
`docs/sdlc/changes/`.

Use it when a change adds user-visible behaviour, touches more than one module,
changes a persisted shape, adds a dependency, or alters a policy. Skip it for a
typo, a translation fix, or a one-line correction — and say so in the commit
message.

## Conventions

- **Documentation lives in three languages.** User-facing docs changes should
  update [README.md](README.md), [README.ko.md](README.ko.md), and
  [README.ja.md](README.ja.md) together. Keeping them structurally identical
  makes review easier.
- **Keep the changelog updated.** Notable user-facing changes and release notes
  are recorded in [CHANGELOG.md](CHANGELOG.md).
- **Design tokens have one source of truth.** Colour/theme changes must update
  [`DESIGN.md`](DESIGN.md) alongside the constants and pass the WCAG 2.1 AA
  contrast tests.
- **Durability matters.** Changes to the store schema, migration/rollback,
  cancellation sidecar, tmux stop/retry, or scan/output limits deserve extra
  tests and an explanation of the failure modes they cover.
- **Local-first means local-first.** No telemetry, accounts, or cloud calls.
  New dependencies are scrutinized accordingly.
- **No secrets.** Never commit API keys, tokens, or personal data.

## Licensing of contributions

By submitting a contribution, you agree that it is licensed under the
[MIT License](LICENSE), the same license as the rest of the project.

## For maintainers

**Landing an outside pull request.** Read the whole diff first, above all what CI and
the hooks would run: `.github/`, `.claude/`, `.cli/`, `scripts/`, and any `build.rs`.
Then bring it into a branch here, because the merge gate asks about CI on that branch:

```sh
make wt.new BR=feature/<NNN-name>
# in that worktree
git fetch origin pull/<number>/head
git merge --squash FETCH_HEAD
```

Add the change record, commit with `--author` naming the contributor, and land it as
any other change, with `Closes #<number>` in the pull request.

**Publishing a release.** Land a change that raises `version` in `Cargo.toml` and
`Cargo.lock` and gives that version its section in [CHANGELOG.md](CHANGELOG.md). Once
CI has passed on `main`, push a tag:

```sh
git fetch origin
git tag v<version> origin/main
git push origin v<version>
```

The *Release* workflow publishes the app CI built for that commit, and refuses a tag
that does not match it. `gh workflow run release.yml -f tag=v<version>` asks all of
that without publishing.

## Reporting bugs and vulnerabilities

Bugs go to this repository's **Issues** tab, using the bug report template.
Security vulnerabilities follow [SECURITY.md](SECURITY.md) — please do not open
public issues for them.
