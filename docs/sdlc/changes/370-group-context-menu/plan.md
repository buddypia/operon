# Plan — Change 370: Create from a group's menu; one order for the column's menus

## Goal
1. A group heading's right-click menu creates: 「新しいセッション…」 (when
   the group holds a project) opens the 新しいセッション sheet on the group's
   project in use, else its first; 「プロジェクトを追加…」 opens the folder
   picker and files the added project into that group, unfolding it.
2. The column's menus read in one order — create, edit, move, then close or
   delete — with separators between the sections.

## Files that change

| File | Role |
|---|---|
| `src/app/project_groups.rs` | Group menu: creation rows, separators |
| `src/app/column_add.rs` | `ui_group_add_items`, `apply_group_add`, `apply_group_project_folder`; separator before 「グループを作成」 |
| `src/app/folder_picker.rs` | `FolderPickerTarget::Group` |
| `src/app/project_rename.rs` | Project menu order |
| `src/app/screens.rs` | Row and tab menus: 「閉じる」 last via `menu_close_item` |
| `src/ui/widgets.rs` | `menu_close_item` |
| `src/tests.rs` | Three new tests |
| `docs/features/session-column/spec.md` | Requirement 23; 11, 14, 20 follow |
| `docs/features/project-list/spec.md` | Requirement 17: the group's picker target |
