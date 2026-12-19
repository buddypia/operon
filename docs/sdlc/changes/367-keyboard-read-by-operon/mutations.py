#!/usr/bin/env python3
"""Change 367's mutation sweep: each rule of the keyboard and input-method
contract in src/text_input.rs is guarded. Undoing any one of them must turn a
`text_input_367_` test red. None needs AppKit or a window.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 2700

TESTS = ["text_input_367_"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

TEXT_INPUT = ROOT / "src/text_input.rs"

MUTATIONS = {
    # Requirement 1, and the bug as reported: winit drops an `insertText:` that
    # arrives with nothing marked during a press that was composing.
    "punctuation-after-a-committed-syllable-dropped": (
        TEXT_INPUT,
        "        if !press.composing {\n"
        "            write_press(&mut self.events, press);\n"
        "        }\n"
        "        self.events.push(egui::Event::Text(text.to_owned()));\n",
        "        if !press.composing {\n"
        "            write_press(&mut self.events, press);\n"
        "            self.events.push(egui::Event::Text(text.to_owned()));\n"
        "        }\n",
    ),
    # Requirement 2: a press the input method kept is reported as a key as well.
    "a-key-the-input-method-kept-is-also-a-key": (
        TEXT_INPUT,
        "        if press.handed_back || !press.composing {\n",
        "        if press.handed_back || press.composing || !press.composing {\n",
    ),
    # Requirement 2: the mark the Korean input method clears after committing
    # is reported as a pre-edit of its own.
    "an-empty-mark-with-nothing-marked-is-a-preedit": (
        TEXT_INPUT,
        "        if text.is_empty() && self.marked.is_empty() {\n",
        "        if text.is_empty() && !self.marked.is_empty() {\n",
    ),
    # Requirement 3: `doCommandBySelector:` no longer hands the key back.
    "a-handed-back-key-is-swallowed": (
        TEXT_INPUT,
        "        if let Some(press) = &mut self.press {\n"
        "            press.handed_back = true;\n"
        "        }\n",
        "        if let Some(press) = &mut self.press {\n"
        "            press.handed_back = false;\n"
        "        }\n",
    ),
    # Requirement 3, the claim in the doc comment of `enters_the_ime_owns`: once
    # Operon reads the keyboard, an Enter that arrives is the person's.
    "an-enter-handed-back-is-taken-for-the-conversions": (
        TEXT_INPUT,
        "    if OWNS_KEYBOARD.get() {\n        return 0;\n    }\n",
        "    if !OWNS_KEYBOARD.get() {\n        return 0;\n    }\n",
    ),
    # Requirement 4: plain typing loses its key event.
    "plain-typing-has-no-key-event": (
        TEXT_INPUT,
        "        if !press.composing {\n"
        "            write_press(&mut self.events, press);\n"
        "        }\n",
        "        if press.composing {\n"
        "            write_press(&mut self.events, press);\n"
        "        }\n",
    ),
    # Requirement 5: ⌘C is reported as the key C.
    "copy-is-a-plain-key": (
        TEXT_INPUT,
        "            egui::Key::C => Some(ClipboardChord::Copy),\n",
        "            egui::Key::C => None,\n",
    ),
    # Requirement 5: what ⌘V pastes keeps its carriage returns.
    "a-paste-keeps-its-carriage-returns": (
        TEXT_INPUT,
        '                .replace("\\r\\n", "\\n");\n',
        '                .replace("\\r\\n", "\\r\\n");\n',
    ),
    # Requirement 6: a key the layout names nothing for has no key at all.
    "a-key-is-not-named-by-its-position": (
        TEXT_INPUT,
        "            key: named.or(physical_key),\n",
        "            key: named,\n",
    ),
    # Requirement 7: with no field asking, a press types nothing.
    "a-key-with-no-field-types-nothing": (
        TEXT_INPUT,
        "            .filter(|_| types && !stroke.is_command_chord());\n",
        "            .filter(|_| false);\n",
    ),
    # Requirement 8: the selection inside the pre-edit is counted in UTF-16.
    "the-preedit-selection-is-counted-in-utf16": (
        TEXT_INPUT,
        "            units += c.len_utf16();\n",
        "            units += 2;\n",
    ),
    # Requirement 8: a composition that loses its field stays on screen.
    "a-composition-outlives-its-field": (
        TEXT_INPUT,
        "        if !allowed && !self.marked.is_empty() {\n",
        "        if !allowed && self.marked.is_empty() {\n",
    ),
    # Requirement 9: text with no key behind it (emoji picker, dictation) is lost.
    "text-with-no-key-behind-it-is-dropped": (
        TEXT_INPUT,
        "            if is_printable(text) {\n"
        "                self.events.push(egui::Event::Text(text.to_owned()));\n"
        "            }\n"
        "            return;\n",
        "            return;\n",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
