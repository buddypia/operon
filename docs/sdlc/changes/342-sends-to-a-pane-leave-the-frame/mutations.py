#!/usr/bin/env python3
"""Change 342's mutation sweep: each claim about a send to an agent's pane is
guarded. Undoing any one of them must turn a test red.
The runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

# A test build takes over twelve minutes on a loaded machine.
RUN_SECONDS = 2700

TESTS = [
    "sends_342_a_click_returns_before_tmux_answers",
    "sends_342_an_answer_says_what_was_sent",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

SEND = ROOT / "src/app/agent_send.rs"
APP = ROOT / "src/app.rs"

MUTATIONS = {
    # The claim: a click returns before tmux answers.
    "sent-on-the-frame": (
        SEND,
        "        self.spawn_background(BackgroundKey::AgentSend(session_id), send);\n",
        "        if let BackgroundResult::AgentInputSent { session_id, sent, result } = send() {\n"
        "            self.finish_agent_send(session_id, sent, result);\n"
        "        }\n",
    ),
    # The claim: notes tmux refused are not marked sent. Marked in the failure
    # arm rather than by merging the arms, which would leave an unreachable
    # pattern: a build error under CI's -D warnings, not a test's catch.
    "notes-marked-on-failure": (
        SEND,
        "            (AgentSend::DiffComments { .. }, Err(error)) => {\n",
        "            (AgentSend::DiffComments { project, .. }, Err(error)) => {\n"
        "                self.diff_annotations.mark_sent(project);\n",
    ),
    # The claim: notes tmux took are marked sent.
    "never-marked": (
        SEND,
        "                self.diff_annotations.mark_sent(project);\n",
        "                let _ = project;\n",
    ),
    # The claim: the answer gives the key back, so the next click sends.
    "key-kept": (
        SEND,
        "        self.background_tasks\n            .remove(&BackgroundKey::AgentSend(session_id));\n",
        "        let _ = session_id;\n",
    ),
    # The claim: the app hands the answer to finish_agent_send.
    "answer-dropped": (
        APP,
        "                } => self.finish_agent_send(session_id, sent, result),\n",
        "                } => {\n                    let _ = (session_id, sent, result);\n                }\n",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
