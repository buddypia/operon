# Spec: 設定

## Behaviour
1. The Settings page (`Page::Settings`) is reached from the toolbar gear, the palette row 「設定を開く」 and the `page.settings` chord (default ⌘,). Those entries keep the last chosen section.
2. A 200 px left column shows 「設定」 and six rows in this order: 「外観」, 「エージェント」, 「通知」, 「データと復旧」, 「キー割り当て」, 「リモート接続」. The chosen section is drawn to the right under a page header whose one-line summary is fixed per section. The app starts on 「外観」. Pinned by `settings_has_five_sections`, `every_setting_is_in_one_section`, `settings_sidebar_label_is_a_panel_label`.
3. The 「エージェント」 row carries a word: 「準備完了」 (success ink) when tmux is present and at least one agent CLI is present, otherwise 「要対応」.
4. Places that send a person here because a tool is missing (the project page setup link, the launch sheet's 「設定を開く」, the launch-progress modal) call `open_settings(SettingsSection::Agents)`, so they land on 「エージェント」. Pinned by `a_missing_tool_opens_the_agents_section`.
5. 「外観」 has three pickers, each persisted at once: 「テーマ」 (ダーク default, ライト, ハイコントラスト（ダーク）) with colour swatches and a one-line detail; 「ターミナルとコードのフォント」 (Sarasa Mono J default, Sarasa Mono K, Sarasa Term J, Sarasa Fixed J) with the cell-width note; 「言語」 (English, 日本語, 한국어, each in its own script). Pinned by `every_setting_is_in_one_section`.
6. A theme change is applied on the next frame by `apply_appearance`: metrics and visuals are reset, cached terminal layouts are cleared so open terminals re-colour. A font change reloads the font definitions and clears the terminal render cache. Pinned by `switching_themes_recolours_open_terminals`.
7. Choosing a language switches the process-wide active language immediately and saves it. On a fresh install the language comes from `LC_ALL`, `LC_MESSAGES`, `LANG`, then `defaults read -g AppleLanguages`, then `AppleLocale`; if none maps to en/ja/ko it is Japanese.
8. 「エージェント」 shows a 「ツール」 card: 「{n}/6 使用可能」 counting tmux, Codex, Claude Code, Antigravity, Git and GitHub CLI, plus 「ツールを再確認」 (re-detects PATH). Each of the three agent rows shows its availability, a 「導入手順」 button when missing (opens the vendor setup URL), 「アカウント {n}」 for agents that support accounts, and the hook cell (「フック 導入済み」, 「フック 未導入」, 「フック 失敗」, reason on hover) while hooks are enabled. A hook install that skipped a registered account folder that is gone shows a warning beside it.
9. tmux, Git and GitHub CLI have their own rows (tmux shows 「brew install tmux」 when missing). When tmux or every agent is missing, a hint says that an app started from Finder also searches Homebrew, `~/.local/bin` and `~/.cargo/bin`.
10. The 「CLI フック・StatusLine セットアップ」 card (drawn by `src/app/meter_view.rs::ui_hooks_setup_card`) explains why hooks are installed, offers a collapsible preview of target config files, retains the 「エージェント CLI のフックで状態を検知する」 toggle alongside one-click setup / re-sync / remove actions, worktree/branch sync checkboxes, a separate option to inherit the current session folder for new tabs (off by default, including for older settings files), StatusLine mode radios (`TelemetrySilent`, `OperonDisplay`, `WrapExisting`, `Off`), an explicit Codex `[tui] status_line` preset button, and the 「初回起動時のフォルダ信頼プロンプトを自動承認する」 checkbox (default on, persisted, marked 「フォルダ信頼のみ」). A dismissible first-run banner (`hooks-setup-banner`) prompts setup on non-Settings pages while fresh installs remain opt-in (`enabled: false, setup_completed: false`). Pinned by `settings_agents_shows_hooks_setup_explanation_and_actions`, `fresh_install_hook_settings_default_to_opt_in_while_legacy_file_stays_enabled`.
11. 「エージェントのアカウント」 lists registered accounts (agent, name, folder, a remove button 「このアカウントを削除」) or 「まだ登録されていません」, and a row to add one: an agent picker limited to agents that support accounts (Codex, Claude Code), a name field (hint 「例: 仕事」) and 「フォルダを選んで追加」, which opens a folder picker.
12. Registering an account requires a supporting agent, a non-empty trimmed name, an existing directory, a directory not already registered, and a name unused for that agent. Success saves the accounts file, clears the name field, shows 「アカウント「{name}」を追加しました。」 and re-runs the hook install so the new folder gets the managed hooks. Cancelling the picker shows 「アカウントの選択をキャンセルしました。」. Only the duplicate directory and name are pinned by a test. Pinned by `the_same_directory_cannot_be_registered_twice`.
13. Removing an account deletes it and every session-to-account record pointing at it, and clears the launch form's selection if it was that account. The folder and its hook entries are left alone.
14. A launch under an account sets that agent's login-folder variable (`CLAUDE_CONFIG_DIR` or `CODEX_HOME`) and nothing else; a session reopens under the account it ran under; launching under the machine's own login records nothing. Pinned by `an_account_is_one_variable_and_the_launch_carries_it`, `a_session_reopens_under_the_account_that_had_it`.
15. 「通知」 has one checkbox 「ターンの完了・入力待ち・終了を通知する」 (default off). Turning it on asks macOS for notification permission. While it is on, a line below says that macOS has to allow Operon's notifications too, and 「macOS の通知設定を開く」 opens that page of System Settings for the running install (change 409). When macOS has refused them, a warning 「macOS が Operon の通知を許可していないため、通知は表示されません。」 takes the line's place, and macOS is asked again when the window gets the focus back. Pinned by `notification_409_settings_lead_to_the_macos_permission`.
16. 「データと復旧」 shows the data file path, 「データフォルダを表示」 (reveals the folder in Finder), the 「セッションの自動整理」 card (change 423: pickers for 「使っていないセッションを自動停止」 and 「終了済みセッションの記録を自動削除」, persisted in `auto-cleanup.json` beside the store with defaults 24 h / 7 d and `オフ` = disabled), the semantic-search model block, and 「tmux をスキャン」, which lists tmux sessions (safe name, existing working directory) that the store does not know. Each result shows its name and working directory and a 「セッションを引き継ぐ」 button, enabled only when a registered project contains that directory. Pinned by `recovery_scan_failure_is_reported_instead_of_as_zero_results`, `recovery_scan_distinguishes_no_server_from_a_real_tmux_failure`, `auto_cleanup_423_settings_ui_and_sidecar_round_trip`.
17. 「キー割り当て」 lists every remappable action with its current chord (or 「なし」) and a 「キー割り当てファイルを開く」 button (see the key bindings feature). Pinned by `the_keys_section_lists_every_action`.
18. 「リモート接続」 lets the user opt in (disabled by default) to outbound-only E2EE remote access through a Cloudflare Workers relay, choose the permission mode (`ReadOnly`, `ChatAndApprove`, `FullControl`), display single-use 300s QR pairing codes (with `#pair=` fragment links), revoke paired devices, trigger the immediate Kill Switch, and inspect the audit log.
19. A paired phone sees the same group → project → session tree in the Mac column order. Terminal bytes it sends reach tmux as keys (arrows, Home/End, PgUp/PgDn, F-keys, Ctrl/Alt chords) rather than literal escape text, and the phone never resizes the Mac's tmux pane. Under `FullControl` only, it can create a group, add a project folder (absolute path, optional group) and start an agent or terminal session in a project; the Mac window carries these out, and a launch option that needs confirmation on the Mac is refused with 「この起動オプションは Mac 側での確認が必要です。」. The phone is told what changed at most every 250 ms (`REMOTE_PUBLISH_INTERVAL`, change 381), the last change always, and what its own request did at once. Pinned by `remote_state_is_built_a_few_times_a_second_and_the_last_change_still_goes`, `remote_358_cursor_and_control_keys_reach_tmux_as_keys`, `remote_358_workspace_actions_need_full_control`, `remote_358_snapshot_carries_groups_and_column_order`, `remote_358_window_carries_out_remote_workspace_actions`.

20. Change 407. The encrypted snapshot can include validated catalog marks, dark-theme RGB accents and 36 × 36 PNG previews of custom icons. A custom file's name, path and source bytes stay on the Mac. The host reserves space for sessions before adding display hints. Older clients can ignore the new fields. Covered by `remote_407_icons_never_send_local_names_or_unvalidated_bytes` and `remote_407_icons_cannot_crowd_out_sessions`.
21. Change 420. Under `FullControl`, `RemoteCommand::SendRawInput` accepts an optional `paste` boolean (defaulting to `false` for backward compatibility). When `paste` is `true`, the host strips hostile paste-end escape sequences via `strip_paste_end` and sends the payload as a single `TerminalInput::Paste` so multi-line pastes use tmux bracketed paste instead of firing Enter on every line break. Pinned by `remote_420_paste_reaches_tmux_as_bracketed_paste_and_strips_paste_end`.

22. Change 421. The encrypted snapshot includes `account_usage` entries carrying each account's plan name, quota windows/buckets, credits/extra-usage flags, API costs, and 5h/24h/7d/active token totals using dark-theme accents, integer tenths/millidollars, and epoch timestamps. Local account paths, `StatusLineInstallState::UserOwned` paths, and API key environment variable names never leave the Mac (`telemetry_hint` sends only `"statusline_user_owned"` or `"hooks_disabled"`). The host allocates `account_usage` inside `REMOTE_MAX_SNAPSHOT_BYTES` strictly after sessions and `pinned`/`unread` flags. `refresh_usage` is permitted in `ReadOnly`, `ChatAndApprove`, and `FullControl` modes and clears `last_plan_poll` to refresh usage on the Mac. Pinned by `remote_421_account_usage_reaches_phone_with_plan_and_tokens`, `remote_421_account_usage_cannot_crowd_out_sessions`, and `remote_421_refresh_usage_allowed_in_read_only`.

23. Change 422. Remote `send_approval.action` adds `space` (`ApprovalAction::Space` → tmux `Space`), and `send_raw_input.data` maps CSI-u Shift+Enter (`ESC[13;2u`) directly to tmux `C-j` (matching change 264 newline-without-submit). On iOS, `SlashCommandCatalog` provides per-CLI frequent and CLI-specific commands for Antigravity CLI (`"gemini"`/`"agy"`), Claude Code, Codex, OpenCode, and Grok Build with a searchable, categorized `SlashCommandSheet` (recent history, category chips, argument-command composer insertion), and the session screen adds a `Space` key across `FullControl`, `ChatAndApprove`, and Agent views alongside `⇧⏎`, `Del`, `^O`, `^T`, `^L`, `^U`, `^B`, `^G`, `^X`, `^Z`, `@`, `?`, `-`, `y`, and `n`. Covered by `remote_422_space_approval_and_shift_enter_reach_tmux_as_keys` and `remote_422_ios_cli_commands_and_space_key_are_wired`.

24. Change 419. `TerminalFrame` trims trailing blank lines (including ANSI-only blanks while keeping middle blanks), snaps tail truncation to a line boundary within the JSON escape budget, and reports `alternate_screen`. `ScrollTerminal` (`ChatAndApprove`+) forwards wheel events to alternate-screen panes in chunks up to `TERMINAL_WHEEL_MAX_NOTCHES` (clamped to `±50`) and is a no-op on normal screens. The host fingerprint includes `alternate_screen` and session `state` alongside output. Covered by `remote_scroll_trims_trailing_blank_lines_and_keeps_middle_blanks` and `remote_scroll_command_permissions_and_alternate_screen_wheel`.

25. Change 424. Remote security hardening patches relay `undici` to `>=8.14.1`, restricts Web Push endpoints to trusted HTTPS push services with `redirect: "error"` and sanitized subscriptions, revokes session `jti` on logout in `__auth_gate__`, aligns PBKDF2 ceiling to `100_000`, adds body/password size limits, SHA-256 deploy-token comparison, `Sec-Fetch-Site` CSWSH/CSRF checks, host-scoped CSP `connect-src`, and `pairedViaGate` Kill Switch cleanup. iOS uses an ephemeral no-redirect `URLSession`, validated origins, `65_536`-byte WebSocket cap, `kSecAttrAccessibleWhenUnlockedThisDeviceOnly` atomic Keychain writes, and Keychain-backed biometric lock gating sheets/background sockets and requiring auth to disable. On the Mac host, `handle_peer_frame` rejects `hello` on established peers, caps/expires pending handshakes, decrypts before rate limiting, and enforces `MAX_DECRYPTED_JSON_BYTES = 32_768`; remote `AddProject` rejects sensitive system and credential folders (including symlinks) with 「セキュリティ上の理由により、このシステムまたは認証情報フォルダはリモートから登録できません。」; and `redact_remote_secrets` additionally masks AWS `ASIA` keys, `sk-or-`/`gsk_`/`pplx-`/`xai-`/`xoxe-`/`dop_v1_`/`sbp_` tokens, and URL passwords. Pinned by `remote_424_hello_cannot_overwrite_established_peer`, `remote_424_invalid_ciphertext_disconnects_even_when_rate_limited_and_rejects_oversized_plaintext`, `remote_424_add_project_blocks_sensitive_system_and_credential_paths`, and `remote_424_secret_redaction_masks_aws_sts_modern_api_keys_and_url_passwords`.

26. Change 425. On iOS, the unwrapped terminal view (`wrapLines == false`) preserves the clamped horizontal scroll offset across live frame updates (`TerminalScrollOffset.resolved`, `NSTextStorage.setAttributedString`, guarded `unwrappedContentSize`, and suppressed automatic `scrollRectToVisible`), defers incoming frames during active drag/deceleration (`SelectionUpdateGate.setScrolling`), and ignores horizontal-dominant swipes in vertical follow/overscroll tracking (`isDirectionalLockEnabled = true`, `TerminalScrollOffset.isHorizontalDrag`). Covered by `remote_425_ios_terminal_preserves_horizontal_scroll_offset`.

## States
- A setting that cannot be saved is reverted on screen (theme, font, language, notifications, folder-trust) and a notice 「データを保存できませんでした。直前の変更は適用されていません: …」 is shown.
- A write that committed but could not be confirmed on disk keeps the change in memory and raises a durability warning; the store write is retried automatically.
- No project registered: the recovery rows say 「引き継ぐ前に、このプロジェクトを登録してください。」 instead of the button.
- An already-registered tmux session: 「そのターミナルセッションは既に登録されています。」. No project contains the directory: 「先に、このターミナルの作業ディレクトリを含むプロジェクトを登録してください。」.
- Account refusals: 「{path} はフォルダではありません。」, 「このフォルダは「{name}」として既に登録されています。」, 「「{name}」という名前は既にあります。」, 「アカウントの名前を入力してください。」, 「選んだアカウントが見つかりません。」, 「アカウント「{name}」のフォルダが見つかりません。」.
- An accounts file over 64 KiB or unparseable is treated as empty (no error shown).
- English and Korean fall back to the Japanese message id for any string without a table row.

## Invariants
- Message ids are the Japanese strings; Japanese is the identity mapping and needs no table. Every table is sorted by message id, keeps the placeholder names of its message id, and no `tr` id carries a placeholder (use `tf!`).
- The language picker's own labels are never translated.
- `Language`, `AppTheme` and `TerminalFont` variants are persisted: they are added, never renamed or removed (old font names keep a serde alias).
- Under test the detected language is always Japanese, so a test cannot switch the language of tests running beside it.
- A new colour is a role on all three palettes; every ink must meet WCAG 2.1 AA against every surface in every theme.
- Accounts file ceiling: `AGENT_ACCOUNTS_FILE_MAX_BYTES` = 64 KiB; it is written atomically.
- An account is a name and a folder; Operon never reads the login contents.
- Pruning drops session-account records whose session or account no longer exists.
- Every child process (for example `defaults`) goes through `run_command_with_timeout` (5 s here).

## Seen in the running app
`python3 scripts/verify-app.py run settings` starts the built application apart from the person's data, follows these steps, and keeps a picture and the window's tree for each (change 314). One `verb words` per line; the words are what the screen shows.

    start empty
    click 検索・操作
    click 設定を開く
    see テーマ、フォント、表示言語
    shot appearance
    click キー割り当て
    shot keys

## Code and tests
- `src/app/screens.rs::ui_settings`: the left list, section header and dispatch to the six section drawers.
- `src/app/screens.rs::ui_settings_appearance`, `ui_settings_agents`, `ui_settings_notifications`, `ui_settings_data`, `ui_settings_keys`, `src/agents/accounts.rs::ui_agent_accounts`, `src/remote/ui.rs::ui_settings_remote`: the section bodies.
- `src/app.rs::SettingsSection`: the six sections with `label()` and `summary()`; `OperonApp::open_settings` selects one.
- `src/app.rs::apply_appearance`: applies theme, metrics and font when they differ from what is applied.
- `src/app.rs::persist`, `apply_persist_result`: save and the revert/retry outcome.
- `src/agents/accounts.rs::add_agent_account`, `forget_agent_account`, `choose_agent_account_folder`, `src/app.rs::scan_orphaned_tmux_sessions`, `adopt_orphaned_tmux_session`: the actions behind the buttons.
- `src/agents/accounts.rs::register_account`, `account_variables`, `account_ready_to_launch`, `AgentAccounts::prune`, `load_agent_accounts`, `save_agent_accounts`: account rules and file.
- `src/theme.rs::AppTheme`, `TerminalFont`: theme and font choices, labels and details.
- `src/i18n.rs::Language`, `detected_language`, `tr`, `tf!`, `set_active_language`: language model and lookup.
- `src/i18n_tables.rs`: the per-language message tables.
- `src/config.rs::AGENT_ACCOUNTS_FILE_NAME`, `AGENT_ACCOUNTS_FILE_MAX_BYTES`: the accounts file name and ceiling.
- `src/store.rs::Store`: carries `theme`, `language`, `terminal_font`, `notifications_enabled`, `auto_approve_workspace_prompts`.
- Tests: `settings_has_five_sections` pins the section order and labels.
- Tests: `every_setting_is_in_one_section` pins that nothing is lost or duplicated across sections.
- Tests: `a_missing_tool_opens_the_agents_section` pins the redirect to 「エージェント」.
- Tests: `the_keys_section_lists_every_action` pins the key list.
- Tests: `settings_sidebar_label_is_a_panel_label` pins the 「設定」 label's style.
- Tests: `switching_themes_recolours_open_terminals` pins the terminal re-colour.
- Tests: `every_theme_stays_readable` pins WCAG AA for every ink on every surface.
- Tests: `only_the_light_theme_builds_egui_from_a_light_base` pins the light/dark base.
- Tests: `bundled_terminal_fonts_keep_cjk_at_exactly_two_ascii_cells` pins the 1:2 cell rule of all four fonts.
- Tests: `bundled_ui_font_has_english_japanese_and_korean_glyphs` pins glyph coverage.
- Tests: `every_translation_table_is_sorted_by_message_id`, `every_translation_keeps_the_placeholder_names_of_its_message_id`, `no_tr_call_carries_a_placeholder` pin the i18n tables.
- Tests: `an_account_is_one_variable_and_the_launch_carries_it`, `the_same_directory_cannot_be_registered_twice`, `a_session_reopens_under_the_account_that_had_it`, `an_account_record_for_a_session_that_is_gone_is_dropped`, `the_hooks_follow_every_account_that_is_registered`, `the_account_row_is_on_the_screen_without_unfolding_anything` pin the account rules.
- Tests: `remote_358_cursor_and_control_keys_reach_tmux_as_keys`, `remote_358_workspace_actions_need_full_control`, `remote_358_snapshot_carries_groups_and_column_order`, `remote_358_window_carries_out_remote_workspace_actions`, `remote_420_paste_reaches_tmux_as_bracketed_paste_and_strips_paste_end`, `remote_421_account_usage_reaches_phone_with_plan_and_tokens`, `remote_421_account_usage_cannot_crowd_out_sessions`, `remote_421_refresh_usage_allowed_in_read_only`, `remote_425_ios_terminal_preserves_horizontal_scroll_offset` pin the phone's workspace actions, key translation, bracketed paste, horizontal scroll preservation, and AI plan usage export.
- Tests: `recovery_scan_failure_is_reported_instead_of_as_zero_results`, `recovery_scan_distinguishes_no_server_from_a_real_tmux_failure` pin the scan outcomes.
- Tests: `auto_cleanup_423_settings_ui_and_sidecar_round_trip` pins the 「セッションの自動整理」 controls and `auto-cleanup.json` persistence/rollback.

## Decisions inherited
- Change 094: settings is five sections, not one long page; a missing tool lands on 「エージェント」, and verdicts are Japanese words rather than AVAILABLE/NOT FOUND.
- Change 031: a login is a name plus a folder handed to the CLI through its own variable; sessions already running keep their account and reopen under it.
- Change 203: the usage reader and the managed hooks follow every registered account folder, not only the machine's own.
- Change 002: user text goes through `tr`/`tf!` with the Japanese string as message id; `format!` is not used for user-facing text.
- Change 013: other-language tables are backfilled, and a missing row silently falls back to Japanese.
- Change 274: wording in all three languages should read as written by a person, not machine-made.
- Change 041: body-size text must clear 4.5:1 and focus marks 3:1 in all themes; the contrast suite enforces it.
- Change 136: one focus look for every button, drawn by the shared helpers in `src/ui/widgets.rs`.
- Change 295: the UI runs on egui 0.37, where `logic` and `ui` are separate; appearance is applied in `logic`.
- Change 366: agent accounts extend to Plan (folder-isolated, unsetting ambient API key env vars) and API key (Keychain or env var) profiles across all five built-in CLIs, with one-click managed Plan profile creation/login and project/group locked bindings.
- Change 423: automatic session cleanup thresholds and `ended_at` timestamps live in sidecar `auto-cleanup.json` (max 256 KiB) and are configurable in Settings → 「データと復旧」.
