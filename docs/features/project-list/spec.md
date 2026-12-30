# Spec: プロジェクトの追加と一覧

## Behaviour
1. `Page::Project` is the session page with a project's detail in its centre (change 329); the toolbar has no page for projects and the session column is the one list of them (`docs/features/session-column/spec.md` behaviour 14). With `store.projects` empty it is where the app starts (`initial_page`) and its centre is the first-run view (`ui_first_launch`): heading 「まずはプロジェクトを開いてください」, the buttons 「プロジェクトフォルダを選択…」, 「フォルダなしでプロジェクトを作成…」 and 「ワークスペースをスキャン…」, a drag hint (with the `project.add` chord when bound), and a checklist 「最初のセッションを始める前に」 with two rows (tmux; at least one coding agent among Claude Code, Codex, Antigravity, OpenCode, Grok Build). When either is missing a 「セットアップ手順を開く」 button goes to Settings → Agents. Pinned by `starts_with_onboarding_until_a_project_exists`, `project_329_no_project_shows_the_first_launch_block`.
2. The first-run 「プロジェクトフォルダを選択…」, the column's 「プロジェクトを追加…」, ⌘O and the palette's 「プロジェクトフォルダを選択…」 open the folder picker (behaviour 14), not the macOS dialog. 「ワークスペースをスキャン…」 is in the first-run view, the column's + and empty-space menu, and the palette. The scan chooses its folder in the same sheet, titled 「スキャンするワークスペースを選択」. Pinned by `folder_317_every_entry_opens_the_picker`, `project_329_the_column_menu_offers_a_scan`.
3. A project's detail opens through `open_project_detail`: a project name in the column, the palette's 「プロジェクトを開く」 and project rows, ⌘2 (`open_chosen_project_detail`: the selected project, else the workspace's, else the first), 「プロジェクトを開く」 in the history, and adding a folder. It selects the project and makes it the workspace's, keeping the tab the detail last showed. 「ターミナルに戻る」 above the header, a session row, or the toolbar's 「セッション」 returns to the terminals. There is no card list and no 「パスを手入力」. Pinned by `project_329_a_name_in_the_column_opens_its_detail`, `project_329_every_way_in_opens_the_detail_on_the_session_page`, `project_329_back_to_the_terminal_from_the_detail`, `project_329_the_card_list_and_manual_entry_are_gone`.
4. A project name's secondary click in the column offers 「プロジェクトを削除…」, which opens that project's detail with the removal confirmation shown. Pinned by `project_329_a_heading_offers_removal_through_the_detail`.
5. Choosing delete sets `pending_project_removal`; the detail's header is followed by a danger-bordered card 「このプロジェクトを Operon から削除しますか？」 with 「記録だけを削除します。ファイル・ブランチ・worktree は残ります。」, then 「キャンセル」 and, at its right, 「Operon から削除」 (`danger_button`). The header's 「プロジェクトを削除…」 shows the same confirmation. The header's buttons are measured before its name: where their words would leave the name less than `PROJECT_NAME_LEAST` (160), 「プロジェクトを削除…」 and 「フォルダを関連付け…」 are their icons, with the words on hover (change 430). Removing the open project returns to the session page while projects remain, and to the first-run view when none does. Pinned by `the_project_detail_offers_deletion_and_confirmation`.
6. Several folders dropped at once, and a workspace scan that imports into an empty store, land on the session page with the column listing them. Pinned by `project_329_several_folders_land_on_the_session_page`.
7. Adding a folder (`register_project_folder`): the path must be a directory, is canonicalised, and the name is its last component. A folder already registered (same canonical path) is not duplicated: that project's detail opens and the notice is 「そのプロジェクトは追加済みのため、開きました。」. A new project is persisted; on success its detail opens on the Overview tab, notice 「プロジェクトを追加しました。」. Pinned by `a_projects_stored_path_is_canonical`.
8. Files or folders dropped while the keyboard is on a live terminal pane, with no sheet that takes folders in front, are not added: their paths are pasted into that pane, after what was half typed in it (`route_dropped_files`, `paste_into_terminal`; change 381). The folder picker takes a drop as its text and the launch sheet as its project; while the sheet for a project without a folder is open a drop is ignored. With none of these in front, dropping folders from Finder (`add_dropped_folders`) adds each one; non-folders are counted and ignored. With more than one folder, or any rejected/duplicate one, the page is the session page and the notice states how many were added, how many were registered/unsaveable and how many were not folders. Dropping no folder says 「Finder からフォルダをドロップすると追加できます。」. Pinned by `accepts_only_finder_folders_from_a_drop`, `text_input_381_a_drop_follows_what_is_half_typed`.
9. Workspace scan (`import_workspace`): the input must be a directory (else 「ワークスペースフォルダを選んでください。」); it runs as a background task keyed `WorkspaceScan`, depth 3, and finishes in `finish_workspace_import`. New repositories are named by their path relative to the scanned folder; repositories already registered are skipped. The notice reports the count imported, or that none was found within 3 levels, with a truncation wording when the visit limit was hit. Pinned by `workspace_scan_stops_at_its_global_visit_limit`.
10. `scan_git_repositories` returns sorted repository roots. A directory holding `.git` is a result and is not descended into; symlinks are not followed; `.git`, `node_modules`, `target`, `.next` are skipped. Pinned by `scans_only_git_repositories_in_workspace`.
11. `remove_project` deletes the project, its session records, native-session references and CLI handoffs from the store, then persists. It never touches files, branches or worktrees on disk. Selection and caches that referenced the project are cleared. Pinned by `test_remove_project_cleans_session_selection_and_path_cache`, `project_removal_waits_for_an_inflight_worktree_mutation`.
12. The launch sheet (「新しいセッション」) shares `register_project_folder` for its 「プロジェクトを追加…」/「フォルダを選択…」 entries and for dropped folders; it neither navigates nor opens the project page (`launch_projects`).
13. Project tabs, in order, with labels: 「概要」, 「変更」, 「worktree」, 「PR」, 「ファイル」, 「エージェント設定」, 「ナレッジ」 (`ProjectTab::all`). Counts on 変更, worktree, PR and ナレッジ come from caches only. Pinned by `the_project_page_has_six_tabs`, `tab_counts_come_from_the_caches`.
14. The folder picker (`ui_folder_picker`, change 317) is a dialog `DIALOG_WIDTH_WIDE` (820) wide. The sheet is titled 「プロジェクトフォルダを選択」, 「スキャンするワークスペースを選択」 for a workspace scan and 「関連付けるフォルダを選択」 for linking a folder. One row holds 「戻る」, 「進む」, 「上のフォルダへ」 and the path field; under it are a line saying what is wrong with the text (or that the folder does not exist yet), a sidebar of places and the child folders of the folder the text points into. At the foot, 「Finder で選ぶ…」 and, when the sheet may make a project without a folder, 「フォルダなしで作成…」 are at the left, 「キャンセル」 and 「開く」 at the right. Text ending in `/` lists that folder; otherwise the last component is a partial name and the parent's folders that start with it (ignoring case) are listed. Only `/…`, `~` and `~/…` are paths. Names starting with `.` show only when the partial starts with `.` or hidden folders are on (14a); a symlink to a folder is listed. A row click selects that folder (change 328); a double-click or ⌘↓ makes it the text; Tab extends the partial to what the matches share and closes a sole match with `/`. Pinned by `folder_317_input_splits_into_a_folder_and_a_partial_name`, `folder_317_listing_holds_child_folders_only`, `folder_317_rows_descend_and_tab_completes`, `folder_328_double_click_and_command_down_go_in`.
14a. The picker behaves like Finder (change 328). Each row shows how long ago the folder changed; the headings 「名前」 and 「変更日」 sort, a second click reversing (名前 starts ascending, 変更日 newest first; ties and unknown times by name, unknown last). ↑↓ move the selection, ⌘↑ goes up, ⌘[ / ⌘] and 「戻る」 / 「進む」 retrace moves (going in, up, a place, a drop; not typing). The sidebar offers ホーム, デスクトップ, 書類, ダウンロード under 「よく使う場所」 and up to six folders holding a project under 「プロジェクトの場所」, reading nothing from disk. 「隠しフォルダを表示」 / ⌘⇧. lists dot-folders. The order and the hidden choice are saved in the store (`Store::folder_picker_view`) and survive a relaunch (change 346). The new keys wait for a conversion, the creation question and a folder being made. Pinned by `folder_328_listing_carries_modified_times`, `folder_328_rows_sort_by_name_or_modified`, `folder_328_arrow_keys_move_the_selection`, `folder_328_back_and_forward_retrace_moves`, `folder_328_sidebar_lists_usual_and_project_places`, `folder_328_hidden_folders_show_on_request`, `folder_328_new_keys_wait_for_the_ime_and_the_question`. Each heading stands over its own column, pinned by `picker_430_the_headings_stand_over_their_columns`.
15. In the picker, 「開く」 (Enter) on a selected row registers that folder (change 328, pinned by `folder_328_a_click_selects_and_enter_opens_it`); with none selected, on an existing typed folder it registers it as behaviour 7 does and closes the picker. On a path that does not exist the button is 「フォルダを作成…」: it asks 「「{path}」を作成しますか？」, and only 「作成して開く」 (beside 「やめる」, which withdraws the question) makes the folder and its missing parents (on a background thread, the sheet showing 「作成中…」) and registers it. 「Finder で選ぶ…」 opens the macOS dialog instead, and cancelling it brings the picker back with its text, listing, selection and history (change 328, pinned by `folder_328_a_cancelled_finder_returns_to_the_sheet`); 「キャンセル」, the × and Esc close with no notice. A folder dropped while the picker shows becomes its text. Pinned by `folder_317_opening_a_typed_folder_adds_the_project`, `folder_317_a_missing_folder_is_created_only_after_confirmation`, `folder_317_finder_is_still_reachable`, `folder_317_cancel_changes_nothing`, `folder_317_a_dropped_folder_fills_the_path`.
16. The picker opens beside the most recently added project, or at `~/` when there is none or macOS guards that folder; it does not open while the restore progress card or the modal of a failed launch shows. Pinned by `folder_317_opens_at_home_rather_than_in_a_guarded_folder`, `folder_317_opens_over_no_other_modal`.
17. The session page's column opens the picker with `FolderPickerTarget::SessionColumn` (its + menu, a right-click on its empty space or a project name, and its empty state's 「プロジェクトを追加…」). A folder opened there is registered as behaviour 7 does, but the page stays the session page, and the project is unfolded in the column and made the workspace's project (`apply_column_project_folder`, `docs/features/session-column/spec.md` behaviour 16). A group heading's 「プロジェクトを追加…」 opens it with `FolderPickerTarget::Group` instead: the folder is handled the same way, then filed into that group (`apply_group_project_folder`, change 370; session-column behaviour 23). Pinned by `column_319_a_project_added_from_the_column_stays_on_the_session_page`, `column_319_a_registered_folder_is_unfolded_and_chosen`, `change_370_a_project_added_from_a_group_joins_it`.
18. The 「未分類」 project of the session column (change 330, `UNSORTED_PROJECT_ID`) is a store record at the home folder but no project here: `registered_projects` leaves it out of the first-launch check, the folder picker's start and places, the launch sheet's project choices, ⌘N and ⌘2 fallbacks, port ownership and orphan-terminal adoption, and it opens no detail. Adding the home folder by hand registers a real project beside it. Pinned by `unsorted_330_is_left_out_of_every_project_list`.
19. Change 406. The project detail header shows the project's 28×28 icon badge (`PROJECT_DETAIL_ICON_SIZE`) beside its name and opens the shared appearance picker from a click on the badge, from the header's icon button (hover 「アイコンと色を変更」) or from 「アイコンと色を変更…」 in the project name's context menu. The header also renames the project (a double-click on the name, its context menu's 「名前を変更」, or the icon button with that hover); the context menu offers 「フォルダ名に戻す」 for a renamed folder project, and a folder project has a 「Finder で表示」 button. A rename is saved for a project with or without a folder; an empty name keeps the old one (「プロジェクト名は空にできません。前の名前のままにしました。」). Pinned by `rename_430_a_project_without_a_folder_keeps_its_new_name`.
20. Change 410. A project may be created by name without a physical folder (`register_pathless_project`, stored as `path: PathBuf::new()` without modifying `Project` in `src/models.rs`, distinct from `UNSORTED_PROJECT_ID`). Creation opens the IME-safe modal sheet `ui_pathless_project_sheet` (one name field, at most 80 characters) from the first-run view (「フォルダなしでプロジェクトを作成…」), the session column's `+`, empty-space menu and empty state (`ColumnAdd::PathlessProject`), a group heading menu (`PathlessProjectTarget::Group`), the launch sheet's project picker and empty state (`LaunchProjectPick::NewPathless`), and the folder picker footer (「フォルダなしで作成…」). Sessions in a pathless project run in the home folder (`~`) with `auto_approve` forced off; repository/folder scanning (Git, worktrees, PRs, files, skills/rules, knowledge, ports, CLI scan, orphan adoption, `.operon/run.sh`, terminal path scanning) is disabled via `folder_projects` and `Project::has_folder`. The detail overview and folder-backed tabs offer 「フォルダを関連付け…」 (`FolderPickerTarget::LinkProject`, `link_project_folder`) to attach a real directory later (rejecting non-folders and folders already registered to another project, clearing per-project caches, and keeping `~` in `session_launch_roots` so older sessions can still relaunch).

## States
- Empty: first-run view above, in the centre of the session page beside the column's 「プロジェクトがありません。」.
- Not a folder: 「既存のフォルダを選んでください。」 and nothing is added.
- macOS dialog cancelled from the picker's 「Finder で選ぶ…」: the picker comes back and nothing is said (change 328). The in-app picker cancelled: nothing is said.
- Picker, text that is not a path: 「/ または ~ で始まるパスを入力してください。」, no listing asked, primary off. A file: 「これはフォルダではありません。」, primary off. Pinned by `folder_317_a_relative_path_or_a_file_opens_nothing`.
- Picker, listing not back: 「読み込み中…」. No child folder: 「フォルダはありません。」 or 「一致するフォルダはありません。」. Denied: 「このフォルダは読み取れません。」. Listed folder missing: 「この場所はまだありません。」. Pinned by `folder_317_listing_says_what_the_typed_path_is`.
- Picker, a folder with more than 5 000 entries: the rows read so far and 「項目が多いため、先頭の {count} 件だけを読みました。パスを最後まで入力すれば開けます。」. Pinned by `folder_317_listing_stops_at_its_entry_limit`.
- Picker, a listing for text no longer in the field is dropped and the current text asked. Pinned by `folder_317_a_stale_listing_is_not_shown`.
- Folder cannot be created: 「「{path}」を作成できませんでした: {error}」, the picker stays open, nothing is registered.
- Picker, a path the disk will not answer for (under a file, or under a folder that may not be looked into): 「このパスは確認できません。」, primary off, creation not offered. Pinned by `folder_317_a_path_that_cannot_be_checked_is_not_created`.
- Picker, Japanese input: while a conversion is open Enter, Esc and Tab are the IME's, and the Enter that confirms it opens nothing. Pinned by `folder_317_an_ime_enter_does_not_open_the_folder`.
- Picker, Tab on `~` completes under the home folder (`~/name/`), and does nothing on a listing cut at the ceiling. Pinned by `folder_317_tab_on_a_bare_tilde_keeps_a_path`.
- Scan already running: 「ワークスペースのスキャンは実行中です。」.
- Scan found nothing: 「3 階層以内に新しい Git リポジトリは見つかりませんでした。」; when also truncated, a variant asking to narrow the folder.
- Scan truncated with results: the import notice adds that some folders may have been omitted.
- Removal refused while a session of the project is Starting, Active, Queued or Unknown: 「実行中のセッションを停止または完了してください。」.
- Removal refused while a worktree mutation of the project runs: 「worktree 操作の完了を待ってください。」.
- Persist failure on add, import or remove: the in-memory store is restored to its previous value.

## Invariants
- Adding or removing a project never writes inside a project folder. A folder that does not exist is created, empty, only after the person confirms in the picker (change 317).
- The picker reads the disk only on background threads (`list_folder`, at most `FOLDER_PICKER_ENTRY_LIMIT` = 5 000 entries of one folder, never recursive) and lists a macOS-guarded folder only when the person typed or clicked into it.
- Two projects never share a canonical path.
- The workspace scan depth is 3 and its visit budget is `FILE_SCAN_VISIT_LIMIT` (100 000 directory entries); it never follows symlinks.
- Folder pickers are not opened from inside a draw pass on the launch sheet; the choice is applied the next frame.
- Removing a project waits for in-flight worktree work and for live sessions; it is never forced.
- Tab counts do no work in the frame (they read caches).

## Seen in the running app
`python3 scripts/verify-app.py run project-list` starts the built application apart from the person's data, follows these steps, and keeps a picture and the window's tree for each (change 314). One `verb words` per line; the words are what the screen shows.

    start project
    click 検索・操作
    click プロジェクトを開く
    see verify-demo
    see ターミナルに戻る
    shot projects
    click 検索・操作
    click プロジェクトフォルダを選択…
    see プロジェクトフォルダを選択
    see Finder で選ぶ…
    see よく使う場所
    see 名前
    see 隠しフォルダを表示
    shot folder-picker
    click 変更日
    shot folder-picker-by-date

## Code and tests
- Symbols:
- `src/app/screens.rs::ui_project_centre`, `ui_first_launch`, `ui_project_detail`: the centre of `Page::Project`: the first-run view, or 「ターミナルに戻る」, the header, the delete confirmation and the tab row.
- `src/app.rs::open_project_detail`, `open_chosen_project_detail`, `Page::has_session_column`: the ways into the detail (change 329).
- `src/app/pathless_project.rs::try_add_project_path`: add or open an existing project and set the notice.
- `src/app/pathless_project.rs::add_dropped_folders`: drop handling and the summary notice.
- `src/app/pathless_project.rs::register_pathless_project`, `ui_pathless_project_sheet`, `apply_pathless_project_for_target`, `ui_pathless_overview`, `ui_pathless_tab_placeholder`: pathless project creation, IME-safe modal, target routing, and detail placeholders (change 410).
- `src/app/launch_projects.rs::import_workspace` and `finish_workspace_import`: scan task and its import and notice.
- `src/app/launch_projects.rs::link_project_folder`: attach a directory to a pathless project later (change 410).
- `src/app.rs::remove_project`: guarded removal of a project's records.
- `src/app.rs::ProjectTab`: tab order, labels, `project_tab_count`.
- `src/app/launch_projects.rs::register_project_folder`: shared folder registration (`RegisteredProject`).
- `src/app/project_rename.rs::ui_project_detail_header` and `src/app/project_appearance.rs::open_appearance_picker`: project detail header 28×28 icon badge and appearance picker trigger (change 406).
- `src/app/folder_picker.rs::ui_folder_picker`: the picker sheet; `list_folder`, `split_folder_input`, `folder_completion`, `folder_picker_start` are its pure parts; `submit_folder_picker` and `confirm_folder_creation` its two presses.
- `src/config.rs::FOLDER_PICKER_ENTRY_LIMIT`: listing ceiling.
- `src/git.rs::scan_git_repositories_with_limit`: the bounded repository walk.
- `src/models.rs::Project`: persisted project (id, path, name, added_at).
- `src/config.rs::FILE_SCAN_VISIT_LIMIT`: scan visit budget.
- Tests:
- `starts_with_onboarding_until_a_project_exists`: first-run state until a project exists.
- `reports_supported_agent_readiness_from_cached_tool_state`: the agent readiness the checklist reads.
- `accepts_only_finder_folders_from_a_drop`: drops keep folders and count the rest.
- `scans_only_git_repositories_in_workspace`: scan results and depth.
- `workspace_scan_stops_at_its_global_visit_limit`: the visit ceiling and truncation flag.
- `the_project_detail_offers_deletion_and_confirmation`: the detail's removal confirmation.
- `project_329_a_name_in_the_column_opens_its_detail`, `project_329_every_way_in_opens_the_detail_on_the_session_page`, `project_329_back_to_the_terminal_from_the_detail`: the ways into the detail and back.
- `project_329_the_column_menu_offers_a_scan`, `project_329_a_heading_offers_removal_through_the_detail`: scan and removal in the column's menus.
- `project_removal_waits_for_an_inflight_worktree_mutation`: removal refused during worktree work.
- `test_remove_project_cleans_session_selection_and_path_cache`: selection and caches cleared on removal.
- `a_projects_stored_path_is_canonical`: stored path is canonical.
- `the_project_page_has_six_tabs`: pins the seven tab labels in order (name is historical).
- `launch_294_registered_folder_is_switched_to`: an already registered folder is selected, not duplicated, from the sheet.
- `launch_294_not_a_folder_leaves_the_sheet_as_it_was`: a non-folder changes nothing.
- `backlog_346_column_scan_opens_picker_and_imports_workspace`: column scan opens the in-app folder picker and imports the workspace.
- `model_check_backlog_346_folder_picker_view_survives_saves_downgrades_and_relaunches`: folder picker sort and show-hidden preferences persist across restarts.
- `project_appearance_sidebar_and_picker_ui_flow`: clicking the project detail header icon opens the appearance picker for that project (change 406).
- `pathless_project_creation_persists_and_rejects_blank_names`, `pathless_project_targets_route_column_group_and_launch_sheet`, `pathless_project_sheet_respects_ime_enter_and_escape`, `pathless_project_home_isolation_and_move_semantics`, `pathless_project_link_folder_validates_clears_caches_and_keeps_relaunch`, `pathless_project_ui_menus_and_detail_placeholders`: pathless project creation, IME safety, routing, home isolation, folder linking, and UI placeholders (change 410).

## Decisions inherited
- Change 044: delete was confirmed in place on the card; since change 329 it is confirmed in the detail, which the column's 「プロジェクトを削除…」 opens.
- Change 093: seven tabs, counts only where a count is information (changes, worktrees, PRs, knowledge), computed from caches.
- Change 158: a project with no sessions offers to start one instead of an empty page.
- Change 166: an empty project says the start once, not twice.
- Change 294: a folder that is not yet a project can be registered from the launch sheet through the same registration as this page.
- Change 317: one in-app picker for typing, walking and creating a project folder, opened from this page and the launch sheet; one level listed rather than a tree, creation confirmed and never `git init`; the macOS dialog kept behind 「Finder で選ぶ…」.
- Change 311: the session column opens projects folded.
- Change 329: projects no longer have a page of their own. The column is the one list, a name opens the detail in the centre, scan and removal moved to the column's menus, and the card list and 「パスを手入力」 went: the picker of change 317 takes a typed path.
- Change 034: documents belong to a root, not to a project, so a project's folder is not the only place a file may live.
- Change 092: the launch form moved out of the Overview tab into its own sheet.
