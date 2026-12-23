# Spec: 状態の検知

## Behaviour
1. Each live session's activity is `Working`, `AwaitingInput`, or `Idle` (`AgentActivity`). `session_activity_for` returns the fresh hook status when there is one, else what the screen tracker last settled on. The row state is `session_status_kind` over that plus queue, cancellation, and the not-started flag. Pinned by `a_late_tool_event_does_not_reopen_a_finished_turn`, `a_late_tool_event_does_not_hide_a_question`.
2. Status groups shown to the person are exactly three, in this order: 「要対応」 (waiting for an answer, or crashed with no auto restore, or blocked by a failed prerequisite), 「実行中」 (starting, working, stopping, queued), 「アイドル」 (turn finished, or not started). Pinned by `status_291_groups_are_three_and_done_stopped_avoid_finished_word`.
3. 「未開始」 is a live `Active` Claude Code or Codex session that has had no first request: the hook `SessionStart` with a startup/clear source sets it, a first `UserPromptSubmit` clears it, a resume leaves 「アイドル」. It counts in the アイドル group, has its own centred-dot mark and the hover 「まだ最初の依頼を受けていません」, and survives a stale hook but not a turn or a new launch. Pinned by `unstarted_308_a_session_is_not_started_until_its_first_request`, `unstarted_308_the_mark_outlives_a_stale_hook_but_not_a_turn_or_a_launch`.
4. Hook mechanism: every managed session gets `OPERON_SESSION`, `OPERON_LAUNCH_TOKEN`, `OPERON_HOOK_ENDPOINT`, `OPERON_HOOK_SOCKET` and `OPERON_EXECUTABLE` in its environment. Operon listens on a Unix socket in `agent-hooks/` of the data directory; one managed shell script per CLI posts each event to it. The scripts, the registered commands and the handoff start `/bin/bash --posix` (`HOOK_SHELL`), the shell macOS's `/bin/sh` hands over to, so a hook is one program start and not two (change 381, `runtime_381_a_hook_starts_the_shell_itself`). An event whose launch token differs from the recorded one, or whose session is unknown, is ignored. A development install's session (change 362) also gets `OPERON_CHANNEL=dev`, and lives on the `tmux -L operon-dev` server. The five variables reach a pane from its session alone: `tmux_command` takes them out of the environment of every tmux it starts (`forget_pane_identity`), so a build that was itself run in another install's pane does not start a server whose panes default to that pane's session and socket (`dev_362_a_tmux_started_from_a_pane_does_not_inherit_the_panes_identity`). Every script begins by handing the event to the script of the same name beside the pane's `OPERON_HOOK_ENDPOINT` when that is another, executable file, so whichever install's script a settings file names, the install that started the pane receives the event. Pinned by `an_installed_hook_command_posts_a_reading_end_to_end`, `the_hook_socket_round_trips_a_posted_event`, `dev_362_a_hook_script_hands_the_event_to_the_install_that_started_the_pane`, `dev_362_a_development_session_says_which_install_started_it`, `dev_362_the_development_install_drives_a_tmux_server_of_its_own`.
5. Events registered: Claude `SessionStart`, `UserPromptSubmit`, `Stop`, `StopFailure`, `PostCompact`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure`, `PermissionRequest` (never `PreCompact`); Codex `SessionStart`, `UserPromptSubmit`, `Stop`, `PreToolUse`, `PostToolUse`, `PermissionRequest`; Antigravity `PreInvocation`, `PostInvocation`, `Stop`, `PreToolUse`, `PostToolUse`. Claude's three tool events are registered with `"async": true`; every other handler is synchronous. Pinned by `claude_tool_hooks_run_async_and_every_other_handler_waits`.
6. Install writes into `~/.claude/settings.json`, `~/.codex/hooks.json` (plus the feature flag and `trusted_hash` entries in `~/.codex/config.toml`), and the `operon-status` bundle of `~/.gemini/config/hooks.json`, plus every registered account folder. Foreign entries are kept; removal deletes only what Operon added. The settings files are shared by both installs and hold one Operon entry per event, so the development install neither installs nor removes anything for a CLI while the stable install's script for it exists and the stable install's hooks are on (its `agent-hooks/settings.json`, on when absent or unreadable); the stable install never yields (`dev_362_leaves_a_settings_file_the_stable_install_holds`). The settings screen reports 「フック 導入済み」/「フック 未導入」/「フック 失敗」 per tool. Pinned by `claude_hook_install_is_idempotent_and_keeps_every_foreign_entry`, `removing_hooks_restores_each_settings_file_to_its_foreign_entries`, `codex_hook_install_writes_a_config_codex_can_load`, `antigravity_hook_install_owns_only_its_bundle`, `a_missing_cli_is_reported_rather_than_registered`.
7. A hook reading is authoritative for `HOOK_STALE_AFTER_SECONDS` (30 minutes) after its last event. Older, or none, and the screen decides. Dropping a stale reading also drops the screen tracker, so the handover is a baseline and announces nothing. Pinned by `a_hook_state_keeps_its_turn_start_and_then_goes_stale`.
8. Screen reading (`detect_agent_activity`) looks only at the last `ACTIVITY_STATUS_TAIL_LINES` (12) non-blank lines: `esc to interrupt`, `esc to cancel`, `ctrl+c to interrupt`, or a Claude turn timer (an ellipsis followed by `(N s`) means `Working`; a workspace-trust prompt or numbered yes/no list means `AwaitingInput`; anything else is `Idle`. Working wins over the prompt shapes. Pinned by `reads_running_and_finished_screens_of_every_agent_cli`, `ignores_interrupt_hints_that_scrolled_above_the_footer`, `reads_run_state_from_the_live_pane_rather_than_its_scrollback`.
9. `observe_agent_activity` acts on `Working` at once but needs `ACTIVITY_CONFIRMATIONS` (2) agreeing polls to leave it.
10. Notices (`activity_notice`): Working→Idle is 「…が完了しました」, Working/Idle→AwaitingInput is 「…が入力を待っています」; the first settled reading is a baseline and a session boundary (`SessionStart` startup/resume/clear, manual `PostCompact`) never notifies. macOS notifications are sent only when 「ターンの完了・入力待ち・終了を通知する」 is on. Pinned by `announces_a_prompt_that_appears_while_idle_or_working`, `a_session_boundary_never_notifies`.
11. Working time (`track_working`, `working_time_label`): a session whose kind is `Working` is timed from when this run first saw it; under one minute shows nothing, 1 to 59 shows 「{n}分」, 60 and over shows 「{n}時間」, appended as 「 · 」 to the pane header, the project row, and the state hover. It restarts when the agent stops and resumes, and is not persisted. Pinned by `working_278_clock_runs_only_while_the_agent_works`, `working_278_time_is_said_in_minutes_then_hours`.
12. A hook status keeps its turn's start time across tool events in the turn, and keeps its last message (at most `HOOK_LAST_MESSAGE_MAX_CHARS`, 200). Pinned by `a_hook_state_keeps_its_turn_start_and_then_goes_stale`.
13. The workspace-trust prompt is answered automatically only when 「初回起動時のフォルダ信頼プロンプトを自動承認する」 is on, only for a prompt matched on the visible screen with a single affirmative option, by moving to that option; anything else is left alone. Pinned by `recognizes_only_workspace_trust_prompts_for_auto_approval`, `a_menu_that_is_not_a_trust_prompt_is_never_answered`.
14. The window's state per session is published to `agents.json` (see agents-cli) using the same reading.
15. Managed hooks for Claude Code and Grok Build also register `CwdChanged` (Claude runs it async) and never register Claude's `WorktreeCreate` replacement hook; every hook script reports a JSON-escaped POSIX `cwd` in the envelope. StatusLine management supports `TelemetrySilent`, `OperonDisplay` (no-`jq` POSIX `sh`), `WrapExisting` (backs up original `statusLine`, preserves user output, forwards telemetry, restores original on remove), and `Off`; Antigravity installs into `~/.gemini/antigravity-cli/settings.json` with `stack_with_default: true` and parses `quota.{remaining_fraction, reset_in_seconds}`. Pinned by `hook_events_include_cwd_changed_for_claude_and_grok_and_never_worktree_create`, `hook_scripts_report_escaped_cwd_and_pass_sh_syntax`, `statusline_wrap_existing_preserves_user_output_forwards_telemetry_and_restores_on_remove`, `statusline_operon_display_renders_without_jq`, `antigravity_statusline_installs_with_stack_with_default_and_removes_cleanly`.

## States
- Hook toggle off or CLI missing: that tool shows 「フック 未導入」 with the reason on hover; the screen reading decides.
- Hook install error: 「フック 失敗」; the reason shows on hover; nothing else is changed.
- Development install while the stable install holds the settings files: the development install writes nothing and still shows 「フック 導入済み」. Known limits: stable data left behind after the stable app is deleted still holds the files; and if the stable entry is missing from a file, development sessions report by screen until the stable install next starts.
- A registered account folder that does not exist is skipped and said, never created.
- Hook body over `HOOK_BODY_MAX_BYTES` (64 KiB) is dropped; headers over `HOOK_HEADER_MAX_BYTES` (8 KiB) likewise; an idle connection is dropped.
- Unrecognised screen wording reads `Idle`, so no false completion is announced.
- A Claude tool post that arrives late (async) after a Stop or after the question it preceded does not turn the row back to working or hide the question.
- Antigravity's tool event after its Stop does not turn a finished row yellow again.

## Invariants
- Hook scripts answer the CLI first and exit 0 on every path; their post is capped at 1.5 s; the hook entry timeout is `HOOK_ENTRY_TIMEOUT_SECONDS` (60).
- Antigravity's `PreToolUse` answer is `ask`, never `allow`.
- Install is idempotent, preserves foreign entries and file mode, and writes only when the document changed.
- In a test build `apply_hooks` does nothing when handed the home folder of the process itself, by its own path or through a link, so running the suite never changes the registrations of the person running it (change 362, `dev_362_a_frame_drawn_by_the_suite_leaves_the_homes_hooks_alone`, `dev_362_the_real_home_is_recognised_through_a_link`).
- The last `HOOK_SEEN_TOOL_IDS_MAX` (64) Claude tool-call ids are kept for ordering.
- `PreCompact` is never registered (an aborted compaction would pin a session at working).
- A reading is never used from a session whose launch token does not match.
- A session poll asks tmux once, with `list-panes -a`, for every session's liveness, terminal device and time of last output (change 344). A screen is read only for a session that wrote something since its last reading, whose pane is another or changed its size, or that was last read `READING_LIFETIME_SECONDS` (30) ago; one `ps` answers for every terminal that needs it (change 381). tmux prints what it has of a line it has spent 100 ms on, so a listing with a line that is not whole is no answer, instead of one that leaves a session out as gone (`tmux_panes_result`). A poll without an answer, also when tmux took too long or refused, changes no status, quote or turn being followed; the next poll asks again (`poll_against`).
- tmux is asked over one open control-mode connection (`run_tmux`), and by a child process whenever there is none; the two give the same `Output`. The connection sits in a hidden session, `_operon_<pid>_<n>`, that is never listed as a session, takes no part in window sizes, and keeps no client but control clients (`send_strays_on`, on the word of tmux's own notifications): whoever comes from the session beside it, as tmux's next and previous do, goes on to the one on its other side, whoever picked it from further away goes back, whoever comes from no session goes to the one used last, and with no session to go to is let go; a window or pane opened in it by a command that named no session goes on to the session used last. A server older than tmux 3.7 can be taken down, with every session on it, by a control client that comes or goes at the wrong moment, so it gets none and children ask instead (`takes_control_clients`; the running server is asked, not the `tmux` on disk). A command that types or starts something is never sent twice when the connection is lost; a reading one is asked again by a child (change 381).
- Status labels stay in the four group words plus 「未開始」; no colour-only distinction.

## Code and tests
- Symbols:
  - `src/tmux/hooks.rs::hook_events`, `hook_runs_async`, `hook_stdout_answer`, `hook_script`: what is registered and how it answers.
  - `src/tmux/hooks.rs::apply_hooks`, `install_claude_hooks`, `install_codex_hooks`, `install_antigravity_hooks`, `install_grok_hooks`, `apply_codex_config`: install and removal per CLI.
  - `src/tmux/hooks.rs::hook_handoff`, `stable_install_holds`, `stable_hooks_enabled`; `src/tmux.rs::tmux_socket`, `tmux_socket_for`, `terminal_attach_script`, `forget_pane_identity`, `PANE_IDENTITY_ENV_KEYS`: two installs sharing one set of CLI settings files (change 362).
  - `src/meter.rs::read_session_meter`, `collect_harness_efficiency`, `refresh_meter_snapshot`: local runtime meter (context %, prompt cache %, estimated cost).
  - `src/meter.rs::priced_model_keys`: the model IDs of the price table (`MODEL_PRICING`), which the model picker reads to name Claude's models (change 373, `docs/features/new-session/spec.md` behaviour 21). A new Claude version is added to that table once and is then both priced and offered.
  - `src/app/meter_view.rs::poll_meter_when_due`, `ui_session_meter`, `ui_home_efficiency_summary`: background polling and draw-path rendering.
  - `src/meter/plan_usage.rs::collect_plan_facts`, `parse_codex_rate_limits`, `parse_claude_profile`; `src/app/account_usage.rs::ui_account_usage`, `usage_entries`, `poll_plan_usage_when_due`: per-account plan usage in the toolbar — one chip per login (CLI icon, account badge, remaining share of the tightest window) whose tooltip lists the plan, every window with its reset, extra usage or credits, and API-key billing. Status-line readings are filed under the session's account (`OperonApp::account_limits`); Codex windows and plan come from the newest rollout in each `CODEX_HOME`, Claude's plan from each config dir's `.claude.json`. Pinned by `statusline_readings_are_filed_per_account`, `plan_facts_come_from_each_login_directory`, `codex_rate_limits_read_windows_plan_and_credits`, `claude_profile_reads_plan_and_extra_usage`, `usage_left_follows_the_tightest_unexpired_window`.
  - `src/tmux/hooks.rs::HookListener`, `serve_hook_connection`, `parse_hook_envelope`: the socket.
  - `src/tmux/hooks.rs::normalise_hook_event`, `HookReading`: an event to working/waiting/done.
  - `src/tmux/hooks.rs::apply_hook_reading`, `HookStatus`, `hook_status_is_fresh`: state machine, ordering guards, 30 minute freshness.
  - `src/tmux.rs::tmux_panes`, `tmux_panes_result`, `TmuxPanes::observation`, `TmuxPanes::device`, `foreground_cli_on`: the poll's one listing, read per session as `tmux_observation` reads one.
  - `src/tmux/connection.rs::run_tmux`, `TmuxConnection`, `Channel`, `READING_COMMANDS`: the open connection, what is asked over it, and when a child answers instead (change 381).
  - `src/tmux/observer.rs::poll_sessions`, `SessionObserver`, `SessionReading::stands`, `take_last_screen`: which sessions a poll reads again, and the last screen kept for a session that ended (change 381).
  - `src/app/meter_view.rs::MeterJobs`, `WORKSPACE_SYNC_TTL`, `src/meter.rs::MeterIndex`: transcripts are read on from where the last meter run stopped, and a session's branch is looked at again when its hint changes, a turn ends, or a hint arrives 30 s or more after the last look (change 381).
  - `src/tmux.rs::detect_agent_activity`, `is_agent_working`, `has_running_turn_timer`, `is_agent_input_prompt`, `agent_status_tail`: screen reading.
  - `src/tmux.rs::observe_agent_activity`, `activity_notice`, `activity_notification_body`: confirmation and notices.
  - `src/tmux.rs::auto_approve_workspace_trust_prompt`, `workspace_trust_answer_keys`: trust prompt.
  - `src/app/working_time.rs::working_time_label`, `track_working`, `with_working_time`: working clock.
  - `src/app.rs::session_activity_for`, `fresh_hook_status`, `drain_hook_events`, `apply_hook_event`, `session_status_kind_for`: where readings meet the row.
  - `src/config.rs::HOOK_STALE_AFTER_SECONDS`, `ACTIVITY_STATUS_TAIL_LINES`, `ACTIVITY_CONFIRMATIONS`: limits.
- Tests:
  - `reads_running_and_finished_screens_of_every_agent_cli`: working versus finished screens.
  - `reads_a_prompt_that_needs_an_answer_as_awaiting_input`: prompt shapes.
  - `ignores_interrupt_hints_that_scrolled_above_the_footer`: the 12-line tail.
  - `reads_run_state_from_the_live_pane_rather_than_its_scrollback`: live pane only.
  - `announces_a_prompt_that_appears_while_idle_or_working`: notices.
  - `a_session_boundary_never_notifies`: boundary events are silent.
  - `a_hook_state_keeps_its_turn_start_and_then_goes_stale`: turn start and 30 minute expiry.
  - `a_bookkeeping_event_after_an_antigravity_stop_keeps_the_row_finished`: agy ordering.
  - `a_late_tool_event_does_not_reopen_a_finished_turn`: late Claude post after Stop.
  - `a_late_tool_event_does_not_hide_a_question`: late post versus a wait.
  - `claude_tool_hooks_run_async_and_every_other_handler_waits`: async rule.
  - `claude_hook_install_is_idempotent_and_keeps_every_foreign_entry`: install.
  - `removing_hooks_restores_each_settings_file_to_its_foreign_entries`: removal.
  - `a_missing_cli_is_reported_rather_than_registered`: 「フック 未導入」.
  - `codex_hook_install_writes_a_config_codex_can_load`: Codex config.
  - `antigravity_hook_install_owns_only_its_bundle`: agy bundle.
  - `the_hook_socket_round_trips_a_posted_event`: socket round trip.
  - `an_installed_hook_command_posts_a_reading_end_to_end`: script end to end.
  - `every_managed_hook_script_is_valid_shell_that_cannot_fail`: scripts exit 0.
  - `runtime_381_the_connection_answers_as_a_child_does`, `runtime_381_no_character_means_anything_to_the_connection`, `runtime_381_a_lost_connection_types_nothing_twice`, `runtime_381_a_silent_server_is_given_up_on`, `runtime_381_where_a_client_is_sent_on_to`, `runtime_381_nobody_stays_in_the_connections_session`, `runtime_381_what_opens_in_the_connections_session_moves_on`, `runtime_381_an_old_server_gets_no_control_client`: the connection to tmux.
  - `runtime_381_a_quiet_session_is_not_read_again`, `runtime_381_when_a_reading_stands`, `runtime_381_the_last_screen_outlives_its_session`, `runtime_381_one_ps_reads_every_terminal`, `runtime_381_a_line_cut_short_says_nothing`, `runtime_381_a_poll_without_an_answer_changes_nothing`, `runtime_381_what_tmux_says_about_a_pane`: what a poll reads.
  - `runtime_381_the_end_of_a_turn_looks_at_the_branch_again`: the branch after a turn.
  - `working_278_clock_runs_only_while_the_agent_works`: working clock.
  - `working_278_time_is_said_in_minutes_then_hours`: label format.
  - `unstarted_308_a_session_is_not_started_until_its_first_request`: 未開始 rule.
  - `unstarted_308_the_mark_outlives_a_stale_hook_but_not_a_turn_or_a_launch`: 未開始 persistence.
  - `recognizes_only_workspace_trust_prompts_for_auto_approval`: trust prompt match.
  - `a_menu_that_is_not_a_trust_prompt_is_never_answered`: no other answers.
  - `status_291_groups_are_three_and_done_stopped_avoid_finished_word`: three groups.
  - `dev_362_leaves_a_settings_file_the_stable_install_holds`: the development install writes a shared settings file only when the stable install is absent or has hooks off.
  - `dev_362_a_hook_script_hands_the_event_to_the_install_that_started_the_pane`: the handoff, run through a real shell.
  - `dev_362_a_frame_drawn_by_the_suite_leaves_the_homes_hooks_alone`: a test's frame leaves its home's registrations as they were, run in a child whose home is a fixture.
  - `unhobble_345_agents_list_json_surfaces_working_seconds_and_context_percent`: wall-clock working start timestamp kept in lockstep during working-time tracking.
  - `backlog_346_hung_cli_detection_and_safe_auto_restore`: foreground process-group OS state (`T`/`Z`), cumulative CPU centiseconds, active child detection, screen hash, hooks, and transcript stamps distinguish hung CLIs from long turns.

## Decisions inherited
- Change 345: `track_working` keeps `working_since_epoch` in lockstep with `working_since` so `agents.json` exposes turn-start timestamps for elapsed-time queries without per-second disk writes.
- Change 015: state comes from the CLIs' own hooks first and from the bottom of the screen second; a hook reading is authoritative for 30 minutes; an unknown screen reads idle so no false completion is announced.
- Change 060: write only keys the CLI's own schema accepts (Codex rejected an Operon `hooks` key).
- Change 056: the trust auto-answer must find the affirmative option, not press whatever is highlighted.
- Change 278: working time is derived in memory from when this run first saw the turn; it is not stored.
- Change 281: waiting agents are counted on the Dock icon.
- Change 291: three status groups; the Finished state no longer blurs with 「アイドル」.
- Change 301: Claude's tool hooks run async so every tool call is not blocked; the ordering guard (seen tool ids) absorbs the resulting races.
- Change 308: 「未開始」 is a separate live state inside 「アイドル」, so a broadcast line cannot become another agent's first request by accident.
- Change 292: the output watcher coalesces bursts and does not poll blindly.
- Change 356: Grok Build reports through Claude-shaped hooks in a file of Operon's own (`~/.grok/hooks/operon-status.json`, `install_grok_hooks`), and Claude's script stands aside when `GROK_HOOK_EVENT` says Grok Build borrowed it. OpenCode has no command hooks; its state comes from the screen (`esc interrupt`), as Grok Build's also can (`ctrl+c:cancel`).
- Change 344: the poll's liveness is one `tmux list-panes -a`, not a `list-panes` per session and another per terminal; the capture stays per session, since it also feeds the conversation preview.
- Change 381: starting a process costs the whole window (33 ms in the middle, 55 ms at the 99th percentile, against 0.3 ms and 0.5 ms over an open connection), so what is asked many times a second goes over one connection, and a session in which nothing happened is not read.
- Change 366: hook installation and missing-account notices skip API-only accounts (which have no Plan login directory) while still following every Plan account folder.
