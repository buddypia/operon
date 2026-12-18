#!/usr/bin/env python3
"""Change 359's mutation sweep: each core invariant of the native PTY +
alacritty_terminal VT engine and static finished-session grid is guarded.
Undoing any one of them must turn a test red. None requires a live tmux server.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 2700

TESTS = ["terminal_359_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

ENGINE = ROOT / "src/terminal/engine.rs"
MANAGER = ROOT / "src/terminal/manager.rs"

MUTATIONS = {
    # The claim: outer tmux attach alt-screen toggles must be suppressed so scrollback persists.
    "alt-screen-not-suppressed": (
        ENGINE,
        "    fn set_private_mode(&mut self, mode: PrivateMode) {\n"
        "        if !is_alt_screen_private_mode(mode) {\n",
        "    fn set_private_mode(&mut self, mode: PrivateMode) {\n"
        "        if true {\n",
    ),
    # The claim: seed_scrollback pushes captured lines above row 0 without a blank gap.
    "seed-scrollback-no-scroll-up": (
        ENGINE,
        "        if used_rows > 0 {\n"
        "            let cmd = format!(\"\\x1b[{used_rows}S\\x1b[H\\x1b[0m\");\n",
        "        if false && used_rows > 0 {\n"
        "            let cmd = format!(\"\\x1b[{used_rows}S\\x1b[H\\x1b[0m\");\n",
    ),
    # The claim: Shift+Enter emits a literal newline rather than CR (Change 264).
    "shift-enter-sends-cr": (
        ENGINE,
        "    if key == egui::Key::Enter && modifiers.matches_exact(egui::Modifiers::SHIFT) {\n"
        "        return Some(vec![b'\\n']);\n",
        "    if key == egui::Key::Enter && modifiers.matches_exact(egui::Modifiers::SHIFT) {\n"
        "        return Some(vec![b'\\r']);\n",
    ),
    # The claim: bracketed paste wraps payload with ESC[200~ ... ESC[201~ and strips embedded end markers.
    "paste-drops-bracketed-framing": (
        ENGINE,
        "    if mode.contains(TermMode::BRACKETED_PASTE) {\n",
        "    if false && mode.contains(TermMode::BRACKETED_PASTE) {\n",
    ),
    # The claim: IME Commit Enter is swallowed rather than double-sent to the PTY.
    "ime-commit-double-sends-enter": (
        ENGINE,
        "                    if enters_the_ime_owns > 0 && *key == egui::Key::Enter {\n"
        "                        enters_the_ime_owns -= 1;\n"
        "                        continue;\n",
        "                    if false && enters_the_ime_owns > 0 && *key == egui::Key::Enter {\n"
        "                        enters_the_ime_owns -= 1;\n"
        "                        continue;\n",
    ),
    # The claim: static finished-session snapshot reuses cached engine when fingerprint matches, preserving selection.
    "static-snapshot-discards-selection": (
        MANAGER,
        "        if let Some(existing) = self.static_panes.get(&session_id) {\n"
        "            if existing.fingerprint == fingerprint && existing.size == (cols, rows) {\n"
        "                return;\n"
        "            }\n"
        "        }\n",
        "        if let Some(existing) = self.static_panes.get(&session_id) {\n"
        "            if false && existing.fingerprint == fingerprint && existing.size == (cols, rows) {\n"
        "                return;\n"
        "            }\n"
        "        }\n",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
