"""Change 375's mutation sweep: the AI chosen last opens the next launch sheet
over a pin made for another AI, from the sheet and from a +, and a CLI quit
with Ctrl+C goes back to a shell as a clean exit does, Grok included. Each
mutation undoes one part and must turn its test red.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
TESTS = [
    "launch_sheet_opens_on_the_last_chosen_agent_over_a_pin_for_another",
    "interrupted_cli_exit_reopens_as_shell",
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
SCREENS = ROOT / "src/app/screens.rs"
MENU = ROOT / "src/app/launch_menu.rs"
RELAUNCH = ROOT / "src/app/relaunch.rs"
MUTATIONS = {
    "pin-always-wins": (
        SCREENS,
        "            .filter(|last| *last != pinned.agent)\n",
        "            .filter(|_| false)\n",
    ),
    "sheet-choice-not-recorded": (
        SCREENS,
        "        self.recent_agent_settings.last_selected_agent = Some(agent.to_owned());\n        if let Err(error)",
        "        if let Err(error)",
    ),
    "plus-launch-not-recorded": (
        MENU,
        "        self.recent_agent_settings.last_selected_agent = Some(agent.to_owned());\n        if prev",
        "        if prev",
    ),
    "interrupt-is-a-failure": (
        RELAUNCH,
        "                if observation.exit_status == Some(INTERRUPTED_EXIT_STATUS)\n",
        "                if observation.exit_status == Some(-1)\n",
    ),
    "interrupt-releases-dependents": (
        RELAUNCH,
        "                    && queued_dependency_count(&self.store.sessions, session.id) == 0 =>\n",
        "                        =>\n",
    ),
    "grok-not-interactive": (
        RELAUNCH,
        "            | \"grok\"\n",
        "",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
