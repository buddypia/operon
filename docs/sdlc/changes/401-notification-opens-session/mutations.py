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
TESTS = ["notification_401_", "announces_a_finished_turn_once_per_managed_session"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
MUTATIONS = {
    "notification-does-not-say-its-session": (
        ROOT / "src/sys.rs",
        "to_nsstring(&session.to_string()),",
        'to_nsstring(""),',
    ),
    "macos-never-told-the-click-was-handled": (
        ROOT / "src/sys.rs",
        "        invoke(completion);\n",
        "        let _ = invoke;\n",
    ),
    "a-click-does-not-wake-the-window": (
        ROOT / "src/sys.rs",
        "let _ = sender.send(session);\n                ctx.request_repaint();\n",
        "let _ = (sender.send(session), ctx);\n",
    ),
    "nobody-registered-for-clicks": (
        ROOT / "src/sys.rs",
        '            msg_send_1(center, sel_registerName(c"setDelegate:".as_ptr()), delegate);\n',
        "            let _ = msg_send_1;\n",
    ),
    "the-frame-does-not-read-clicks": (
        ROOT / "src/app.rs",
        "        self.open_clicked_notification(ctx);\n",
        "",
    ),
    "the-first-click-wins": (
        ROOT / "src/app/session_order.rs",
        "clicks.try_iter().last()",
        "clicks.try_iter().next()",
    ),
    "a-click-throws-a-typed-request-away": (
        ROOT / "src/app/session_order.rs",
        "if self.sheet_holds_typing() {",
        "if false {",
    ),
    "the-window-stays-in-the-dock": (
        ROOT / "src/app/session_order.rs",
        "        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));\n",
        "",
    ),
    "the-palette-stays-over-the-terminal": (
        ROOT / "src/app/session_order.rs",
        "        self.close_command_palette();\n        self.open_waiting_session(session_id);\n",
        "        self.open_waiting_session(session_id);\n",
    ),
    "a-turn-is-announced-for-another-session": (
        ROOT / "src/app.rs",
        "bodies.push((id, body));",
        "bodies.push((Uuid::nil(), body));",
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
