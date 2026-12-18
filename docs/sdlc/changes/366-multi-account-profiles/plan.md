# Change 366 — Multi-CLI Plan & API Accounts, Project Bindings, and UI Badges

## Goal
Support isolated Plan login and API key accounts across all five built-in CLIs,
project/group account binding with optional lock enforcement, one-click Plan
profile creation & login in Settings, and visual account badges on tabs, session
rows, and terminal pane headers.

## Files that change
- `src/config.rs`
- `src/glyphs.rs`
- `src/exec.rs`
- `src/agents/accounts.rs`
- `src/tmux.rs`
- `src/tmux/hooks.rs`
- `src/app.rs`
- `src/app/launch_menu.rs`
- `src/app/screens.rs`
- `src/ui/widgets.rs`
- `src/i18n_tables.rs`
- `src/tests.rs`
- `docs/features/settings/spec.md`
- `docs/features/session-lifecycle/spec.md`
- `docs/features/status-detection/spec.md`
- `docs/features/terminal-pane/spec.md`
- `docs/features/session-column/spec.md`
