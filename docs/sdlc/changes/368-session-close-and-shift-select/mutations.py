#!/usr/bin/env python3
"""Change 368's mutation sweep: the hover × on a session row and the pinned
Shift+drag selection are each guarded. Undoing any one must turn a test red.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 2700

TESTS = [
    "row_close_hovered_row_shows_a_close_that_closes_its_tab",
    "row_close_a_pinned_row_shows_no_close",
    "shift_drag_selection_survives_redraws_and_copies_what_was_selected",
    "plain_drag_selection_still_follows_the_programs_redraws",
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

ENGINE = ROOT / "src/terminal/engine.rs"
SCREENS = ROOT / "src/app/screens.rs"

MUTATIONS = {
    "pinned-selection-not-restored": (
        ENGINE,
        "            None => self.term.selection = Some(pinned.selection.clone()),",
        "            None => {}",
    ),
    "copy-ignores-snapshot": (
        ENGINE,
        "        if let Some(text) = self.pinned.as_ref().and_then(|pinned| pinned.text.clone()) {",
        "        if let Some(text) = None::<String> {",
    ),
    "plain-drag-pins-too": (
        ENGINE,
        "        self.term.selection = Some(Selection::new(ty, point, side));\n        self.pinned = None;",
        "        self.term.selection = Some(Selection::new(ty, point, side));\n        self.pinned = Some(PinnedSelection { selection: Selection::new(ty, point, side), text: None });",
    ),
    "pinned-row-shows-close": (
        SCREENS,
        "                                let mut close_row = !pinned\n",
        "                                let mut close_row = true\n",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
