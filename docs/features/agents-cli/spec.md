# Spec: エージェント間の連携 (Operon agents)

## Behaviour
1. The binary run with the first argument `agents` (`AGENTS_CLI_SUBCOMMAND`) is `run_agents_cli`; verbs are `list [--json]`, `read <ID> [--lines N]`, `send <ID> <text>`, `wait <ID> [--until idle|waiting|either] [--timeout S]`. No verb prints `agents_usage`. The caller names itself by the conversation its CLI says it is run in (`CODEX_THREAD_ID`, `CLAUDE_CODE_SESSION_ID`), by `OPERON_SESSION` (the tmux name) and by its current directory. A managed session is given `OPERON_SESSION` and `OPERON_EXECUTABLE` also while the status hooks are off (change 430). Pinned by `agents_309_usage_names_every_verb`, `hooks_430_a_session_knows_itself_with_the_hooks_off`.
2. The caller's session is the one that shows its conversation (`AgentEntry::conversation`), else the one `OPERON_SESSION` names (`caller_session`, change 440). Codex runs the commands of all its panes from one server under the identity of the pane that started it, so what a Codex runs goes by that name only while the named session shows no conversation of its own and is of the project the command is run in. The caller's project is the project of its own session in the snapshot; failing that, the nearest registered project at or above its directory, or the project whose linked git worktree the directory is in. Only that project's sessions are visible to every verb. Pinned by `agents_309_list_shows_only_the_callers_project`, `agents_309_caller_is_found_by_session_then_folder`, `status_440_a_command_is_known_by_its_conversation`.
3. `<ID>` is the 8-character id `list` prints; any prefix of at least `AGENTS_ID_PREFIX_MIN` (4) characters (hyphens ignored, case-insensitive) naming exactly one session works. Shorter is exit 2 「セッション ID は 4 文字以上で指定してください。」; none is 「{id} に一致するセッションがありません。」; several is 「{id} は複数のセッションに一致します: …」 listing their ids. Pinned by `agents_309_target_prefix_must_name_exactly_one_session`.
4. `list` prints one row per session: id, state, agent, branch (`-` if none), name, and 「（自分）」 on the caller's own row. With only the caller present it adds 「このプロジェクトに他のセッションはありません。」. `--json` prints `{"project", "sessions": [{id, name, agent, state, branch, folder, self, working_seconds, context_percent}]}` where `working_seconds` is computed from the snapshot's turn-start timestamp `working_since` while `working` and `context_percent` comes from `SessionMeter::context_percent()`. Control characters are stripped from every field. Pinned by `agents_309_list_shows_only_the_callers_project`, `unhobble_345_agents_list_json_surfaces_working_seconds_and_context_percent`.
5. `read` returns the last N lines (default `AGENTS_READ_LINES_DEFAULT` 40, max `AGENTS_READ_LINES_MAX` 200) of the target's terminal with escape sequences and control characters (except newline and tab) removed. N outside 1..200 is a usage error. Pinned by `agents_309_read_returns_the_tail_within_its_ceiling`.
6. `send` joins the words, trims, and sends the text plus Enter. It refuses: empty text (usage); over `AGENTS_SEND_MAX_CHARS` (4,000); any control character, judged before trimming (「改行や制御文字を含む内容は送信できません。1 行にまとめてください。」); the caller itself (「自分自身には送信できません。」); a terminal at the shell's prompt, without an agent (`at-prompt`: exit 2 「{name} ではエージェントが動いていません。」, for the shell would run the text); one whose published state is otherwise not `idle` or `not-started` (exit 5); and one whose screen, re-read just before typing as its CLI draws it (`withholds_message`), shows a turn or a question (exit 5), or a menu or another view over the composer (`Hidden`), or Claude Code's list of sessions, whose box starts another conversation (`starts_another_session`; both exit 5 「{name} の画面に入力欄が出ていないため送信しません。」, change 433). The fresh screen can only withhold a send, never grant one. `read` and `send` go to the pane the agent is in (`AgentEntry::target`, change 440). Pinned by `agents_309_send_types_only_into_an_idle_agent_of_the_same_project`, `status_433_only_an_agent_at_rest_is_written_to`, `status_433_a_session_its_agent_has_left_is_not_published_as_running`, `agents_309_send_refuses_empty_long_or_control_text`, `agents_309_f1_control_characters_at_the_edges_are_refused`.
7. `wait` returns success when the target's state matches `--until` (`either` by default: idle or waiting). If the state already matched at the start, it returns only after the state has been left once, or has held `AGENTS_WAIT_SETTLE_SECONDS` (9) seconds: what a turn that no hook reports takes at most to be seen and published while Operon is behind other windows. `--timeout` is 1..`AGENTS_WAIT_SECONDS_MAX` (3600), default 600. If the target becomes `failed` or `lost`, or disappears: exit 2 「{name} は終了しました。」; if it is or comes to be `at-prompt`: exit 2 「{name} ではエージェントが動いていません。」. Timeout while not matching: exit 4; timeout while it has matched throughout: success. Pinned by `agents_309_wait_returns_when_the_state_arrives_or_times_out`, `agents_309_wait_options_are_checked`, `status_433_a_session_its_agent_has_left_is_not_published_as_running`.
8. Exit codes: 0 done, 1 tmux failure (`AGENTS_EXIT_TERMINAL`), 2 target/project/ended (`AGENTS_EXIT_TARGET`), 3 Operon not running (`AGENTS_EXIT_NOT_RUNNING`), 4 wait timeout, 5 the target cannot take an instruction now (`AGENTS_EXIT_BUSY`: 「{name} は作業中のため送信しません（状態: {state}）。」 when it is working, else 「{name} は今は指示を受け付けられないため送信しません（状態: {state}）。」), 64 usage. Pinned by `agents_309_tmux_failure_is_reported_with_its_reason`, `agents_309_stale_or_missing_snapshot_says_operon_is_not_running`.
9. The state each verb sees is the one the window shows, published to `agents.json` beside the store: `starting`, `working`, `waiting`, `idle`, `not-started`, `running`, `at-prompt`, `blocked`, `ready`, `queued`, `failed`, `lost`, `checking`, `stopping`; finished and stopped sessions are not listed. A terminal without an agent is `running` while a command runs in it and `at-prompt` while its shell waits (change 433). The folder is the session's worktree, else its project path. Pinned by `agents_309_snapshot_names_each_live_session_with_its_state`.
10. The window checks every `AGENTS_SNAPSHOT_CHECK_SECONDS` (1) whether the snapshot changed and hands a changed one to a writer thread; an unchanged one is rewritten every `AGENTS_SNAPSHOT_HEARTBEAT_SECONDS` (15). The file is removed on exit. Pinned by `agents_309_snapshot_is_due_on_change_or_heartbeat_only`, `agents_309_writer_applies_in_order_and_removal_is_last`.
11. Broadcast: 「アイドル中のエージェントへ送信…」 in the palette opens a sheet for the workspace's project (else the selected one). Targets are that project's agents that have finished a turn or are not started (`takes_a_request`) with a running terminal, never a terminal without an agent, listed with checkboxes, none chosen at open, with 「すべて選択」/「選択を解除」. Enter, or the button 「{n} 件に送信」 (enabled once someone is chosen and the line is not empty), hands the trimmed line to each chosen target that is still idle, off the frame: its screen is read once more, as `agents send` does, and the line and Enter are typed into the agent's pane (`message_agent`, change 440). Then it notices 「{n} 件のエージェントに送信しました。」, with 「送信できなかったエージェント: {name} ({reason})」 behind it, and staying up, when some were withheld or failed. One broadcast is on its way at a time. Empty text, or nobody chosen, sends nothing and says nothing. Pinned by `broadcast_306_sheet_opens_with_nobody_chosen_and_a_row_ticks`, `broadcast_282_reaches_only_the_projects_idle_running_agents`, `broadcast_306_send_reaches_only_the_chosen_idle_agents`, `unstarted_308_counts_as_idle_and_receives_a_broadcast`, `status_440_what_did_not_go_is_told_and_kept`.
12. Sessions that become idle while the sheet is open are added unchosen. Escape, the × and 「キャンセル」 close the sheet; with nobody idle it shows 「アイドル中のエージェントはいません。」. Pinned by `broadcast_306_an_agent_idle_after_opening_is_not_chosen`.

## States
- Snapshot missing, unreadable, over `AGENTS_SNAPSHOT_MAX_BYTES` (1 MiB), or older than `AGENTS_SNAPSHOT_STALE_SECONDS` (60): exit 3 「Operon が起動していないため、エージェントの状態を取得できません。」.
- Caller outside any registered project: refused with the target exit code.
- Target tmux name failing `is_safe_tmux_name`: refused (「{id} のターミナル名が不正です。」).
- tmux failure on read or send: exit 1 with tmux's reason.
- Output is written with `write_all` and a closed pipe is ignored.
- A working, waiting, or ended agent is never a broadcast recipient even if it was chosen earlier.

## Invariants
- The command never asks the window to do anything; it reads the snapshot and reaches tmux directly.
- Sends only reach agents that have finished their turn (or not yet started) in the caller's own project; the screen is re-read right before typing.
- The guardrails are not a security boundary: caller identity comes from its environment and directory, and anything running as the same user can already reach tmux.
- The snapshot is written off the frame thread; nothing in the draw path touches the disk.
- The broadcast line and the CLI `send` both type into the terminal as a single line followed by Enter, after one more look at its screen.
- One state word per kind, shared with the window; the CLI does not judge states a second time.

## Code and tests
- Symbols:
  - `src/tmux/control.rs::agents_cli`, `run_agents_cli`, `agents_usage`: dispatch and entry.
  - `src/tmux/control.rs::agents_list`, `agents_read`, `agents_send`, `agents_wait`: the four verbs.
  - `src/tmux/control.rs::find_target`, `caller_session`, `caller_project`, `fresh_snapshot`: scoping and staleness.
  - `src/tmux/control.rs::AgentSnapshot`, `AgentEntry`, `agent_state_token`, `read_agent_snapshot`, `agents_snapshot_path`: the published state.
  - `src/tmux/control.rs::AgentHost`, `LiveAgentHost`: the seam for tmux and the clock.
  - `src/app/agent_snapshot.rs::AgentSnapshotWriter`, `track_agent_snapshot`, `finish_agent_snapshot`, `agent_snapshot`: the writer thread and heartbeat.
  - `src/app/broadcast.rs::open_broadcast_sheet`, `broadcast_targets`, `broadcast_recipients`, `send_broadcast`, `finish_broadcast`, `ui_broadcast_sheet`: the sheet and the send.
  - `src/config.rs::AGENTS_SNAPSHOT_FILE`, `AGENTS_SEND_MAX_CHARS`, `AGENTS_WAIT_SECONDS_MAX`: limits.
- Tests:
  - `agents_309_list_shows_only_the_callers_project`: project scoping.
  - `agents_309_target_prefix_must_name_exactly_one_session`: id prefixes.
  - `agents_309_send_types_only_into_an_idle_agent_of_the_same_project`: send gate.
  - `agents_309_send_rechecks_the_screen_before_typing`: fresh screen check.
  - `agents_309_send_refuses_empty_long_or_control_text`: text limits.
  - `agents_309_f1_control_characters_at_the_edges_are_refused`: control characters before trimming.
  - `agents_309_read_returns_the_tail_within_its_ceiling`: read limits.
  - `agents_309_wait_returns_when_the_state_arrives_or_times_out`: wait rules.
  - `agents_309_wait_options_are_checked`: wait options.
  - `agents_309_stale_or_missing_snapshot_says_operon_is_not_running`: exit 3.
  - `agents_309_tmux_failure_is_reported_with_its_reason`: exit 1.
  - `agents_309_usage_names_every_verb`: usage text.
  - `agents_309_snapshot_names_each_live_session_with_its_state`: snapshot content.
  - `agents_309_snapshot_is_due_on_change_or_heartbeat_only`: snapshot cadence.
  - `agents_309_writer_applies_in_order_and_removal_is_last`: writer order and removal.
  - `agents_309_caller_is_found_by_session_then_folder`, `status_440_a_command_is_known_by_its_conversation`: caller identity.
  - `broadcast_306_sheet_opens_with_nobody_chosen_and_a_row_ticks`: nobody chosen at open.
  - `broadcast_306_send_reaches_only_the_chosen_idle_agents`: chosen recipients only.
  - `broadcast_306_an_agent_idle_after_opening_is_not_chosen`: late idle joins unchosen.
  - `broadcast_306_nobody_chosen_sends_nothing_and_keeps_the_line`: empty choice.
  - `broadcast_282_reaches_only_the_projects_idle_running_agents`: target set.
  - `unstarted_308_counts_as_idle_and_receives_a_broadcast`: not-started is a target.
  - `unhobble_345_agents_list_json_surfaces_working_seconds_and_context_percent`: live working duration and context fullness signals in JSON listing.

## Decisions inherited
- Change 440: a command is known by the conversation it is run in before the pane it names, because Codex's shared server gives the commands of every pane the name of one; and a broadcast looks at each screen before it types, as `send` did already.
- Change 345: `AgentEntry` stores turn-start `working_since` (Unix epoch seconds) rather than ticking elapsed seconds so `agents.json` stays byte-stable during a turn, and `list --json` computes `working_seconds` beside `context_percent`.
- Change 309: the window publishes its own state judgement to `agents.json` and the command reads it, so the CLI never disagrees with the window; scope is the caller's project, sends only to finished agents, with a screen re-check; stated as guardrails and not a security boundary.
- Change 282: one line can be sent to the idle agents of a project at once from the command palette.
- Change 306: broadcast reaches only sessions the person ticks, none preselected, after it reached tabs nobody chose.
- Change 308: a not-started agent counts as idle for send, wait and broadcast, and is listed as `not-started`.
- Change 281: the Dock badge counts waiting agents, using the same state reading.
- Change 279: a waiting agent can be answered from its row, with the same typed-line mechanism.
- Change 241: a custom command may not contain a line break; control characters are refused.
- Change 258: an agent starting in a project is told its knowledge exists, through the session-start hook.
