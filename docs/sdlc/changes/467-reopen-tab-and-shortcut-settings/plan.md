# Plan: セッションタブの即時復元改善と設定画面でのショートカット編集

## Goal
1. Closing a session tab and pressing ⇧⌘T (`tab.reopen`, or whichever shortcut it was rebound to) reliably and immediately restores it: plain terminals that were automatically stopped (or mid-stop) as idle on close are not immediately re-closed and revive cleanly as a live shell instead of opening a dead pane; closed tabs reopen into their original split pane group when that group still exists; and tabs already reopened in another project's workspace are skipped cleanly.
2. Users can customize every remappable shortcut directly in Settings → 「キー割り当て」 without editing JSON by hand or restarting Operon: clicking a shortcut button records the next chord (with `Esc` to cancel, `Backspace`/`Delete` to unbind, modifier validation, reserved system shortcut protection, and conflict resolution via swap or overwrite), per-row clear/reset buttons and a header 「すべて既定に戻す」 button manage edits, and changes take effect immediately while atomically saving to `keybindings.json` (rolling back on write failure).
3. All new copy is localized across Japanese, English, and Korean in `src/i18n_tables.rs`, documentation and feature specs match the new behavior, and narrow-window (760×540) layout and theme invariants remain green.

## Files that change

| File | Role |
|---|---|
| `src/app.rs` | Add minimal fields (`closed_tab_groups`, `auto_stopped_closed_terminals`, `reopen_after_stop`, `keymap_recording`, `keymap_edit_error`, `keymap_conflict`), load keymap beside `data_file`, invoke `handle_keymap_recording` before shortcut dispatch, preserve/revive reopened auto-stopped terminals in `BackgroundResult::SessionStopped`, update `SettingsSection::Keys::summary()`, and clean up state in `cleanup_removed_session_state`. |
| `src/app/keymap.rs` | Add chord normalization/serialization (`format_chord`, `write_keymap_at`, `read_keymap_at`, `keymap_path_beside`), `Keymap` mutation/conflict/default helpers, `KeymapConflict`, `handle_keymap_recording`, in-app rebind/swap/replace/reset persistence with rollback, and `OperonApp::ui_settings_keys`. |
| `src/app/screens.rs` | Remove the read-only `ui_settings_keys` implementation so `ui_settings` dispatches directly to `OperonApp::ui_settings_keys` in `src/app/keymap.rs`. |
| `src/app/session_order.rs` | Add `workspace_tab_is_open` across active and project workspaces, remember closed tab split groups via `remember_closed_tab_in_group`, keep `project_workspaces` selection consistent in `close_session_tab`, track idle auto-stopped plain terminals in `finish_closed_terminal_probe`, and restore original group plus revive auto-stopped/stopping plain terminals in `reopen_closed_tab`. |
| `src/ui/session_tree.rs` | Derive `Hash` on `WorkspaceTab` so `closed_tab_groups` can index closed tabs directly. |
| `src/i18n_tables.rs` | Add sorted EN/KO translations for all new Settings → Keys copy, validation/conflict messages, and notices. |
| `docs/features/keybindings/spec.md` | Document in-app shortcut editing, immediate persistence/rollback, conflict resolution, and recording validation. |
| `docs/features/keybindings/brief.md` | Update user-facing keybindings brief to describe in-app shortcut editing and immediate effect. |
| `docs/features/settings/spec.md` | Document interactive shortcut customization under Settings → 「キー割り当て」. |
| `docs/features/settings/brief.md` | Update Settings brief for in-app shortcut editing. |
| `docs/features/terminal-pane/spec.md` | Document improved `tab.reopen` behavior (original split group, cross-project open check, and reviving auto-stopped plain terminals). |
| `docs/MANUAL.ja.md` | Update Section 8 and Section 9 for in-app shortcut editing and closed-tab restoration behavior. |
| `docs/MANUAL.md` | Update Section 8 and Section 9 in English to match. |
| `docs/MANUAL.ko.md` | Update Section 8 and Section 9 in Korean to match. |
| `src/tests.rs` | Add unit, integration, and multi-theme/multi-language narrow-window layout tests for closed-tab restoration and in-app shortcut customization. |

## Decisions
- Keep `src/app.rs` and `src/app/screens.rs` deltas minimal (even shrinking `src/app/screens.rs`) because both sit near the `largest_module_lines` band; place recording, persistence, and `ui_settings_keys` in `src/app/keymap.rs`.
- Preserve `closed_tabs: Vec<WorkspaceTab>` unchanged and store split group affinity in a companion `closed_tab_groups: HashMap<WorkspaceTab, Uuid>` so existing tests asserting directly on `app.closed_tabs` stay compatible.
- Preserve `end_closed_terminal_if_idle` / `finish_closed_terminal_probe` stop behavior (pinned by `closed_365_*`) while marking auto-stopped plain terminals in `auto_stopped_closed_terminals` and coordinating mid-stop restores via `reopen_after_stop`, so explicitly stopped sessions never unexpectedly relaunch while accidentally closed plain terminals recover seamlessly.
- Resolve `keybindings.json` relative to `data_file`'s parent directory (`keymap_path_beside`) so production uses the exact same app data path while tests never read or mutate the developer's real `keybindings.json`.
- Require at least one non-Shift modifier (`⌘`, `⌃`, or `⌥`) when recording shortcuts in the UI, accept only keys supported by `key_table()` / `key_matches` (so every recorded chord is guaranteed to fire), and block reserved macOS/clipboard chords (`⌘C`, `⌘V`, `⌘X`, `⌘Q`, `⌘H`).
- Offer inline conflict resolution (swap bindings or unbind the previous owner) instead of silently overwriting another action's shortcut.
