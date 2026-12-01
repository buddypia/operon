# Intent: projects live on a page of their own, apart from the sessions that run in them

- **Status**: approved
- **Opened**: 2026-12-01

## Problem

The person asked (2026-12-01):

> プロジェクトとセッションをわざわざ別ページに分ける意味なんてあるかな？

The agent answered that the separate projects page has little reason left: the
same projects are listed in three places — the home page's 「プロジェクトから始める」,
the projects page's cards, and the session page's left column — and the column
already groups sessions by project, folds, reorders, chooses a project and adds
one (change 319). What only the projects page has is a project's detail tabs
(概要・変更・worktree・PR・ファイル・エージェント設定・ナレッジ), removing a
project, scanning a workspace, typing a path by hand, and the first-launch
checklist. The agent proposed folding the page into the session page: the
column as the one list of projects, a project's name opening its detail in the
centre the way 「履歴」 already replaces the terminal, scan and removal moved to
the column's menus, and the first-launch checklist kept where a person with no
project lands. The person answered:

> ならば統合しよう。

Today, looking at a project's changes or files means leaving the session page
for another page with no column, finding the project among cards, and coming
back to the session page to reach its terminals again. The toolbar offers two
neighbouring destinations, プロジェクト and セッション, whose difference a person
has to learn.

## Who feels it, and when

- A person running agents on the session page who wants to look at a project's
  diff, worktrees or files: every time, they switch page, lose the column of
  sessions, pick the project again from a card, and switch back.
- A new person reading the toolbar: プロジェクト and セッション look like two
  places to work, and the projects page's card list is a fourth listing of the
  same folders.

## Desired outcome

- The toolbar has ホーム and セッション, and no プロジェクト.
- On the session page, clicking a project's name in the left column shows that
  project's detail — its name, path, and the seven tabs as today — in the
  centre, with the column still on the left. 「ターミナルに戻る」, clicking a
  session, or the toolbar's セッション brings the terminals back.
- ⌘2 (「プロジェクトを開く」) and every other way that used to open a project on
  the projects page — the palette, a project added, a history row's 「worktree」, a file
  opened from the palette — open that project's detail on the session page.
- Scanning a workspace is offered from the column's + and its empty-space menu;
  removing a project is offered from a project heading's right-click menu and
  from the detail's 「削除…」, with the same confirmation as today.
- A person with no project still lands on 「まずはプロジェクトを開いてください」
  with the first-launch checklist.

## Constraints this change inherits

- macOS only; `eframe`/`egui` 0.37 immediate-mode GUI: no file-system call in
  a draw path.
- User-facing text is Japanese, with rows in every language table.
- Sizes come from the type scale and buttons from the helpers in `DESIGN.md`.
- No persisted shape changes; a keymap file that binds `page.projects` keeps
  working.

## Systems likely affected

`src/app.rs` (`Page`, the central panel, navigation callers),
`src/app/screens.rs` (toolbar, project detail, column heading menu),
`src/app/column_add.rs`, `src/app/keymap.rs`, `src/app/folder_picker.rs`,
`src/app/toast.rs`, `src/i18n_tables.rs`, and the feature documents and screen
flow for `project-list`, `project-overview`, `session-column`, `keybindings`,
`app-shell`.

## Open questions

None left open. The agent's own defaults, recorded in `state.yaml`: ⌘2 keeps
its action id and label and now opens the chosen project's detail; the 「パスを
手入力」 panel goes, because the folder sheet of change 317 takes a typed path
and the macOS dialog for a scan takes one with ⌘⇧G.

## Not in scope

- Renaming プロジェクト to ワークスペース.
- Changing what any of the seven detail tabs shows.
- Changing the home page's project list.
