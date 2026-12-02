# Intent: a session is bound for life to the project it was started in

- **Status**: approved
- **Opened**: 2026-12-02

## Problem

The person asked (2026-12-02):

> セッションに属さないターミナルを開きたいだけならどうしたらいいんだろう。一時的用途で気軽に開けない気がする

and, after the agent explained that every terminal is a record under a chosen
project:

> 今はプロジェクトの中にターミナルを作ると思うけ、気軽に作ったセッション（ターミナル・CLIなど）にD&Dやプロジェクト名に付与することが気軽にできるようにしたい。そうすることで自由自在に他のセッションやプロジェクトへD&Dで移動することができて簡単に利用できる。

Today a terminal or an agent CLI can only be started after choosing a project,
and it stays under that project for as long as it exists. A row in the
session column can be dragged only among its own project's rows. A terminal
opened for a quick look somewhere has to be filed under some project first,
and a session that turned out to belong to another project cannot be moved
there.

## Who feels it, and when

- A person who wants a shell for a minute — to run a command, check a path,
  try a tool — and has no project in mind. They pick an arbitrary project, and
  the terminal sits among that project's work.
- A person who started a Claude Code or a terminal under one project and then
  realises the work is for another. The row stays under the first project, and
  the second project's group does not show it.

## Desired outcome

Answers the person gave to the agent's questions (2026-12-02), each chosen
from the options offered:

- Where a casual session starts: 「未分類グループ」 — a 「未分類」 group at the top
  of the column, whose start offers a terminal or a CLI at once, running in the
  home folder.
- What a move does: 「所属だけ移す」 — the session is listed under the project it
  is dropped on; its shell or CLI keeps running in the folder it started in,
  and resuming its conversation keeps working.
- 「他のセッションへD&D」 meant 「ペインのタブ移動」 — tabs moved among panes,
  which already exists within a project's workspace.

Observable afterwards:

1. From the 「未分類」 group a person starts a terminal or a CLI in one step,
   without choosing a project or a folder, and it opens in a pane.
2. Dragging a session row onto another project's heading lists it under that
   project, both in the column and among that project's tabs, and it is gone
   from where it was.
3. The moved session keeps running; after Operon restarts it is restored and
   relaunches as before.
4. The same move is available without dragging, from the row's right-click
   menu. (Proposed by the agent, not asked for; the person approves it with
   the screen.)

## Constraints this change inherits

- macOS only; `eframe`/`egui` 0.37 immediate-mode GUI.
- User-facing text is Japanese; code, comments, and docs are English.
- The persisted store is on real machines. An older Operon must still read a
  store this version wrote.
- A launch path passes the existing gates; a working directory is still one a
  registered project owns.

## Systems likely affected

`src/app.rs`, `src/app/screens.rs`, `src/app/session_order.rs`,
`src/app/launch_menu.rs`, `src/ui/session_tree.rs`, `src/tmux.rs`,
`src/git.rs`, `src/knowledge.rs`, `src/config.rs`, `src/i18n_tables.rs`.

## Open questions

None left: the three above were answered by the person.

## Not in scope

- Icons in the column's right-click menus — the person asked for them in the
  same message; it is change 331, its own route.
- Changing a running session's working directory on a move (`cd`).
- A terminal with no record at all, which disappears when closed.
- Dragging a tab from one project's workspace into another's pane.
