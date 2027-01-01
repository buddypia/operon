#!/usr/bin/env python3
"""Mutation sweep for change 463: session stop confirmation modal."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

FLOW = "session_stop_confirm_opens_modal_and_only_stops_on_confirm"
WARNINGS = "session_stop_confirm_shows_contextual_warnings_and_resumability"
DISMISS = "session_stop_confirm_auto_dismisses_when_session_ends_or_removed"
DIALOG_HOLD = "dialog_430_no_chord_changes_the_page_under_a_question"
DIALOG_PLACE = "dialog_430_every_dialog_has_one_width_and_one_place"

TESTS = [FLOW, WARNINGS, DISMISS, DIALOG_HOLD, DIALOG_PLACE]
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

DIALOGS = ROOT / "src/app/dialogs.rs"
APP = ROOT / "src/app.rs"

MUTATIONS = {
    "bypass-stop-confirmation-modal": (
        DIALOGS,
        "        self.pending_session_stop = Some(session_id);\n",
        "        self.stop_session(session_id);\n",
        FLOW,
    ),
    "drop-pending-session-stop-from-dialog-holds-answer": (
        DIALOGS,
        "            || self.pending_session_stop.is_some()\n",
        "",
        DIALOG_HOLD,
    ),
    "omit-ui-session-stop-modal-from-ui-dialogs": (
        DIALOGS,
        "        self.ui_session_stop_modal(ctx, palette);\n",
        "",
        DIALOG_PLACE,
    ),
    "skip-working-interruption-warning": (
        DIALOGS,
        "            SessionStatusKind::Working => Some(tr(\n"
        '                "エージェントが応答を生成中です。終了すると進行中の処理が中断されます。",\n'
        "            )),\n",
        "            SessionStatusKind::Working => None,\n",
        WARNINGS,
    ),
    "skip-listening-ports-warning": (
        DIALOGS,
        "                if !own_ports.is_empty() {\n",
        "                if false {\n",
        WARNINGS,
    ),
    "skip-cleanup-pending-session-stop-on-remove": (
        APP,
        "        if self.pending_session_stop == Some(session_id) {\n"
        "            self.pending_session_stop = None;\n"
        "        }\n",
        "",
        DISMISS,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
