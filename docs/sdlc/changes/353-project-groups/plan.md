# Plan: project groups in the session column

- **Spec**: docs/features/session-column/spec.md, item 20
- **Approved**: pending (the request: 「プロジェクトをまとめるグループにしたい。グループも生成してプロジェクトをD&Dで移動できるようにして」)
- **Status**: implemented, awaiting the person's look at the screen

## What the person asked for

Groups that gather projects in the session page's column, created from the
column, with projects moved into and out of them by drag and drop.

## Files that change

| File | Change |
|---|---|
| `src/app/project_groups.rs` | New: `ProjectGroup`, the column tree and its moves, drop geometry, the group heading, create/rename/delete/fold. |
| `src/ui/session_tree.rs` | `SessionArrangement::groups`; `ColumnDrag::Group`. |
| `src/app/session_order.rs` | `SidebarLine` in the view cache, groups in its fingerprint, `commit_session_arrangement` keeps group ids, the terminal page's project drop goes through the tree. |
| `src/app/screens.rs` | `ui_workspace_projects` draws group headings and indented members, and lands project and group drags. |
| `src/app/column_add.rs` | 「グループを作成」 (`ColumnAdd::Group`). |
| `src/app.rs`, `src/glyphs.rs`, `src/i18n_tables.rs` | Rename state, `ICON_GROUP` / `ICON_ADD_GROUP`, English and Korean rows. |
| `docs/features/session-column/spec.md`, `docs/features/index.yaml`, `docs/features/domains.yaml` | Item 20, the module's place in the catalogues. |
| `CHANGELOG.md`, `src/tests.rs` | The entry; the four `change_353_*` tests. |

## Shape

- **Persisted beside the order, not in the store.** `SessionArrangement`
  (`session-order.json`) gains `groups: Vec<ProjectGroup>` with
  `#[serde(default)]`, so an older file reads with no groups and the store's
  shape does not change. A group's id stands in `projects` where its heading is
  drawn, followed by its members, so the terminal page's flat list and every
  other reader of `sort_column_projects` keep grouped projects together.
- **One tree, one move.** `column_tree` builds the top-level items (projects
  and groups with members); `move_in_tree` moves a project or a group to a
  `ColumnDrop`; `write_column_tree` writes members and the flattened order.
  Every edit — drag, menu, delete — goes through it.
- **Drop geometry.** Inside a group's block below the middle of its heading,
  a project joins the group among its drawn members (a folded or empty group
  outlines and takes it last); elsewhere it lands among the top-level items.
  A group moves among top-level items only.
- **Creation and edits.** 「グループを作成」 in the column's + and empty-space
  menu; rename by double-click or menu; 「グループを削除」 keeps the members in
  place, so it does not ask; a project's menu offers 「グループへ移動」 and
  「グループから外す」.

## Tests

`change_353_tree_moves_projects_into_out_of_and_among_groups`,
`change_353_drop_geometry_reads_the_group_block`,
`change_353_groups_persist_and_old_files_still_load`,
`change_353_dragging_a_project_onto_a_group_heading_files_it` (a real drag
through egui frames, the indent, and folding). The last caught the sidebar
cache not hashing the groups, so a fold did not redraw.
