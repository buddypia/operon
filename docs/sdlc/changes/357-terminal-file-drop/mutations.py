#!/usr/bin/env python3
"""Mutation sweep for change 357. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path("/Users/a13973/dev/buddypia/operon/.worktrees/feature/terminal-file-drop")

RUN_SECONDS = 1800

TESTS = [
    "dropped_file_is_pasted_into_the_terminal_in_front",
    "terminal_drop_text_escapes_paths_like_a_terminal",
    "terminal_paste_reaches_tmux_as_a_bracketed_paste",
    "model_check_357_terminal_drop_escapes_every_character_and_routes_every_state",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "the-focused-live-pane-is-never-the-drop-target": (
        ROOT / "src/app/screens.rs",
        "self.terminal_drop_target = Some(session_id);",
        "self.terminal_drop_target = None;",
    ),
    "a-drop-on-the-terminal-pastes-nothing": (
        ROOT / "src/app/launch_projects.rs",
        "self.queue_terminal_input(session_id, vec![TerminalInput::Paste(text)]);",
        "let _ = (session_id, text);",
    ),
    "a-drop-is-sent-as-typing-not-a-paste": (
        ROOT / "src/app/launch_projects.rs",
        "vec![TerminalInput::Paste(text)]",
        "vec![TerminalInput::Text(text)]",
    ),
    "shell-specials-are-not-escaped": (
        ROOT / "src/ui/terminal.rs",
        "text.push('\\\\');",
        "{}",
    ),
    "paths-run-together-without-a-space": (
        ROOT / "src/ui/terminal.rs",
        "text.push(' ');",
        "{}",
    ),
    "a-sheet-that-takes-folders-loses-the-drop-to-the-terminal": (
        ROOT / "src/app/launch_projects.rs",
        "if self.folder_picker.is_some() || self.launch_sheet_shows() {",
        "if false {",
    ),
    "tmux-pastes-without-brackets": (
        ROOT / "src/tmux.rs",
        '["paste-buffer", "-p", "-d",',
        '["paste-buffer", "-d",',
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
