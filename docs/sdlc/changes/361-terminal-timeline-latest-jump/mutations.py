#!/usr/bin/env python3
"""Change 361's mutation sweep: each claim about prompt timeline jump,
the Latest button, tmux scrollback sync, and nested TMUX sanitization is guarded.
Undoing any one of them must turn a test red. None needs tmux.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 2700

TESTS = [
    "terminal_overlay_preserves_scroll_to_when_find_bar_is_closed",
    "prompt_timeline_jumps_vt_terminal_pane_to_recorded_turn_line",
    "terminal_latest_button_scrolls_vt_pane_to_bottom_even_with_slight_drag",
    "terminal_engine_apply_parsed_scrollback_preserves_viewport_and_offset",
    "terminal_engine_content_line_count_matches_plain_lines",
    "tmux_command_unsets_nested_tmux_env_vars",
]
CHECKS = [
    [
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "--",
        *TESTS,
    ]
]

APP = ROOT / "src/app.rs"
TERMINAL_OUTPUT = ROOT / "src/app/terminal_output.rs"
ENGINE = ROOT / "src/terminal/engine.rs"
TMUX = ROOT / "src/tmux.rs"

MUTATIONS = {
    "closed-overlay-drops-scroll-to": (
        TERMINAL_OUTPUT,
        "        _ => TerminalSearchOverlay {\n            matches: &[],\n            current: None,\n            scroll_to,\n            palette,\n        },",
        "        _ => TerminalSearchOverlay {\n            matches: &[],\n            current: None,\n            scroll_to: None,\n            palette,\n        },",
    ),
    "total-lines-ignores-pty": (
        APP,
        "            .content_line_count(session_id)\n",
        "            .content_line_count(session_id).filter(|_| false)\n",
    ),
    "latest-button-does-not-scroll-to-bottom": (
        TERMINAL_OUTPUT,
        "                .with_engine(session_id, |engine| engine.scroll_to_bottom());",
        "                .with_engine(session_id, |_engine| {});",
    ),
    "content-line-count-includes-empty-tail": (
        ENGINE,
        "            if !self.row_is_empty(Line(raw_line)) {",
        "            if !self.row_is_empty(Line(raw_line)) || raw_line == end {",
    ),
    "scrollback-sync-drops-offset-shift": (
        ENGINE,
        "            let delta = applied.saturating_sub(old_history);",
        "            let delta = 0;",
    ),
    "tmux-command-keeps-nested-env": (
        TMUX,
        '    command.env_remove("TMUX").env_remove("TMUX_PANE");',
        "    let _ = &mut command;",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
