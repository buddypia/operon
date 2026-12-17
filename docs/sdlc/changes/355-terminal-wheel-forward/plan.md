# Plan: the wheel scrolls a full-screen CLI's own history

- **Spec**: n/a (`bugfix` route — docs/features/terminal-pane/spec.md gains behaviour 17)
- **Approved**: 2026-12-17 (the person's 「承認進めて」, approvals.log)
- **Status**: approved

## The finding

The person scrolled a Claude Code pane to read back what the AI wrote, and
only Operon's own view moved. Measured on the running sessions with
`tmux list-panes -a -F '#{alternate_on} #{mouse_any_flag} #{mouse_sgr_flag} #{history_size}'`:
every Claude Code pane (2.1.351) is `1 1 1 0` — on the alternate screen, with
mouse reporting on in the SGR encoding, and no tmux history at all. The CLI
keeps its history itself. Operon's scroll area held only the pane's rows and
took the wheel, so the CLI never heard it. A native terminal hands the wheel
to the program in this state.

## The change

- `src/tmux.rs`: the capture's marker also asks for `#{alternate_on}`,
  `#{mouse_any_flag}` and `#{mouse_sgr_flag}`; `parse_tmux_cursor_line` reads
  them into `TerminalCursor::mouse` (`TerminalMouse`). A marker without them
  reads as a plain screen. `TerminalInput::Bytes` goes to tmux as
  `send-keys -H` hex.
- `src/ui/terminal.rs::terminal_wheel_input`: on the normal screen, nothing —
  the pane's scroll area keeps the wheel and tmux's history. On the alternate
  screen, wheel reports (button 64 up, 65 down, one-based cell) in SGR or the
  legacy encoding, or Up/Down keys when no mouse was asked for, as xterm's
  alternate-scroll does. At most `TERMINAL_WHEEL_MAX_NOTCHES` = 10 per frame.
- `src/app/terminal_output.rs::forward_terminal_wheel`, called by
  `ui_terminal_pane` before the rows: with the pointer over an alternate-screen
  pane it takes the frame's scroll delta (so the scroll area stays put),
  carries the part of a row left over into the next frame, and queues the
  reports through `queue_terminal_input`.

## Verification

- `wheel_355_marker_flags_say_who_owns_the_wheel`, `wheel_355_normal_screen_keeps_the_wheel`,
  `wheel_355_alternate_screen_sends_the_reports_the_cli_asked_for`,
  `wheel_355_bytes_reach_tmux_as_hex`: pure.
- `wheel_355_a_real_pane_reports_its_mouse_mode` asks the suite's tmux server
  about a plain shell and a pane that turned on 1049, 1003 and 1006. CI has no
  tmux, so it returns there.
- Measured by hand on a scratch tmux server: `send-keys -H` with an SGR wheel
  report reaches `cat -v` as `^[[<64;5;10M`.
- `mutations.py` undoes each claim; 6 of 6 caught.

## Risks

- A CLI on the alternate screen that ignores wheel reports now scrolls nothing,
  where before Operon's view moved over the pane's rows — which held nothing
  more to show.
- The marker is three fields longer; an old three-field marker still parses.
