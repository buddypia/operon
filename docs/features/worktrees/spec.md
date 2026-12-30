# Spec: worktree とセットアップ

## Behaviour
1. The 「worktree」 tab (`ProjectTab::Worktrees`, `ui_worktrees`), which shows the number of worktrees (the main one included) once they are read, opens with the line 「別ブランチの作業フォルダで、複数のセッションを並行できます。」 and a refresh button at its right end. Below it are the branch-name input (hint 「新しいブランチ名（例: feature/my-change）」), the button 「worktree を作成」 and the line 「作成した worktree が次のセッションの作業フォルダになります。」, then the list from `git worktree list --porcelain`, one card per worktree. A card names 「メインの worktree」 or 「追加の worktree」 with the branch, or 「detached HEAD（ブランチ未設定）」, at the left, its actions at the right end of the same row, and the folder path below; a card narrower than 900 puts the actions on a row below. The actions, left to right: 「この場所で新しいセッション」, the icon button 「Finder で表示」, the menu 「外部エディタで開く」, and for non-main worktrees 「メインラインにマージ…」 (only with a branch) and 「削除…」. Pinned by `lists_main_and_linked_git_worktrees`, `worktree_430_the_actions_stand_at_the_right`.
2. Creating (`create_worktree_from_mainline`) resolves the mainline in order: `refs/remotes/origin/HEAD` target, `refs/remotes/origin/main`, `refs/remotes/origin/master`, `refs/heads/main`, `refs/heads/master`, each verified to resolve to a commit. The base is passed fully qualified with `--no-track`. The destination is `<project parent>/<project name>-worktrees/<branch>` with characters other than ASCII alphanumerics, `-`, `_`, `.` replaced by `-`. Pinned by `detects_the_base_ref_from_origin_head`, `refuses_to_create_a_worktree_with_no_detectable_base`, `qualifies_the_base_ref_so_a_tag_cannot_win`.
3. A name is taken when the branch exists, the destination exists or a registered worktree holds the path; the next free `name-2`, `name-3`… is used. After creation `branch.<name>.base` is written to git config and `push.autoSetupRemote` is set when unset. The result names the created branch and its base. Pinned by `numbers_the_second_worktree_of_the_same_name`, `skips_a_name_whose_branch_exists_without_a_worktree`, `records_the_creation_base_in_git_config`, `leaves_an_existing_push_autosetupremote_alone`.
4. Removal (`remove_worktree`) refuses while any session reserving that worktree is starting, active or queued; otherwise runs `git worktree remove <path>` (30 s), after a confirmation inside that worktree's card (`delete_question`): 「この worktree を削除しますか？」, 「未コミットの変更があると Git が拒否します。ブランチは残ります。」, then 「キャンセル」 and the destructive button 「worktree を削除」. Git's refusal on uncommitted changes is shown (「Git が削除を拒否しました: …」). The main worktree is never removed. The branch is kept.
5. Landing (`git_land_worktree`, dialog 「worktree をメインラインにマージ」 with 「現在の worktree の変更をメインラインにマージします。」, the rows 「マージ元」 and 「マージ先」, a checkbox 「マージ成功後に worktree とブランチを自動で削除する」 on by default, 「キャンセル」 and 「マージを実行」; while it runs the notice is 「worktree をメインラインにマージしています…」) runs `git merge --no-ff --no-edit -- <branch>` in the main checkout. On success the notice states branch, mainline and commit count, and, if chosen, `git worktree remove` and `git branch -d` follow. Pinned by `refuses_to_land_over_a_merge_already_in_progress`, `landing_and_the_projects_other_git_writes_wait_for_each_other`, `landing_waits_for_a_session_in_the_main_checkout`.
6. The same landing is offered as 「worktree をメインラインにマージ…」 in the terminal menu of a session in a linked worktree whose branch is known. A session in the project folder is not offered it, because there is no worktree to merge. Pinned by `merge_430_only_a_worktrees_session_offers_it`.
7. A failed merge of any kind (non-zero exit, timeout, spawn error, a conflict) takes one path (`undo_failed_landing`): the merge is aborted and the mainline restored to its prior commit. A conflict names up to 10 files plus 「ほか {n} 件」. Pinned by `a_conflicting_landing_is_aborted_and_names_the_files`, `a_landing_stopped_by_a_hook_is_undone`, `a_landing_that_cannot_be_undone_says_so`, `a_landing_that_left_the_tree_changed_is_not_called_unchanged`.
8. After creating a worktree, if `.operon/setup.sh` exists in it (≤ 64 KiB) a card 「このリポジトリのセットアップを実行しますか？」 below the list on the worktree tab shows the first 8 lines and 「… 全 {n} 行」 with the checkbox 「内容が変わるまで、今後は確認しない」 (ticked at first) and the buttons 「実行しない」 and 「実行する」. 「実行する」 re-reads the file; if the digest equals the shown one, the bytes are saved under the approved-scripts directory beside the store, named by digest, and run in a dedicated session through `bash -c '. "$approved"'` with `$0` set to the repository path. A changed file asks again; a vanished or oversized one does not run (「{path} を読み直せませんでした。実行していません。」). When the run ends the notice is 「セットアップが完了しました。」, 「セットアップが終了コード {n} で終わりました。セッションを開いて確認してください。」 or 「セットアップがどう終わったか読み取れませんでした。セッションを開いて確認してください。」. Pinned by `reads_a_setup_script_and_its_digest`, `treats_a_missing_setup_script_as_nothing_to_do`, `refuses_a_setup_script_past_its_byte_ceiling`, `rechecks_the_setup_script_at_the_moment_of_running`, `a_setup_script_runs_end_to_end_in_a_path_with_a_space`.
9. A remembered approval is the pair (project, digest) kept in the setup-trust sidecar; any edit changes the digest and asks again. An unreadable trust file means nothing is approved. Pinned by `approves_a_setup_script_per_project_and_per_content`, `an_edited_setup_script_is_not_the_one_that_was_approved`.
10. If the repository commits `.operon/run.sh`, the session terminal menu offers 「実行スクリプト（.operon/run.sh）を起動…」, which opens 「実行スクリプトの確認」 (「.operon/run.sh を実行しようとしています。」, 「内容を確認してから承認してください。」, the first 8 lines and 「… 全 {n} 行」, 「キャンセル」, 「承認して実行」). Approval re-reads the file: a changed digest runs nothing and shows the new content under 「{path} の内容が変わったため実行しませんでした。もう一度確認してください。」, and a file that cannot be read says 「{path} を読み直せませんでした。実行していません。」. The approved copy runs in a terminal with agent kind `script`; 「実行スクリプトを停止」 stops it; it is not started twice while running. Every run asks again. Pinned by `test_run_script_discovery_and_preview`, `a_running_run_script_is_not_started_twice`, `the_run_script_and_the_templates_are_read_off_the_frame`, `dialog_430_the_run_script_says_what_is_not_shown`.
11. Checkpoints: for a session with a working folder other than the home folder (a linked worktree or the project folder itself), the `···` menu of the session header has a section 「チェックポイント」 with 「手動チェックポイントを作成」, which notices 「チェックポイントを作成しました。」 or 「チェックポイントを作成できませんでした: {error}」, and the submenu 「チェックポイントへロールバック」 with the newest 5 entries 「{summary}（ターン {turn}）」 (choosing one rolls back: 「チェックポイントへロールバックしました。」 or 「チェックポイントへロールバックできませんでした: {error}」), each with 「差分をコピー」 (notice 「差分をコピーしました。」 or 「差分をコピーできませんでした: {error}」). A checkpoint is a commit of that folder built with a temporary index, stored under `refs/operon/checkpoints/<session id>/<turn>`; the user's index is untouched. The number is one more than the highest among those refs, and the ref is only ever created, so a checkpoint taken after a relaunch or beside another replaces none (change 381). With the status hooks on, one is captured at each request. Rollback runs `git checkout <full commit id> -- .` and leaves later-created files; the diff copy is bounded to 1 MB. Only a full commit id is accepted. Pinned by `test_checkpoints_create_list_restore_diff`, `a_checkpoint_is_named_by_a_whole_object_id`, `a_checkpoint_diff_is_copied_from_a_background_thread`, `a_relaunched_app_never_moves_an_existing_checkpoint_ref`, `runtime_381_rollback_points_made_side_by_side_are_all_kept`.
12. Listening ports (`ui_session_ports`): the session header shows a badge for the listeners in this session's folder (`:{port} {process}` for exactly one, 「{n} ポート稼働中」 for several; with none there but some elsewhere in the project, 「プロジェクトで {n} ポート稼働中」; a split pane has no badge, and a header without room for the whole badge leaves it out), and a menu with sections 「この作業フォルダ」 and 「プロジェクト内のほかの場所」, each port with a button that opens it in the browser (hover 「ブラウザで開く: {url}」) and a 「URL をコピー」 icon; a row of the second section also names its folder (「プロジェクトのルート」 for the root). 「このプロセスを停止…」 opens the sheet 「ポートを停止」 (「:{port} {process} を停止しますか？」, the facts of item 16, 「終了シグナル（SIGTERM）を送ります。Operon の外で起動したプロセスも含まれます。」, 「キャンセル」), confirmed with 「停止」. Pinned by `ports_262_menu_sections_name_folders_and_offer_stop`.
13. A port is credited to the deepest of a session worktree, a project worktree or the project root that contains the listener's working directory (from `lsof`). Pinned by `attributes_a_port_to_the_deepest_worktree_that_contains_it`.
14. Stopping re-checks that the same process still listens on that port, sends SIGTERM, then confirms it is gone; the notice is one of 「{process} を停止しました（:{port}）。」, 「{process} に停止を求めましたが、まだ :{port} で動いています。」, 「{process} に停止を求めましたが、止まったか確かめられませんでした。」, 「:{port} はもう {process} が使っていないため、何もしませんでした。」, 「ポートの持ち主を確かめられなかったため、停止しませんでした。」, 「このプロセスは停止できません。」, or 「{process} を停止できませんでした: {error}」. Pinned by `ports_262_stop_sequence_checks_before_signalling`, `ports_262_stop_never_reports_stopped_without_seeing_it_gone`, `ports_262_stop_refuses_operon_and_init`.
15. Each listed port shows who started it, when, and with what (change 318). The scan runs `/bin/ps` twice for every listed PID at once — `-ww -o pid=,ppid=,etime=,lstart=,command=` under `LC_ALL=C`, and `-E -ww -o pid=,command=` — and keeps the parent PID, the start (`MM/DD HH:MM` and how long ago), the command line redacted (`NAME=value` and `--flag value` whose name holds KEY/TOKEN/SECRET/PASSWORD/PASSWD/AUTH/CREDENTIAL/COOKIE, the word after `Bearer`/`Basic` or after such a header name ending in `:`, any other flag's value by the same rules, URL user information and such query values, and known token prefixes become `***`; cut at 1000 characters), and only the `OPERON_SESSION` value of the environment, when it has a managed session name's shape (`is_safe_tmux_name`). A process's record runs until the next line opening with a PID asked about, and a PID opening two records is not believed. Pinned by `ports_318_reads_process_details_from_ps`, `ports_318_elapsed_time_forms`, `ports_318_reads_the_session_tag`, `ports_318_command_line_hides_secrets`, `ports_318_scan_without_ps_still_lists_ports`.
16. The tag names the session: 「{name}」, 「{name}」（停止中） when it is not starting or active, 削除済みのセッション, 起動元不明 (no tag), or 起動元を読み取れませんでした. A server whose session is stopped or removed is marked 「終了忘れ?」 in its row and counted in the badge as 「終了忘れ? {n}」 in the warning colour; an untagged or unread one never is. Each row shows the origin, 親は終了済み when the parent is PID 1, the start, and the command; the stop confirmation lists 起動したセッション, 起動時刻, コマンド, フォルダ, PID and 親プロセス. Pinned by `ports_318_origin_names_the_session_and_marks_leftovers`, `ports_318_menu_rows_show_origin_time_and_command`, `ports_318_badge_counts_leftovers`, `ports_318_confirmation_lists_every_detail`.
17. A stored session relaunches in a git worktree of any registered project, not only its own (`session_path_owner`, change 330), so a session moved to another project still relaunches in the worktree it ran in; every project folder is compared before any `git worktree list` runs. The session column's 「未分類」 home folder owns no worktree, even when the home folder is a repository. Pinned by `move_330_a_moved_session_relaunches_where_it_ran`.
18. When hook/statusLine events report a worktree or branch change, Operon asynchronously probes the session's real git worktree and branch (including an unambiguous unclaimed linked worktree fallback when created without `cd`), syncs `worktree_path` / `branch` for Diff, Files and Ports while preserving `Session.native_session_cwd` for CLI resume (change 416), and auto-renames the tab only when eligible (`Session.auto_named` or generated name), never overwriting manually renamed tabs or mainline branches. Pinned by `branch_and_worktree_auto_rename_respects_manual_names_and_mainline_branches`, `crash_416_worktree_sync_preserves_native_session_cwd_and_resumes_from_original_dir`.
19. `is_allowed_session_path` and `session_path_owner` accept subdirectories inside a project or its linked worktrees using longest-prefix matching for non-`$HOME` roots, while enforcing exact match only for `$HOME` so 「未分類」 and pathless projects never claim unrelated repositories under home (change 416). Pinned by `crash_416_plain_terminal_cd_tracking_and_home_boundary`.

## States
- Loading and error: 「worktree を読み込んでいます…」, 「worktree を取得できません: …」; creation while another worktree action runs says 「worktree の操作が既に実行中です。」 and the create button shows 「worktree 操作の完了待ち」.
- Empty name: 「worktree のブランチ名を入力してください。」. A name Git does not accept: 「worktree を作成できませんでした: 有効な Git ブランチ名ではありません。」.
- No mainline: creation refused with 「プロジェクトのメインラインブランチを検出できませんでした。origin/HEAD、origin/main、origin/master、main、master のいずれかが必要です。」.
- Landing refused: uncommitted changes in the worktree or the main checkout; the main checkout on another branch; another merge in progress; same source and target; nothing to merge; a session starting, active, queued or unknown in the worktree or the main checkout (「この worktree またはメインの worktree で実行中・順番待ちのセッションがあります。停止・完了・キャンセルしてからマージしてください。」).
- Landing that cannot be undone, or that left the tree changed, says so rather than reporting unchanged.
- Setup or run script missing: nothing is drawn. A setup script over 64 KiB is reported as too large, not previewed; a run script over 64 KiB leaves its menu item undrawn, with no notice.
- No `lsof`: no ports are shown and no error.
- No `ps`, or a line cut by its ceiling: the port is listed with 起動元を読み取れませんでした and no time or command.
- Port stop refused for Operon itself and for init.

## Invariants
- A new worktree always branches from the mainline, never from whatever is checked out, and never tracks it.
- No setup or run script runs without the person having approved it from its first lines and line count; what runs is the approved copy of the bytes with that digest, not the file in the repository.
- Landing, commit, push and draft on one project exclude one another (one `GitMutation`/`WorktreeMutation` at a time).
- Project removal waits for in-flight worktree work.
- Checkpoints never change the user's index; rollback never deletes files.
- Port scan interval 30 s, timeout 8 s, at most 200 entries, 512 KiB of output (4 MiB for `ps -E`); a port is signalled only after its holder is re-confirmed.
- A command line is redacted in the scan; the raw line and the rest of a process's environment are never kept.
- The path reaches a shell quoted (a path with a space works).
- No force or remote operation is part of landing; it is local.
- Change 410: pathless projects own no worktrees or listening ports (`folder_projects`), just like 「未分類」, and home-folder sessions (`session_runs_at_home`) never capture, list, or restore git checkpoints.

## Code and tests
- Symbols:
- `src/app/screens.rs::ui_worktrees`: tab body, create row and list; `ui_worktree_card` and `ui_worktree_actions`: one card with its actions and delete confirmation.
- `src/ui/widgets.rs::delete_question`: the confirmation inside a card.
- `src/app/dialogs.rs::ui_land_worktree_modal` and `ui_run_script_modal`: the landing dialog and the run-script confirmation.
- `src/app/ports_view.rs::ui_session_ports`, `ui_port_stop_modal`: ports badge and menu; the stop confirmation.
- `src/app.rs::create_worktree`, `remove_worktree`, `land_worktree`, `capture_checkpoint`, `capture_manual_checkpoint`, `restore_checkpoint`, `ui_setup_prompt`: the actions and the setup card.
- `src/git.rs::detect_worktree_base`, `create_worktree_from_mainline`, `worktree_name_candidate`, `configure_created_worktree`, `worktree_destination`, `list_worktrees`: creation.
- `src/git.rs::git_land_worktree`, `undo_failed_landing`: landing and its undo.
- `src/git.rs::git_create_checkpoint`, `git_list_checkpoints`, `git_restore_checkpoint`, `git_diff_checkpoint`: checkpoints.
- `src/git/setup.rs::read_setup_script`, `decide_setup_run`, `keep_approved_script`, `setup_command`, `SetupTrust`: setup digest, approval and run.
- `src/git/setup.rs::read_run_script`, `decide_run_script_run`: the run-script counterparts.
- `src/git/ports.rs::scan_listening_ports`, `attribute_ports`, `stop_listening_port`, `port_stop_notice`: ports; `parse_ps_details`, `parse_ps_environment`, `redact_command_line`, `port_origin`, `PortOrigin`: who started each one.
- `src/config.rs::SETUP_SCRIPT_RELATIVE_PATH`, `RUN_SCRIPT_RELATIVE_PATH`, `SETUP_SCRIPT_MAX_BYTES`, `CHECKPOINTS_REF_PREFIX`, `PORT_SCAN_MAX_ENTRIES`: names and limits.
- Tests:
- `lists_main_and_linked_git_worktrees`: list parsing, main flag.
- `worktree_430_the_actions_stand_at_the_right`: title left, actions right, narrow cards.
- `replaces_unsafe_branch_characters_in_worktree_path`: destination sanitising.
- `detects_the_base_ref_from_origin_head`: mainline order.
- `refuses_to_create_a_worktree_with_no_detectable_base`: no mainline refused.
- `numbers_the_second_worktree_of_the_same_name`: numbering.
- `skips_a_name_whose_branch_exists_without_a_worktree`: a taken branch name.
- `qualifies_the_base_ref_so_a_tag_cannot_win`: fully qualified base.
- `records_the_creation_base_in_git_config`: base recorded.
- `leaves_an_existing_push_autosetupremote_alone`: config not overridden.
- `refuses_to_land_over_a_merge_already_in_progress`: landing refused.
- `a_conflicting_landing_is_aborted_and_names_the_files`: conflict undo.
- `a_landing_stopped_by_a_hook_is_undone`: any failure undone.
- `a_landing_that_cannot_be_undone_says_so`: honest failure.
- `a_landing_that_left_the_tree_changed_is_not_called_unchanged`: honest result.
- `landing_and_the_projects_other_git_writes_wait_for_each_other`: exclusion.
- `landing_waits_for_a_session_in_the_main_checkout`: sessions block landing.
- `project_removal_waits_for_an_inflight_worktree_mutation`: removal waits.
- `reads_a_setup_script_and_its_digest`: digest and preview.
- `treats_a_missing_setup_script_as_nothing_to_do`: no script.
- `refuses_a_setup_script_past_its_byte_ceiling`: 64 KiB ceiling.
- `approves_a_setup_script_per_project_and_per_content`: approval scope.
- `an_edited_setup_script_is_not_the_one_that_was_approved`: edits re-ask.
- `rechecks_the_setup_script_at_the_moment_of_running`: fresh read at run time.
- `the_setup_command_survives_a_worktree_path_with_a_space`: quoting.
- `a_setup_script_runs_end_to_end_in_a_path_with_a_space`: end to end run.
- `test_run_script_discovery_and_preview`: run script discovery.
- `a_running_run_script_is_not_started_twice`: single run.
- `the_run_script_and_the_templates_are_read_off_the_frame`: reads off the draw path.
- `dialog_430_the_run_script_says_what_is_not_shown`: the line count, and asking again after a change.
- `test_checkpoints_create_list_restore_diff`: checkpoint lifecycle.
- `a_checkpoint_is_named_by_a_whole_object_id`: only full ids.
- `a_checkpoint_diff_is_copied_from_a_background_thread`: diff copy off-frame.
- `attributes_a_port_to_the_deepest_worktree_that_contains_it`: attribution.
- `ports_262_stop_sequence_checks_before_signalling`: stop checks first.
- `ports_262_stop_never_reports_stopped_without_seeing_it_gone`: stop confirmation.
- `ports_262_stop_refuses_operon_and_init`: protected processes.
- `ports_262_menu_sections_name_folders_and_offer_stop`: menu sections.
- `ports_318_reads_process_details_from_ps`, `ports_318_reads_the_session_tag`, `ports_318_command_line_hides_secrets`: what `ps` says, redacted.
- `ports_318_origin_names_the_session_and_marks_leftovers`, `ports_318_badge_counts_leftovers`: 終了忘れ?.
- `ports_318_menu_rows_show_origin_time_and_command`, `ports_318_confirmation_lists_every_detail`: rows and confirmation.
- `ports_318_scan_without_ps_still_lists_ports`, `ports_318_elapsed_time_forms`: scan and `etime`.
- `crash_416_plain_terminal_cd_tracking_and_home_boundary`: longest-prefix ownership and `$HOME` boundary.

## Decisions inherited
- Change 018: a worktree branches from the project's mainline, fully qualified and untracked, because branching from whatever was checked out gave agents the wrong starting point.
- Change 019: a repository may declare setup, but is never run until the person has seen those exact contents; the approval is of the digest, and the approved bytes are what run.
- Change 023: dev servers are attributed to the worktree that owns them by working directory.
- Change 110: landing, run scripts and checkpoints keep the agent loop local.
- Change 381: a checkpoint's number is read from the refs, not kept in memory, because a relaunch started it over at 1 and moved an earlier one.
- Change 115: landing refuses before it merges when the main checkout has work in it, and any failed landing is undone, so it cannot undo the main checkout's work.
- Change 262: ports are narrowed to the session's folder, told apart from the rest of the project, and stoppable only after the holder is re-confirmed.
- Change 318: a server is credited to the session whose `OPERON_SESSION` it inherited, read from its environment rather than its parent chain, which is gone exactly when a server has been left behind; nothing is recorded across scans.
- Change 209: the setup script is read once under its ceiling and run from an approved copy, so a swapped file cannot run.
