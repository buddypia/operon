#!/usr/bin/env python3
"""The mutation sweep a change copies. Put it in the change directory as
`mutations.py` and fill in the blocks below. The runner is
scripts/mutation_sweep.py, and its header holds the seven rules every sweep
keeps — read it before writing a mutation. Rule 4 is the one a copy forgets:
mutate the claim, not only the counter. Its line in the change's
verification.yaml is `empirical-mutation`, and CI runs the sweep itself.
"""
import shutil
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
TESTS = [
    "native_403_the_program_in_a_real_pane_gets_the_mouse_and_a_shell_does_not",
    "native_403_the_pointer_alone_ends_no_jump",
    "native_403_what_stays_the_panes_own_over_a_program",
    "native_403_the_click_that_gives_the_keyboard_presses_nothing",
    "native_403_a_program_gets_every_click_once",
    "native_403_shift_click_reaches_the_program_and_shift_drag_does_not",
    "native_403_only_a_program_that_asked_hears_of_the_pointer_alone",
    "native_403_shift_click_selects_on_from_a_small_drag_far_above",
    "native_403_shift_click_selects_from_where_was_clicked",
    "native_403_shift_click_moves_the_near_end",
    "native_403_the_place_of_a_click_follows_its_text",
    "native_403_a_drag_past_the_edge_scrolls_as_fast_at_any_frame_rate",
    "native_403_a_drag_goes_on_over_the_button_at_the_corner",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK.
RENDER = ROOT / "src/terminal/render.rs"
ENGINE = ROOT / "src/terminal/engine.rs"
MANAGER = ROOT / "src/terminal/manager.rs"
PANE = ROOT / "src/app/terminal_output.rs"
MUTATIONS = {
    "a-program-gets-a-press-meant-for-its-history": (
        RENDER,
        "let takes_press = tracks && engine.display_offset() == 0;",
        "let takes_press = tracks;",
        "native_403_what_stays_the_panes_own_over_a_program",
    ),
    "the-click-that-focuses-presses-something": (
        RENDER,
        "} else if shift || only_focuses {",
        "} else if shift {",
        "native_403_the_click_that_gives_the_keyboard_presses_nothing",
    ),
    "a-lost-release-stays-down": (
        RENDER,
        "if !primary_down {",
        "if false {",
        "native_403_a_program_gets_every_click_once",
    ),
    "shift-click-loses-its-shift": (
        RENDER,
        "const REPORT_SHIFT: u8 = 4;",
        "const REPORT_SHIFT: u8 = 0;",
        "native_403_shift_click_reaches_the_program_and_shift_drag_does_not",
    ),
    "every-program-hears-of-the-pointer-alone": (
        RENDER,
        "&& engine.mode().contains(TermMode::MOUSE_MOTION)",
        "",
        "native_403_only_a_program_that_asked_hears_of_the_pointer_alone",
    ),
    "shift-click-starts-anew": (
        RENDER,
        "if !engine.extend_selection(point, side) {",
        "if true {",
        "native_403_shift_click_selects_on_from_a_small_drag_far_above",
    ),
    "a-click-leaves-no-place-to-select-from": (
        RENDER,
        "SelectionType::Simple | SelectionType::Block => {\n                        engine.start_pinned_selection(point, side, SelectionType::Simple);",
        "SelectionType::Simple | SelectionType::Block => {\n                        engine.clear_selection();",
        "native_403_shift_click_selects_from_where_was_clicked",
    ),
    "the-far-end-moves": (
        ENGINE,
        "selection = Selection::new(selection.ty, range.end, Side::Right);",
        "selection = Selection::new(selection.ty, range.start, Side::Left);",
        "native_403_shift_click_moves_the_near_end",
    ),
    "the-place-of-a-click-stays-behind": (
        ENGINE,
        "line.ty = SelectionType::Lines;",
        "",
        "native_403_the_place_of_a_click_follows_its_text",
    ),
    "a-drag-scrolls-by-frames": (
        RENDER,
        "let elapsed = ui.input(|input| input.stable_dt).min(0.1);",
        "let elapsed = 1.0 / 60.0;",
        "native_403_a_drag_past_the_edge_scrolls_as_fast_at_any_frame_rate",
    ),
    "a-drag-stops-over-the-button": (
        RENDER,
        "(!from_text && on_it(pointer.hover_pos()))",
        "on_it(pointer.hover_pos())",
        "native_403_a_drag_goes_on_over_the_button_at_the_corner",
    ),
}
# CI has no tmux. There the guards that run a real pane return early, and a
# mutation only they catch would read as uncaught, so those are swept where tmux
# exists.
if shutil.which("tmux"):
    MUTATIONS["the-pointer-alone-ends-a-jump"] = (
        PANE,
        "self.pty_terminals.write_hover(session_id, &outcome.hover);",
        "self.pty_terminals.write_bytes(session_id, outcome.hover.as_bytes());",
        "native_403_the_pointer_alone_ends_no_jump",
    )
    MUTATIONS["the-button-never-reaches-the-program"] = (
        PANE,
        ".write_bytes(session_id, outcome.reports.as_bytes());",
        ".write_bytes(session_id, b\"\");",
        "native_403_the_program_in_a_real_pane_gets_the_mouse_and_a_shell_does_not",
    )
    MUTATIONS["a-shell-gets-the-mouse-because-tmux-asked"] = (
        MANAGER,
        ".is_some_and(|pane| pane.link.readings().mouse.tracking)",
        ".is_some()",
        "native_403_the_program_in_a_real_pane_gets_the_mouse_and_a_shell_does_not",
    )

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
