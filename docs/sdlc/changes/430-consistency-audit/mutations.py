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
    "design_430_the_spacing_and_radii_are_the_documents",
    "states_430_the_three_clients_colour_a_state_alike",
    "agents_430_every_list_has_one_order",
    "verb_430_what_stops_is_red_wherever_it_stands",
    "menu_430_a_narrow_row_cuts_the_name_before_the_caret",
    "terminal_430_ends_inside_the_smallest_window",
    "split_430_the_columns_beside_terminals_make_room_for_them",
    "dialog_430_the_keys_are_for_the_dialog_in_front",
    "dialog_430_a_pull_request_answers_its_own_sheet",
    "account_430_deleting_one_asks_first",
    "git_430_a_branch_is_named_before_its_first_push",
    "hooks_430_a_session_knows_itself_with_the_hooks_off",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
(
    SPACING,
    STATES,
    AGENTS,
    RED,
    CARET,
    PROMPT,
    COLUMNS,
    KEYS,
    ANSWER,
    ACCOUNT,
    BRANCH,
    ITSELF,
) = TESTS
APP = ROOT / "src/app.rs"
WIDGETS = ROOT / "src/ui/widgets.rs"

MUTATIONS = {
    # The claim itself: the document says one number, the app draws another.
    "the-document-names-another-gap": (ROOT / "DESIGN.md", "  sm: 8px\n", "  sm: 9px\n", SPACING),
    "the-iphone-paints-a-failure-as-a-warning": (
        ROOT / "ios/OperonRemoteApp/Theme.swift",
        'case "failed": return danger\n        case "lost"',
        'case "failed": return warning\n        case "lost"',
        STATES,
    ),
    "the-agents-stand-in-another-order": (
        ROOT / "src/config.rs",
        'AGENTS: &[&str] = &["claude", "codex", "gemini", "opencode"',
        'AGENTS: &[&str] = &["claude", "codex", "opencode", "gemini"',
        AGENTS,
    ),
    "a-delete-icon-is-as-quiet-as-any-other": (
        WIDGETS,
        "matches!(icon, ICON_DELETE | ICON_STOP)",
        "matches!(icon, ICON_STOP)",
        RED,
    ),
    "a-narrow-menu-folds-its-name-onto-a-second-line": (
        WIDGETS,
        "        .truncate()\n        .gap(SPACE_SM);",
        "        .gap(SPACE_SM);",
        CARET,
    ),
    "the-terminal-runs-past-the-window": (
        ROOT / "src/app/screens.rs",
        "let terminal_height = ui.available_height();",
        "let terminal_height = ui.available_height().max(320.0);",
        PROMPT,
    ),
    "the-columns-keep-their-width-beside-a-split": (
        ROOT / "src/ui/session_tree.rs",
        "let cut = (*length - min).clamp(0.0, over.max(0.0));",
        "let cut = (*length - min).clamp(0.0, 0.0 * over);",
        COLUMNS,
    ),
    "a-dialog-behind-takes-the-keys": (
        ROOT / "src/ui/dialog.rs",
        ".is_none_or(|layer| layer.id == egui::Id::unique(id))",
        ".is_none_or(|layer| layer.id == egui::Id::unique(id) || !id.is_empty())",
        KEYS,
    ),
    "an-answer-closes-another-worktrees-sheet": (
        APP,
        ".take_if(|sheet| sheet.worktree == worktree);",
        ".take_if(|_| true);",
        ANSWER,
    ),
    "an-account-goes-before-the-answer": (
        ROOT / "src/agents/accounts.rs",
        "if answer == Some(true) {",
        "if answer != Some(false) {",
        ACCOUNT,
    ),
    "a-branch-without-an-upstream-has-no-name": (
        ROOT / "src/git.rs",
        "        branch: branch.clone(),",
        "        branch: None,",
        BRANCH,
    ),
    "a-session-without-hooks-does-not-know-itself": (
        APP,
        "reports: self.hooks_enabled,",
        "reports: true,",
        ITSELF,
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
