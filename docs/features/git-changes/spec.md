# Spec: 変更・コミット・PR

## Behaviour
1. The 「変更」 tab (`ProjectTab::Git`) draws `ui_git`: a row of three views, `GitView::Changes` 「変更ファイル」, `GitView::Diff` 「差分」, `GitView::History` 「コミット履歴」, and a refresh button. Refresh reloads the changes and the diff (Changes), the diff (Diff) or the history (History).
2. In 「変更ファイル」 the pane is two columns: left (width min(280, 40% of the pane, at least 200)) with 「変更されたファイル」, the file rows, the commit box and the push row; right with the diff pane. The list scrolls while the commit box and the push row under it stay in view (change 430); the commit box is drawn only when there are changed files. Each row has a checkbox (hover 「次のコミットに含めます」), a status letter (`git_status_badge`: A, D, R, U or M, its hover saying which), the file name with its folder after it in a quieter ink (`path_label`; click selects it and filters the diff, hover shows the full path and 「このファイルの差分だけを表示します」) and, at the right end, an icon button 「エディタで開く」 that opens the file in Operon's editor. Selecting a file keeps the view on 「変更ファイル」. Pinned by `the_changes_sub_tab_draws_the_file_list_and_commit_box_beside_the_diff_pane`, `clicking_a_changed_file_filters_the_diff_without_leaving_the_changes_sub_tab`.
3. The first time a project's changes arrive, and the first time after a successful commit, `ensure_staged_selection` ticks tracked modifications and leaves untracked (`??`) files unticked; files that change after that arrive unticked, and paths that stopped being changed are dropped from the selection. Pinned by `the_staged_selection_is_settled_when_the_changes_arrive`.
4. The diff pane 「未コミットの差分」 shows the file count and `+added −removed`, 「すべて表示」 when one file is selected, and at the right end 「AI レビュー」. Its lines take notes, which are sent to the agent from under the pane (see the diff-notes spec). The diff is `git diff --no-ext-diff --unified=3 HEAD` (or `--cached` before the first commit) plus each untracked file as a no-index diff against `/dev/null`. Pinned by `git_changes_include_untracked_renamed_and_unborn_repository_content`, `git_diff_enforces_one_capture_budget_for_large_tracked_and_untracked_content`.
5. The diff is parsed once (`parse_unified_diff`) into files with kind (added, removed, modified, renamed), hunks and lines; a rewritten line pairs removed/added lines and marks only the changed words (`mark_rewritten_words`). Files fold individually. Rows are virtualised. Pinned by `parses_the_diff_shapes_git_writes_for_a_working_tree`, `a_rewritten_line_marks_only_the_words_that_changed`, `a_line_past_the_word_comparison_ceiling_still_marks_its_middle`.
6. Each hunk header shows 「ステージ」 (`git apply --cached` of that hunk alone) and 「破棄」 (reverse-apply on the working tree). Discard has no confirmation. After either, changes and diff are re-read; after a stage, the file is ticked and remembered as hunk-staged; after a discard, open unmodified editor documents of that file reload. Notices: 「ハンクをステージしました。」, 「ハンクの変更を破棄しました。」, or 「ハンクを操作できませんでした: …」. Pinned by `ide_261_extract_and_apply_single_hunk_stage_and_discard`, `ide_261_diff_pane_hunk_buttons_emit_stage_and_discard`.
7. The commit box has a multiline 「コミットメッセージ」 per project and, under it, the button 「{N} ファイルをコミット」 (enabled when N>0 and no git write is running). Commit stages exactly the ticked files (`git_stage_for_commit`: index reset, then `git add` of ticked files; files staged by Operon's hunk buttons are kept as they are) and runs `git commit -m <message>` with the message as one argv element. An empty message says 「コミットメッセージを入力してください。」; no ticked file says 「コミットするファイルを選んでください。」. Pinned by `stages_exactly_the_files_that_were_ticked`, `commits_a_message_that_would_break_a_shell`, `a_hunk_staged_by_hand_stops_the_commit_rather_than_being_overwritten`, `a_commit_message_stays_with_the_project_it_was_written_for`.
8. 「AI に書かせる」 (drawn only when `commit_message_agent` finds a usable CLI, its hover text 「{agent} が、選んだファイルの差分を読んで書きます」 names the agent) stages the ticked files, summarises the staged files and patch, asks the agent for a message and writes it into the box; it never commits. While running the label is 「書いています…」.
9. A failed commit draws, above the message field, a strip 「コミット失敗: {summary}」 with a cross that closes it (hover 「この通知を閉じる」) and, on the line below the text, 「AI で修正」 (`fix_commit_failure_with_ai`); a notice 「コミットできませんでした: {error}」 carries the whole error. 「AI で修正」 sends the failure to the project's running agent session, waits while that agent is working (「エージェントの応答が終わるまで待ってください。」), and with no such session copies the prompt (「アクティブなセッションがありません。修正プロンプトをクリップボードにコピーしました。」). Pinned by `summarizes_various_git_commit_failures`, `builds_fix_commit_failure_prompt_with_clean_context`.
10. The push row, under the commit box, states the branch against its upstream on a line of its own: 「このブランチは origin にまだありません。」, 「{upstream} と同じ状態です。」, 「{upstream} より {n} コミット先行しています。」, 「{upstream} より {n} コミット遅れています。」 or both; 「push」 and 「PR を作成…」 stand on the next line. 「push」 is enabled only when behind is 0 and (no upstream, or ahead>0). A branch without upstream is pushed with `--set-upstream origin <branch>`. The notices are 「push しています…」, then 「push しました。」 or 「push できませんでした: {error}」. Pinned by `git_430_a_branch_is_named_before_its_first_push`, `reads_how_far_a_branch_is_from_its_upstream`, `refuses_to_push_over_a_remote_that_moved`, `pushes_a_new_branch_with_its_upstream_and_never_with_force`, `no_source_file_can_force_a_push`.
11. 「PR を作成…」 (drawn only when `gh` is available, in the push row and in the terminal menu of a session whose branch is known, in a worktree or in the project folder) opens the sheet 「PR を作成」 with 「タイトル」 (default `feat: changes from <branch>` without `origin/`, empty without a branch), 「説明」, the checkbox 「下書きとして作成」, 「差分を説明に入れる」, 「キャンセル」 and 「PR を作成」 (enabled while the title is not empty). 「差分を説明に入れる」 appends to the description the first 500 characters of the diff of the commits since the branch left the mainline (uncommitted changes excluded); with none it says 「メインラインとの差分はありません。」. Creating runs `gh pr create --title --body [--draft]`: the sheet says 「PR を作成しています…」 and 「キャンセル」 reads 「閉じる」 (closing does not withdraw the request). Success closes the sheet with the notice 「PR を作成しました: {url}」; a failure stays in the sheet with what was typed, or becomes a notice when the sheet was closed or is another worktree's by then. Pinned by `dialog_430_a_refused_pull_request_keeps_what_was_typed`, `dialog_430_a_pull_request_answers_its_own_sheet`, `dialog_430_the_branch_diff_is_what_the_pull_request_carries`.
12. The PR tab (`ProjectTab::PullRequests`) has 「認証済み GitHub CLI 経由」 with 「更新」 at the right end, and lists open PRs (`gh pr list --state open --limit 30`) one card each: number, 「下書き」 mark and title at the left and 「ブラウザで開く」 at the right end of the same row, then the branch and 「レビュー: {decision} · チェック: {summary}」. The decision reads 「承認済み」, 「変更を要求」, 「必要」 or 「なし」, the summary 「{n} 件が失敗」, 「{n} 件が実行中」, 「{n} 件すべて成功」 or 「なし」. A review that asks for changes is written in the warning colour and checks with a failure in the danger colour. Without `gh` a warning strip says 「GitHub CLI を利用できません。次のコマンドでインストールしてください: brew install gh」. Once the list is read, the tab shows its count. Pinned by `summarizes_pull_request_checks`, `pr_430_what_went_wrong_stands_out_on_its_card`.
13. 「AI レビュー」 runs the local agent read-only and ephemeral at `medium` effort (`ai_diff_review_command`) on the current diff, surfaces the `AI_REVIEW_TIMEOUT_SECONDS` budget in the prompt, shows the result in a card 「AI コードレビュー評価」 with 「コピー」 and 「閉じる」, and is disabled as 「AI レビュー中…」 while running. Pinned by `ai_diff_review_prompt_and_clean_response`, `unhobble_345_one_shot_commands_calibrate_effort_and_ephemerality`, `unhobble_345_prompts_surface_budget_and_avoid_ritual_scaffolds`.
14. 「コミット履歴」 shows the newest 50 commits (`git log --graph --decorate --oneline -n 50`) as a code block under 「最近のコミット」.
15. The tab shows the changed-file count as its badge, emphasised because uncommitted changes ask to be looked at.
16. The side panel of a session has its own 「変更」 view (`ui_session_changes_tab`; its tab reads 「変更 {count}」 when there are changes): the files changed in the folder the session works in, which is its worktree when it runs in one and the project folder otherwise, each with its status letter, name and folder; pressing a row opens the file. They are read off the frame, again every 2 seconds while the view is on screen and every 10 while another tab of the panel is (the count alone is drawn then), and the marks on the side panel's file list follow the same folder. Pinned by `changes_430_a_worktree_session_lists_its_own_changes`.

## States
- Loading: 「Git の状態を更新しています…」, 「差分を読み込んでいます…」, 「履歴を読み込んでいます…」, 「PR を読み込んでいます…」; in the side panel 「変更を読み込んでいます…」.
- Clean tree: 「未コミットの変更はありません。」 under 「変更されたファイル」 and 「変更はありません。」 in the diff.
- No open PRs: 「オープン中の PR はありません。」; a read that fails says 「PR を読み込めませんでした: {error}」.
- Side panel: nothing changed is 「変更はありません。」, a failed read 「変更を読み取れませんでした: {error}」.
- Git error: 「Git の状態を取得できません: …」, 「Git の差分を取得できません: …」, 「Git の履歴を取得できません: …」.
- A hand-made partial staging (outside Operon) refuses the commit, naming the files, and tells the person to commit in a terminal or `git reset` first.
- Remote ahead: push refused, 「リモートが進んでいます。先に pull してください。」.
- Git write already running: 「Git の操作が既に実行中です。」.
- Diff too large: truncated with 「… 差分を {n} KiB で切り詰めました」.
- A draft or a review that fails: 「コミットメッセージを書けませんでした: {error}」, 「AI レビューに失敗しました: {error}」.
- No diff to review: 「レビュー対象の差分がありません。」; agent without a non-interactive mode: 「このエージェントには下書きの実行方法がありません。」.
- Binary or rename-only change: a line 「内容の変更なし」 where there are no hunks.

## Invariants
- No force push in any spelling (`no_source_file_can_force_a_push` scans the source).
- The index is only reset with `git reset` without `--hard`; a hand-made partial staging is never overwritten.
- The diff captured for display is bounded by `GIT_DIFF_MAX_BYTES` (180 000) across tracked and untracked content together.
- AI review times out at 120 s (`AI_REVIEW_TIMEOUT_SECONDS`) and returns at most 32 KiB; the commit-message agent runs at `low` effort with a 120 s timeout and 8 KiB ceiling; commit 60 s; push 120 s; `gh pr create` 60 s.
- Commit messages travel as an argv element, never through a shell.
- Word marks are bounded by `DIFF_WORD_TOKEN_LIMIT` (128 tokens per side) and computed during parsing, not per frame.
- Selection of ticked files is settled when the changes arrive, not while drawing.
- Every child process goes through the `exec` helpers with a timeout.
- Asking for the status takes no lock in the repository: `git_command` sets `GIT_OPTIONAL_LOCKS=0` (change 435, `git_435_asking_for_the_status_never_writes_the_index`).
- Operon's commit and merge start no automatic git maintenance, which would run inside their deadline; the agents' and the person's own git still do (change 435, `git_435_no_maintenance_runs_inside_a_commit_or_a_merge`).

## Code and tests
- Symbols:
- `src/app/screens.rs::ui_git`: the three views, file list, split layout.
- `src/app/screens.rs::ui_git_diff_view`: diff header, AI review panel, pane, hunk actions.
- `src/app/screens.rs::ui_commit_box` and `ui_push_row`: commit box, failure strip, upstream sentence, push and PR buttons.
- `src/ui/session_tree.rs::ui_session_changes_tab`, `request_worktree_changes`: the side panel's changes view.
- `src/app/screens.rs::ui_pull_requests`: PR list.
- `src/app/dialogs.rs::ui_create_pr_modal`: the creation sheet; `src/git.rs::git_branch_diff`: the diff it inserts.
- `src/app.rs::record_staged_change`, `push_project`, `ensure_staged_selection` and `src/app/screens.rs::apply_diff_hunk_action`: the actions behind them.
- `src/git.rs::git_working_tree_diff`: the bounded working-tree diff.
- `src/git.rs::parse_porcelain_changed_files`, `parse_unified_diff`, `mark_rewritten_words`: status and diff parsing, word marks.
- `src/git.rs::git_stage_exactly`, `git_stage_for_commit`, `git_record_staged`, `git_push`, `git_upstream_state`: staging, commit, push.
- `src/git.rs::git_stage_hunk`, `git_discard_hunk`, `extract_single_hunk_patch`: per-hunk actions.
- `src/git.rs::git_create_pull_request`, `list_pull_requests`, `summarize_checks`: PR calls.
- `src/git.rs::commit_message_prompt`, `ai_diff_review_prompt`, `summarize_commit_failure`: agent prompts.
- `src/ui/diff.rs::diff_pane_with_actions`, `diff_pane_with_cache`, `DiffRenderCache`: the virtualised diff pane, cached row/offset tables, bounded shaped row galley cache (`src/config.rs::MAX_CACHED_DIFF_ROW_GALLEYS`), and hunk buttons.
- `src/config.rs::GIT_DIFF_MAX_BYTES`, `MAX_CACHED_DIFF_ROW_GALLEYS`, `AI_REVIEW_TIMEOUT_SECONDS`, `COMMIT_MESSAGE_TIMEOUT_SECONDS`: the limits.
- Tests:
- `perf_322_r3_diff_render_cache_hits_and_bounded_galley_cache`: steady-frame row/galley reuse, collapse invalidation, and bound check.
- `parses_porcelain_changes_including_untracked_and_renames`: status parsing.
- `git_changes_include_untracked_renamed_and_unborn_repository_content`: untracked and unborn cases.
- `parses_the_diff_shapes_git_writes_for_a_working_tree`: diff parser shapes.
- `a_rewritten_line_marks_only_the_words_that_changed`: word marks.
- `a_line_past_the_word_comparison_ceiling_still_marks_its_middle`: the token ceiling.
- `git_diff_enforces_one_capture_budget_for_large_tracked_and_untracked_content`: diff byte budget.
- `reads_how_far_a_branch_is_from_its_upstream`: ahead and behind.
- `stages_exactly_the_files_that_were_ticked`: commit stages only ticked files.
- `commits_a_message_that_would_break_a_shell`: message passed intact.
- `refuses_to_push_over_a_remote_that_moved`: push refused when behind.
- `pushes_a_new_branch_with_its_upstream_and_never_with_force`: first push.
- `no_source_file_can_force_a_push`: no force anywhere.
- `a_hunk_staged_by_hand_stops_the_commit_rather_than_being_overwritten`: partial staging refused.
- `the_staged_selection_is_settled_when_the_changes_arrive`: default ticks.
- `a_commit_message_stays_with_the_project_it_was_written_for`: per-project message.
- `summarizes_various_git_commit_failures`: failure summaries.
- `builds_fix_commit_failure_prompt_with_clean_context`: the 「AI で修正」 prompt.
- `ai_diff_review_prompt_and_clean_response`: review prompt and cleanup.
- `summarizes_pull_request_checks`: CI check summary.
- `git_430_a_branch_is_named_before_its_first_push`: a new branch is named before it is pushed.
- `changes_430_a_worktree_session_lists_its_own_changes`: the side panel's list, count and marks for a worktree.
- `dialog_430_a_refused_pull_request_keeps_what_was_typed`: the sheet keeps its text and shows the error.
- `dialog_430_a_pull_request_answers_its_own_sheet`: an answer for one worktree leaves another's sheet alone.
- `dialog_430_the_branch_diff_is_what_the_pull_request_carries`: only what the branch committed is inserted.
- `the_changes_sub_tab_draws_the_file_list_and_commit_box_beside_the_diff_pane`: two-column layout.
- `clicking_a_changed_file_filters_the_diff_without_leaving_the_changes_sub_tab`: file selection.
- `ide_261_extract_and_apply_single_hunk_stage_and_discard`: hunk stage and discard.
- `ide_261_diff_pane_hunk_buttons_emit_stage_and_discard`: the buttons emit the actions.
- `diff_277_open_diff_stays_on_screen_while_it_is_read_again`: no blink on re-read.
- `unhobble_345_one_shot_commands_calibrate_effort_and_ephemerality`: calibrated effort and ephemeral flags for commit drafts and AI diff review.
- `unhobble_345_prompts_surface_budget_and_avoid_ritual_scaffolds`: time-budgeted review prompt and goal-focused commit-fix prompt.

## Decisions inherited
- Change 345: AI diff review runs under its own `ai_diff_review_command` (`medium` effort, ephemeral) with a 120 s budget surfaced in the prompt and without forced clean-section boilerplate; commit-message drafts run at `low` effort and ephemeral.
- Change 006: mark only words that changed in a rewritten pair, bounded and computed at parse time, so a rewrite reads as a rewrite.
- Change 020: reading a diff and handing corrections back are one screen; notes anchor to what a line said.
- Change 022: the loop up to the commit stays inside Operon.
- Change 047: AI review is read-only and advisory; review notes carry sent and resolved states.
- Change 205: the find bar and the commit box do not overlap.
- Change 222: the file list and commit box stay beside the live diff; selecting a file filters instead of switching view.
- Change 261: hunk-level stage and discard act only on the project checkout; discard is immediate.
- Change 277: an open diff stays on screen while it is re-read.
- Change 307: other comparisons (revision, one commit) offer neither hunk buttons nor notes.
- Change 110: landing, run scripts, checkpoints and IDE hand-offs round the loop out locally.
- Change 447: `src/git/pr_feedback.rs` and `src/app/pr_feedback.rs` fetch failing CI checks (with tail-bounded failure log excerpts via `run_command_with_tail_output_limit`), non-`APPROVED`/`DISMISSED` reviews, and inline review threads via GraphQL `reviewThreads` (REST fallback). Resolved, outdated, and bot items are excluded from default selection and hidden until 「解決済み・自動コメントも表示」 is enabled. Sent messages wrap untrusted external PR text in explicit untrusted-data framing, author/association labels, and dynamic-length backtick fences.
