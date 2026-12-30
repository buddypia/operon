# Spec: 新しいセッション

## Behaviour
1. 「新しいセッション」 (⌘N, or the buttons that open it) draws the launch sheet over the current page without navigating. Esc or 「閉じる」 closes it without launching (an open popup takes the Esc first); ⌘↩ presses the launch button when it is enabled. A stray click on the scrim does nothing.
2. The sheet header carries a project picker. Projects are listed with the latest-started first, then never-used ones by newest added, and a filter 「プロジェクトを絞り込み」 appears from 8 projects (`LAUNCH_PROJECT_FILTER_MIN`). The list ends with 「新しいプロジェクト…」, which opens the in-app folder picker (`docs/features/project-list/spec.md` behaviour 14–16) in the sheet's place; the sheet returns, with the request typed so far, when the picker closes. A folder dropped on the sheet becomes its project. A folder that is already a project is switched to, not duplicated; a path that is not a folder changes nothing. Pinned by `launch_294_recent_projects_come_first`, `launch_294_project_list_ends_with_new_project`, `folder_317_the_launch_sheet_takes_the_typed_folder`.
3. With no project at all the sheet shows 「まだプロジェクトがありません。」 and 「フォルダを選択…」 instead of closing.
4. 「エージェント」 offers Codex, Claude Code and Antigravity (persisted kind `"gemini"` launches `agy`) with a mark for those available on this Mac, and 「別のコマンドを使う」, which asks for 「起動コマンド（必須）」.
5. 「アカウント」 appears only for Claude Code and Codex with a registered account; the default is 「このマシン」.
6. 「依頼（任意）」 takes the first message. 「テンプレートを挿入」 offers four built-in requests and the files in the project's `.operon/prompts/`. 「GitHub Issue から取得…」 (only when `gh` is available) lists open issues; choosing one fills the request and the session name. `@` opens candidates `@diff`, `@knowledge:<title>` and project files (up to 8); they are inserted as text and not expanded by Operon. Pinned by `test_prompt_templates_defaults_and_custom`, `test_github_issue_parsing`.
7. 「作業場所」 is 「プロジェクト直下」 or 「ワークツリー: {branch}」 (a worktree made in the project's worktree tab), with 「プロジェクト直下に戻す」 and 「作業フォルダを Finder で表示」.
8. 「詳しい設定（任意）」 is folded by default and holds 「セッション名（任意）」, the CLI's own mode (labelled with that CLI's word), 「推論の深さ」, the CLI's switches, 「追加の引数（任意）」 (not for the custom command), 「再開する会話 ID（任意）」, and 「ほかのセッションの後に開始」. Mode, effort and switches are chosen only from the CLI's own catalogue; `resolve_agent_flags` enforces switches that exclude each other, and setting a mode that invalidates a ticked switch unticks it. Pinned by `the_launch_screen_offers_every_mode_and_switch_the_agent_has`.
9. 「追加の引数（任意）」 accepts whitespace-separated switches that start with `-`, use only the characters allowed for agent commands, are written `--name=value`, and are at most 1,024 characters. A switch the sheet owns (`--model`, `--effort`, `--permission-mode`, `--sandbox`, `--mode`, `--session-id`, `--resume`, `--conversation`, `--new-project`, or any ticked-switch flag) is refused. They are appended after the ticked options. Pinned by `typed_launch_arguments_refuse_bare_words_unsafe_characters_and_owned_options`.
10. A conversation ID resumes that conversation with every merged option (`claude <options> --resume <id>`, `codex resume <options> <id>`, `agy <options> --conversation <id>`). It is refused with a message for an unsafe ID, a non-empty request, or a ticked switch the resume cannot honour. The ID is empty at app start, cleared after a launch and when the agent changes. Pinned by `a_resume_id_reopens_that_conversation_with_every_merged_option`, `a_resume_id_refuses_malformed_ids_a_request_and_a_new_project`.
11. 「複数エージェントで並走（別 worktree で比較）」 is drawn only when the project is a Git repository. With two or more of the agents a session can start with (`arena_candidates`, from `WORKSPACE_LAUNCH_CHOICES`) ticked (only available ones by default), a launch gives each its own new worktree and branch named `<base>-<agent>`; fewer than two ticked means no arena. Pinned by `ide_261_parallel_arena_agents_and_branch_names`, `overlap_393_every_agent_on_the_sheet_joins_a_parallel_run`, `overlap_393_opencode_and_grok_start_in_parallel`.
12. A dangerous switch or mode shows 「危険」 and 「{label}（危険）」; the launch button stays disabled until 「理解したうえで起動する」 is ticked. The same gate applies to a custom command and to typed arguments carrying such a flag, and editing the arguments withdraws the tick. Pinned by `a_dangerous_switch_cannot_be_launched_without_the_acknowledgement`, `a_dangerous_switch_typed_into_a_custom_command_still_asks`, `typed_launch_arguments_that_skip_permissions_need_the_acknowledgement`.
13. 「この設定を毎回使う」 pins the current agent, model, mode, effort, switches, command, arguments and account. Each opening of the sheet starts from the pin. Editing the form does not change the pin; 「今の設定で固定し直す」 does. A pinned account that no longer exists opens as 「このマシン」; unchanged pin keeps its acknowledgement. Pinned by `pinned_launch_fills_the_sheet_each_time_it_opens`, `pinned_launch_drops_what_no_longer_holds`.
14. Without a pin, the last-used model, mode, effort, switches, custom command and arguments per agent, and the last selected agent, are written to `recent-agent-settings.json` and loaded on the next opening and on app start. Pinned by `recent_agent_settings_save_and_load_round_trip`, `recent_agent_settings_sanitizes_invalid_options`.
15. The footer shows 「ターミナルだけ開く」 (plain `tmux` shell, no agent) and 「{agent} を起動  ⌘↩」. The launch button is disabled, with a reason shown, for 「起動コマンドを入力してください」, 「tmux が必要です」, 「選んだ AI が見つかりません」 (with 「設定を開く」), 「worktree 操作の完了待ち」, or 「上の確認にチェックを入れてください」.
16. 「ほかのセッションの後に開始」 queues the session until every selected predecessor is done; a waiting session offers 「今すぐ開始」. A failed or cancelled predecessor leaves the waiting session blocked and never starts it. Pinned by `queues_until_every_dependency_is_done`, `failure_or_cancellation_never_releases_a_dependency`.
17. A launch shows a progress modal naming 「作業フォルダ」, 「プロジェクト」, 「エージェント」, 「起動コマンド」 and the request; on success it opens the terminal workspace with the new session selected, on failure it shows the reason with 「再試行」, 「設定を開く」 and 「閉じる」. A successful launch clears the request. Pinned by `the_launch_modal_names_what_it_is_doing`.
18. The terminal workspace's tab-strip 「+」 opens a menu with the plain terminal and Codex / Claude Code / Antigravity (an unavailable CLI is disabled with 「未準備（設定で確認）」). The menu defaults to the pane’s project root. Users can opt into inheriting the session folder in Settings. Choosing an agent starts it there with no request, using the pin when it is for the same CLI, else the last-used options. Beside an agent that takes a model the row names the model that press starts with (「既定」 for the CLI's own default); pressing the name instead opens the model list of behaviour 21 and starts the agent on the model chosen there. It writes neither the sheet's draft nor `recent-agent-settings.json`. If those options need the danger acknowledgement, and neither the pin carries it nor 「理解したうえで起動する」 is remembered for exactly that agent, mode, switches and arguments, nothing starts and the sheet opens on that CLI and folder. Pinned by `session_273_agent_launch_uses_pane_and_remembered_options`, `session_273_dangerous_options_open_the_sheet`, `consent_437_a_remembered_tick_covers_the_plus_menu_and_the_phone`, `session_273_missing_cli_is_disabled`.
19. A paired phone with `FullControl` can start a session in a project (change 358): a plain terminal goes through `launch_empty_session_at`, an agent choice through `workspace_agent_launch` with `LaunchPlace::Project`. A choice that would open the Mac's confirm step is refused with 「この起動オプションは Mac 側での確認が必要です。」 instead of waiting on a dialog nobody sees; a combination already agreed to on the Mac opens no such step (behaviour 18). Pinned by `remote_358_window_carries_out_remote_workspace_actions`, `consent_437_a_remembered_tick_covers_the_plus_menu_and_the_phone`.
20. Newly launched `Session` records initialize `auto_named: false` so automatic worktree/branch renaming applies only when eligible and never overwrites a user-entered tab name.
21. 「モデル」 is chosen beside the agent, under 「アカウント」 and outside the folded section, for every agent that takes a model (`agent_accepts_model`). The field names the model in use with its `--model` value beside it, 「既定（CLI に任せる）」 when the CLI is left to choose. Pressing it opens one list, shared with the Handoff card and the + menu: a search field, 「既定（CLI に任せる）」, then the models under the sections their CLI files them in. Claude Code has no command that lists its models, so each alias (`fable`, `opus`, `sonnet`, `haiku`) is named by the newest version in the price table (`MODEL_PRICING`) under 「最新」 and still started by the alias; the two versions before each are offered by full ID under 「以前のバージョン」. A CLI that serves several vendors is filed by vendor. A list longer than 8 is led by up to 3 「最近使ったモデル」. Typing narrows the list by name, ID or description, and what is typed — one safe word no CLI listed — can be used as the ID. ↑↓ and Enter choose from the keyboard; 「モデル一覧を再取得」 fetches the lists again. Pinned by `picker_373_claude_aliases_are_named_by_their_newest_version`, `picker_373_rows_are_sectioned_searched_and_led_by_recent_models`, `picker_373_what_is_typed_can_be_used_as_an_id`, `picker_373_the_launch_sheet_chooses_a_model_beside_the_agent`, `picker_373_a_typed_id_is_chosen_from_the_keyboard`, `picker_373_the_plus_menu_lists_models_and_starts_the_one_chosen`.
22. Change 410. The launch sheet's project picker places 「フォルダなしで作成…」 (`LaunchProjectPick::NewPathless`) before 「新しいプロジェクト…」, and the empty-project view offers 「フォルダなしで作成…」 beside 「フォルダを選択…」. When a pathless project is selected, 「作業場所」 shows 「ホームフォルダ (~)」 with 「フォルダ未設定」, and Git/folder-only controls (arena, GitHub Issue fetch, `@` context mentions and autocomplete) are omitted.
23. Change 429. `AgentModelCatalog::start_refresh` runs per-CLI discovery in parallel via `std::thread::scope`, and `AgentModelCatalog::revision` increments whenever `poll` (or `set_for_test`) updates the catalog so callers such as `sync_remote_bridge` publish freshly discovered models without waiting for the next snapshot interval. Pinned by `remote_429_get_terminal_history_and_refresh_models_permissions`.

## States
- tmux missing: launch and 「ターミナルだけ開く」 are refused with the reason; the + menu still lists 「ターミナル」 and reports the missing tmux when chosen.
- Agent missing: the button is disabled and a shortcut to Settings is shown.
- Worktree mutation running: launches are fenced until it ends.
- Launch failure: the progress modal's error state; no session record is kept for a refused resume ID or refused arguments.
- A settings file with unknown or unsafe values is sanitised on load (strings capped at 1,024 characters, custom command at 4,096) and old files without newer fields load with defaults.
- A pinned launch that no longer holds (missing agent, option, account) drops what is invalid.

## Invariants
- Options come only from each CLI's own catalogue or a guarded typed switch; Operon never invents a flag.
- A launch that includes a permission-skipping flag cannot start without the acknowledgement, whichever way the flag got there (ticked, typed, custom command, remembered, pinned, resume).
- Opening, changing and closing the sheet never navigates away from the current page, and a stray click never discards a request in progress.
- The ID of a conversation to resume belongs to one CLI and is never remembered.
- The + menu never rewrites the sheet's draft or the remembered settings.
- Launch commands pass `is_safe_agent_command` / `is_safe_agent_option`.
- Settings are saved atomically beside the store as `recent-agent-settings.json`.

## Code and tests
- Symbols:
  - `src/app/screens.rs::ui_launch_sheet`: the sheet, scrim, Esc and ⌘↩ handling.
  - `src/app/screens.rs::ui_launch_form`, `ui_launch_options`, `ui_launch_footer`: form, option pickers, footer.
  - `src/app.rs::ui_launch_modal`: the launch progress modal.
  - `src/app/launch_projects.rs::launch_project_choices`: project order and filter; `register_project_folder` adds a folder.
  - `src/app/launch_menu.rs::ui_workspace_launch_menu`: the tab strip's + menu; `workspace_agent_launch` decides start or confirm.
  - `src/agents.rs::build_agent_launch_command`: the command from agent, options and request.
  - `src/agents.rs::resolve_agent_flags`, `agent_flag_options`: switch catalogue and exclusivity.
  - `src/agents.rs::launch_needs_acknowledgement`, `arguments_need_acknowledgement`: the danger gate.
  - `src/agents.rs::typed_launch_arguments`: validation of typed switches.
  - `src/agents.rs::launch_command_resuming`: resume with merged options.
  - `src/agents.rs::commit_message_command`, `ai_diff_review_command`, `knowledge_judge_command`: read-only, ephemeral one-shot CLI helpers with calibrated reasoning effort (`low` / `medium`).
  - `src/agents/models.rs::AgentModelCatalog`, `AgentModelOption`: dynamic per-CLI model discovery (Codex cache, `agy models`, `grok models`; Claude's aliases named from `src/meter.rs::priced_model_keys`) merged with MRU; `model_picker_rows`, `model_picker_typed_entry` decide what the list shows.
  - `src/app/model_picker.rs::ui_model_picker`, `ui_model_list`: the model field and its list; `src/app/launch_menu.rs::ui_launch_model_row`, `ui_handoff_model_picker` place them.
  - `src/agents/settings.rs::RecentAgentSettings`, `PinnedLaunch`, `sanitize_agent_launch_settings`: remembered and pinned settings.
  - `src/util.rs::arena_candidates`, `parallel_arena_agents`, `arena_worktree_branch_name`: the arena's agents and branches.
  - `src/config.rs::PROMPT_TEMPLATES_RELATIVE_DIR`, `LAUNCH_EXTRA_ARGS_MAX_CHARS`: template directory and argument ceiling.
- Tests:
  - `the_launch_screen_offers_every_mode_and_switch_the_agent_has`: catalogue on screen.
  - `a_dangerous_switch_cannot_be_launched_without_the_acknowledgement`: danger gate.
  - `a_dangerous_switch_typed_into_a_custom_command_still_asks`: custom command gate.
  - `typed_launch_arguments_refuse_bare_words_unsafe_characters_and_owned_options`: typed switch rules.
  - `typed_launch_arguments_that_skip_permissions_need_the_acknowledgement`: typed danger.
  - `a_resume_id_reopens_that_conversation_with_every_merged_option`: resume command.
  - `a_resume_id_refuses_malformed_ids_a_request_and_a_new_project`: resume refusals.
  - `recent_agent_settings_save_and_load_round_trip`: remembered settings.
  - `recent_agent_settings_sanitizes_invalid_options`: sanitising.
  - `pinned_launch_fills_the_sheet_each_time_it_opens`: pin behaviour.
  - `pinned_launch_drops_what_no_longer_holds`: stale pin.
  - `ide_261_parallel_arena_agents_and_branch_names`: arena agents and branch names.
  - `queues_until_every_dependency_is_done`: ordering.
  - `failure_or_cancellation_never_releases_a_dependency`: blocked queue.
  - `the_launch_modal_names_what_it_is_doing`: progress modal.
  - `session_273_agent_launch_uses_pane_and_remembered_options`: + menu launch.
  - `session_273_dangerous_options_open_the_sheet`: + menu danger path.
  - `session_273_missing_cli_is_disabled`: unavailable CLI.
  - `consent_437_a_remembered_tick_covers_the_plus_menu_and_the_phone`: remembered consent outside the sheet.
  - `picker_373_claude_aliases_are_named_by_their_newest_version`: Claude's list.
  - `picker_373_rows_are_sectioned_searched_and_led_by_recent_models`: sections, search, recent models.
  - `picker_373_what_is_typed_can_be_used_as_an_id`: typed IDs and the + menu's caption.
  - `picker_373_the_launch_sheet_chooses_a_model_beside_the_agent`: the sheet's model field.
  - `picker_373_a_typed_id_is_chosen_from_the_keyboard`: search focus, typed ID, Enter.
  - `picker_373_the_plus_menu_lists_models_and_starts_the_one_chosen`: the + menu's model list.
  - `launch_294_project_list_ends_with_new_project`: project list.
  - `launch_294_folder_dropped_on_the_sheet_becomes_its_project`: dropped folders.
  - `launch_294_recent_projects_come_first`: project order.
  - `test_prompt_templates_defaults_and_custom`: templates.
  - `test_github_issue_parsing`: issue import.
  - `unhobble_345_one_shot_commands_calibrate_effort_and_ephemerality`: calibrated effort and ephemeral flags for read-only helpers.

## Decisions inherited
- Change 345: read-only one-shot helpers (`commit_message_command`, `ai_diff_review_command`, `knowledge_judge_command`) pass explicit effort and ephemeral/no-persistence flags per CLI.
- Change 042: a launch shows a progress modal and reports failure in plain Japanese with retry.
- Change 072: each agent remembers its own last launch settings across sessions and restarts.
- Change 092: the launch form is a sheet over the current page, not a tab, so starting a session never navigates.
- Change 138: 「この設定を毎回使う」 pins a whole combination; the form's edits do not alter it, so a launch is repeatable.
- Change 156: a person's own switches are accepted only as guarded, non-owned switches, and a conversation ID resumes with every merged option; refusals write no record.
- Change 219: the launching CLI's terminal must not be hidden by the progress modal.
- Change 261: arena launches, `@` mentions and template/issue sources feed the request without Operon expanding them.
- Change 273: the + menu starts a terminal or agent in the pane's place without touching the sheet's draft, and sends dangerous options through the sheet.
- Change 294: adding a project happens inside the sheet, and the sheet never closes just because no project exists.
- Change 356: OpenCode and Grok Build replace Freehand. Grok Build offers model, effort, permission mode and `--always-approve`; OpenCode offers `--auto` and no model field (`agent_accepts_model`), since its interactive command takes none.
- Change 373: the model is part of choosing the agent, so it is on the sheet's face and not in the optional fold; a model is shown by a name a person recognises with the exact value the CLI is started with beside it; Claude's names are derived from the price table instead of a second list to keep in step.
- Change 393: the sheet's ticks and the arena launch read one list. The launch kept its own of three, so OpenCode and Grok Build were left out unsaid, and those two alone started one session of the agent selected above them.
- Change 437: a remembered 「理解したうえで起動する」 counts wherever that exact combination starts, the + menu and a paired phone included. Only the pin's consent counted there, and the pin is for one CLI, so every other CLI agreed to on the Mac was refused on the phone.
