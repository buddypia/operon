---
version: alpha
name: Operon
description: >-
  The design system for Operon, a local-first macOS workspace for
  coding-agent sessions. Three themes — Dark, Light, and a high-contrast dark —
  share one set of semantic roles, so a colour is chosen by what it means and
  the theme decides what it looks like.
omitted:
  - section: components
    reason: >-
      Components are functions of `src/ui/widgets.rs`, `src/ui/dialog.rs` and
      `src/ui/files.rs` rather than a set of tokens. The prose below names them.
colors:
  # Brand. These four name the identity; every role below is mixed from them or
  # from the neutral ramp, and each theme re-mixes them for its own surfaces.
  primary: "#FF9438"
  secondary: "#78AFFF"
  tertiary: "#37D2A1"
  neutral: "#1B1B1B"

  # ---- Dark: the default theme ----
  dark-window: "#1B1B1B"
  dark-panel: "#1B1B1B"
  dark-raised: "#191919"
  dark-card: "#1E1E1E"
  dark-inset: "#0A0A0A"
  dark-row-selected: "#383838"
  dark-scrim: "#000000DC"
  dark-on-scrim: "#FFBE5A"
  dark-control: "#3C3C3C"
  dark-control-hovered: "#464646"
  dark-control-active: "#373737"
  dark-selection: "#383838"
  dark-selection-border: "#DCDCDC"
  dark-border-subtle: "#3C3C3C"
  dark-border: "#767676"
  dark-border-strong: "#FFFFFF"
  dark-text-strong: "#F2F2F2"
  dark-text: "#CDCDCD"
  dark-text-muted: "#A0A0A0"
  dark-text-faint: "#999999"
  dark-branch: "#C8C8C8"
  dark-link: "#5AAAFF"
  dark-code-bg: "#404040"
  dark-accent: "#FF9438"
  dark-accent-text: "#FF9438"
  dark-accent-soft: "#FFBE5A"
  dark-on-accent: "#1A1004"
  dark-info: "#78AFFF"
  dark-success: "#37D2A1"
  dark-calm: "#7EC4B0"
  dark-warning: "#F6BB37"
  dark-danger: "#EE6666"
  dark-sand: "#B49678"
  dark-diff-added-bg: "#10281C"
  dark-diff-added: "#5AD79B"
  dark-diff-removed-bg: "#2E1618"
  dark-diff-removed: "#FF8A85"
  dark-diff-added-emphasis: "#1A5138"
  dark-diff-removed-emphasis: "#722D31"
  dark-agent-codex: "#30B8A7"
  dark-agent-claude: "#DE7748"
  dark-agent-antigravity: "#6996F4"
  dark-agent-opencode: "#E6B450"
  dark-agent-grok: "#A78BFA"
  dark-agent-unknown: "#92929E"
  dark-terminal-bg: "#0A0C10"
  dark-terminal-border: "#2D313A"
  dark-terminal-fg: "#CED4DE"
  dark-ansi-black: "#7B8494"
  dark-ansi-red: "#EE6666"
  dark-ansi-green: "#37D2A1"
  dark-ansi-yellow: "#F6BB37"
  dark-ansi-blue: "#78AFFF"
  dark-ansi-magenta: "#C184FC"
  dark-ansi-cyan: "#3ACDDE"
  dark-ansi-white: "#CED4DE"
  dark-ansi-bright-black: "#A6AEBC"
  dark-ansi-bright-red: "#FF8080"
  dark-ansi-bright-green: "#68E8B1"
  dark-ansi-bright-yellow: "#FFD261"
  dark-ansi-bright-blue: "#97C4FF"
  dark-ansi-bright-magenta: "#D5A8FF"
  dark-ansi-bright-cyan: "#64E1EF"
  dark-ansi-bright-white: "#F5F7FA"

  # ---- Light ----
  light-window: "#FAF9F7"
  light-panel: "#F7F5F2"
  light-raised: "#FFFFFF"
  light-card: "#EFECE6"
  light-inset: "#FFFFFF"
  light-row-selected: "#B4D6FA"
  light-scrim: "#000000C8"
  light-on-scrim: "#FFCD82"
  light-control: "#E6E2DB"
  light-control-hovered: "#DCD7CF"
  light-control-active: "#CFC9C0"
  light-selection: "#B4D6FA"
  light-selection-border: "#00537D"
  light-border-subtle: "#DCD7CF"
  light-border: "#877F72"
  light-border-strong: "#1A1C1E"
  light-text-strong: "#0F1113"
  light-text: "#24282C"
  light-text-muted: "#565C63"
  light-text-faint: "#5F656C"
  light-branch: "#1D4E98"
  light-link: "#1F5FBF"
  light-code-bg: "#ECE8E1"
  light-accent: "#E1701A"
  light-accent-text: "#A9490F"
  light-accent-soft: "#8A5310"
  light-on-accent: "#1A1004"
  light-info: "#1F5FBF"
  light-success: "#0B704F"
  light-calm: "#2E6A5A"
  light-warning: "#855C00"
  light-danger: "#B3261E"
  light-sand: "#7A5A34"
  light-diff-added-bg: "#DDF3E4"
  light-diff-added: "#0B6E3F"
  light-diff-removed-bg: "#FBE3E2"
  light-diff-removed: "#A62019"
  light-diff-added-emphasis: "#85CF9D"
  light-diff-removed-emphasis: "#F3A5A0"
  light-agent-codex: "#0D6E64"
  light-agent-claude: "#A6441B"
  light-agent-antigravity: "#2B4EBA"
  light-agent-opencode: "#8A5A00"
  light-agent-grok: "#5B3FC4"
  light-agent-unknown: "#545460"
  light-terminal-bg: "#FCFBF8"
  light-terminal-border: "#D5CFC6"
  light-terminal-fg: "#24282C"
  light-ansi-black: "#2B3036"
  light-ansi-red: "#B3261E"
  light-ansi-green: "#0B704F"
  light-ansi-yellow: "#855C00"
  light-ansi-blue: "#1F5FBF"
  light-ansi-magenta: "#783D9E"
  light-ansi-cyan: "#0D6975"
  light-ansi-white: "#565C63"
  light-ansi-bright-black: "#4A5057"
  light-ansi-bright-red: "#9B1E18"
  light-ansi-bright-green: "#095F43"
  light-ansi-bright-yellow: "#714E00"
  light-ansi-bright-blue: "#1950A3"
  light-ansi-bright-magenta: "#663288"
  light-ansi-bright-cyan: "#0B5A64"
  light-ansi-bright-white: "#1A1C1E"

  # ---- High contrast (dark) ----
  contrast-window: "#0C0D0F"
  contrast-panel: "#141416"
  contrast-raised: "#1C1D21"
  contrast-card: "#222328"
  contrast-inset: "#040507"
  contrast-row-selected: "#0A6E96"
  contrast-scrim: "#000000EB"
  contrast-on-scrim: "#FFD08A"
  contrast-control: "#33363D"
  contrast-control-hovered: "#3E424B"
  contrast-control-active: "#2A2D34"
  contrast-selection: "#0A6E96"
  contrast-selection-border: "#DCEEFF"
  contrast-border-subtle: "#4A4F5A"
  contrast-border: "#7A8290"
  contrast-border-strong: "#FFFFFF"
  contrast-text-strong: "#FFFFFF"
  contrast-text: "#F5F7FA"
  contrast-text-muted: "#D6DAE0"
  contrast-text-faint: "#A9AFB8"
  contrast-branch: "#B4D2FF"
  contrast-link: "#8CC4FF"
  contrast-code-bg: "#2A2E36"
  contrast-accent: "#FFA45C"
  contrast-accent-text: "#FFB26E"
  contrast-accent-soft: "#FFD08A"
  contrast-on-accent: "#100A02"
  contrast-info: "#A6C8FF"
  contrast-success: "#5BE8BE"
  contrast-calm: "#A0D8C8"
  contrast-warning: "#FFD35C"
  contrast-danger: "#FF8A8A"
  contrast-sand: "#D6BA98"
  contrast-diff-added-bg: "#0B3324"
  contrast-diff-added: "#7EEEBC"
  contrast-diff-removed-bg: "#3A1A1C"
  contrast-diff-removed: "#FFA8A4"
  contrast-diff-added-emphasis: "#136E4A"
  contrast-diff-removed-emphasis: "#7D3236"
  contrast-agent-codex: "#5EDCCC"
  contrast-agent-claude: "#FF9E6E"
  contrast-agent-antigravity: "#96B8FF"
  contrast-agent-opencode: "#FFD27A"
  contrast-agent-grok: "#C9B8FF"
  contrast-agent-unknown: "#BEBECA"
  contrast-terminal-bg: "#040507"
  contrast-terminal-border: "#606876"
  contrast-terminal-fg: "#F5F7FA"
  contrast-ansi-black: "#7E8696"
  contrast-ansi-red: "#FF8A8A"
  contrast-ansi-green: "#5BE8BE"
  contrast-ansi-yellow: "#FFD35C"
  contrast-ansi-blue: "#A6C8FF"
  contrast-ansi-magenta: "#D6A8FF"
  contrast-ansi-cyan: "#78E2F0"
  contrast-ansi-white: "#F5F7FA"
  contrast-ansi-bright-black: "#A8B0BE"
  contrast-ansi-bright-red: "#FFB4B4"
  contrast-ansi-bright-green: "#96F5D6"
  contrast-ansi-bright-yellow: "#FFE494"
  contrast-ansi-bright-blue: "#C8DEFF"
  contrast-ansi-bright-magenta: "#E8CAFF"
  contrast-ansi-bright-cyan: "#AAF0FA"
  contrast-ansi-bright-white: "#FFFFFF"
typography:
  title:
    fontFamily: Sarasa UI J
    fontSize: 24px
    fontWeight: 400
    lineHeight: 1.25
  heading:
    fontFamily: Sarasa UI J
    fontSize: 20px
    fontWeight: 400
    lineHeight: 1.3
  metric:
    fontFamily: Sarasa UI J
    fontSize: 28px
    fontWeight: 400
    lineHeight: 1.1
  section:
    fontFamily: Sarasa UI J
    fontSize: 15px
    fontWeight: 400
    lineHeight: 1.35
  action:
    fontFamily: Sarasa UI J
    fontSize: 15px
    fontWeight: 400
    lineHeight: 1.3
  control:
    fontFamily: Sarasa UI J
    fontSize: 13.5px
    fontWeight: 400
    lineHeight: 1.3
  body-lg:
    fontFamily: Sarasa UI J
    fontSize: 16px
    fontWeight: 400
    lineHeight: 1.5
  body:
    fontFamily: Sarasa UI J
    fontSize: 14px
    fontWeight: 400
    lineHeight: 1.5
  label:
    fontFamily: Sarasa UI J
    fontSize: 12.5px
    fontWeight: 400
    lineHeight: 1.4
  caption:
    fontFamily: Sarasa UI J
    fontSize: 12px
    fontWeight: 400
    lineHeight: 1.4
  chip:
    fontFamily: Sarasa UI J
    fontSize: 11.5px
    fontWeight: 400
    lineHeight: 1.3
  terminal:
    fontFamily: Sarasa Mono J
    fontSize: 15px
    fontWeight: 400
    lineHeight: 1.0
spacing:
  xs: 4px
  sm: 8px
  md: 12px
  lg: 18px
  xl: 26px
  page-gutter: 26px
  control-height: 28px
  control-height-small: 24px
  toolbar-height: 52px
  traffic-light-inset: 78px
rounded:
  control: 6px
  card: 10px
  window: 12px
---

# Operon Design System

The front matter is the token SSOT. `src/theme.rs` paints the same values, and
tests in `src/tests.rs` hold the two together: every colour, spacing and radius
by value, every literal text size to a level of the type scale, and every button
to one of the two control heights. `apply_interface_metrics` hands a button's
padding and height and the text sizes to the whole window.

Only the Regular face of Sarasa is bundled. Emphasis is size and `text-strong`
ink, never weight.

## Colour

- A colour is picked by role, never by hue, so that a theme is a table swap.
- `accent` draws lines and dots, and fills a button only where work starts: the
  one in the toolbar, and the answer of a dialog that goes ahead. Words in the
  brand colour take `accent-text`, which stays readable in every theme.
  `accent-soft` marks small things in running text: the marker of a list, inline
  code, the mark of a diff note.
- `success` is what runs, is connected or is in place, such as a tool that was
  found. `warning` is what a person should look at. `danger` is what failed, and
  what deletes or stops something: the word and the icon of that control are
  `danger` at rest, in a row and in a menu as much as on a button of its own.
  Outside a dialog, a stop that interrupts nothing is not (「停止」 of an idle
  session, 「使っていないセッションを停止…」, which opens the list of them,
  「収集を止める」), and neither is giving up work the app itself is doing (「中止」 of
  a download). In a dialog the answer that stops or deletes always is.
- A state keeps one colour: Working and Running `success`; Idle and Not started
  `calm`; Waiting, Blocked, Queued and Stopping `warning`; Failed `danger`;
  Starting and Ready `info`; Stopped and Lost `sand`; Done and Checking
  `text-faint`. The groups that states are counted in take `warning` (要対応),
  `success` (実行中) and `calm` (アイドル). A state is always drawn with a mark or
  a word, never by colour alone.
- Text on any surface it is used on meets WCAG 2.1 AA in all three themes.
  `text-muted` does not stand on `control`, where it reads 4.2:1 in the dark
  theme: `text` does.

## Selection

Selected looks the same everywhere: the `row-selected` fill, the
`selection-border` line around a choice that has an outline, and text in the
strongest ink, with a second line in `text`. A choice egui draws itself, such as
a row of a pull-down, has its words in `selection-border`. A row picked from a
list takes the fill alone.

The two filters of the left column show what they narrow to in their own way. A
chosen group of states is washed and outlined in its colour, and a chosen CLI is
a `control-active` fill with a `border` line.

Where the person is adds a 2px `accent` line: under an open tab, at the left of a
session's row or a section of Settings, and around the one terminal of several
that takes the keys. `paint_tab_mark` and `paint_row_mark` draw the line under a
tab and at the left of a row. The tabs inside a page take the line alone.

The project the person is in has its name in `accent-text` and a `border` line
around its heading in the left column. While the group that holds it is folded,
the group's heading looks so instead.

## Parts

Pages are built from the functions of `src/ui/widgets.rs`, and the file tree from
those of `src/ui/files.rs`. A new page uses them before it draws anything of its
own.

| Part | Use |
|---|---|
| `page_header`, `page_column`, `back_button` | The title of a page with its actions at the right and a rule under them; the column with the page's gutter; the way back, whose words start at the page's left edge |
| `card_frame`, `wide_card`, `section_title` | One part of a page: its name, and the card its rows are listed in |
| `list_point` | A point of a list: its marker in `accent-soft`, and words whose second line starts under the first |
| `clickable_card` | A card that takes the click as a whole |
| `number_tile`, `metric_tile` | A number under the word for what it counts, faint when it is zero or not read yet (「—」); the same with an icon, pressed to see what it counts |
| `title_row`, `heading_row`, `refresh_row` | One line whose buttons keep the right end; the heading of a part with its buttons, which go under it, still at the right, when the two do not fit; the line over a list that 「更新」 reads again |
| `capped_label`, `capped_path` | One line of words no wider than it is given, cut with 「…」 and whole on hover; a path loses its outer folders and keeps the name of the file |
| `keep_together` | In a line that wraps, a name and the control it names go to the next line as one |
| `setting_row`, `setting_choice` | One setting, what it is on the left and its control on the right; its pull-down, one width to a card |
| `tool_status_row`, `readiness_row`, `hook_cell` | A tool and whether it is there; something that has to be in place; whether a CLI's hooks are installed |
| `theme_swatches`, `brand_mark_image` | The colours of a theme; the app's own mark |
| `script_preview`, `code_block` | The first lines of a repository's script; monospaced text that scrolls |
| `launch_field`, `launch_chip`, `launch_choice_button` | One question of the New session sheet, one answer to it, and one row of the + menu that starts something |
| `primary_button`, `secondary_button`, `danger_button` | The one that starts work (see Colour); every other action; one that deletes or stops, outlined with `danger` words |
| `quiet_button`, `trailing_quiet_button` | Wording without an outline; the same at the right end of a line, where its words end with the cards below |
| `choice_mark` | Around every check box and radio button, whose empty edge is `border`. What a choice means stands under it, in line with its words |
| `icon_square`, `icon_button`, `small_icon_button` | A control that is only an icon (see below) |
| `icon_text_button`, `verb_button`, `verb_button_in` | A button that leads its words with an icon; one that changes a session's state, in `danger` when it stops or deletes, but for the stop of an idle session, which interrupts nothing; the same in the room that is left, where it keeps only its icon if the word does not fit |
| `resume_copy_button`, `plumbing_row` | Copying the command that resumes a session; one technical value with its copy button |
| `session_row_close_button` | The cross at the right end of a session's row under the pointer |
| `more_menu`, `menu_custom_button` | The ··· with the rarer actions of what it stands beside; a menu behind any button |
| `menu_item`, `menu_item_text`, `menu_close_item` | An entry with its icon and word in `link`, or in `danger` when it removes or stops; 「閉じる」 last in a session's menu, absent when the session is pinned |
| `named_menu`, `choice_box`, `fold` | The button that opens a menu, a pull-down, and a section that folds. All three wear the same caret; in a narrow row the button's name is cut before its caret |
| `pick_row`, `PickRow` | A row of the model picker and the command palette: 28px, 44px with a second line, a check on the one in use |
| `banner`, `banner_frame`, `notice_row`, `banner_actions` | A notice (see below) |
| `empty_state` | A list with nothing in it yet: a mark and a centred sentence on a card |
| `delete_question` | The question asked under the thing it would delete, in a card outlined in `danger`, 「キャンセル」 left of the deed |
| `restore_progress_footer` | The last lines of the restore card: what it is doing, and 「バックグラウンドで続ける」 |
| `nav_tab`, `nav_row`, `tab_item_with_count`, `tab_bar` | A page in the toolbar; a page in a list beside it; a tab inside a page; the row of those tabs and the rule they sit on |
| `tab_frame`, `editor_frame` | An open tab of a session or a file; the surface a file is shown on |
| `path_label`, `meta_separator`, `meta_fact` | A file by its name, then its folder; the 「·」 between two pieces of metadata; one more piece on a line that wraps, which goes to the next line whole and without its 「·」 |
| `status_chip`, `session_status_icon`, `session_status_icon_sized`, `session_status_mark` | A state as mark and word, explained on hover; the mark alone; the mark where the word does not fit, with the word and what it means on hover |
| `session_badge`, `session_badge_with_account`, `account_chip` | A CLI's mark with the state's dot; the same with the account's dot; an account's name in its colour, or only its mark where the name does not fit |
| `status_filter_tile`, `agent_filter_toggle`, `status_count_chip` | The two filters of the left column; how many of a project's sessions are in a group |
| `paint_button_focus`, `focus_stroke` | The ring around what has the keyboard focus |
| `hairline`, `paint_splitter_h`, `paint_splitter_v` | A rule; the handle between two panes, in `accent` while hovered or dragged |
| `file_tree_rows`, `file_tree_rows_cached_with_fp` | The rows of the file tree, 24px each |
| `git_status_badge`, `git_status_wording` | The letter of a changed file in its colour, and its words on hover |

A button with only an icon is a square as tall as its row: 28px on pages and
toolbars, 24px in dense rows. `icon_square` makes it so, and `icon_button`,
`small_icon_button`, `more_menu` and `session_row_close_button` go through it.
The marks of the CLI filter are the exception, 28 × 24.

A notice is one shape: its mark, its words wrapping beside the mark, and, where
it can be put away, a cross at the right end of the first line with
「この通知を閉じる」 on hover. Its buttons stand on the line under the words, in
line with them. `banner` is that row in `banner_frame`, whose outline takes the
tone, and it has no cross. A strip with a cross or with buttons is made of
`banner_frame`, `notice_row` and `banner_actions`. The notice in the lower right
corner of the window is `notice_row` on a card of its own, as wide as its words.

What a notice says picks its mark and its tone:

- Something is done and leaves nothing to read or to do: a check in `success`. It
  goes by itself after four seconds.
- Something to read, something still running, or something to do first: ⓘ in
  `info`. It stays until the cross.
- Something was tried and failed: the warning mark in `danger`, with the reason.
  It stays until the cross.
- Data may be lost, or somebody has to look: the warning mark in `warning`.

The sessions that wait, at the top of Home, are rows to press and not a notice:
their card is outlined in `warning`.

A tab inside a page has no fill. Its 2px `accent` line lands on the rule under
the row, and its count is a plain figure after the word, in `accent-text` only
when it asks to be looked at and is not zero. Tabs that do not fit go to the next
line whole.

The window goes down to 760×540, and every page and dialog holds there in all
three languages: nothing is drawn over anything else, and no button leaves the
window. What stands at the right end of a line is measured first, and what is
left of it gives way. A title, a path or a branch is cut and is whole on hover, a
sentence wraps, a field gets narrower. Buttons that still do not fit go to the
line below or keep only their icon, with their words on hover. A fact that does
not fit the end of its line ("3 files", "Checks: 1 passed") starts the next one
whole (`keep_together`, `meta_fact`). The swatches of a theme, which only repeat
its name in colours, are left out.

A terminal has its least width before a column beside it has more than its own:
the right column narrows first, then the left, and neither closes for it. A page
in the place of the terminals leaves the columns as wide as they were set. Its
last row, where the prompt is, stays inside the smallest window.

A line of a file or of a diff is one row beside its number and scrolls sideways,
in the editor as in every diff; the two columns of a side-by-side diff have one
bar and move together. Running text wraps.

The toolbar says less before it runs over the page tabs: first the chords go,
then the words of every button but the one that starts work, and the AI usage
leaves out its bars, its names and its lesser window. A login that still does not
fit is counted in 「+N」, so in the smallest window the usage can be its mark and a
count.

The row of views over a file shares its line with the actions from 860px of
width; below that the actions move under it. A card of a worktree or a pull
request has its title at the left and its actions at the right end of the same
line; a worktree card narrower than 900px puts the actions on a line below.

Agents to choose from stand in one order wherever they are listed: Claude Code,
Codex, Antigravity, OpenCode, Grok Build (`WORKSPACE_LAUNCH_CHOICES`). A sentence
that names several of them keeps that order.

## Icons

`src/glyphs.rs` names the vocabulary. One action has one icon wherever it
appears.

- A plus starts a session or adds something. 「セッションを開始」 has it everywhere.
- ▶ sets going what is ready: a script, what the New session sheet and the
  broadcast sheet are set to, the automatic setup of the hooks, and a session
  that waits (今すぐ開始) or failed (再試行).
- A trash can deletes. A button with a cross closes something or takes it off the
  screen and deletes nothing. Beside words, the cross says that something is not
  there, such as a tool that was not found.
- An open folder shows a folder in Finder, or lets one be chosen.
- The side panel comes back with its own mark (`ICON_PANEL_SHOW`), and
  「パネルの配置を変更」 has another (`ICON_PANEL_PLACEMENT`).
- The marks of states are drawn by the app (`StatusMark`) on a session's mark,
  on its rows and tabs and in the counts of a project; a status chip, the state
  filters and Home's tiles use Phosphor glyphs for the states. The marks of the
  CLIs are their own artwork.
- An icon without words has them on hover.

## Dialogs

Every sheet, progress card and confirmation that stops everything else is drawn
by `src/ui/dialog.rs`: `dialog` is the veil and the card, and `dialog_title`,
`dialog_body`, `dialog_quote`, `dialog_rule`, `dialog_buttons` and
`dialog_escape` are its parts. A question asked on the page itself is a card
there, such as `delete_question`, and keeps Cancel left of the action too.

- It is 560px wide (820px for the folder picker) and starts a tenth of the way
  down the window. The title is `body-lg` in `text-strong`, with a cross at the
  right end. A progress card has a spinner before its title and no cross, because
  closing it stops nothing. One that says something failed has its title in
  `danger` behind a warning mark, and the cross.
- A list or a form too tall for the window scrolls, so that the buttons stay on
  screen.
- Every key goes to the front one (`dialog_in_front`), Enter as much as Esc. Esc
  closes it, unless a list or a menu is open or an input method is converting. A
  click outside closes only the command palette and the appearance picker, which
  hold nothing that could be lost.
- The answers stand at the right end of the last line, Cancel left of the
  action. An action that deletes or stops is `danger_button`.
- A confirmation closes once it is answered, and the result is a notice. A sheet
  somebody typed into stays until the work succeeds and shows the reason when it
  does not.
- What is typed goes to it and not to the terminal behind it, and while one waits
  for an answer no shortcut changes the page behind it.

## Words

These are the rules of the Japanese, which is the source; English and Korean are
in `src/i18n_tables.rs`.

- A sentence of a notice, of an empty list or of an explanation on a page ends
  with 「。」, unless a value or a reason put into it ends it, or 「…」 does for work
  still running. A question ends with 「？」. A heading, the line under a page's
  title, a label, a button and a hover hint of one sentence take no mark. The
  English and the Korean end with a full stop where the Japanese does.
- Names of controls are quoted with 「」, and parentheses are the full-width （）.
- A space stands between Japanese and Latin words (AI レビュー) and between a
  number and its unit: 5 分, 12 件. Saved names (「セッション1」) and the usage chips
  (「残85%」) are written as one.
- Three dots are written 「…」, a folder is 「フォルダ」, and 「worktree」 is in lower
  case.
- Numbers beside a name follow it (すべて 12), and pieces of metadata are
  separated by 「·」.

## Clients

The iPhone and iPad app and the web client draw with the dark theme only. Their
colour tokens have the values of the dark theme here
(`ios/OperonRemoteApp/Theme.swift`, `relay/public/styles.css`), which a test
checks; there `bg-window`, `bg-card`, `bg-terminal` and `fg-terminal` are
`window`, `card`, `terminal-bg` and `terminal-fg`. Controls and cards have the
same radii, except that a badge or a pill is a capsule there and a `.target` button keeps the system's shape. A text field is outlined in `border`, a card and a rule in
`border-subtle`. What a finger presses is 44pt or more, and the iPhone app's text
follows Dynamic Type. The working indicator keeps still when Reduce Motion is on.

Both draw a session's state in the colour the Mac does; only the counts of a
group of sessions take the group's colour. Selected looks as it does on the Mac
too: the fill and the `accent` line at the left of the open session's row and
under an open session's tab, the line alone under a tab inside a page, and the
`selection-border` line around a choice that is on. A session nobody has looked
at since it finished has a 7px `accent` dot before its name, where the Mac draws
the name in `text-strong`. What cannot be undone is asked on the spot, Cancel
left of the deed.

A session's CLI goes by the short name the Mac's rows have: Claude, Codex,
Antigravity, OpenCode, Grok.

In the iPhone and iPad app (`Theme.swift`):

- A button is `.target`, and `.prominentTarget` where it starts the work of the
  screen or answers a question. A capsule in a band is `pillLabel`, a text field
  `operonField`; a field in a system form and a search field stay the system's
  own, and the composer of a session has its own rounder outline. The system's
  paste button keeps the system's size.
- A key is neutral. A colour in its fill says that it stops or refuses
  (`danger`), approves (`success`) or needs a second look (`warning`), and its
  words are `text` on every one of them. The one exception is the Enter of the
  arrow pad, filled with `accent` and worded in `on-accent`.
- A sheet that only shows something has 「閉じる」 at the right and its other
  buttons at the left. A sheet somebody fills in has 「キャンセル」 at the left and
  the deed at the right.

A project's own colour marks its icon and edge and leaves the text readable.
