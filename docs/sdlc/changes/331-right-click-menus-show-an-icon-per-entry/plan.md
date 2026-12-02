# Plan: the session column's menus lead each entry with an icon

- **Spec**: `./spec.md`
- **Approved**: 2026-12-02
- **Status**: approved

## Files that change

| File | Change |
|---|---|
| `src/glyphs.rs` | five `ICON_*` and their `ICON_VOCABULARY` rows |
| `src/ui/widgets.rs` | `menu_item`, `menu_item_text` |
| `src/app/column_add.rs` | `ColumnAdd::icon`; the add items through `menu_item` |
| `src/app/screens.rs` | the row, tab and heading menus and the move submenu |
| `src/tests.rs` | `menu_331_*` |
| `DESIGN.md` | `menu_item` in the *Controls* table |
| `docs/features/session-column/spec.md`, `brief.md` | the menus' icons |
| `docs/features/terminal-pane/spec.md`, `brief.md` | the tab menu's icons |

## Order of work

1. Glyphs and the helper.
2. Tests for R1–R4, then the call sites.
3. `DESIGN.md`, feature docs; `make q.fast`; named tests; mutation sweep.

## Risks

| Risk | How it shows up | What catches it |
|---|---|---|
| A glyph the font lacks renders as a box | tofu in the menu | `every_icon_resolves_from_the_bundled_icon_font` |
| Words no longer start at one x | ragged menu | `menu_331_words_in_one_menu_start_at_one_x` |
| A test that finds an entry by its exact text stops finding it | existing menu tests fail | the named test groups `column_319_`, `session_286_`, `project_329_`, `move_330_` |

## Proof of completion

- `make q.fast`; `cargo test --locked menu_331_ column_319_ session_286_ project_329_ move_330_ session_253_`.
- `mutations.py`: every mutation caught.
- The built app shows the icons.

## Departures from the plan

- `move_target_icon` lives in `src/app/column_add.rs`, not in the column's drawing: `session_column_project_is_a_heading_not_a_card` (change 245) forbids `ICON_PROJECT` inside `ui_workspace_projects`, and CI caught the first placement there.
