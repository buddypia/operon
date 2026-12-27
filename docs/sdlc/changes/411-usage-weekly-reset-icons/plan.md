# Plan: Expand Topbar Usage Strip with Weekly Reset Schedules & Icon-Driven Readouts

## Goal
1. Use available topbar space to show both the 5-hour window (`5h`) and the 7-day weekly window (`7d`, including local weekday + clock reset such as `金 14:00` / `Fri 14:00` / `금 14:00`), plus local token totals for single-window and Codex Business accounts, stepping down gracefully (`Full` → `DualCompact` → `Compact` → `+N`) so chips never overlap the navigation tabs.
2. Stay 100% ban-safe by reading exclusively from passive local sources (Claude Code & Antigravity `statusLine` payloads and Codex rollout logs), fixing partial `statusLine` overwrites and parsing extra Claude weekly buckets and Codex weekly-only `primary` windows.
3. Pair official vendor marks with semantic Phosphor icons (`ICON_WINDOW_5H`, `ICON_WINDOW_7D`, `ICON_TOKENS`, `ICON_CACHE`, `ICON_COST`, `ICON_PLAN`, `ICON_QUOTA`, `ICON_LOCAL_SAFE`, `ICON_REFRESH`) across topbar chips, hover tooltips, detail popover, session meter, and home efficiency card.

## Files that change

| File | Role |
|---|---|
| `src/glyphs.rs` | Add 8 usage-domain Phosphor icon constants and register them in `ICON_VOCABULARY` |
| `src/util.rs` | Pure-safe RFC 8536 TZif parser (`/etc/localtime` cached in `OnceLock`), `civil_from_days`, `weekday_from_days`, `time_until_compact_from`, local weekday+clock reset formatters |
| `src/meter/plan_usage.rs` | Warm local timezone cache on background worker; map Codex weekly-only `primary` (`window_minutes >= 4320`) to `seven_day` |
| `src/tmux/hooks.rs` | Parse extra Claude `rate_limits` window keys (e.g. `seven_day_sonnet`, `seven_day_opus`) into `QuotaBucket` entries |
| `src/app/account_usage.rs` | Add `merge_rate_limits`, responsive `ChipDetail` (`Full` / `DualCompact` / `Compact`), multi-window chips with weekly resets, icon-driven popover and tooltip |
| `src/app/meter_view.rs` | Add semantic icons to `ui_session_meter` and `ui_home_efficiency_summary` |
| `src/i18n_tables.rs` | Add sorted EN/KO translations for weekday labels, local-only indicator, and 7-day tooltip summary |
| `docs/features/app-shell/spec.md` | Document adaptive dual-window/weekly-reset toolbar chips and icons |
| `docs/features/status-detection/spec.md` | Document TZif local clock formatting, partial `statusLine` merge, extra Claude buckets, and Codex weekly-only `primary` mapping |
| `src/tests.rs` | Add tests for TZif/clock formatting, `merge_rate_limits` & extra buckets, responsive topbar chips, and popover/meter icons |

## Decisions
- Pure-safe RFC 8536 TZif parsing in `src/util.rs` warmed by `collect_plan_facts` avoids adding dependencies, `unsafe` `localtime_r`, or draw-path filesystem I/O.
- Keep `src/app.rs`, `src/app/screens.rs`, and all high-risk/paused surfaces untouched.
- Preserve existing `Compact` chip geometry so `six_usage_chips_with_resets_stay_clear_of_the_navigation` and `overlap_393_usage_chips_keep_clear_of_the_tabs` continue to pass unmodified.
