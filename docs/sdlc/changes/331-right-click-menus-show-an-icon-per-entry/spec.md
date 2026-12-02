# Spec: the session column's menus lead each entry with an icon

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. **A session's menu.** A session row's right-click in the column and a
   session tab's right-click in the tab strip draw 「名前を変更」 with
   `ICON_EDIT`, 「ピン留め」 with `ICON_PIN`, 「ピン留めを外す」 with
   `ICON_UNPIN`, 「閉じる」 with `ICON_CLOSE`; the row's 「プロジェクトへ移動」
   with `ICON_MOVE`, and in its submenu 「未分類」 with `ICON_UNSORTED` and
   every project with `ICON_PROJECT`. Pinned by
   `menu_331_a_session_menu_leads_each_entry_with_its_icon`.
2. **A project's menu.** A project name's right-click draws 「セッションを開始」
   with `ICON_START`, 「プロジェクトを追加…」 with `ICON_ADD_PROJECT`, and
   「プロジェクトを削除」 with `ICON_DELETE`, icon and word in `palette.danger`.
   Pinned by `menu_331_a_project_menu_leads_each_entry_and_marks_removal`.
3. **The column's add menu.** The column heading's + and a right-click on the
   column's empty space draw 「新しいセッション…」 with `ICON_ADD`,
   「プロジェクトを追加…」 with `ICON_ADD_PROJECT`, and
   「ワークスペースをスキャン…」 with `ICON_SEARCH` (`ColumnAdd::icon`). Pinned by
   `menu_331_the_column_add_menu_leads_each_entry_with_its_icon`.
4. **One helper, aligned.** Every entry above is drawn by `menu_item` in
   `src/ui/widgets.rs`: frameless until hovered, 28px (`CONTROL_HEIGHT`), the
   icon in a fixed slot left of the word so the words of one menu start at
   one x. The words, what each entry does, and the order are unchanged. Pinned
   by `menu_331_words_in_one_menu_start_at_one_x` and
   `every_button_keeps_a_documented_height`.

## Behaviour

Nothing changes but the drawing: every entry still does what it did. A
disabled entry does not exist in these menus today.

## Design

- `src/glyphs.rs`: `ICON_UNPIN` (`PUSH_PIN_SLASH`), `ICON_MOVE`
  (`ARROW_BEND_UP_RIGHT`), `ICON_UNSORTED` (`TRAY`), `ICON_ADD_PROJECT`
  (`FOLDER_PLUS`), `ICON_DELETE` (`TRASH`), each in `ICON_VOCABULARY`.
  `ICON_EDIT`, `ICON_PIN`, `ICON_CLOSE`, `ICON_START`, `ICON_ADD`,
  `ICON_SEARCH`, `ICON_PROJECT` are reused.
- `src/ui/widgets.rs`: `menu_item(ui, palette, icon, label, danger) ->
  Response` — `quiet_button`'s frameless 28px button whose text is the icon in
  a fixed-width slot, then the word; `palette.link` or `palette.danger`.
  `menu_item_text(palette, icon, label)` builds the same text for a submenu's
  title (`ui.menu_button`).
- `src/app/column_add.rs`: `ColumnAdd::icon`; `ui_column_add_items` and
  `ui_column_add_project_item` call `menu_item`.
- `src/app/screens.rs`: the row menu, the tab menu, the heading menu, the
  submenu.
- `DESIGN.md`: the *Controls* table gains `menu_item`.

## Policy conformance

- Glyphs only through `ICON_*` (palette-and-glyphs rule); colours only through
  `Palette` roles (`link`, `danger`); no new role.
- No per-frame allocation beyond today's: the menu's text is built only while
  the menu is open.

## Flagged concerns

None.

## Acceptance

The four tests above pass; in the built app a session row's right-click shows
an icon beside each entry.

## Rejected alternatives

- **An icon as an `egui::Image`.** The icon family is a font; a glyph keeps the
  stroke width of every other icon and its colour follows the text.
- **Icons in every menu of the app.** Offered to the person and not chosen.
