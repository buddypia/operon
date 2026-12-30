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
TESTS = [
    "remote_434_a_phone_renames_a_session_as_its_mac_tab_does",
    "remote_434_ios_session_menu_is_short_and_on_every_tab",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
RENAME, MENU = TESTS
UI = ROOT / "src/remote/ui.rs"
VIEWS = ROOT / "ios/OperonRemoteApp/Views"

MUTATIONS = {
    "any-permission-renames": (
        ROOT / "src/remote/protocol.rs",
        "    match command {\n        RemoteCommand::GetSnapshot { .. }\n        | RemoteCommand::GetSessionDetail { .. }\n        | RemoteCommand::SubscribeTerminal",
        "    match command {\n        RemoteCommand::RenameSession { .. } => Ok(()),\n        RemoteCommand::GetSnapshot { .. }\n        | RemoteCommand::GetSessionDetail { .. }\n        | RemoteCommand::SubscribeTerminal",
        RENAME,
    ),
    "automatic-name-comes-back": (
        UI,
        "                session.name = name;\n                session.auto_named = false;",
        "                session.name = name;",
        RENAME,
    ),
    "name-keeps-its-line-break": (
        UI,
        "if c.is_control() { ' ' } else { c }",
        "if c.is_control() { c } else { c }",
        RENAME,
    ),
    "empty-name-is-blamed-on-a-missing-session": (
        UI,
        """                if name.is_empty() {
                    return Err(
                        tr("セッション名は空にできません。前の名前のままにしました。").to_owned(),""",
        """                if name.is_empty() {
                    return Err(
                        tr("セッションが見つかりません。").to_owned(),""",
        RENAME,
    ),
    "other-tabs-have-no-menu": (
        VIEWS / "SessionView.swift",
        "                                    .contextMenu { actions(tab) }\n",
        "",
        MENU,
    ),
    "toolbar-repeats-the-plus-menu-again": (
        VIEWS / "SessionView.swift",
        "                if !manager.permissionMode.allowsChatAndApprove {\n                    // Read-only draws no dock",
        "                if true {\n                    // Read-only draws no dock",
        MENU,
    ),
    "rows-have-no-menu": (
        VIEWS / "WorkspaceRows.swift",
        ".contextMenu { SessionActionItems(session: session, prompt: $prompt) }",
        "",
        MENU,
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
