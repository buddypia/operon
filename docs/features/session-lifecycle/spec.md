# Spec: 停止・再試行・再開

## Behaviour
1. `session_verb` returns at most one verb per session, by status and by whether a cancellation is pending. A pending cancellation: 「停止中…」 (action Stop; hint says pressing again retries the stop). `Active`: 「停止」 (Stop, danger). `Queued`: 「今すぐ開始」 (Start). `Failed`/`Lost`: 「会話 ID から再開」 (ResumeNative) when `native_session_id` is set, else 「再試行」 (Start). `Exited`/`Cancelled` with a native id: 「会話 ID から再開」. Every other state has no verb. Pinned by `session_verb_names_one_verb_per_state`, `only_an_idle_stop_loses_its_red`.
2. The resume verb's hover lists the carried launch options (「引き継ぐ設定: …」); the verb is `danger` when the carried command holds a dangerous flag. Pinned by `the_resume_hint_names_what_it_will_carry`.
3. `stop_session` refuses anything but an `Active` session (notice 「停止できるのは、実行中またはキャンセル保留中のセッションだけです。」), ignores a second press while a stop task runs, writes the cancellation intent to the store first (`persist_cancellation_intent`), then runs `tmux kill-session` in the background with a 5 s timeout. A failure is accepted when tmux is then observed `Dead` or `Gone`. Pinned by `cancellation_intent_survives_restart_before_external_stop_result_is_saved`.
4. A stop that has not landed keeps its intent; a later poll that finds the terminal gone settles the session as `Cancelled`, closes its tab (unless it is being removed) and clears its unread mark.
5. Retry (`prepare_tmux_for_retry`) asks `tmux_observation` first: `Alive` is refused (「そのターミナルはまだ実行中です。…」), `Dead` is killed then retried, `Gone` proceeds, `Unknown` is refused (「古いターミナルがまだ開いているか判定できませんでした。」). A cleanup error is forgiven if a re-observation shows the terminal gone. Pinned by `retry_state_matrix_refuses_unsafe_terminals_and_cleans_only_dead_ones`, `retry_preparation_preserves_live_tmux_and_removes_dead_tmux`.
6. `can_retry_session` is true only for `Failed` and `Lost`. A stored agent command containing a line break is refused at retry. Pinned by `retry_state_matrix_refuses_unsafe_terminals_and_cleans_only_dead_ones`, `a_stored_agent_command_with_a_line_break_is_refused_at_retry`.
7. Deleting a session: the row's ✕ opens 「実行中のセッションを削除しますか？ 停止後に一覧から取り除きます。」 for a running session; 「削除」 stops it, then `remove_session_record` removes the record after the terminal is gone. Files and worktrees are never deleted.
8. 「ターミナルを閉じる」/「残ったターミナルを閉じる」 kills the leftover tmux session of an ended session (`close_tmux_session_confirming_gone`, 5 s timeout; a disappearance during the call counts as success). Pinned by `terminal_cleanup_accepts_a_concurrent_disappearance_but_not_a_live_failure`.
9. Closing a session tab (✕, ⌘W) removes it from the screen; an agent keeps running; ⇧⌘T reopens it. A plain terminal Operon started (kind `terminal`, `SessionOrigin::PlainTerminal`) that is `Active`, is not a setup session and has nothing queued behind it is probed in the background (`end_closed_terminal_if_idle` → `tmux_terminal_is_idle`: one pane whose device holds exactly one process, a known shell that leads the terminal's foreground group and is neither stopped nor a zombie, and no client on a terminal device that this process did not start — Terminal.app, a second Operon). Idle, still `Active` and still without a tab, it is stopped through `stop_session` and ends `Cancelled`; any doubt (a second process, a second pane, somebody else's client, tmux not answering) keeps it running. A tab closed automatically (`close_finished_session_tab`) asks nothing. Pinned by `closed_365_closing_a_tab_ends_only_an_idle_plain_terminal`, `closed_365_only_a_lone_shell_at_its_prompt_reads_as_idle`, `closed_365_a_live_pane_is_idle_only_while_its_shell_waits`.
10. Queued sessions start when their prerequisite finishes (`ready_queued_session_ids`, `start_ready_queued_sessions`); 「今すぐ開始」 starts one early. A session whose prerequisite failed is blocked and does not start by itself. Cancelling or removing a queued session is durable. Pinned by `cancelling_a_queued_session_is_durable`, `removing_a_queued_session_cancels_then_deletes_its_record`, `persisted_ready_queue_is_discovered_after_restart`.
11. Workspace layout (tabs per group, order, front tab, split shares, focus, selected session, which project the workspace shows) is written to `workspace-layout.json` beside the store within one two-second tick of a change (up to 6 s in the background, change 381) and on quit, and read back on start. Nothing is written before the first layout or when unchanged. Pinned by `the_workspace_comes_back_after_a_relaunch`, `a_damaged_workspace_file_restores_only_what_is_whole`.
12. At start, a session stored as `Starting`/`Active`/`Unknown` whose terminal the first look finds gone or dead (`Lost`/`Failed`) is started again in place (same record, tab, tmux name) without moving the selected tab or page: a CLI with a saved conversation reopens it with its original launch options (`RelaunchKind::Resume`), a plain terminal opens a shell (`RelaunchKind::Shell`). A brief toast reads 「前回開いていたセッションを {count} 件再開しました。」. Only an open session is started again (`session_is_open`: it has a tab, or no workspace sync has placed it yet); one whose tab was closed stays `Lost`/`Failed` (change 365). Pinned by `sessions_running_at_the_quit_come_back_when_their_terminal_is_gone`, `closed_365_a_relaunch_restores_only_the_sessions_still_on_screen`, `the_relaunch_says_how_many_sessions_it_reopened`, `model_check_a_session_is_relaunched_only_at_its_first_stored_look`.
13. During a live run, a forced kill, crash, or lost tmux session of an interactive session with a relaunch kind is auto-restored in the same tab without taking focus; a session whose tab was closed has no tab to come back in and is left as it ended (change 365). A CLI that has stopped answering and whose conversation can be reopened is restored the same way; its terminal is first ended in the background, what a poll, a capture or a keystroke finds of it meanwhile decides nothing, and a session the person stopped meanwhile stays stopped (`apply_hang_observations`, `restore_hung_sessions`; change 381). Pinned by `runtime_381_a_hung_session_is_ended_off_the_frame`, `status_291_midrun_crash_auto_restores_in_same_tab_with_toast`, `closed_365_a_session_whose_tab_was_closed_is_not_restored_midrun`, `status_291_auto_restore_cooldown_stops_crash_loop_until_manual_retry`.
14. A clean exit (status 0) of an interactive terminal/agent session (`is_interactive_terminal_session`) leaves a login shell in the same pane and folder; the session's kind becomes `terminal`, the tab stays, and no `Pane is dead` footer is drawn. Open tabs saved as `Exited` by an older build are re-checked at load. A session whose tab was closed is not reopened as a shell: it ends `Exited` (change 365). Pinned by `pane_288_clean_exit_reopens_interactive_session_as_shell`, `pane_288_configure_tmux_suppresses_dead_pane_banner_and_keeps_scrollback`.
15. Before a native resume the transcript is checked (`check_transcript_resume_readiness`): healthy proceeds; empty or missing falls back to a fresh start with a Japanese notice; a truncated last line is cut back to valid JSONL first. A Claude conversation whose identity rotated is resumed under the corrected id. Pinned by `resume_refuses_empty_transcript_and_falls_back_to_clean_start`, `resume_sanitizes_truncated_trailing_transcript_line`, `resuming_a_session_with_no_transcript_starts_it_fresh_once`.
16. A terminal in which a CLI reports a conversation id takes that CLI's kind (`take_cli_kind`); a session launched as a CLI never changes kind. Pinned by `a_terminal_takes_the_kind_of_the_cli_running_in_it`.
17. A managed agent session is created, and respawned on retry, with the `PATH` Operon itself holds (`session_variables`, change 327), so the command `tool_available` found is the one that runs even when the tmux server was started by another program with another `PATH`. Pinned by `login_shell_path_327_sessions_carry_operons_path`.

18. A stored session relaunches against whichever registered folder owns its working directory (`session_launch_folder`, `session_path_owner`), its own project's checked first and every folder compared before any `git worktree list` runs, so a session moved to another project (change 330) still relaunches where it ran. The 「未分類」 folder owns only itself, never a worktree under it, and a launch there never answers a folder-trust prompt. A directory no registered project owns is refused with 「作業ディレクトリが、登録済みのどのプロジェクトのフォルダでも Git worktree でもありません。」. A saved tab whose session has since moved is not counted as placed at restore, so it opens in its own project's workspace. Pinned by `move_330_a_moved_session_relaunches_where_it_ran`, `move_330_a_moved_session_keeps_a_tab_after_a_relaunch`.
19. 「使っていないセッションを停止…」 in the command palette opens a sheet over every project's sessions whose conversation got its last answer 24 hours ago or more (`IDLE_STOP_AFTER_SECONDS`), longest unused first (change 392). The time is the last answer's own `timestamp` in the Claude Code or Codex transcript, kept by the meter as it reads (`SessionMeter::last_turn_at`), so a relaunch, which touches the file and the terminal, does not make a session look used, and no transcript is read for this. Listed is an `Active` session in the `Free` status group with a conversation id; left out are a pinned one, one a queued session waits for, one with a listening port of its own, and everyone until the first port scan is in. Everyone listed is ticked on opening; a session that joins while the sheet is open is not. 「N 件を停止」 stops the ticked ones still listed: every cancellation intent is written with one save before tmux is touched, and none is stopped when that save fails; the terminals then end one after another in one background task (`close_tmux_session_confirming_gone`), and the results are recorded with one save. A session a poll settled meanwhile is left as it is, one whose stop could not be confirmed keeps its intent and the notice says so. While the task runs the sheet lists nobody and 「停止」 on a session it is stopping does nothing. The list scrolls after eight rows, fewer in a low window, so the buttons stay on screen. Nothing is ever stopped without the button. Pinned by `idle_392_lists_a_session_a_day_after_its_last_answer_longest_unused_first`, `idle_392_leaves_out_whatever_a_stop_could_lose_or_break`, `idle_392_the_meter_reads_when_the_last_answer_was_written`, `idle_392_sheet_shows_who_stops_and_stops_only_the_ticked`, `idle_392_a_long_list_keeps_its_buttons_inside_the_smallest_window`, `idle_392_stops_the_terminals_after_every_cancellation_is_on_disk`, `idle_392_a_session_settled_or_unconfirmed_meanwhile_is_left_as_it_is`.

## States
- tmux missing: no automatic restore, relaunch, or retry is attempted (`self.tools.tmux`).
- Cancel pending and the store cannot confirm it durable: stop does not proceed until a recovery copy is confirmed.
- Restore refused: a session whose tab was closed, custom command, CLI session with no conversation id or no transcript, a session stopped before the quit, one that exited cleanly before the quit, or one still alive. It stays `Lost`/`Failed` with its manual verb and no toast.
- Missing, unreadable, over 1 MiB, or malformed `workspace-layout.json`: what is valid is restored, a project whose layout cannot be made whole falls back to opening its live sessions; unreadable file equals no file. Never a pane without a group, a session in two groups, more than `PANE_MAX` panes, or a share outside 0..1.
- A layout write that fails is said once.
- Persist failure after finding tmux gone keeps the session `Lost` and retries the save in the background.

## Invariants
- Automatic restores of one session form a streak: the pause after the n-th is `AUTO_RESTORE_COOLDOWN_SECONDS × 2^(n-1)` (15, 30, 60, 120, 240 s). A crash inside the pause leaves the session `Failed`/`Lost` and schedules a retry for when the pause ends; the retry is dropped if by then the session is no longer down or has a pending cancellation, waits while a launch is under way, and a retry that does not start the session counts as one and schedules the next. After `AUTO_RESTORE_MAX_RETRIES` (5) retries a further crash is not retried and a persistent banner names the session. A crash `AUTO_RESTORE_STABLE_SECONDS` (300) or more after the last restore starts a new streak. A manual start or resume clears the streak and any scheduled retry. Pinned by `auto_restore_326_repeat_crash_is_retried_after_its_pause`, `auto_restore_326_pause_doubles_and_gives_up_after_five_retries`, `auto_restore_326_a_handled_session_drops_its_scheduled_retry`, `auto_restore_326_a_retry_that_cannot_run_is_not_lost`, `auto_restore_326_a_stable_run_starts_a_new_streak`.
- Stop is recorded as intent before tmux is touched, so a crash or restart between the two still ends as `Cancelled`.
- Retry never kills a live terminal and never proceeds when liveness is `Unknown`.
- Every child process of these paths goes through `run_command_with_timeout`: 5 s for the kill-session a person is waiting for, 30 s (`TMUX_PATIENCE`, change 381) for what nobody waits for and giving up on would leave half done, such as making a session or ending a hung one.
- What a launch sends to tmux is never too long for it: past the 16 KB or the thousand arguments a `tmux` process takes, the command goes in through standard input (`run_tmux_child`, change 381). Pinned by `runtime_381_no_text_is_too_long_for_tmux`.
- A resume with no transcript never re-enters the resume path (it starts fresh once); an auto restore never selects the session, changes the page, or replaces the notice.
- Tmux session names are built through `managed_tmux_name` and checked by `is_safe_tmux_name`; the prefix is spelled in one place.
- A cleanly exited unpinned session closes its tab into 履歴; a pinned one stays.

## Code and tests
- Symbols:
  - `src/tmux.rs::tmux_observation` and `parse_tmux_observation`: Alive/Dead/Gone/Unknown plus exit status of a session's pane.
  - `src/tmux.rs::can_retry_session`, `retry_tmux_action`, `prepare_tmux_for_retry`: retry gate and old-terminal cleanup.
  - `src/tmux.rs::close_tmux_session_confirming_gone`, `tmux_cleanup_failure_result`: kill with re-observation.
  - `src/tmux.rs::launch_stored_session`, `stored_launch_command`: relaunch from the stored record.
  - `src/tmux.rs::respawn_tmux_pane`, `dead_pane_reopen_steps`, `reopen_or_start_plain_terminal`, `configure_tmux_session_steps`: shell fallback and the dead-pane footer suppression.
  - `src/app.rs::session_verb`, `resume_verb`, `SessionVerb`: the one verb per state.
  - `src/app.rs::stop_session`, `remove_session_record`, `start_ready_queued_sessions`: stop, delete, queue start.
  - `src/app/idle_stop.rs::idle_stop_targets`, `stop_idle_sessions`, `finish_idle_stop`, `ui_idle_stop_sheet`: the sessions unused for a day, their stop, and the sheet.
  - `src/app/relaunch.rs::relaunch_kind`, `RelaunchKind`, `take_cli_kind`, `terminal_provenance`: what a gone session is restarted as.
  - `src/app/relaunch.rs::reconcile_observed_tmux_gone`, `auto_restore_after_resize_gone`, `relaunch_remembered_sessions`, `restore_forced_sessions`: first-look and mid-run restore.
  - `src/app/relaunch.rs::auto_restore_ready`, `record_auto_restore`, `clear_auto_restore_cooldown`, `schedule_auto_restore`, `run_scheduled_auto_restores`: the streak, its doubling pause, and the scheduled retry.
  - `src/app/relaunch.rs::restore_workspace_layout`, `workspace_layout_snapshot`, `save_workspace_layout_if_changed`: tab and split persistence.
  - `src/ui/session_tree.rs::WorkspaceLayout`, `load_workspace_layout`, `save_workspace_layout`: the saved layout types and file.
  - `src/cli.rs::check_transcript_resume_readiness`: transcript validation before resume.
- Tests:
  - `session_verb_names_one_verb_per_state`: the verb table above.
  - `the_resume_hint_names_what_it_will_carry`: the hover lists carried options.
  - `only_an_idle_stop_loses_its_red`: red hover rule for the stop verb.
  - `retry_state_matrix_refuses_unsafe_terminals_and_cleans_only_dead_ones`: retry gate by tmux state.
  - `retry_preparation_preserves_live_tmux_and_removes_dead_tmux`: retry cleanup.
  - `terminal_cleanup_accepts_a_concurrent_disappearance_but_not_a_live_failure`: kill re-observation.
  - `a_stored_agent_command_with_a_line_break_is_refused_at_retry`: command gate at retry.
  - `cancellation_intent_survives_restart_before_external_stop_result_is_saved`: stop intent is durable.
  - `cancelling_a_queued_session_is_durable`: queued cancel survives.
  - `idle_392_lists_a_session_a_day_after_its_last_answer_longest_unused_first`, `idle_392_leaves_out_whatever_a_stop_could_lose_or_break`: who is listed.
  - `idle_392_the_meter_reads_when_the_last_answer_was_written`: the time comes from the transcript.
  - `idle_392_palette_opens_the_sheet_with_everyone_ticked`, `idle_392_sheet_shows_who_stops_and_stops_only_the_ticked`, `idle_392_sheet_closes_without_stopping_and_says_when_nobody_is_idle`, `idle_392_a_long_list_keeps_its_buttons_inside_the_smallest_window`: the sheet.
  - `idle_392_stops_the_terminals_after_every_cancellation_is_on_disk`, `idle_392_a_session_settled_or_unconfirmed_meanwhile_is_left_as_it_is`: the stop and its record.
  - `removing_a_queued_session_cancels_then_deletes_its_record`: delete order.
  - `persisted_ready_queue_is_discovered_after_restart`: queue after relaunch.
  - `the_workspace_comes_back_after_a_relaunch`: layout round trip.
  - `a_damaged_workspace_file_restores_only_what_is_whole`: layout damage.
  - `sessions_running_at_the_quit_come_back_when_their_terminal_is_gone`: first-look restore.
  - `the_relaunch_says_how_many_sessions_it_reopened`: the toast.
  - `model_check_a_session_is_relaunched_only_at_its_first_stored_look`: relaunch only at the first look.
  - `status_291_midrun_crash_auto_restores_in_same_tab_with_toast`: mid-run crash restore.
  - `status_291_auto_restore_cooldown_stops_crash_loop_until_manual_retry`: 15 s cooldown.
  - `auto_restore_326_repeat_crash_is_retried_after_its_pause`, `auto_restore_326_pause_doubles_and_gives_up_after_five_retries`, `auto_restore_326_a_handled_session_drops_its_scheduled_retry`, `auto_restore_326_a_retry_that_cannot_run_is_not_lost`, `auto_restore_326_a_stable_run_starts_a_new_streak`: the retry streak.
  - `status_291_clean_exit_and_stop_close_unpinned_tab_but_keep_pinned_and_history_open`: tab closing on clean exit or stop.
  - `pane_288_configure_tmux_suppresses_dead_pane_banner_and_keeps_scrollback`: no dead-pane footer.
  - `pane_288_clean_exit_reopens_interactive_session_as_shell`: clean exit leaves a shell.
  - `resume_refuses_empty_transcript_and_falls_back_to_clean_start`: empty transcript fallback.
  - `resume_sanitizes_truncated_trailing_transcript_line`: torn last line.
  - `resuming_a_session_with_no_transcript_starts_it_fresh_once`: no recursion.
  - `a_terminal_takes_the_kind_of_the_cli_running_in_it`: kind follows the CLI.
  - `backlog_346_hung_cli_detection_and_safe_auto_restore`: multi-signal hang detection distinguishes frozen/stopped CLIs from long turns and safely restores recoverable sessions without killing unrecoverable ones.

## Decisions inherited
- Change 045: validate the transcript before any native resume; an empty one starts fresh and a torn last line is repaired, because blind resumes revived wrong or crashing conversations.
- Change 270: a relaunch restores tabs and splits from `workspace-layout.json` and restarts only sessions found gone at the first look; clean `/exit`, cancelled, and custom-command sessions are never restarted.
- Change 288: a clean exit keeps the pane as a login shell and suppresses tmux's dead-pane footer; crashes restore in the same tab.
- Change 291: automatic restore has a 15 s per-session cooldown so a crash loop ends in 要対応; clean exit and stop close unpinned tabs into 履歴.
- Change 326: a crash inside the cooldown is retried after a doubling pause, five times at most, then stops with a banner, because a passing cause left unattended sessions stopped for good.
- Change 303: a vanished pane must not loop output errors; adopted or untracked CLI terminals recover their conversation on crash.
- Change 123: a tmux connect error must not block deleting a session.
- Change 160: a launch must not fail when a second pty is unavailable.
- Change 156: a launch may carry the person's own arguments or a chosen conversation id.
- Change 027: a restart keeps the options the agent was launched with.
- Change 305: a CLI tab keeps its mark across a relaunch.
- Change 381: a hung CLI's terminal ends off the frame; tmux has 30 s where giving up would lose something.
- Change 366: Plan account launches unset ambient API key env vars in tmux and support Grok (`GROK_HOME`) and OpenCode (`XDG_*_HOME`) directory isolation alongside Claude and Codex.
- Change 392: sessions unused for a day are stopped together, but only by the person: they were what filled the memory of a Mac left running, and which of them still matters is not something Operon can tell.
