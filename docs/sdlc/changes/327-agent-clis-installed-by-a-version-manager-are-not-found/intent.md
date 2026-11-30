# Intent: agent CLIs installed by a version manager are not found

- **Status**: approved
- **Opened**: 2026-12-01

## Problem

The person asked, in their words: 「codexやagyはデフォルトのパスまま使えない？パスを
指定されたらそれを使えば良いけど、特に指定されてなければClaude Codeのように
Claudeのコマンドでパス指定せず利用するのが自然だと思う。エラーになったらお知らせ
する必要はある。」 — can Codex and Antigravity not be used by their plain command
names, the way Claude Code is? A command the person spelled with a full path should
be used as given; otherwise the plain name should work, and a failure should be
reported.

Measured on the person's machine on 2026-12-01: Operon opened from Finder or the
Dock does not see the command search path the person's terminal has. It sees the
system's short default plus four fixed folders. `claude` lives in one of those
four, so it is found. `codex` installed through a version manager (mise) is not:
an older copy left in Homebrew's folder is run instead (0.167.2 where the
terminal runs 0.172.0). `agy` resolves to a copy in `~/.local/bin`, skipping the
wrapper the person's profile puts first on `PATH` (it switches the CLI's sign-in
mode), so Operon's `agy` is not the terminal's. On a machine without such a copy,
`agy`, whose folder only the shell profile adds, is not found at all. (Corrected
on 2026-12-01: the first draft said `agy` was not found on this machine; the
in-app proof showed the copy in `~/.local/bin`.) The same holds for anything installed by nvm,
asdf, volta, pnpm, bun, or a profile-added folder.

When asked how to fix it, the person answered: 「これはOSSだから俺の環境だけでなく
他の環境でも正しく動く必要があるし、業界標準や一般的なやり方で対応する必要がある。」
— Operon is open source, so the fix must work on other people's machines too and
follow the common, industry-standard way.

## Who feels it, and when

Anyone who installs an agent CLI the way its own instructions suggest (npm
through a Node version manager, a vendor installer that edits the shell profile)
and then opens Operon from the Dock. They choose Codex or Antigravity on the
launch screen and are told it is not on PATH, or silently get a stale version,
though the same command works in their terminal.

## Desired outcome

Opened from the Dock or Finder, Operon finds and runs the same `codex`, `agy`,
`claude`, or custom command that the person's own terminal would run by that
name, with no path to configure. A command written as a full path is run as
written. When a CLI still cannot be found, or the terminal's search path cannot
be read, the person is told in a notice.

## Constraints this change inherits

- macOS only; `eframe`/`egui` 0.37 immediate-mode GUI.
- Local-first: no telemetry, no accounts, no cloud calls, no new `unsafe`.
- User-facing text is Japanese; code, comments, and docs are English.
- Every child process goes through `src/exec.rs`, with a timeout.

## Systems likely affected

`src/main.rs` (the PATH setup), `src/tmux.rs` (the environment a session's
agent runs in), `src/app.rs` (a startup notice), `src/i18n_tables.rs`.

## Open questions

None left: the person chose the common approach on 2026-12-01.

## Not in scope

- A per-agent path setting on the settings page. A full path written in a
  custom launch command already works; the person's answer asked for the
  common approach, which needs no setting.
- Importing any variable other than `PATH` from the shell.
