# Plan: support OpenCode and Grok Build, and remove Freehand

- **Spec**: `./spec.md`
- **Status**: approved

## Files that change

| File | Change |
|---|---|
| `assets/agent-icons/*.png`, `SOURCES.md`, `THIRD_PARTY_NOTICES.md` | add `opencode.png` and `grok.png`, remove `freehand.png`, attribution |
| `DESIGN.md`, `src/theme.rs`, `src/glyphs.rs` | `agent-opencode` / `agent-grok` tokens and marks |
| `src/cli.rs`, `src/config.rs`, `src/store.rs` | providers, constants, tool detection, OpenCode database lookup |
| `src/agents.rs`, `src/agents/settings.rs` | launch, allocation, resume, options, flags, `agent_accepts_model` |
| `src/tmux.rs`, `src/tmux/hooks.rs` | screen grammar, working footers, Grok hooks, Claude script guard |
| `src/history.rs`, `src/transcript.rs`, `src/meter.rs`, `src/app/*.rs`, `src/ui/widgets.rs`, `src/knowledge.rs`, `src/util.rs` | remove Freehand, add the two CLIs to every list |
| `src/i18n_tables.rs`, `src/tests.rs` | copy and tests |
| `README.md`, `README.ja.md`, `README.ko.md`, `CHANGELOG.md` | documentation |
| `docs/features/history-handoff/spec.md`, `docs/features/session-column/spec.md`, `docs/features/status-detection/spec.md`, `docs/features/terminal-pane/spec.md` | the two CLIs in place of Freehand |
| `docs/features/new-session/spec.md` | OpenCode and Grok Build launch options |
| `docs/features/knowledge/spec.md`, `docs/features/local-data/spec.md` | judge routing and tool detection for the two CLIs |

## Order of work

1. Replace the provider and its tables; build.
2. Launch, resume, hooks, screen reading; tests.
3. Copy, docs; `cargo fmt --check`, `cargo clippy --locked -- -D warnings`,
   `cargo test --locked`, `bash scripts/check-bands.sh`.

## Proof of completion

- `cargo fmt --check`
- `cargo clippy --locked -- -D warnings`
- `cargo test --locked`
- `bash scripts/check-bands.sh`
- `bash scripts/check-approvals.sh docs/sdlc/changes/356-opencode-grok-replace-freehand`
- `bash scripts/check-readiness.sh docs/sdlc/changes/356-opencode-grok-replace-freehand`
