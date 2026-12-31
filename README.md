# Operon

**Run every AI coding agent on your Mac from one window, and always know which one needs you.**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform: macOS](https://img.shields.io/badge/platform-macOS-black.svg)](#requirements)
[![Language: Rust](https://img.shields.io/badge/language-Rust-orange.svg)](https://www.rust-lang.org/)

English · [한국어](README.ko.md) · [日本語](README.ja.md) · Manual: [EN](docs/MANUAL.md) · [KO](docs/MANUAL.ko.md) · [JA](docs/MANUAL.ja.md)

---

Operon is a native macOS app, written in Rust, for running and supervising
Claude Code, Codex CLI, Antigravity CLI, OpenCode, Grok Build, or any custom
agent across all of your projects. Each agent runs in its own `tmux` session, so
the work outlives the app and stays attachable from any terminal.

Operon has no telemetry, no account, and no cloud service. The Mac app and the
mobile web app speak English, Japanese, and Korean. The iPhone and iPad app is in
Japanese only.

![Operon home: sessions waiting on you, running, and idle across every project](docs/images/01-home.png)

## Why Operon

- **You see who is waiting.** Operon tells a working agent from one stopped on a
  question, counts the waiting ones in the toolbar and on the Dock icon, and
  opens the longest-waiting one with `⌘J`.
- **Work survives.** Quit Operon and the agents keep running. After a crash or a
  Mac restart, each open tab comes back with its saved conversation.
- **Agents work in parallel without colliding.** Give one request to two or more
  of Claude Code, Codex, Antigravity, OpenCode, and Grok Build, each in its own git
  worktree and branch, then compare the results and merge the one you want.
- **You review before anything ships.** Stage or discard single hunks, leave notes
  on lines and send them back in one message, then commit, push, and open the
  pull request. Operon has no force push.
- **A conversation can change CLI.** Hand off from Claude Code to Codex, or to
  any other built-in agent, without running a model to build the summary.
- **Your iPhone is a remote.** Answer prompts and type into live terminals over
  an end-to-end encrypted relay that you host yourself. It is off by default.
- **You see what is left.** The toolbar shows the remaining plan quota of each
  account, read from local files with no network request.

## Screenshots

The screenshots show the Japanese interface; switch the language in Settings.
The projects, sessions, agent output, and usage figures in them are a demo.

| | |
| --- | --- |
| ![A Claude Code session waiting on a permission prompt, with the session column and the side panel](docs/images/02-needs-you.png) | ![Two agents of one project side by side in split tab groups](docs/images/07-split.png) |
| **Needs you** — a waiting permission prompt is detected and the session is counted under Needs you. | **Side by side** — drag a tab to an edge to watch up to four panes at once. |
| ![Uncommitted diff with word-level highlights and per-hunk stage and discard](docs/images/04-diff.png) | ![The new-session sheet: agent, parallel run, account, model, request, and where to work](docs/images/06-new-session.png) |
| **Diff review** — every hunk can be staged or discarded on its own. | **New session** (`⌘N`) — agent, account, model, and a request built from templates, GitHub issues, or `@` context. |
| ![A Claude Code session in its own git worktree: the live terminal beside the file tree](docs/images/03-session-claude.png) | ![Search & actions palette with the main actions and their keys](docs/images/05-palette.png) |
| **Live session** — the real tmux terminal, with files, conversation, and changes beside it. | **Search & actions** (`⌘K`) — actions, sessions, projects, files, and symbols. |

## Requirements

| Requirement | Notes |
| --- | --- |
| macOS 12 or later | Apple Silicon or Intel |
| Rust toolchain | Only to build from source: install with [rustup](https://rustup.rs/) |
| CMake and Xcode Command Line Tools | Only to build from source: `brew install cmake` and `xcode-select --install` |
| tmux | Required to launch sessions: `brew install tmux` |
| At least one agent CLI | `claude`, `codex`, `agy`, `opencode`, or `grok` on `PATH`, or any custom command |
| gh (optional) | For pull requests and issues |

## Getting started

Download `Operon-<version>-macos-universal.zip` from [Releases](https://github.com/buddypia/operon/releases),
unzip it, and move `Operon.app` to `/Applications`. The app is not notarized by Apple
yet, so macOS stops the first launch: open **System Settings → Privacy & Security** and
press **Open Anyway**.

Or run it from source:

```sh
git clone https://github.com/buddypia/operon.git
cd operon
cargo run --release
```

The first-run screen shows whether tmux and your agent CLIs are ready and links
to setup help when something is missing. Add a project folder with `⌘O`, then
start a session with `⌘N`. Quit any installed build before running from source,
and vice versa: only one copy may use the session index.

To build `dist/Operon.app` instead, run `bash scripts/package-macos.sh`
([details](#build-and-release-channels)).

## Supported agents

| Agent | Command | Status from | Hand off from | Hand off to | Remaining quota | Accounts |
| --- | --- | --- | :---: | :---: | :---: | --- |
| Claude Code | `claude` | Hooks | ✓ | ✓ | ✓ | Plan, API |
| Codex CLI | `codex` | Hooks | ✓ | ✓ | ✓ | Plan, API |
| Antigravity CLI | `agy` | Hooks | ✓ | ✓ | ✓ | API |
| Grok Build | `grok` | Hooks | — | ✓ | — | Plan, API |
| OpenCode | `opencode` | Plugin | — | ✓ | — | Plan, API |
| Custom | any command | Screen | — | — | — | — |

Hooks are small entries that Operon adds to a CLI's own settings when you turn
them on; OpenCode gets a small plugin that does the same. They report working,
waiting, and finished directly; turning the switch off removes exactly what was
added. Without them, Operon reads the terminal screen.

## Features

This is the short version. The [user manual](docs/MANUAL.md) covers daily use.

### Sessions and supervision

- **One column for everything.** Projects, project groups, and their live
  sessions, arranged by drag and drop. A status tile counts the sessions that
  need you; in **History** they are pinned above the projects, longest wait
  first, with a one-line reply field.
- **Filters.** Three toggles in the session column's header — **要対応**, **実行中**, **アイドル** —
  (**Needs you**, **Running**, and **Idle** in English) show live counts, and a
  segment below them narrows by CLI.
- **Native terminal.** Mouse selection, `⌘C`, `⌘F` search through the scrollback,
  links that open with `⌘`-click, and file paths: click one for a menu of what to
  do with it, or `⌘`-click to open it in the editor at the right line.
- **Launch exactly what you mean.** Pick the model, permission mode, reasoning
  effort, and switches from each CLI's own list. Options that skip permission
  checks need your explicit agreement before launch.
- **Queue and broadcast.** Start a session after another finishes, or send one line
  to the idle agents you tick.
- **Automatic restore.** A session that crashes in an open tab restarts by itself.
  If it keeps crashing, Operon waits 15, 30, 60, 120, and 240 seconds between
  attempts, then stops and tells you.
- **Runtime meter.** Context use, prompt-cache hits, and estimated API cost for
  Claude Code and Codex sessions, plus a 7-day comparison on the home page.
- **Several accounts per CLI.** Keep work and personal logins apart, and bind an
  account to a project or a group. API keys stay in the macOS Keychain or an
  environment variable.
- **Your keys.** Shortcuts live in `keybindings.json`, and `⌘K` lists the main
  actions with their current keys.

### Git, review, and worktrees

- **Readable diffs.** Word-level highlights, side-by-side or inline view, a revision
  picker, and per-line commit annotations.
- **Notes to the agent.** Write on a diff line; one action sends every note in the
  project to the running agent with file and line. Nothing is sent while that
  agent is in the middle of a turn.
- **Commit what you ticked.** Choose files, write the message or have a local CLI
  draft it, then push. Push refuses when the remote has moved on.
- **Worktrees end to end.** Create one from the mainline, prepare it with
  `.operon/setup.sh`, run it with `.operon/run.sh`, and land it with
  `git merge --no-ff`. A conflict rolls the merge back.
- **Checkpoints.** With status hooks on, every request in a worktree session
  snapshots the files first, and you can roll back to one of the latest five.
- **GitHub through `gh`.** Create a pull request, see review and CI status, and
  start a session from an issue.
- **Dev servers by folder.** Each session shows the ports its own folder listens on,
  which session started each server, and a stop button.
- **Built-in editor.** Syntax highlighting, rendered Markdown, and a refusal to
  overwrite a file that an agent changed after you opened it.

### Handoff between CLIs

- Hand a Claude Code, Codex, or Antigravity conversation to any built-in agent, or
  fork it within the same CLI. The original conversation is not changed.
- The bundle holds the first request, recent turns, and the last 3 tool results,
  each shortened to at most 1,000 characters with errors kept. It is built by
  rule, so no model runs and no tokens are spent.
- Resume past conversations in their original CLI, and search local Claude and
  Codex history in full text.

### Project knowledge (opt-in)

- Turns a project's conversations into short notes on decisions, causes and fixes,
  procedures, cautions, and facts, each linked to its source and marked verified
  or unconfirmed.
- Search by meaning runs on your Mac's GPU with
  [EmbeddingGemma 2](https://huggingface.co/google/embeddinggemma-2) (one 310 MB
  download). At most 30 summary calls a day go to a CLI you already use.
- With status hooks on, new Claude Code and Codex sessions receive the titles of
  up to 10 relevant notes. Agents can search the rest with
  `"$OPERON_EXECUTABLE" knowledge search "query" --json`.

### iPhone and mobile remote (opt-in)

- **Two clients.** A native [iPhone app](ios/README.md) (iOS 17 or later, built with
  Xcode) and a mobile web app served by your relay.
- **What you can do.** In both clients, see sessions in the Mac's tab order, answer
  prompts and send instructions, watch the terminal live, and preview files of the
  session folder. With full control you can also type into the terminal. The
  iPhone app also shows groups and projects, sends slash commands with one tap,
  draws the terminal in color, and with full control starts, stops and archives
  sessions and restarts failed or lost ones.
- **On iPhone and iPad**, recognize projects and groups by the icons and colors
  you chose on your Mac. Filter by status and CLI, then tap a tab to switch
  sessions. On a wide iPad, keep the list next to your conversation.
- **How it is protected.** Your Mac only makes an outbound connection on port 443.
  Traffic is end-to-end encrypted with P-256 and AES-256-GCM, and pairing uses a
  single-use QR code that expires after 300 seconds. By default, API keys and
  tokens that match known patterns are masked before they leave the Mac
  ([protocol](docs/REMOTE_PROTOCOL.md)).
- **How you stay in control.** Three permission levels (read-only, chat and approve,
  full control), **Revoke** for each device, and **Disconnect all now**, which
  closes every connection and turns remote access off.
- **Your own relay.** Deploy it to Cloudflare Workers with
  `cd relay && npm install && npx cf login && npm run deploy`
  ([relay guide](relay/README.md)).

### Agents that direct agents

An agent in an Operon session can list, read, message, and wait for the other
sessions of the same project:

```sh
"$OPERON_EXECUTABLE" agents list
"$OPERON_EXECUTABLE" agents send <ID> "Run the tests and report failures"
"$OPERON_EXECUTABLE" agents wait <ID>
```

A message reaches only an agent that has finished its turn or has not started
yet. These limits are guardrails, not a security boundary: an agent allowed to run
`agents send` can prompt the others with their permissions
([manual](docs/MANUAL.md#agents-that-direct-agents)).

### Safety and limits

- One Operon process owns the session index at a time. Updates are atomic, and an
  index written by a newer version is left untouched.
- Closing a tab leaves its agent running. Removing a session or a project never
  deletes your files.
- By default, Operon stops sessions that have been unused for 24 hours and
  removes the records of sessions that ended more than 7 days ago. Sessions that
  are pinned, working, unread, running a server, in need of you, or waited for by
  a queued session are not stopped, nor are open agent sessions that cannot be
  resumed; conversation history, worktrees, and files are not touched (**Settings → Data and recovery →
  Automatic session cleanup**).
- Large inputs are capped, and the app says so: the folder picker reads at most
  5,000 directory entries of one folder, files over 128 KiB open read-only up to
  8 MiB, and long diffs are marked as truncated.
- Three themes, including high contrast. Automated tests hold text contrast to WCAG
  2.1 AA ([`DESIGN.md`](DESIGN.md)).

## Build and release channels

```sh
bash scripts/package-macos.sh
```

This builds `dist/Operon.app` for your Mac's architecture, verifies it, and swaps it
in atomically, keeping the last good build for rollback. With `--universal` it runs on
both Apple Silicon and Intel; CI builds the downloads that way at every landing
([publishing a release](CONTRIBUTING.md#for-maintainers)). The bundle is ad-hoc signed.
Opening without a warning on other Macs needs an Apple Developer ID certificate and
notarization.

### Switch between canary and stable

Test new changes in `dist/Operon.app` while your daily build stays at
`/Applications/Operon Stable.app`:

```sh
bash scripts/operon-channel.sh status            # show HEAD, the running process, and both builds
bash scripts/operon-channel.sh canary --build    # package dist/Operon.app and switch to it
bash scripts/operon-channel.sh stable            # switch back to the stable build
bash scripts/operon-channel.sh stable --promote  # make the verified canary the new stable build
bash scripts/operon-channel.sh stable --rollback # restore the previous stable build
```

Sessions run in `tmux`, so they keep running while you switch.

### Run a development build beside the stable app

Canary and stable share one bundle ID, one data folder, and one `tmux` server, so
only one runs at a time. The development build is a separate app that stays open
beside them:

| | Stable | Development |
| --- | --- | --- |
| Bundle | `Operon.app` (`local.operon`) | `Operon Dev.app` (`local.operon.dev`) |
| Data | `~/Library/Application Support/com.local.operon/` | `~/Library/Application Support/com.local.operon-dev/` |
| `tmux` server | the default one | `tmux -L operon-dev` |

```sh
bash scripts/operon-channel.sh dev --build   # package dist/Operon Dev.app and open it
bash scripts/package-macos.sh --dev          # build the development bundle only
OPERON_CHANNEL=dev cargo run                 # unbundled, against the development data
```

It starts empty, with its own projects, sessions, settings, and pairing. While a
stable install with hooks turned on exists, the development build leaves the shared
hook settings alone; its own sessions still report to it.

## Privacy

- **Operon itself** sends no telemetry and needs no account. Its data stays in
  `~/Library/Application Support/com.local.operon/`.
- **Agents are separate tools** and may send project content to their provider.
  Review each agent's permission and sandbox mode before launch.
- **Handoff archives** hold original transcripts, which can include sensitive
  prompts, tool output, and code. Only your macOS account can read them, and each
  is deleted seven days after its last use.
- **Project knowledge** is stored in Operon's data folder; automatic collection
  never writes to the repository. Only entries you review and apply are written
  to `AGENTS.md` (optionally linked from `CLAUDE.md` via `@AGENTS.md`) or
  `.operon/prompts/<slug>.md`. The model is downloaded once from huggingface.co.
  Exchanges chosen for a summary go to the provider of the CLI that writes it.
- **Remote access** connects only to the relay URL you set. The relay sees
  ciphertext and routing hashes, not your content.

## Documentation

| Document | What it covers |
| --- | --- |
| [User manual](docs/MANUAL.md) | Daily use, shortcuts, settings, data locations, troubleshooting |
| [iPhone app](ios/README.md) | Features and installation with Xcode (Japanese) |
| [Relay](relay/README.md) | Deploying and operating your own relay |
| [Remote protocol](docs/REMOTE_PROTOCOL.md) | The encryption and message format |
| [Changelog](CHANGELOG.md) | What changed |

## Contributing

Issues, pull requests, and translations are welcome. See
[CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).
Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).
Please keep [README.md](README.md), [README.ko.md](README.ko.md), and
[README.ja.md](README.ja.md) in sync.

## License

Released under the [MIT License](LICENSE).

Bundled third-party assets keep their own licenses; see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). The agent icons in
`assets/agent-icons/` are trademarks of their owners and are **not** covered by the
MIT License. [Phosphor Icons](https://phosphoricons.com) is under the
[MIT License](assets/fonts/LICENSE-PHOSPHOR.txt), and
[Sarasa Gothic](https://github.com/be5invis/Sarasa-Gothic) is under the
[SIL Open Font License 1.1](assets/fonts/LICENSE-SARASA.txt).
[Symbols Nerd Font](https://github.com/ryanoasis/nerd-fonts) is under the
[licenses listed with it](assets/fonts/LICENSE-NERD-FONTS.txt).
