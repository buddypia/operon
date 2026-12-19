# Intent: A development install that runs beside the stable app

- **Status**: approved
- **Opened**: 2026-12-18

## Problem

The person asked:
- 「Stableアプリと開発アプリを分けたい。どうしたらいい？」
- 「進めて」 (in reply to the proposal: split bundle ID, name and icon / data directory / tmux server / CLI hooks per install)

`canary` (`dist/Operon.app`) and `stable` (`/Applications/Operon Stable.app`, `/Applications/Operon.app`) are one app in several places. They share the bundle ID `local.operon`, the data directory `~/Library/Application Support/com.local.operon/`, the default tmux server and the instance lock. A build under development therefore cannot be opened without quitting the app the person is working in, and when it is opened it reads and writes the same store, sessions and settings.

## Who feels it, and when

- The person developing Operon inside Operon: trying a build means quitting the app that holds the running agent sessions, and a build with a store bug writes to the only copy of the data.

## Desired outcome

1. A development build opens beside the stable app, both running at once.
2. The development build keeps its own data, its own tmux sessions, and its own identity in the Dock and in macOS (name, icon, bundle ID).
3. The stable install is unchanged: same bundle, same data, same release flow, no migration.
4. The agent CLIs' hook registrations, which are files both installs share, keep working for the stable install whatever the development install does.

## Constraints this change inherits

- Work only in a feature worktree; never commit on `main`.
- `src/sys.rs` and `src/main.rs` (`unsafe-and-path`) are not touched.
- `src/store.rs` (`store`) and `scripts/package-macos.sh` (`bundle-swap`) are paused surfaces: a person approves the plan.
- A hook must never make its CLI fail, and a CLI's settings file belongs to the person: entries that are not Operon's survive untouched.
- All `#[test]` functions live in `src/tests.rs`; README is kept in three languages.

## Systems likely affected

`src/config.rs`, `src/store.rs`, `src/tmux.rs`, `src/tmux/hooks.rs`, `src/tests.rs`, `scripts/package-macos.sh`, `scripts/make-icns.sh`, `scripts/operon-channel.sh`, `assets/operon-dev-icon-1024.png`, `README.md`, `README.ja.md`, `README.ko.md`, `CHANGELOG.md`, `docs/features/local-data/spec.md`, `docs/features/status-detection/spec.md`.
