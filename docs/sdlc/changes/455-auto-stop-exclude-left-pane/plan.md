# Plan: exclude open left-pane sessions from auto-stop by default

## Goal
1. Exclude open sessions shown in the left session list (`session_is_open`) from automatic idle termination by default so open tabs are not stopped and removed unexpectedly.
2. Add a checkbox in Settings → 「データと復旧」 → 「セッションの自動整理」 (「セッション一覧に表示中のセッションも自動終了の対象にする」, unchecked by default, disabled when idle auto-stop is 「オフ」) persisted in `auto-cleanup.json` as `include_open_sessions` so checking it makes open left-pane sessions eligible for automatic termination just like archived sessions.

## Files that change

| File | Role |
|---|---|
| `src/app/auto_cleanup.rs` | Add `include_open_sessions` (default `false`) to `AutoCleanupState`, guard `session_eligible_for_auto_idle_stop` with `self.auto_cleanup.include_open_sessions \|\| !self.session_is_open(session.id)`, and persist/roll back it in `set_auto_cleanup_policy`. |
| `src/app/screens.rs` | Update the 「セッションの自動整理」 summary copy and add the 「セッション一覧に表示中のセッションも自動終了の対象にする」 checkbox disabled when idle auto-stop is off. |
| `src/i18n_tables.rs` | Replace the old summary message id and add sorted `EN_TABLE`/`KO_TABLE` rows for the new summary and checkbox labels. |
| `docs/features/session-lifecycle/spec.md` | Document `include_open_sessions`, the new tests, and change 455. |
| `docs/features/session-lifecycle/brief.md` | Update the auto-cleanup description and defaults (`6 時間` / `1 日`) and mention the new option. |
| `docs/features/settings/spec.md` | Document the new checkbox, disabled state, persistence, rollback, test name, and change 455. |
| `docs/features/settings/brief.md` | Mention the new checkbox under 「データと復旧」. |
| `src/tests.rs` | Opt existing `auto_cleanup_423_`/`auto_cleanup_452_` tests into `include_open_sessions = true`, update `auto_cleanup_423_settings_ui_and_sidecar_round_trip`, and add `auto_cleanup_455_` tests for open-session exclusion and settings checkbox persistence/rollback. |

## Decisions
- Use `session_is_open(session.id)` (which is `session_has_a_tab(id) || !workspace_seen_sessions.contains(&id)`) because every row in the Sessions page left pane has a tab and any live session not yet placed by `sync_workspace_live_sessions` will open in the left pane on first sync; only archived sessions (`workspace_seen_sessions.contains(&id) && !session_has_a_tab(id)`) have `session_is_open == false`.
- Keep `include_open_sessions` in the `auto-cleanup.json` sidecar with `#[serde(default)]` defaulting to `false`, so existing files without the field opt out of stopping open sessions automatically without modifying `store-v2.json`.
- Disable the checkbox when `next_idle_hours == 0` so it clearly reflects that automatic idle stopping is off while keeping its saved boolean value intact.
- Check `session_eligible_for_auto_idle_stop` consistently in `auto_idle_stop_candidates`, `start_auto_idle_stop`, and `finish_auto_idle_terminal_probe`, so reopening a tab during an in-flight plain-terminal probe also protects it.

## Proof of completion
- `cargo fmt --check`, `cargo clippy --locked -- -D warnings`, and `cargo test --locked` pass for `auto_cleanup_455_`, `auto_cleanup_423_`, `auto_cleanup_452_`, `idle_392_`, `every_translation`, `every_setting_is_in_one_section`, `every_japanese_literal_is_a_message_or_named_data`, and `no_screen_word_uses_a_word_the_glossary_avoids`.
- `docs/sdlc/changes/455-auto-stop-exclude-left-pane/mutations.py` turns red on every mutation.
- `python3 scripts/change.py verify`, `python3 scripts/change.py close --remaining none`, and `python3 scripts/change.py check` exit 0.
