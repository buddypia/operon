# Spec: 履歴と CLI をまたぐ Handoff

## Behaviour
1. Discovery: 「ローカル CLI セッションを検出」 runs `scan_native_cli_sessions(project, 80)` in the background over Codex (`~/.codex/sessions` and its index), Claude Code (`~/.claude/projects`) and Antigravity (history index, process logs, per-conversation transcripts). Sessions belong to the project or its worktrees only. Each card shows the conversation id, branch, and last user request. The page draws only the first 12 results (`CLI_SESSIONS_SHOWN`) and, when more were found, says 「{total} 件のうち新しい {shown} 件を表示しています。」. Pinned by `discovers_local_claude_cli_sessions_for_a_project`, `discovers_native_codex_sessions_only_for_the_project`, `discovers_antigravity_sessions_with_conversation_ids`.
2. A card offers 「元の CLI で再開」 (native resume of that conversation) or a 「復元先」 choice with optional model and effort (remembered per CLI), and 「Handoff バンドルで引き継ぐ」; one 「Handoff メモ（任意）」 field sits above the cards. A card also has 「Finder で表示」 and a button that copies the resume command (「「{command}」をコピー」). Above the cards the section lists the project's three latest handoffs (source, destination, time). Choosing the same CLI is labelled 「〈エージェント名〉（同じ CLI に複製）」 and starts a second conversation without touching the source. The picker starts on another CLI, installed when one is (Codex, or Claude Code for a Codex conversation), and never preselects the source CLI (`default_handoff_target`). Pinned by `restore_never_preselects_the_cli_the_conversation_already_lives_in`, `restore_preselects_an_installed_destination`, `full_history_restore_offers_only_destinations_that_can_hold_the_history`, `a_handoff_starts_its_destination_on_the_chosen_model_and_effort`.
3. The `···` menu (also opened by a right click) of a Claude Code, Codex, Antigravity, or OpenCode session row, in the session column and in the history page's 「プロジェクト別」 list, lists 「〈エージェント名〉 へ Handoff」 for every supported CLI other than its own, labelled with the destination's configured model and effort (`handoff_menu_label`); disabled while an import runs. Grok Build rows offer none, as Grok Build does not store assistant replies locally (change 445). Pinned by `the_session_menu_names_the_handoff_model_and_effort`, `grok_174_surfaces_unreadable_transcript_and_settings_disclosure`.
4. A handoff never writes into the destination CLI's own store. `import_full_cli_history_with_note` validates the destination launch options first (a refused option costs no archive), snapshots the source transcript byte for byte, builds the bundle, and the destination starts a new session whose first message is the bundle. While this runs a dialog names the conversation and the destination, counts the seconds and offers 「バックグラウンドで続ける」, which closes only the dialog. Pinned by `import_full_cli_history_writes_handoff_bundle_and_manifest_without_touching_destination_store`, `shared_history_snapshot_preserves_the_source_jsonl_byte_for_byte`.
5. Bundle (`build_compact_handoff_bundle`) holds: the task (first user turn, else title or last request), source and destination CLI and the snapshot path, up to `HANDOFF_BUNDLE_MAX_TURNS` (8) recent User/Assistant turns of at most `HANDOFF_BUNDLE_TURN_MAX_CHARS` (1,200) characters each, up to `HANDOFF_TOOL_RESULTS_MAX` (3) latest tool results of at most `HANDOFF_TOOL_RESULT_MAX_CHARS` (1,000) characters (error and failure lines kept, repeats counted), and the person's note last. Total under `HANDOFF_BUNDLE_MAX_BYTES` (6,000). What looks like a secret in the turns, the task and the note is masked with `redact_remote_secrets` before anything is chosen or cut (the `source.jsonl` snapshot itself stays byte for byte). Pinned by `compact_handoff_bundle_bounds_turns_and_bytes_and_strips_tool_spam`, `a_long_handoff_keeps_the_persons_instruction_whole`, `a_handoff_carries_the_latest_tool_results_shortened`, `safer_defaults_handoff_bundle_masks_secrets`.
6. Over budget, what gives way, in order: older excerpt turns; tool results oldest first; the last turn's text; the task; the note only when it alone exceeds the budget. Every cut is marked with `HANDOFF_SHORTENED_MARKER` and never splits a marker. Tool results are never presented as User or Assistant turns; reasoning is not carried as native reasoning. Pinned by `a_handoff_gives_up_tool_results_before_the_last_turn_task_or_note`, `a_handoff_cut_never_splits_a_marker_inside_the_text`, `a_shortened_tool_result_keeps_its_error_lines_and_counts_repeats`.
7. Archive: each handoff stores `source.jsonl` (`SHARED_SESSION_SNAPSHOT_FILE_NAME`), `handoff-bundle.md` and `manifest.json` under `shared-sessions/<id>/` beside the store, directories `0700` and files `0600`. A conversation whose fingerprint is unchanged reuses its snapshot and note (a new non-empty note replaces the old one); one that moved on is snapshotted again; a reuse whose snapshot is gone or empty takes a fresh one. Pinned by `the_transcript_archive_is_readable_only_by_its_owner`, `an_unchanged_conversation_handed_off_again_reuses_its_snapshot_and_note`, `a_conversation_that_moved_on_is_snapshotted_again`.
8. Expiry: an archive unused by any handoff for `HANDOFF_ARCHIVE_TTL_SECONDS` (7 days) is deleted at the next launch or next handoff; only compact-handoff archives expire, archives made by earlier full-history restores stay. Sweep, reuse lookup and rewrite share one lock so a sweep cannot delete an archive a handoff is using. Pinned by `handoff_archives_unused_for_the_ttl_are_deleted_and_nothing_else_is`.
9. Restore accounting: every source record is classified by `TRANSCRIPT_VOCABULARY` (`transcript_class`) as conversation, reasoning, or operational; a kind with no row is restored as a counted fragment and named in the notice (`restore_classification_notice`), never dropped silently. The notice promises no marker the text does not carry. Pinned by `the_transcript_vocabulary_is_well_formed`, `an_unclassified_record_is_restored_and_reported`, `the_notices_printed_counts_account_for_every_record_read`.
10. Resume safety: before a native resume the transcript is checked (`check_transcript_resume_readiness`): empty or missing falls back to a fresh start with a notice; a truncated last line is repaired first. Pinned by `resume_refuses_empty_transcript_and_falls_back_to_clean_start`.
11. A managed Claude terminal's own conversation is read from Claude Code's session registry (`~/.claude/sessions/<pid>.json`), which outranks the stored id; Codex and Antigravity are recovered by time and workspace, and an ambiguous Codex match is refused. Pinned by `a_live_managed_claude_terminal_recovers_its_own_conversation_not_an_older_one`, `refuses_to_recover_an_ambiguous_managed_codex_conversation`.
12. 「ローカル履歴」 search (`search_local_transcripts`, background, one at a time) scans recent Claude Code and Codex transcripts for the words of the query, up to 50 hits, headed 「履歴の一致」. The search is started with 「履歴を検索」 or Enter in the field, and each word match has 「Finder で表示」. When 「意味検索」 is chosen and the model is ready, up to 20 indexed conversations of knowledge-enabled projects at cosine 0.70 or above are listed first under 「意味で一致（ナレッジが有効なプロジェクト）」, each with 「会話を開く」, and the word matches are then headed 「キーワードで一致」. 「「{query}」に一致するローカル履歴を {count} 件見つけました。」 reports the result; when a limit was reached or a file could not be read, the notice says instead that part of the history was left out. 「一致する履歴はありませんでした。」 appears only after a finished search for the text now in the field; while one runs the panel says 「履歴を検索しています…」. Under no match, while search by meaning is not in use, a line 「意味検索を有効にすると表記揺れも検索できます。」 offers 「設定で有効化する」. Pinned by `zero_match_transcript_search_obeys_shared_byte_and_line_budgets`.
13. 「セッションを検索」 keeps a session when the trimmed, case-insensitive text is contained in its list title, name, request, agent name, stored agent word, project name, or branch; list and grid use the same function. The 「グリッド」 view draws one card per project with 「セッションを開始」 and 「プロジェクトを開く」, and in it a card per session with its state, title, agent, account (when the session has one), what it depends on (or 「単独で開始します。」), 「{parent} によりブロック中」 when a dependency blocks it, 「セッションを削除」, 「ターミナルを表示」, closing a finished terminal, and stop, start or resume. A row of the 「プロジェクト別」 list has the title on its first line and, on its second, the agent's mark, the state (with the working time) and, for a session in a worktree, the branch set apart by 「·」 (change 430).
14. Multi-workspace crash recovery (change 416) expands seed workspaces with canonical spellings and linked git worktrees without expanding `$HOME` (`expanded_recovery_workspaces`, `path_matches_recovery_workspaces`). Claude registry matching prioritizes exact `tmux` session names before workspace and clock-skew fallback (`registered_claude_conversation_in_workspaces`, `corrected_managed_claude_conversation_in_workspaces`), and `claude_transcript_path_in_workspaces` falls back to a bounded `projects_root` scan when a legacy record lost its original directory. `recover_managed_claude_session_in_workspaces` allows empty goals, `codex_rollout_paths_in` scans without the old 160-file cap, Antigravity logs match workspace subdirectories and keep the matched `cwd`, and OpenCode recovers read-only from `session_v2` and legacy `session` with millisecond/second normalization and tie refusal (`recover_managed_opencode_session_in`, `opencode_session_directory_in`). Pinned by `crash_416_claude_registry_tmux_priority_and_hook_cwd_semantics`, `crash_416_manual_cli_recovery_across_claude_codex_antigravity_and_opencode`.

## States
- With no project that has a folder, the 「CLI セッション（過去の会話の検出と復元）」 section is not drawn. Before a scan it says 「Operon の外で起動したネイティブセッションを検出します。」; a scan that found nothing says 「このプロジェクトのローカル CLI セッションは見つかりませんでした。」. Until a scan has run, a project with saved references also says 「ローカル参照 {remembered_count} 件を保存済み。更新すると最新の履歴が優先されます。」.
- Source transcript unreadable: 「この会話のローカル履歴ファイルを読めないため復元できません: …」, nothing is written.
- Source with no restorable records: 「選択した元履歴には、復元できる記録がありません。」.
- Source over 100,000 records, or with more than 20 MiB of turn text: refused with a message that says which limit (`read_transcript_conversation`).
- Destination option refused by the launch gate: refused before any archive is made.
- Reused bundle: the finish notice says so.
- Search limits reached (entries, bytes, lines) or unreadable files: the result says history was omitted.
- A search already running: 「ローカル履歴の検索が既に実行中です。」
- Antigravity is read from its history index, process logs and transcript files only; no Antigravity database is opened.

## Invariants
- Bundle under 6,000 bytes, 8 turns, 1,200 characters per turn, 3 tool results of 1,000 characters each (`src/config.rs` constants).
- The task and the person's note are each held to 1,200 characters first (`HANDOFF_BUNDLE_TURN_MAX_CHARS`). Over the byte budget the note is cut last, only when it alone exceeds what is left.
- Creating a bundle runs no model and spends no tokens; the destination store is untouched.
- The source snapshot is a byte-for-byte copy; archive directory mode `0700`, file mode `0600`.
- Transcript scan budgets: `TRANSCRIPT_CANDIDATE_LIMIT` 600 files, `TRANSCRIPT_SEARCH_BYTE_LIMIT` 64 MiB, `TRANSCRIPT_SEARCH_LINE_LIMIT` 500,000, `TRANSCRIPT_FILE_MAX_BYTES` 20 MiB per file, `FILE_SCAN_VISIT_LIMIT` 100,000 entries; the manifest read is capped at `HANDOFF_MANIFEST_MAX_BYTES` and the archive scan at `HANDOFF_ARCHIVE_SCAN_MAX_ENTRIES`.
- A reader keeps no judgement of its own about another CLI's record kinds; `src/transcript.rs` is the only table.
- A conversation id is never inferred from what a terminal looks like when its own CLI publishes it.

## Code and tests
- Symbols:
  - `src/history.rs::import_full_cli_history_with_note`: the handoff pipeline (validate, snapshot or reuse, bundle, manifest).
  - `src/history.rs::build_compact_handoff_bundle`, `shorten_tool_result`, `handoff_tool_results`, `shorten_to_bytes`: bundle assembly and cuts.
  - `src/history.rs::sweep_expired_handoff_archives`, `reusable_handoff_archive`, `transcript_fingerprint`: archive reuse and expiry.
  - `src/history.rs::full_history_restore_destination`, `full_history_restore_transcript`: allowed destinations and source.
  - `src/history.rs::read_transcript_conversation`, `restore_classification_notice`, `RestoreClassification`: classification and its notice.
  - `src/history.rs::prompt_transcript_file_stamp`: lightweight file stamp (`modified`, `len`) used to detect transcript updates during prompt-turn hydration.
  - `src/transcript.rs::TRANSCRIPT_VOCABULARY`, `TranscriptClass`, `transcript_class`: the keep/exclude table.
  - `src/cli.rs::scan_native_cli_sessions`, `scan_codex_cli_sessions_in`, `scan_claude_cli_sessions_in`, `scan_gemini_cli_sessions_in`: discovery.
  - `src/cli.rs::search_local_transcripts`, `search_transcript_hit_limited`, `TranscriptSearchLimits`: full-text search with budgets.
  - `src/cli.rs::snapshot_native_transcript`, `shared_session_archive_directory`, `create_private_directory`: the archive on disk.
  - `src/cli.rs::check_transcript_resume_readiness`, `recover_managed_claude_session_in`, `recover_managed_claude_session_in_workspaces`, `recover_managed_codex_session_in_workspaces`, `recover_managed_antigravity_session_in_workspaces`, `recover_managed_opencode_session_in`, `opencode_session_directory_in`, `claude_transcript_path_in_workspaces`, `registered_claude_conversation_in_workspaces`, `corrected_managed_claude_conversation_in`, `corrected_managed_claude_conversation_in_workspaces`, `read_claude_session_registry_in`: resume safety and identity.
  - `src/app.rs::handoff_cli_session`: the app entry for both menus.
  - `src/app/history_cli.rs::ui_history_cli_section`, `ui_cli_sessions`: the CLI session discovery section and per-session resume/handoff cards.
  - `src/agents/settings.rs::handoff_menu_label`: the menu label.
- Tests:
  - `compact_handoff_bundle_bounds_turns_and_bytes_and_strips_tool_spam`: turn, byte and plumbing limits.
  - `a_long_handoff_keeps_the_persons_instruction_whole`: the note survives.
  - `a_handoff_cut_never_splits_a_marker_inside_the_text`: marker integrity.
  - `a_handoff_carries_the_latest_tool_results_shortened`: tool results section.
  - `a_shortened_tool_result_keeps_its_error_lines_and_counts_repeats`: error lines kept.
  - `a_handoff_gives_up_tool_results_before_the_last_turn_task_or_note`: cut order.
  - `a_tool_result_with_blank_lines_never_reads_as_conversation`: tool output is not a turn.
  - `import_full_cli_history_writes_handoff_bundle_and_manifest_without_touching_destination_store`: no destination write.
  - `a_handoff_starts_its_destination_on_the_chosen_model_and_effort`: chosen model and effort.
  - `the_session_menu_names_the_handoff_model_and_effort`: menu label.
  - `an_unchanged_conversation_handed_off_again_reuses_its_snapshot_and_note`: reuse.
  - `a_conversation_that_moved_on_is_snapshotted_again`: fresh snapshot.
  - `handoff_archives_unused_for_the_ttl_are_deleted_and_nothing_else_is`: expiry.
  - `shared_history_snapshot_preserves_the_source_jsonl_byte_for_byte`: byte-for-byte copy.
  - `the_transcript_archive_is_readable_only_by_its_owner`: modes.
  - `full_history_restore_offers_only_destinations_that_can_hold_the_history`: destinations.
  - `restore_never_preselects_the_cli_the_conversation_already_lives_in`: the source CLI is never preselected.
  - `the_transcript_vocabulary_is_well_formed`: table shape.
  - `an_unclassified_record_is_restored_and_reported`: unknown kinds.
  - `the_notices_printed_counts_account_for_every_record_read`: accounting.
  - `discovers_local_claude_cli_sessions_for_a_project`: Claude discovery.
  - `discovers_native_codex_sessions_only_for_the_project`: Codex discovery.
  - `discovers_antigravity_sessions_with_conversation_ids`: Antigravity discovery.
  - `zero_match_transcript_search_obeys_shared_byte_and_line_budgets`: search budgets.
  - `resume_refuses_empty_transcript_and_falls_back_to_clean_start`: empty transcript.
  - `a_live_managed_claude_terminal_recovers_its_own_conversation_not_an_older_one`: registry identity.
  - `refuses_to_recover_an_ambiguous_managed_codex_conversation`: ambiguity.
  - `crash_416_claude_registry_tmux_priority_and_hook_cwd_semantics`, `crash_416_manual_cli_recovery_across_claude_codex_antigravity_and_opencode`: multi-workspace recovery, tmux registry priority, direct Codex rollout lookup, Antigravity subdirectory capture, and OpenCode SQLite recovery.

## Decisions inherited
- Change 003: what to carry from another CLI's records is one table (`TRANSCRIPT_VOCABULARY`), because a restore had silently carried under half of a conversation.
- Change 061: a record with no row is restored and counted, not dropped, and the notice no longer claims fidelity nothing checks.
- Change 004: a terminal's conversation comes from Claude Code's own registry, not inference.
- Change 045: validate and repair the transcript before any native resume.
- Change 179: handoff builds a compact bundle plus a byte-for-byte source snapshot and does not synthesize history into the destination's store.
- Change 180: the destination's model and effort are chosen and remembered; unchanged conversations reuse their archive; archives expire after 7 days.
- Change 185: a long handoff keeps the person's instruction whole and says where Operon cut.
- Change 187: a cut never leaves a marker fragment.
- Change 193: the last tool results travel, shortened with errors kept, as a separate section and never as conversation.
- Change 310: session search reads what the row shows; "no match" is said only after a finished history search.
- Change 356: Freehand is gone. `CliProvider::OpenCode` and `CliProvider::Grok` are handoff destinations only: `full_history_restore_transcript` refuses them as a source, because OpenCode keeps conversations in SQLite and Grok Build keeps none locally.
- Change 346: adds `src/transcript.rs::transcript_file_stamp` so background session polls can check transcript growth for hung-CLI detection without filesystem I/O in draw-path modules.
- Change 416: crash recovery searches across expanded linked worktrees and non-`$HOME` subdirectories, prioritizes Claude registry `tmux` matches, removes the 160-file cap on Codex ID lookup, and reads OpenCode SQLite defensively in read-only mode.
- Change 427: `prompt_transcript_file_stamp` lets background prompt-turn hydration check transcript growth without reading the full file on every poll.
- Change 438: `SpokenTranscript` in `src/history.rs` reads what the two sides said for the 会話 panel of the terminal pane. A restore and a handoff read as before: `TRANSCRIPT_VOCABULARY` still carries tool results and summaries across.
- Change 445: OpenCode joins discovery and handoff-from via its read-only local SQLite database (`OPENCODE_DB` or `~/.local/share/opencode/opencode.db`), supporting both `session_v2`/`session_message` and legacy `session`/`message`/`part` schemas with directory-filtered SQL queries (`WHERE directory = ?1 ORDER BY time_updated DESC LIMIT ?2`) and cached `canonicalize()`. Grok Build remains resume/destination-only and reports clearly why local replies cannot be read for handoff or knowledge collection.
- Change 446: `handoff_cli_session_with_options`, `handoff_managed_session_with_options`, and `finish_full_history_import_with_options` honor locked project/group account bindings (`validate_launch_account` and `account_ready_to_launch` before spawning), remember the destination session's account, restrict Claude registry correction to Claude sessions, and preserve the source session's allowed linked git worktree path (`is_allowed_session_path`).
