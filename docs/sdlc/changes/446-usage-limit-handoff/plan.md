# Plan: Lightweight usage-limit detection and zero-cost CLI handoff

## Goal
1. Detect exhausted plan quota windows strictly from structured `PlanFacts` and `RateLimits` telemetry (`account_limits` and `plan_facts`), with no terminal screen scraping or automatic follow-up typing.
2. Respect `USAGE_LIMIT_STALE_SECONDS` (30 minutes), expired `resets_at` windows, Claude `extra_usage == Some(true)`, and Codex `CodexCredits::Unlimited` so users are not prompted to switch unnecessarily.
3. Render a compact inline session-header banner offering one-click zero-cost handoff to installed, non-exhausted CLI/account targets while strictly honoring locked project/group account bindings.
4. Preserve allowed worktree paths during handoff, validate `validate_launch_account` and `account_ready_to_launch` before spawning or creating orphaned sessions, guard Claude registry correction to Claude targets only, and clean up banner state on session/project removal.

## Files that change

| File | Role |
|---|---|
| `src/meter.rs` | Expose `pub(crate) mod usage_limit` |
| `src/meter/usage_limit.rs` | `detect_plan_usage_limit`, `recommend_switch_targets`, `UsageLimitWindow`, `UsageLimitSignal`, `SwitchTargetRecommendation` |
| `src/history.rs` | `can_handoff_from_provider` (Claude/Codex/Gemini) |
| `src/app/usage_limit.rs` | `HandoffExecutionOptions`, inline `ui_usage_limit_banner` using `ICON_RESTORE` |
| `src/app.rs` | Banner state (`dismissed_usage_limits`, `usage_limit_target_choices`), `*_with_options` handoff methods, locked binding validation, `account_ready_to_launch` preflight, allowed worktree preservation, Claude-only guard, state cleanup |
| `src/app/screens.rs` | Render `self.ui_usage_limit_banner(ui, session_id)` in the session header; move `ui_history_cli_section` and `ui_cli_sessions` into `src/app/history_cli.rs` to stay under the 9500-line ceiling |
| `src/app/history_cli.rs` | Host `ui_history_cli_section` and `ui_cli_sessions` extracted verbatim from `src/app/screens.rs` |
| `src/i18n_tables.rs` | Add 8 sorted EN/KO translation rows for usage-limit banner copy |
| `docs/features/domains.yaml`, `docs/features/index.yaml`, `docs/features/status-detection/spec.md`, `docs/features/history-handoff/spec.md` | Record usage-limit detection and handoff behaviour |
| `src/tests.rs` | Add 4 tests (`usage_limit_446_*`) covering quota detection, locked bindings, worktree preservation, unready-account refusal, and cleanup |

## Decisions
- Abandoned terminal regex scraping, auto-sending `"続けてください"`, and background retry state machines in favor of structured `PlanFacts`/`RateLimits` readings and an explicit user click.
- Reused `OperonApp.account_limits` and `OperonApp.plan_facts` directly rather than adding a parallel cache or duplicating `MeterSnapshot` state.
- Enforced `validate_launch_account` and `account_ready_to_launch` both before starting background full-history import and before finishing it, preventing orphaned sessions or registry drift.
