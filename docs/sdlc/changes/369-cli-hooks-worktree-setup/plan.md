# Change 369 — CLI Hooks & StatusLine Auto-Setup with Worktree Tab/Path Sync

## Goal
Add an opt-in CLI hooks & StatusLine setup experience that explains why hooks are
installed before modifying external CLI configs, automatically syncs session tab
names and Diff/Files/Ports working paths when worktrees or branches are created
or switched (without registering Claude Code's `WorktreeCreate` replacement hook),
and supports OSS-safe StatusLine modes across Claude Code, Antigravity (`agy`),
and Codex CLI (`[tui] status_line` preset).

## Files that change
- `src/config.rs`
- `src/models.rs`
- `src/tmux/hooks.rs`
- `src/git.rs`
- `src/app.rs`
- `src/app/meter_view.rs`
- `src/app/launch_menu.rs`
- `src/app/screens.rs`
- `src/i18n_tables.rs`
- `src/tests.rs`
- `docs/features/settings/spec.md`
- `docs/features/status-detection/spec.md`
- `docs/features/worktrees/spec.md`
- `docs/features/local-data/spec.md`
- `docs/features/new-session/spec.md`
