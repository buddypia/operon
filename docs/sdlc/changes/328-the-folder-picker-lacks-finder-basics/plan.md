# Plan: the folder picker sorts, selects, goes back, offers usual places, and survives a cancelled Finder

- **Spec**: `./spec.md`
- **Approved**: 2026-12-01
- **Status**: approved

## Files that change

| File | Change |
|---|---|
| `src/app/folder_picker.rs` | `FolderEntry`, modified times and the hidden flag in `list_folder`; `FolderSort*`, `FolderPickerView`, `FolderRow`, `FolderPlace`; `sorted_folder_rows`, `folder_picker_places`; the new handlers; selection-first submit; `apply_finder_folder_choice`; the sidebar, headings, rows, checkbox and keys in `ui_folder_picker`. |
| `src/app.rs` | The `folder_picker_view` field and its default. |
| `src/glyphs.rs` | Eight `ICON_*` constants and their `ICON_VOCABULARY` entries. |
| `src/i18n_tables.rs` | Rows in every table for every new string. |
| `src/tests.rs` | The ten `folder_328_` tests; `folder_317_` tests follow the new `list_folder` argument, `entries`, `FolderRow`, the double-click descent (R9) and the Finder return (R12); `native_folder_picker_result_adds_a_project_and_cancel_is_non_mutating` is unchanged and must stay green. |
| `DESIGN.md` | Only if a suite check asks for the new icons there. |
| `docs/MANUAL.ja.md`, `docs/MANUAL.md`, `docs/MANUAL.ko.md` | The picker paragraph gains sorting, selection, keys, places and the Finder return. |
| `docs/features/project-list/spec.md`, `docs/features/project-list/brief.md` | Behaviour 14 and 15 and the cancelled-dialog failure line rewritten; the new tests under `Pinned by`. |
| `docs/features/glossary.yaml`, `docs/features/flow.yaml` | Only if a suite check asks (no new sheet or way is added). |
| `docs/sdlc/changes/328-…/verification.yaml`, `mutations.py` | One obligation per requirement and the mutation sweep. |

## Order of work

1. Pure layer: `FolderEntry`, `list_folder(.., show_hidden)`,
   `sorted_folder_rows`, `folder_picker_places`; tests R1, R2 (pure part), R7
   (pure part), R8 (listing part) written first and watched failing; the
   `folder_317_` call sites follow.
2. State and handlers: `folder_picker_view`, rows, selection, history,
   places, sort/hidden handlers, selection-first submit,
   `apply_finder_folder_choice`. Tests R3, R6, R9 first.
3. Drawing and keys in `ui_folder_picker` (egui 0.37 `Button::selectable`,
   `right_text`, `double_clicked`, `ScrollArea` offset checked in the
   registry source). Tests R2 (headings), R4, R5, R7 (click), R10 through
   frames; `folder_317_rows_descend_and_tab_completes` moves to double-click.
4. Icons, strings; `make q.fast`; `cargo test --locked folder_3`.
5. Documents.
6. Build and look at it in the application per
   `.claude/skills/feature-pilot/references/verify-in-the-app.md`.

## Risks

| Risk | How it shows up | What catches it |
|---|---|---|
| A double-click also reports a click, so the second press selects again or descends twice | going in lands one level too deep | R4 test drives a real double-click |
| The new arrow keys reach the field or a conversion | caret jumps, IME candidates lost | R10 test |
| Sorting per frame | stutter on 5 000 rows | rows built only on listing / view change (Design); `.claude/rules/rust.md` review |
| A stale listing for the old hidden setting is shown | hidden folders flicker back | listing compared on text and hidden flag (R8 test) |
| The cancel notice of the handlers changes by accident | the projects page stops saying a dialog was cancelled | `native_folder_picker_result_adds_a_project_and_cancel_is_non_mutating` stays green |
| The restored picker after Finder is drawn while the launch sheet is also drawn | two sheets | `launch_sheet_shows` already false while the picker exists; R9 test checks the launch target |

## Proof of completion

- `cargo test --locked folder_328_` — 10 passed.
- `cargo test --locked folder_317_` — all passed.
- `make q.fast` — passes.
- The built application shows the sheet as `screen.md` draws it.

## Departures from the plan

- **「戻る」「進む」 sit beside the field, with 「上のフォルダへ」, not on the
  location row.** `spec.md` Behaviour put them on the location row; the
  layout the person approved (`screen.md`) draws `[‹][›][↑]` before the
  field, and the person's picture wins. The location row now holds the path
  alone.
- **`folder_328_a_click_selects_and_enter_opens_it` uses a fresh egui
  context for its second click**: two clicks on one row within egui's 0.3 s
  are a double-click, which is the behaviour, so the test needs its own clock.
- **The in-app run (`verify-app.py run project-list`) gained steps for the
  sidebar, the headings and the hidden checkbox.** Pressing 「変更日」 through
  the accessibility tree is not drawn until the window repaints, so the
  driver re-sends it and the picture shows the order turned twice (oldest
  first); one press turning it once is held by
  `folder_328_rows_sort_by_name_or_modified`, which clicks the heading.
