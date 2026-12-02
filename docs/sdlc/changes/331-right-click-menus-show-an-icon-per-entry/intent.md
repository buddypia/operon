# Intent: a right-click menu in the session column is words alone, so what each entry does is read rather than seen

- **Status**: approved
- **Opened**: 2026-12-02

## Problem

The session column's menus — a session row's right-click, a project name's
right-click, the column's + and a right-click on its empty space — list their
entries as link-coloured words with nothing beside them. 「プロジェクトを削除」
looks like 「プロジェクトを追加…」; 「プロジェクトへ移動」 (change 330) is one more
line of the same grey-blue. A person has to read every line to find the one
they want.

## Who feels it, and when

The person who asked for change 330, in their words: 「アイコンも追加しておきたいね。
新しくこのプロジェクト用で例えば左サイドバーで右クリックしたら出てくるメニューに
アイコンを追加することでどんな機能なのかがわかりやすくなる。」 Anyone opening
those menus many times a day.

## Desired outcome

1. Every entry of the column's menus leads with an icon from the app's one icon
   family that shows what it does; the words stay.
2. The removal entry is drawn in the danger colour.
3. A session tab's right-click in the tab strip, which offers the same entries
   as a session row, shows the same icons.

## Constraints this change inherits

- Icons come from `src/glyphs.rs` (`ICON_*`, `ICON_VOCABULARY`), never a literal.
- Buttons go through a helper in `src/ui/widgets.rs` and keep the 28px height.
- User-facing words are unchanged; no new strings.

## Systems likely affected

`src/glyphs.rs`, `src/ui/widgets.rs`, `src/app/screens.rs` (the column and tab
menus), `src/app/column_add.rs`, `DESIGN.md`.

## Open questions

None: the person approved the screen (「この内容で進める (Recommended)」).

## Not in scope

Other menus of the app (files, changes, template insertion, `···`): the person
was offered them and chose the column's and the tab's.
