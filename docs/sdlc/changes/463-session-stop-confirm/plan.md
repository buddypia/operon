# Plan: セッション終了時に確認モーダルを表示する

## Goal
1. Executing a stop action on any running (`Active`) session from a UI surface (terminal header button, Home/Project/History row buttons and menus, and run-script stop menu item) opens a confirmation modal titled 「セッションを終了しますか？」 instead of stopping immediately.
2. The modal presents the session identity card (CLI badge with account dot, title, live status chip, project, agent, account, branch, and worktree path), contextual warning banners (in-progress interruption for `Working`/`RunningCommand`/`Waiting`/`Running`, active listening ports in the folder, queued dependent sessions, pinned-tab retention), and resumability guidance (whether the conversation can be resumed from History, plain terminal note, or non-resumable CLI note).
3. Cancelling (`キャンセル`, `Esc`, or `×`) leaves the session running; confirming (`終了する`) dismisses the modal and invokes `stop_session`. Retrying an already-pending cancellation (「停止中…」) goes straight to `stop_session` without re-asking. If the session exits or is removed while the modal is open, the modal auto-dismisses.

## Files that change

| File | Role |
|---|---|
| `src/app.rs` | Add `pending_session_stop: Option<Uuid>` field, initialize to `None`, clear in `cleanup_removed_session_state`. |
| `src/app/dialogs.rs` | Register `pending_session_stop` in `dialog_holds_answer` and `ui_dialogs`; add `request_stop_session` and `ui_session_stop_modal`. |
| `src/app/screens.rs` | Route the 5 UI stop entry points through `request_stop_session`. |
| `src/i18n_tables.rs` | Add sorted EN/KO translations for all 12 new modal strings. |
| `docs/features/session-lifecycle/spec.md` | Document `request_stop_session`, `pending_session_stop`, and `ui_session_stop_modal`. |
| `src/tests.rs` | Update row/menu/run-script stop tests, register `"session-stop"` in `dialogs_430()`, and add `session_stop_confirm_*` tests. |

## Decisions
- Confirm on all `Active` sessions (not only `Working`/`Waiting`) so stopping a running session from any surface is deliberate, while keeping interruption warning banners scoped to active/interruptible states (`Working`, `RunningCommand`, `Waiting`, `Running`).
- Keep `src/app.rs` additions minimal (field, init, cleanup) because `src/app.rs` is near the `largest_module_lines` band; implement the request gate and modal in `src/app/dialogs.rs`.
- Leave `session_removal_confirmation` (already confirmed deletion), `finish_closed_terminal_probe` (automatic idle terminal cleanup), and `src/remote/ui.rs` (confirmed on the remote client) calling `stop_session` directly.
- Reuse `src/ui/dialog.rs` (`dialog`, `dialog_title`, `dialog_body`, `dialog_rule`, `dialog_buttons`, `dialog_escape`) and `src/ui/widgets.rs` (`card_frame`, `session_badge_with_account`, `status_chip`, `meta_fact`, `banner`, `danger_button`, `secondary_button`) so all three themes and 760×540 narrow viewports stay consistent with `DESIGN.md`.
- Ignore scrim outside-clicks per `DESIGN.md` § Dialogs; close only via `キャンセル`, `×`, `Esc`, or confirming `終了する`.
