#!/usr/bin/env python3
"""The mutation sweep a change copies. Put it in the change directory as
`mutations.py` and fill in the blocks below. The runner is
scripts/mutation_sweep.py, and its header holds the seven rules every sweep
keeps — read it before writing a mutation. Rule 4 is the one a copy forgets:
mutate the claim, not only the counter. Its line in the change's
verification.yaml is `empirical-mutation`, and CI runs the sweep itself.
"""
import sys
from pathlib import Path

# 1. WHERE. This checkout, found from this file: docs/sdlc/changes/<change>/ is
#    four levels down, and the sweep runs from anywhere.
ROOT = Path(__file__).resolve().parents[4]

# 2. HOW LONG one check may take before the sweep stops waiting for it. Two
#    orders of magnitude above a healthy run, because this bound is here to end
#    a hang and not to measure anything.
RUN_SECONDS = 1800

# 3. WHAT SAYS THE GUARDS ARE GREEN. One command per list; the first non-zero
#    exit ends the check. Name the guards rather than running the whole suite —
#    a sweep runs this once per mutation.
SAID = "timeline_438_only_what_the_two_said_is_listed"
GROWS = "timeline_438_a_transcript_is_read_on_as_it_grows"
FIRST_LINE = "timeline_438_a_message_is_known_by_its_first_line"
FULL_SCREEN = "timeline_438_a_full_screen_cli_goes_to_the_reply"
CARD = "timeline_438_a_card_has_the_request_and_the_reply"
TESTS = [SAID, GROWS, FIRST_LINE, FULL_SCREEN, CARD]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
HISTORY = ROOT / "src/history.rs"
JUMP = ROOT / "src/terminal/jump.rs"
OUTPUT = ROOT / "src/app/terminal_output.rs"
SCREENS = ROOT / "src/app/screens.rs"
MUTATIONS = {
    "a-tool-result-is-a-request-again": (
        HISTORY,
        'is(block, "type", &["text", "input_text", "output_text"])\n                && block["text"].as_str().is_some_and(was_said)',
        'is(block, "type", &["text", "input_text", "output_text", "tool_result"])\n                && block["text"].as_str().is_none_or(was_said)',
        SAID,
    ),
    "a-compaction-summary-is-a-request": (
        HISTORY,
        'value.get("isCompactSummary") == Some(&serde_json::Value::Bool(true))',
        'value.get("isCompactSummary") == Some(&serde_json::Value::Bool(false))',
        SAID,
    ),
    "the-first-message-is-the-reply": (
        HISTORY,
        "            turn.reply = Some(kept(text));\n",
        "            turn.reply.get_or_insert(kept(text));\n",
        SAID,
    ),
    "a-transcript-is-read-from-its-start-each-time": (
        HISTORY,
        "let goes_on = self.path == path && self.read_to > 0 && {",
        "let goes_on = self.path != path && self.read_to > 0 && {",
        GROWS,
    ),
    "a-line-being-written-is-given-up": (
        HISTORY,
        'if read == 0 || (record.is_err() && !line.ends_with(b"\\n")) {',
        "if read == 0 {",
        GROWS,
    ),
    "any-message-that-begins-alike-is-the-reply": (
        JUMP,
        "shown.chars().count() >= REPLY_ROW_CHARS && self.0.starts_with(&shown)",
        "shown.chars().count() < REPLY_ROW_CHARS || self.0.starts_with(&shown)",
        FIRST_LINE,
    ),
    "a-reply-to-another-request-will-do": (
        JUMP,
        "if self.is_in_the_answer() && self.reply.as_ref().is_some_and(is_shown) {",
        "if self.reply.as_ref().is_some_and(is_shown) {",
        FULL_SCREEN,
    ),
    "a-click-on-the-reply-goes-to-the-request": (
        SCREENS,
        "                            chosen = Some((index, true));\n",
        "                            chosen = Some((index, false));\n",
        CARD,
    ),
    "a-newer-reply-is-not-taken": (
        OUTPUT,
        "                        turn.reply = Some(reply);\n",
        "                        turn.reply.get_or_insert(reply);\n",
        CARD,
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
