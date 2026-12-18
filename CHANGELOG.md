# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- The iPhone remote app walks the workspace like Operon and types into the terminal correctly (change 358): group → project → session in the Mac column's order; in Full Control, create a group, add a project folder, and start a terminal or any agent CLI from the phone. The terminal follows new output in colour, survives reconnects, takes keys as they are typed (software or hardware keyboard) with a Ctrl/Alt/Esc/Tab/arrow key bar, and the host now turns cursor keys and Ctrl/Alt chords into real keys instead of Escape plus text.
- Project groups in the session column (change 353): 「グループを作成」 from the column's **+**, rename and delete from a group's menu, fold a group, and drag a project into a group, out of it, or among its members, or drag a group among the column's items. Groups are kept in `session-order.json`; an older file reads with none.
- Opt-in end-to-end encrypted mobile remote access and self-hostable Cloudflare Workers relay (change 350): outbound-only `wss://...:443` host bridge (`src/remote/`), 3-flight mutual P-256 ECDH + ECDSA + HKDF-SHA256 + AES-256-GCM E2EE handshake, 3 permission tiers (`ReadOnly`, `ChatAndApprove`, `FullControl`), 300s single-use `#pair=` QR pairing, Kill Switch, per-device revocation, redacted JSONL audit trail, Settings → リモート接続 UI & topbar pill, zero-knowledge SQLite-backed Durable Object relay + strict-CSP mobile PWA with zero-payload VAPID wakeup (`relay/` via `cf` CLI), and open protocol specification with deterministic cross-language vectors (`docs/REMOTE_PROTOCOL.md`).
- OpenCode (`opencode`) and Grok Build (`grok`) as built-in agents (change 356): official icons and palette tokens, sidebar filter slots, Arena runs, and handoff destinations. Grok Build launches with `--model`, `--effort`, `--permission-mode` or `--always-approve`, gets its conversation ID up front (`--session-id`), resumes with `--resume`, and reports its state through lifecycle hooks in `~/.grok/hooks/operon-status.json`. OpenCode takes its first request through `--prompt`, gets an ID in its own `ses_` shape (`-s`), resumes with `--session` once its database holds the conversation, and is read off the screen. Neither is a handoff source or appears in the runtime meter, because neither keeps a local transcript file.
- A zero-network per-session runtime meter (context fullness %, prompt cache hit %, estimated API cost) and a 7-day cross-agent efficiency card on Home comparing Codex CLI and Claude Code (change 333).

### Removed
- Freehand (`freehand`), added in change 333 and never released, is no longer a built-in agent (change 356).
- Knowledge: per-project notes distilled from conversations with Claude Code, Codex, and Antigravity, ranked on-device with EmbeddingGemma 2 (at most 30 summary calls a day), shown as a list or a map, marked verified or unconfirmed, replaced when a later conversation proves one wrong, briefed to Claude Code and Codex at session start, and searchable with `Operon knowledge search`.
- Cross-CLI Handoff bundle: a conversation moves to another CLI (or forks within the same one) as a compact bundle of the first request, recent turns, and the last 3 tool results, with a model and reasoning effort per destination; an unchanged conversation reuses its snapshot, and unused archives are deleted after seven days.
- Ports in the session header are split by folder (this working folder, elsewhere in the project), and a server can be stopped from its row after a confirmation.
- Agent IDE actions: land a worktree into main, `.operon/run.sh`, create a pull request and fetch a GitHub issue through `gh`, checkpoints with rollback, external editors, per-hunk stage and discard, `@` context in the request, parallel runs across worktrees, send code or the latest terminal error to an agent, `⌘K` file and symbol search, and prompt templates.
- Session sidebar filters: status tiles with live counts and a CLI segment.
- Session tabs show their state; the new-terminal **+** follows the last tab; `⌘W` closes a tab and `⌃Tab` / `⌃⇧Tab` move between tabs.
- Session names are numbered and can be renamed from the sidebar or a tab.
- Text files between 128 KiB and 8 MiB open read-only in a virtualised, highlighted viewer.
- Standardized open-source repository documentation and metadata (`CHANGELOG.md`).
- Extended `.gitignore` to cover macOS metadata (`._*`, `.Spotlight-V100`, `.Trashes`), editor configurations (`.idea/`, `.vscode/`, `*.swp`), and Rust tooling artifacts (`*.rs.bk`, `*.profraw`, `*.profdata`).

### Changed
- The mouse wheel over a full-screen CLI (Claude Code, or any program on the alternate screen) scrolls that CLI's own history, as in a native terminal (change 355): the wheel goes to it as mouse reports in the encoding it asked for, or as ↑/↓, instead of moving Operon's view of a screen that had no history to show. Shells and other normal-screen output still scroll in the pane as before.
- The two-second session poll asks tmux once for every session's liveness (change 344): one `tmux list-panes -a` replaces one or two `list-panes` per session, so twenty idle agents start about twenty fewer processes a tick. Each agent's screen is still captured for its preview. A session is now matched by its exact name, where `-t` could fall back to a window of that name or a longer session name.
- Session column top label is now a quiet 「セッション一覧」 (12.5px muted), project names use the 15px section scale, and pinned sessions place `ICON_PIN` to the left of the agent mark in both the sidebar gutter (keeping marks aligned) and central workspace tabs.
- Page titles are larger (24px) with room under the toolbar; the session column's 「プロジェクト」 heading reads above the project names; session rows are 28px tall and indented under their project's name.
- The session page's left column is a list of projects: each starts folded to its name and counts and opens from the mark beside its name, folded projects sit closer together, and a filter lists matching sessions either way.
- Restore project selection controls around central tabs, keep live sessions out of archived-history flooding, and preserve each project's open files, focused tab and split layout when switching.
- Sessions and files share central workspace tabs with draggable horizontal and vertical groups; the session sidebar lists projects. Internal file opens keep the session page, and closing a session tab leaves its agent running.
- The project **Changes** tab splits into a file list and a diff pane.
- The idle session group reads 手すき, so it no longer reads as waiting on you.
- Dark chrome is unified with restrained orange accents; the command palette sits near the top of the window.
- README screenshots retaken from a demo workspace, and the README and user manual (English, 日本語, 한국어) brought up to date, including new Handoff and Knowledge chapters in the manual.
- Cleaned up redundant `.tmp/` entry in `.gitignore`.

### Fixed
- The new-session sheet's agent row offers OpenCode and Grok Build, as a tab strip's **+** menu already did: the sheet kept its own three-CLI list and now draws the same `WORKSPACE_LAUNCH_CHOICES`, in the same order (Terminal, Claude Code, Codex CLI, Antigravity, OpenCode, Grok Build).
- Wide characters (Hangul, CJK, emoji) rendered over a colored background in the live PTY terminal pane no longer insert extra spaces after each glyph or drift from the cursor/IME caret (`paint_terminal_grid` keeps `WIDE_CHAR_SPACER` cells for background quads only and advances text columns from `Flags::WIDE_CHAR`).
- Hyperlinks (OSC 8) in the terminal pane, such as the source links Claude Code prints, show only their label instead of `]8;id=…;https://…\` beside it, and clicking the label opens the link's own URL; only `http`/`https` targets are opened.
- CI and weekly scan no longer stall waiting for macOS arm64 runners (change 349): removed the duplicate `pull_request` trigger from `ci.yml`, moved non-build checks (`fmt`, hook checks, bands, and `check-landing.sh`) and the weekly `audit` job to `ubuntu-latest`, consolidated macOS `clippy`, `cargo test`, and branch-only `run-obligations.sh` into a single `test` job with `package` serialized after it on `main` (at most one concurrent `macos-latest` runner per workflow run), and upgraded `actions/checkout` from `v4` to `v6` for Node.js 24.
- A worktree's build output no longer piles up (change 348): since cargo 1.100 put each unit under `target/<profile>/build/<package>/<hash>/`, `scripts/prune-target.sh` and `scripts/seed-target.sh` looked for a `deps/` that is no longer written, so the weekly prune reclaimed 0 B and every new worktree built cold. Both read the new layout now. A worktree that carried several changes and ended on a detached origin/main was never the one the landing cleanup removed, and one reached 54 GB; `scripts/prune-landed-worktrees.sh`, run by `make wt.new` and the landing cleanup, removes a clean, fully landed worktree idle for a day.
- A security advisory for a crate the app is built from now turns CI red on every branch (change 343): CI's new `dependency audit` job runs `cargo audit` and the weekly scan's own verdict (`scripts/check-audit.sh`), so the merge waits until the lock is updated. Before, only the weekly scan looked. It failed three Mondays in a row on url and serde_json while changes kept merging green.
- Sending text to an agent no longer holds the window (change 342): 「セッションにまとめて送る」 for review notes, a commit failure's 「AI で修正」, the editor's 「エージェントに送る」 and 「直近のエラーをエージェントに送る」 hand the text to tmux in the background and say how it went when tmux answers. Before, each waited on tmux on the frame, up to five seconds with a busy tmux, and the window froze meanwhile. Review notes still count as sent only once tmux took them.
- A background job that stops on an internal error no longer leaves the screen waiting (change 341): a launch reads as failed with a retry instead of starting forever, a file that could not be opened is a read-only tab instead of an empty one that could be saved over it, a model download can be fetched again, and the new-folder sheet and the restore window let go.
- An interrupted turn no longer reads as working for half an hour (change 340): Claude Code sends no `Stop` hook when a turn is interrupted, so the row stayed 作業中 until the hook state went stale; once the hooks have been quiet for 15 seconds, an idle prompt on two polls in a row ends the turn without a notice. A reported question is still left to the hooks.
- A branch is judged as the merge that lands it before anyone merges it (change 338): CI builds the merge commit a landing would make and asks main's review gate about it (`scripts/check-landing.sh`). A record naming another diff, or a conflict with main, now turns the branch red. Before, a pull request merged on GitHub was first judged when the main checkout pulled it, already on main.
- A file that cannot be read is no longer treated as empty and overwritten (change 337): a Codex `config.toml` Operon cannot read, or that is not text, is left as it was and the hook install says why, instead of being replaced with Operon's trust entries alone; Operon's own accounts, launch settings, hook switch, session arrangement and workspace layout files that cannot be used are moved aside as `*.unreadable-*.json`, and the start says where, before a default can be saved over them; an agent's settings file kept elsewhere and linked into place is written where the link points and stays a link; and `.operon.bak` keeps what the file held before Operon first wrote it, and a backup that cannot be made stops the write.
- A command's timeout bounds the whole call (change 336): a timed-out or cancelled command is killed with everything it started, and a command that exits while something it left running still holds its output returns by its deadline, instead of waiting for that program, which held up the background work it belonged to (refreshing sessions, a project's changes) for as long as that program ran. A background task that crashes gives its slot back and says so, so the same work can be asked for again.
- Emoji and Nerd Fonts icons in a terminal (an agent CLI's status line, a prompt theme) draw instead of boxes (change 334): a character the bundled faces lack comes from the macOS font cascade, as in a terminal app, with emoji in colour and two cells wide, and private-use icons come from the bundled Symbols Nerd Font Mono. The rest of the interface keeps its single Sarasa face.
- Terminal caret box no longer drifts one row below the running CLI's input row or outside the pane with scrollback: the cursor is tracked from tmux row coordinates, drawn only on rows the pane actually shows, and the IME candidate window follows it.
- Terminal caret box cannot go stale or escape the pane (change 167): a poll whose capture comes back without the marker line clears the stored cursor instead of keeping the last one, the box is gated to cells fully inside the pane (egui's spare row, half cells and columns past the pane's current width draw nothing until the next capture), and a pane-echoed marker line can no longer pose as the genuine cursor report.

## [0.1.0] - 2026-10-05

### Added
- Initial public release of Operon: A local-first macOS cockpit for AI coding agents.
- Multi-agent cockpit supervising Claude Code, Codex CLI, and Antigravity CLI sessions.
- Native macOS UI built with `eframe`/`egui` and Phosphor icons.
- Local-first architecture: SQLite session metadata store, zero telemetry, no accounts or cloud dependencies.
- Interactive git diff viewer with word-level diffing and line staging.
- Unified terminal integration over `tmux` with session supervision and timeline navigation.
- Multi-lingual documentation and UI support (English, 日本語, 한국어).
- Hardened SDLC governance, worktree isolation, and automated quality gates.
