# Plan: Redesign AI plan usage topbar and detail popover for clarity and alignment

## Goal
1. Add a recognizable leading `ICON_QUOTA` 「プラン」 pill in the topbar so users immediately identify the cluster as AI plan usage, with explicit `5h`/`7d` window tags, clean spacing, and distinct active selection styling.
2. Remove unlabeled raw cumulative token totals from quota-percentage toolbar chips, label fallback tokens with period and unit (`7d 929M tok`), scale billion-level token counts to `B` (`12.0B`, `1.62B`), and format USD amounts with thousands commas (`$7,288.91`).
3. Eliminate overlapping text in the AI Plan & Usage popover via a 2-row header, interactive account switcher tabs (`すべて (N)` + per-login pills displaying only the selected card cleanly), 2-line card headers with plan pills, and an aligned 4-column `egui::Grid` for local-log token totals.

## Files that change

| File | Role |
|---|---|
| `src/meter.rs` | Scale `format_compact_tokens` to `B`/`M`/`K` and add thousands commas in `format_usd` |
| `src/glyphs.rs` | Add `ICON_WINDOW_24H` and register it in `ICON_VOCABULARY` |
| `src/app/account_usage.rs` | Add leading `UsageHeaderChip`, explicit `5h`/`7d` chip tags, labeled fallback tokens, 2-row popover header, account switcher tabs, 2-line card headers, and 4-column token grid |
| `src/i18n_tables.rs` | Add sorted EN/KO translations for the new UI labels |
| `docs/features/app-shell/spec.md` | Document updated topbar plan badge, popover layout, and `ICON_WINDOW_24H` |
| `docs/features/status-detection/spec.md` | Document updated quota-chip formatting, billion/comma units, and popover token grid |
| `src/tests.rs` | Add formatter and popover overlap/tab tests; update topbar and popover icon assertions |

## Decisions
- Reuse the existing `"プラン"` i18n key (`Plan` / `플랜`) for the leading pill rather than duplicating it.
- Hide the leading pill in `Compact` tier so crowded toolbars keep existing 6-chip clearance unchanged.
- Keep entries in stable order when switching popover tabs and filter to the selected card so tabs never jump and no second card is half-clipped.
