# Plan: auto session cleanup

## Goal
1. Automatically stop unused live/archived sessions after a configurable idle threshold (default 24 hours, `0` = off) so idle CLI agents, `NotStarted` sessions, closed-tab background sessions, and idle plain terminals (including leftover login shells reopened after `/exit`) do not linger inside projects.
2. Automatically prune old ended session records (`Exited`, `Cancelled`, `Failed`, `Lost`) after a configurable retention period (default 7 days, `0` = off), closing lingering tabs, cleaning caches/accounts/arrangement IDs, and best-effort killing leftover `TmuxState::Dead` panes in the background while keeping native CLI transcripts, worktrees, and project files intact.
3. Let users adjust both thresholds from Settings → データと復旧 (「セッションの自動整理」) while protecting pinned, working, waiting/awaiting-input, unread, setup, port-owning, queued-dependent, busy plain-terminal, open non-resumable `custom`, selected, pending-cancel, and pending-relaunch/auto-restore sessions.

## Files that change

| File | Role |
|---|---|
| `src/config.rs` | Sidecar filename/limit, default thresholds, check interval, and picker option arrays |
| `src/tmux/observer.rs` | Surface `last_outputs: Vec<(Uuid, u64)>` (`window_activity`) in `SessionReadings` |
| `src/app/auto_cleanup.rs` | Sidecar persistence (`auto-cleanup.json`), pure timestamp/label helpers, idle auto-stop, ended auto-prune, and policy setter |
| `src/app/idle_stop.rs` | Record `ended_at` when manual idle stop transitions sessions to `Cancelled` |
| `src/app/relaunch.rs` | Record `ended_at` on `reconcile_observed_tmux_gone` and `apply_hang_observations` transitions to `Lost`/`Cancelled` |
| `src/app.rs` | Wire `auto_cleanup` module, background keys/results, `session_last_output`, `cleanup_removed_session_state`, `ended_at` tracking, `stop_session` guard, and `logic` tick |
| `src/app/screens.rs` | Add 「セッションの自動整理」 settings card in `ui_settings_data` |
| `src/i18n_tables.rs` | Sorted `EN_TABLE`/`KO_TABLE` rows for new Japanese copy |
| `docs/features/session-lifecycle/spec.md` | Document automatic idle stop and ended-record pruning behavior, invariants, symbols, and tests |
| `docs/features/settings/spec.md` | Document the 「セッションの自動整理」 controls and `auto-cleanup.json` sidecar |
| `docs/features/status-detection/spec.md` | Document `SessionReadings::last_outputs` (`window_activity`) surfaced by `SessionObserver::observe` |
| `docs/features/index.yaml` | Register `src/app/auto_cleanup.rs` under `session-lifecycle` |
| `docs/features/domains.yaml` | Register `src/app/auto_cleanup.rs` in the domain module map |
| `src/tests.rs` | Unit tests prefixed `auto_cleanup_423_` and update `every_setting_is_in_one_section` |

## Decisions
- Store policy and per-session `ended_at` timestamps in a sidecar `auto-cleanup.json` beside `store-v2.json` rather than modifying `src/store.rs` or `src/models.rs`, avoiding schema bumps, paused-surface edits, and updates to 95 `Session` literals in `src/tests.rs`.
- Keep manual `idle_stop_targets` and `IDLE_STOP_AFTER_SECONDS` unchanged so all existing `idle_392_*` manual-sheet guarantees remain intact.
- Use `SessionStatusKind::Running` (not `SessionStatusGroup::Free`) with `window_activity` and background `tmux_terminal_is_idle` probing for plain terminals so shells with foreground commands are never auto-stopped.
- Initialize `last_auto_cleanup_check` to `Instant::now()` on app construction so unrelated test fixtures calling `logic()` with synthetic old `created_at` values are never pruned on frame 0.
- Reuse existing `"{p0}時間"` and `"{p0}日"` translation keys where possible; add only new keys cleanly in sorted UTF-8 order.
