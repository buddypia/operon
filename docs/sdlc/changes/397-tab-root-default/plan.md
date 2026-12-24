# Plan: 新しいタブは既定でプロジェクト直下から開始する

## Goal
1. Open a terminal or agent at the clicked pane’s project root by default. Allow users to inherit the session folder.

## Files that change

| File | Role |
|---|---|
| `src/app/launch_menu.rs` | Resolve the default folder for both launch types. |
| `src/app/meter_view.rs` | Offer folder inheritance beside worktree preferences. |
| `src/tmux/hooks.rs` | Persist the preference with a false default. |
| `src/i18n_tables.rs` | Translate the checkbox. |
| `docs/features/new-session/spec.md` | Describe quick launch. |
| `docs/features/settings/spec.md` | Describe the preference. |
| `docs/features/terminal-pane/spec.md` | Document the shared shortcut and menu policy. |
| `docs/features/status-detection/spec.md` | Separate worktree sync from new tab placement. |
| `src/tests.rs` | Check root launches and saved opt-in across split panes. |

## Decisions
- Use the registered project path so nested projects and worktrees outside the repository work without layout assumptions. Preserve explicit folder choices and resume paths.
