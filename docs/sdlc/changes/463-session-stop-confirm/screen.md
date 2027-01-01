# Screen: session stop confirmation modal

- **Status**: approved

Rendered via `src/ui/dialog.rs` (`dialog` width `DIALOG_WIDTH` = 560 px, starting at `DIALOG_TOP` = 0.1) across Dark, Light, and High-Contrast themes and down to 760×540 in Japanese, English, and Korean:

1. **Header**: `dialog_title` with `DialogMark::Plain`, title 「セッションを終了しますか？」, and close button (`×`).
2. **Scrollable body** (`dialog_body`, so long titles/paths and multiple banners never push the footer off-screen):
   - **Session identity card** (`card_frame` filled with `palette.card`):
     - Row 1: `session_badge_with_account` (18 px), truncating session title (`15.0px` strong, `palette.text_strong`, full title on hover), and right-aligned `status_chip` (`12.5px`).
     - Row 2 (`horizontal_wrapped`, `12.0px`, separated by `meta_fact`): project display name, agent label, account name (in `account.ink(palette)` when set), and branch (`ICON_BRANCH`, `palette.branch` when set).
     - Row 3 (when `worktree_path` is set): truncating monospace `friendly_path` (`11.5px`, `palette.text_faint`, full path on hover).
   - **Contextual warning banners** (`banner` with `ICON_ATTENTION` in `palette.warning`, or `ICON_NOTICE` in `palette.info`):
     - Interruption warning for `Working`, `RunningCommand`, `Waiting`, and `Running` (omitted for `Idle`, `NotStarted`, `AtPrompt`).
     - Active listening ports warning when the session owns listening ports (`ports.own`).
     - Queued dependent sessions warning when `queued_dependency_count > 0`.
     - Pinned-tab notice when `is_session_pinned` is true.
   - **Aftermath note**:
     - Resumable CLI (`native_session_id.is_some()`): `info` banner noting conversation history is preserved in History and files/worktrees remain intact.
     - Plain terminal (`agent == "terminal"`): muted wrapped label noting the terminal process ends and files/worktrees remain intact.
     - Non-resumable CLI: muted wrapped label noting files/worktrees remain intact and the conversation cannot be resumed from History without a conversation ID.
3. **Footer**: `dialog_rule` and `dialog_buttons` with `secondary_button` 「キャンセル」 to the left of `danger_button` 「終了する」. Scrim clicks are ignored; `Esc`, `×`, and 「キャンセル」 dismiss without stopping.
