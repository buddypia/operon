# Threat model for Operon

This file tells a security reviewer or scanner where to look. Report a vulnerability as [SECURITY.md](../SECURITY.md) asks, never in a public issue.

## What this project does and where untrusted input enters

Operon is a local-first macOS cockpit for AI coding agents such as Claude Code, Codex CLI and Antigravity CLI. It launches agent processes, keeps their tmux sessions, reads their transcripts, and can optionally be driven from a paired phone.

Untrusted or semi-trusted input enters through:

1. **Terminal streams**: text, escape sequences and status output from agent processes, shown in terminal panes and read from tmux.
2. **Agent transcripts**: JSON and JSONL files written by other tools and read from disk, including when a conversation is restored into another CLI.
3. **Repository content**: files, diffs and branch names, plus `.operon/setup.sh`, `.operon/run.sh` and `.operon/prompts` in a project that somebody else may have written.
4. **Agent hooks**: events that small scripts, registered in each CLI's own settings, post to a local Unix socket.
5. **Remote access** (off by default): frames from a paired phone, carried by a relay that is not trusted with plaintext. See [REMOTE_PROTOCOL.md](../docs/REMOTE_PROTOCOL.md).

## Components that matter most and least

Most important:

- `src/exec.rs` and `src/agents.rs`: process execution, shell quoting, launch gates and the environment that agents inherit.
- `src/tmux.rs` and `src/tmux/`: tmux command construction, session name checks, and the hook scripts and socket.
- `src/remote/` and `relay/`: pairing, key agreement, replay protection, permission modes, rate limits, and masking of secrets in output sent to a phone.
- `src/transcript.rs` and `src/history.rs`: parsing other tools' files, and writing them during a restore.
- `src/git/setup.rs`: showing and running scripts that come from a repository.
- `src/store.rs`: the session index, its migrations and its file permissions.
- `src/knowledge.rs`: per-project databases distilled from conversations, which may contain secrets.

Out of scope:

- Styling and layout in `src/ui/` and `src/theme.rs`, unless what is drawn misleads a person about what they are approving.
- An attacker who already has a shell as the same macOS user, or physical access to an unlocked Mac.

## How to exercise it

- `cargo test --locked` runs the suite on macOS, and `cargo test --locked <filter>` a part of it. `tmux` must be installed.
- `npm ci --ignore-scripts && npm test` in `relay/` runs the relay's own tests.
- The app links the Objective-C runtime and Metal, so it does not build on Linux. A Linux container can read the source and run the relay tests only.

## Severity

- **Critical**: a command runs outside what the person or the agent's own session started; a file is read or written outside the intended directories; an unpaired client or the relay reads session content or issues commands; an API key or token leaves the Mac.
- **High**: a paired client exceeds its permission mode; shell or tmux command injection; a repository script runs without the approval the app promises; a crafted transcript corrupts another tool's files.
- **Medium**: unbounded memory, CPU or disk use from a large or malformed stream; a secret that masking should have caught appears in remote output.
- **Low**: a clean panic on invalid internal state that crosses no boundary.

## Leave alone

- Renderer or window errors that only occur because no display is available.
- Agent CLIs doing what the person approved in that CLI.
