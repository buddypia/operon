#!/usr/bin/env python3
"""Change 341's mutation sweep: each state a panicked job used to leave waiting
is released. Turning off any arm, the send, or the call must turn the test red.
The runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

# A test build takes over twelve minutes on a loaded machine.
RUN_SECONDS = 2700

TESTS = ["a_panicked_job_leaves_nothing_waiting_on_screen"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

RELEASE = ROOT / "src/app/panicked_job.rs"
APP = ROOT / "src/app.rs"

MUTATIONS = {
    # The claim: a panicked launch fails, with its window and its quiet wish.
    "launch-left-starting": (
        RELEASE,
        "            BackgroundKey::SessionStart(session_id) => BackgroundResult::SessionStarted {\n",
        "            BackgroundKey::SessionStart(session_id) if false => BackgroundResult::SessionStarted {\n",
    ),
    "empty-launch-left-starting": (
        RELEASE,
        "            BackgroundKey::EmptySessionStart(session_id) => BackgroundResult::EmptySessionStarted {\n",
        "            BackgroundKey::EmptySessionStart(session_id) if false => BackgroundResult::EmptySessionStarted {\n",
    ),
    # The claim: a panicked read leaves no editable empty tab.
    "empty-tab-editable": (
        RELEASE,
        "            BackgroundKey::FileOpen(document) => BackgroundResult::FileOpened {\n",
        "            BackgroundKey::FileOpen(document) if false => BackgroundResult::FileOpened {\n",
    ),
    # The claim: a panicked download frees the next fetch.
    "download-held": (
        RELEASE,
        "            BackgroundKey::ModelDownload => BackgroundResult::ModelChecked {\n",
        "            BackgroundKey::ModelDownload if false => BackgroundResult::ModelChecked {\n",
    ),
    # The claim: the failure is handed to the arm that handles a failure.
    "failure-never-sent": (
        RELEASE,
        "        let _ = self.background_sender.send(failure);\n",
        "        let _ = failure;\n",
    ),
    # The claim: a panicked folder creation gives the sheet back.
    "sheet-kept-waiting": (
        RELEASE,
        "                    picker.creating = false;\n",
        "",
    ),
    # The claim: a panicked restore closes its window, and only its own.
    "restore-window-kept": (
        RELEASE,
        "                    self.restore_progress = None;\n",
        "",
    ),
    "any-restore-window-closes": (
        RELEASE,
        "                    .is_some_and(|progress| progress.import_id == *import_id)\n",
        "                    .is_some_and(|_| true)\n",
    ),
    # The claim: the app asks for the release at all.
    "never-released": (
        APP,
        "                    self.release_panicked_job(&key, &message);\n",
        "",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
