# Spec: a phone remote that types into the terminal correctly and walks the workspace like Operon

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. `send_raw_input` data is read as a terminal's output to the pane: CSI and SS3 cursor, editing and function keys become tmux key names with their xterm modifiers (`ESC[1;5C` is `C-Right`), control characters become `C-a`…`C-z`, ESC and a printable character is that character with Meta, CR LF is one Enter, printable text stays literal, and a sequence no key name spells goes on as raw bytes. Pinned by `remote_358_cursor_and_control_keys_reach_tmux_as_keys` and `remote_350_raw_input_to_terminal_inputs_mapping`.
2. `create_session`, `create_group` and `add_project` are refused below Full Control, as raw input is. Pinned by `remote_358_workspace_actions_need_full_control`.
3. The snapshot lists projects in the session column's order, with the column's groups (members in order), whether a project is 「未分類」, and the launch choices the Mac can start now; a snapshot without these fields still reads. Pinned by `remote_358_snapshot_carries_groups_and_column_order`.
4. The window carries out a remote workspace action with its own paths and answers with what it created or the notice it gave: a named group with no rename editor, a folder given as an absolute or `~/` path registered (and moved into the named group), a session started in the project's own folder, a refusal when tmux is missing or the project unknown. Pinned by `remote_358_window_carries_out_remote_workspace_actions`.
5. Over the live relay a permitted workspace action reaches the window as `BridgeEvent::WorkspaceRequest`, and the window's reply reaches that client as a `command_result` carrying `created_id`; a refused one never reaches the window. Pinned by `remote_350_live_ws_loopback_e2e_pairing_snapshot_and_command`.

## Behaviour (iPhone app, `ios/`)

- Home lists waiting sessions, 「未分類」, the groups, and projects outside a group; group → its projects; project → its sessions and 「新しいセッション」 with each launch choice; session → its live terminal. A created item opens at once.
- The terminal follows the newest line until the person scrolls back (「最新へ」 returns), renders SGR colours and inverse rows, pinches to resize the font, and can wrap lines.
- In Full Control: tapping the terminal opens a keyboard that sends each key as it is pressed; a key bar adds Ctrl/Alt (held for one key), Esc, Tab, ⇧Tab, arrows, Enter, ⌫, ^C/^D/^R, Home/End/PgUp/PgDn; a text field sends Japanese or longer text followed by Enter; a hardware keyboard's arrows, Escape, Tab and Ctrl+letter arrive as keys. Keys typed within 25 ms go in one message.
- The phone resubscribes its terminal after every reconnect; the 「80×24」 resize is gone.

## Design

- `RemoteLayout` (groups, column order, launch choices) is computed by the window and sent to the bridge only when it changes (`BridgeControl::UpdateLayout`).
- Workspace actions round-trip window ⇄ bridge as `BridgeEvent::WorkspaceRequest` / `BridgeControl::WorkspaceReply`; the bridge audits and answers the asking peer only.
- `LaunchPlace::Project(id)` lets `workspace_agent_launch` start in a named project's folder; launch options that need the danger acknowledgement are refused remotely rather than opened.
- The iOS kit gains `TerminalText` (SGR → styled spans) and `TerminalKeys` (keys → bytes), tested with `swift test`.

## Policy conformance

| Policy | Applies? | How satisfied |
| --- | --- | --- |
| Permission tiers (change 350) | Yes | Workspace actions need Full Control; refused ones are audited and never reach the window. |
| Draw-path isolation | Yes | The window does only store work it already does for its own buttons; network stays on the bridge thread. |
| Wire compatibility | Yes | New fields are `serde(default)` / `decodeIfPresent`; older peers ignore them. |
| User-facing text via `tr` | Yes | Five new refusals have EN/KO rows. |

## Acceptance

- Every requirement's test passes and `python3 docs/sdlc/changes/358-remote-mobile-workspace/mutations.py` catches every mutation.
- `swift test --package-path ios/OperonRemoteKit` passes and the iOS app builds for the simulator.
- On a paired iPhone in Full Control: ↑/↓ moves an agent's menu selection, Ctrl+C interrupts, the terminal keeps updating after the phone locks and returns, and a session started from a project screen opens on the phone and appears in the Mac column.

## Rejected alternatives

- **Send every key as raw bytes (`send-keys -H`).** tmux documents `-H` for ASCII; Japanese text would need its own path anyway, and key names keep the host's input in the same shape the Mac pane sends.
- **Let the bridge thread write the store for workspace actions.** It would duplicate launch checks (tools, accounts, danger acknowledgement, worktree locks) the window already owns; the round trip reuses them.
- **Fit the Mac's tmux window to the phone.** The Mac window resizes the tmux window to fit its own pane whenever that pane changes size, so the two would fight and the Mac view would shrink; the phone scales its font, wraps or scrolls instead.

## Flagged concerns

- Starting a session from the phone selects it in the Mac window, as the Mac's own **+** does; the person is away from the Mac when this matters.
- Launch options that need the danger acknowledgement are refused from the phone; the person confirms them on the Mac once (the pin carries the acknowledgement afterwards).
- A software keyboard without IME is used for direct typing; Japanese goes through the text field.
- Not verified on a physical iPhone in this session: the iOS app was built and its kit tested, but not run against a live relay.
