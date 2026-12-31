# Spec: ナレッジ

## Behaviour
1. Knowledge is opt-in per project. On the project's 「ナレッジ」 tab a disabled project shows an explanation, 「このプロジェクトでナレッジを集める」, and when the model is absent 「モデルを取得して始める（310 MB）」. No database is created and no conversation read until it is enabled. The menu 「収集を止める」 has 「収集を止める（ナレッジは残す）」, which disables collection and keeps entries, and 「ナレッジを削除…」, which asks, in a card under the tab's heading (`delete_question`), 「{n} 件のナレッジを削除しますか？」 (「元に戻せません。」, 「キャンセル」, 「ナレッジを削除」) and then clears and disables. Pinned by `knowledge_edits_create_a_database_only_on_enable`.
2. The embedding model is EmbeddingGemma 2 (`ggml-org/embeddinggemma-2-GGUF`, a pinned revision, Q8_0, 768 dimensions). It is downloaded once, checked against a pinned SHA-256 and byte size, and used on this Mac only. Settings → データと復旧 → 「意味検索（EmbeddingGemma 2）」 can fetch (「モデルを取得（310 MB）」), cancel (「中止」), retry (「再試行」), delete (「モデルを削除」), and choose 「ローカル履歴の検索」 between 「キーワードのみ」 and 「意味検索」.
3. A run starts 30 s after launch and every 600 s, or on 「今すぐ更新」. One run takes the enabled projects one after another; for each it lists at most 200 sessions, processes at most 20 conversations, embeds at most 1,500 texts, and stops after 180 s. A second run is not started while one is running. A conversation whose transcript changed in the last 300 s is left for a later run, also on 「今すぐ更新」.
4. A conversation is split into exchanges (a person turn with the agent's reply). Exchanges under 120 characters are dropped and long ones capped at 4,000; at most 400 per conversation in one run; later runs continue where the last one stopped. Exchanges are ranked locally against fixed keep/drop exemplars plus a structure bonus; at most 8 candidates per conversation go on.
5. An exchange that quotes the knowledge command, or whose vector is within cosine 0.98 of an exchange already recorded as a source, is not a candidate. Pinned by `exchanges_quoting_knowledge_results_or_copies_are_not_candidates`.
6. Candidates go to one judge call per conversation, run by the CLI that held the conversation (read-only, ephemeral) with a working directory outside the project. If that CLI is not installed or paused, the remaining CLIs are tried in order (Claude Code, Codex, Antigravity). A provider that paused stays skipped for the rest of the run. Timeout 120 s, prompt ≤ 64 KiB (person turn cut to 800 chars, agent turn to 1,600), answer ≤ 16 KiB. At most 30 judge calls per project per UTC day. Pinned by `judge_command_is_read_only_ephemeral_and_runs_outside_the_project`, `cli_judge_falls_back_to_an_available_cli_and_skips_failed_ones`.
7. The judge answers 0 to 5 entries, each with a kind (「決定」「原因」「手順」「注意」「事実」), a title (≤ 40 chars), a body (≤ 400 chars), a boolean `verified`, and optionally a `replaces` naming an offered existing entry. A new entry within cosine 0.85 of an existing one reinforces it instead of adding; `verified` is never downgraded by reinforcement.
8. An entry the judge says is out of date replaces the related, unpinned entry it names, keeping its history; pinned entries are never replaced. Related entries are offered only while the run's embedding budget lasts. Pinned by `knowledge_257_a_run_replaces_what_the_judge_says_is_out_of_date`.
9. Freshness is `exp(−days / τ)` with τ = 30 days × (1 + ln(1 + references + recurrences)). Pruning removes entries below 0.10. A pinned entry is not pruned. At most 2,000 entries per project; when pinned entries fill the limit, runs only reinforce. The 2,000 cap and reinforce-only are not pinned by a test. Pinned by `freshness_decays_slower_for_used_entries` and `stale_unpinned_entries_are_removed_and_pinned_ones_kept`.
10. A conversation that cannot be judged is a failed attempt only when the answer was unusable; a missing, signed-out, timed-out or non-zero CLI is a pause that spends nothing. After 3 failed attempts a conversation is retried after 7 days; 「再試行」 forces it. Pinned by `an_unavailable_judge_pauses_without_spending_attempts`.
11. The tab's heading 「ナレッジ」 has 「今すぐ更新」 and the menu 「収集を止める」 at its right end. The status line under it is one of: 「会話を整理しています…（{done}/{total}）」, 「モデルがないため停止中」 (with 「モデルを取得」), 「ナレッジを新しいモデルで作り直しています…（{done}/{total}）」, 「{cli} で判定できませんでした。次回の更新で再試行します。」, 「本日の判定回数の上限に達しました。明日続きを処理します。」, 「固定したナレッジが上限（2000 件）に達したため、新しいナレッジを追加していません。」, or 「{n} 件 · 最終更新 {updated} · EmbeddingGemma 2 · {device} · 本日の判定 {used}/{cap} 回」. A count 「処理できなかった会話 {n} 件」 offers 「再試行」. Pinned by `knowledge_ui_shows_embedding_gemma_device_and_available_cli_summary`.
12. 「表示:」 (drawn once there are entries) switches 「一覧」 and 「マップ」. 「並び:」 (not drawn over the map) offers 「鮮度」, 「参照回数」, 「新しい順」; 「種類:」 offers 「すべて」 and the five kinds. The search box 「ナレッジを検索」 ranks entries by cosine to the query and shows at most 50 of those at 0.70 or above; none gives 「一致するナレッジはありません。」. Pinned by `knowledge_search_ranks_by_meaning_not_words`.
13. Each entry shows its kind, 「検証済み」 or 「未確認」, its title, a freshness bar and 「参照 {n}」, then a pin mark when pinned and the CLI of its latest source. The open entry shows its body and, per source conversation, 「出典: {cli} · {when}」 with 「会話を開く」; below them are 「固定」 / 「固定を外す」 and 「削除」. Opening an entry counts a reference. Pinned by `knowledge_256_the_tab_says_which_entries_were_verified`.
14. The map places every entry as a point from its vector: neighbours by meaning (8 nearest, edges at cosine ≥ 0.72), groups by modularity (at least 3 members; named 16 chars from the most central title, rest 「その他」), layout by a bounded iteration, outlined by convex hulls. Shape encodes kind, radius references plus recurrences (3 to 9 px), opacity freshness (floor 0.25), a ring marks a pinned entry. Hover shows 「{kind} · 鮮度 {p}% · 参照 {n}」. Selecting a point or a list row opens the same entry. Search and kind filter dim non-matches. Drag pans, scroll or pinch zooms around the pointer, and group titles show at every zoom while entry titles show past zoom 1.8. Lines join each entry to its 4 nearest (cosine ≥ 0.72), a point under 30% freshness is drawn in the warning colour, 「全体を表示」 in the map's corner fits every point again, and a legend below explains the shapes, size, opacity and pin ring. The right panel (under the map when the tab is narrower than 700 px) lists 「グループ」 with 「グループ一覧」 to return. Pinned by `knowledge_map_lays_out_the_largest_base_in_time`.
15. Saved positions are keyed by a fingerprint of each vector. An entry that has not changed keeps its place; changed vectors lay out afresh.
16. While status hooks are on, at the start of a Claude Code or Codex session, a hook runs `"$OPERON_EXECUTABLE" knowledge brief` and hands the CLI at most 10 titles (pinned, then verified, then freshest; ≤ 1,500 chars) with the search command. Antigravity, OpenCode and Grok Build get nothing. The tab says which it is: 「Claude Code と Codex のセッション開始時に、ナレッジの題名（最大 10 件）と検索方法をその CLI に渡しています。」, or, with the hooks off, that nothing is handed over at session start because the status hooks are off, and that they can be turned on in the エージェント section of Settings; the opt-in card states the same condition. Pinned by `knowledge_258_brief_lists_pinned_then_verified_then_freshest`, `knowledge_258_a_slow_brief_gives_up_and_says_nothing`, `knowledge_258_opt_in_says_what_agents_are_given`.
17. `"$OPERON_EXECUTABLE" knowledge search "<query>" [--limit N] [--json]` (default limit 5; a managed session has `OPERON_EXECUTABLE` set whether or not the status hooks are on, pinned by `hooks_430_a_session_knows_itself_with_the_hooks_off`) resolves the project from the working directory, including a worktree, and prints ranked hits, each of which counts as a reference. While the base is being rebuilt for a new model it exits 3. With `--json` stdout is only the JSON array, and rows carry `verified`. The tab ends with 「エージェントから参照:」, the command and a copy button. Pinned by `knowledge_cli_json_is_the_only_stdout`.
18. Entries and conversation vectors live in `knowledge/<project id>.sqlite3` in Operon's data folder; the directory is mode 0700 and files 0600. Pinned by `knowledge_files_are_private`.
19. The session column's 「未分類」 project at the home folder (change 330) is never a knowledge project: `project_for_directory` and `project_containing` skip it, so a search from a folder under home resolves no project rather than the home folder, and `start_knowledge_run` never runs it. Pathless projects (change 410, empty `path`) are skipped in the same way until a folder is linked. Pinned by `unsorted_330_is_left_out_of_every_project_list`.
20. Automatic promotion proposals (zero extra LLM calls) surface up to `KNOWLEDGE_MAX_PROMOTION_PROPOSALS` (5) unpromoted, undismissed `Pitfall`, `Procedure`, or `Decision` entries when a project has a folder and any of these signals hold: distinct source CLIs ≥ 2 (`CrossCli`), pinned (`Pinned`), `verified` with `recurrences ≥ 1` or `reference_count ≥ 2` (`VerifiedRepeated`), or `recurrences ≥ 2` (`Repeated`). Proposals are cached on `KnowledgeView` per snapshot `Arc`, preloaded on opening a project's detail page, emphasised on the 「ナレッジ」 tab count, and summarised on the 「概要」 tab with 「ナレッジで確認」. Each proposal row shows a one-line body preview with 「確認して反映…」 and 「無視」 (dismiss runs on its own per-entry `BackgroundKey::KnowledgeDismiss` so rapid clicks are never dropped), and an entry's detail offers 「ルールに反映…」 (or 「ルール反映済み」 with 「もう一度反映…」 once promoted). Clicking any of those opens the shared `dialog()` modal (`ui_knowledge_promote_modal`) where the user chooses `AGENTS.md（ルール）` or `.operon/prompts/（テンプレート）`, sees the exact destination, optionally links `CLAUDE.md` with `@AGENTS.md` (defaulting on when `CLAUDE.md` lacks it or neither file exists, skipped when already linked or symlinked to the same file), edits the text (without losing edits when switching targets, with 「初期案に戻す」), sees a bloat warning above `AGENTS_MD_BLOAT_WARN_LINES` (200), gets inline slug/collision validation, and clicks 「リポジトリに反映」 to write atomically. Failed writes keep the dialog open with the draft and error; successful writes close it, invalidate prompt/rule caches, and show a brief toast. `AGENTS.md` inserts strictly inside the existing non-fenced `## Learned from Operon` section, preserves in-repo symlinks, refuses symlinks escaping the repository root, and refuses duplicate content; `.operon/prompts/<slug>.md` requires a safe ASCII slug and refuses to overwrite existing files or symlinks. Repository writes happen strictly before marking `promotions` as `promoted`, and `replace_entry` clears any stale `promotions` row for the replaced entry. Pinned by `knowledge_promotion_proposals_select_verified_cross_cli_and_repeated`, `knowledge_promotions_table_migrates_and_cascades_on_delete`, `knowledge_apply_promotion_writes_agents_md_and_blocks_duplicates`, `knowledge_apply_promotion_links_claude_md_and_guards_symlinks`, `knowledge_apply_promotion_writes_prompt_template_and_guards_slug`, `knowledge_edit_promote_does_not_mark_db_on_write_failure`, `knowledge_promote_result_preserves_draft_on_error_and_toasts_on_ok`, `knowledge_replace_entry_clears_stale_promotion`.

## States
- Model missing: collection is stopped, the tab says 「モデルがないため停止中」, and `"$OPERON_EXECUTABLE" knowledge search` exits 3.
- Model download: progress, 「確認中…」, 「中止」, failure 「取得できませんでした: {reason}」 with 「再試行」; a download that exits the app is stopped on exit.
- Knowledge load fails: the tab offers 「再試行」. Map fails: 「マップを作れませんでした: {error}」 with 「再試行」; while computing: 「配置を計算しています…」.
- No entries: 「まだナレッジはありません。このプロジェクトで会話を続けると、重要なやり取りがここに追加されます。」.
- A map result computed for an older snapshot, or for fewer entries than now, is not drawn.
- The CLI refuses an unknown or disabled project (exit 2) and wrong arguments (exit 64 with usage), and the brief prints nothing for a project outside every registered folder, with no database, disabled, or empty.
- A database with a newer schema than the app knows is refused. An older one gains the `verified` column and the map table without a version bump.

## Invariants
- Nothing is read, judged or stored for a project that has not enabled knowledge.
- Conversation content is embedded locally and never sent to a model service; only ranked candidates go to the user's own agent CLI.
- The judge runs outside the project folder, so its runs do not appear among the project's conversations.
- The map layout, neighbour computation and brief never run in the draw path; the brief gives up after 3 s and prints nothing.
- Automatic knowledge collection never writes into the repository; only an explicit click on 「リポジトリに反映」 writes the approved rule or template.
- A pinned entry is never replaced, pruned, or counted as free space.
- A recorded `verified` is never lowered by reinforcement.
- The brief needs no model; search does.

## Code and tests
- Symbols:
  - `src/knowledge.rs::KnowledgeDatabase`: SQLite store (entries, sources, vectors, conversations, map positions).
  - `src/knowledge.rs::run_project`: one project's run; `process_conversation` handles one conversation.
  - `src/knowledge.rs::rank_candidates_with_texts`, `exchange_score`: local ranking against exemplars.
  - `src/knowledge.rs::judge_prompt`, `parse_judge_answer`, `CliJudge`: the second step.
  - `src/knowledge.rs::freshness`: decay formula.
  - `src/knowledge.rs::search_entries`, `knowledge_cli`, `knowledge_brief`, `knowledge_brief_cli`: search and the agent-facing commands.
  - `src/knowledge.rs::promotion_proposals`, `default_promotion_draft`, `default_promotion_draft_from`, `promotion_prompt_slug`, `is_safe_prompt_slug`, `agents_md_line_count`, `inspect_agents_md_context`, `apply_promotion_to_project`: zero-LLM promotion proposal ranking, `CLAUDE.md` link detection, symlink-safe section insertion, and guarded repository writes.
  - `src/knowledge/embed.rs::download_model`, `delete_model`, `SharedEmbedder`: model lifecycle and runtime.
  - `src/knowledge/map.rs::compute_map`, `map_groups`, `convex_hull`: map computation.
  - `src/app/knowledge.rs::ui_knowledge`, `ui_knowledge_promotions`, `ensure_knowledge_loaded`, `knowledge_proposal_count`, `promote_knowledge`, `apply_knowledge_promoted`, `knowledge_status_line`, `ui_model_block`: the tab, cached proposals, async promotion lifecycle, status line, settings block.
  - `src/app/dialogs.rs::ui_knowledge_promote_modal`: shared `dialog()` confirmation and edit sheet for repository promotions.
  - `src/ui/knowledge_map.rs::MapView`: map view and coordinates.
  - `src/config.rs::KNOWLEDGE_DAILY_JUDGE_CALLS`, `KNOWLEDGE_MAX_ENTRIES`, `KNOWLEDGE_BRIEF_ENTRIES`, `KNOWLEDGE_MAX_PROMOTION_PROPOSALS`, `AGENTS_MD_BLOAT_WARN_LINES`: the limits.
- Tests:
  - `knowledge_search_ranks_by_meaning_not_words`: search by meaning.
  - `judge_command_is_read_only_ephemeral_and_runs_outside_the_project`: judge isolation.
  - `judge_prompt_stays_under_its_ceiling`: prompt bound.
  - `judge_calls_stop_at_the_daily_cap`: 30 calls per day.
  - `exchanges_quoting_knowledge_results_or_copies_are_not_candidates`: no self-feeding.
  - `freshness_decays_slower_for_used_entries`: decay.
  - `knowledge_files_are_private`: modes 0700 and 0600.
  - `cli_judge_falls_back_to_an_available_cli_and_skips_failed_ones`: fallback.
  - `an_unavailable_judge_pauses_without_spending_attempts`: pause rule.
  - `knowledge_ui_shows_embedding_gemma_device_and_available_cli_summary`: status line and card.
  - `knowledge_cli_json_is_the_only_stdout`: JSON output contract.
  - `knowledge_cli_exits_3_without_the_model`: missing model.
  - `knowledge_edits_create_a_database_only_on_enable`: opt-in.
  - `a_knowledge_tab_that_failed_to_load_offers_a_retry`: load failure.
  - `knowledge_map_positions_go_with_their_entry`: stable positions.
  - `knowledge_map_lays_out_the_largest_base_in_time`: layout budget.
  - `knowledge_map_is_computed_off_the_frame`: off-frame computation.
  - `knowledge_map_and_list_share_the_open_entry`: shared selection.
  - `knowledge_256_the_tab_says_which_entries_were_verified`: verified mark.
  - `knowledge_257_a_run_replaces_what_the_judge_says_is_out_of_date`: replacement.
  - `knowledge_258_brief_lists_pinned_then_verified_then_freshest`: brief order.
  - `knowledge_258_a_slow_brief_gives_up_and_says_nothing`: brief timeout.
  - `knowledge_258_opt_in_says_what_agents_are_given`: what the tab says is handed over, with the hooks on and off.
  - `knowledge_promotion_proposals_select_verified_cross_cli_and_repeated`: proposal eligibility, priority, cap, and exclusions.
  - `knowledge_promotions_table_migrates_and_cascades_on_delete`: additive table open, cascade delete, and clear.
  - `knowledge_apply_promotion_writes_agents_md_and_blocks_duplicates`: `AGENTS.md` heading creation, middle-section insertion, fenced-code ignore, bloat line count, and duplicate refusal.
  - `knowledge_apply_promotion_links_claude_md_and_guards_symlinks`: `CLAUDE.md` `@AGENTS.md` linking, idempotency, in-repo symlink preservation, and escaping symlink refusal.
  - `knowledge_apply_promotion_writes_prompt_template_and_guards_slug`: template write, overwrite refusal, slug guard, and prompt template pickup.
  - `knowledge_edit_promote_does_not_mark_db_on_write_failure`: write-before-DB ordering and dismiss persistence.
  - `knowledge_promote_result_preserves_draft_on_error_and_toasts_on_ok`: error preserves modal draft, success closes modal, sets brief toast, and clears template/rule caches.
  - `knowledge_replace_entry_clears_stale_promotion`: replacing an entry clears any stale promotion state.
  - `knowledge_tab_renders_promotion_proposals_without_writing_repo`: Knowledge tab renders proposal list without touching repo files.

## Decisions inherited
- Change 157: knowledge is opt-in per project, uses a pinned local model, ranks locally first and lets the conversation's own CLI judge second, outside the project, capped at 30 calls per day.
- Change 171: the map is computed off the frame from vectors and positions are kept per fingerprint so entries do not jump between runs.
- Change 225: no single vendor CLI is required; the judge prefers the conversation's CLI and falls back to any installed one, with no settings dropdown. The golden exemplars are pinned and not edited.
- Change 256: each entry records whether it was verified, and reinforcing never lowers it.
- Change 257: an entry a later conversation shows wrong is replaced (keeping history), never a pinned one.
- Change 258: sessions receive titles and the search command through a hook, bounded by 10 entries and 3 s, and a missing or empty knowledge base says nothing.
- Change 356: OpenCode and Grok Build are not judge CLIs, and their conversations are not collected: a run lists only Codex, Claude Code and Antigravity conversations (`scan_native_cli_sessions`).
- Change 445: OpenCode conversations are now collected from its local SQLite database (`read_opencode_session_stamp_in`, `read_opencode_conversation_classified_in`), with transient SQLite errors (`SQLITE_BUSY`, `SQLITE_LOCKED`, I/O errors) returning `OpenCodeReadError::Transient` and skipping the conversation for retry instead of persisting `TooLarge` or `Unreadable`. Grok Build remains skipped because it does not store assistant replies locally.
