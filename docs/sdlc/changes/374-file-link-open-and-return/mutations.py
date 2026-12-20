"""Change 374's mutation sweep: a path that missed is asked about again once
the miss is stale, and closing a file returns to the tab it was opened from.
Each mutation undoes one part of either and must turn its test red. None needs
tmux.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
TESTS = [
    "a_missed_terminal_path_is_asked_again_once_its_miss_is_stale",
    "closing_a_file_returns_to_the_tab_it_was_opened_from",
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
PATHS = ROOT / "src/app/terminal_paths.rs"
TABS = ROOT / "src/ui/session_tree.rs"
APP = ROOT / "src/app.rs"
MUTATIONS = {
    "stale-miss-waits-for-new-output": (
        PATHS,
        "        self.expire_terminal_path_misses(probed_at);\n",
        "",
    ),
    "miss-with-no-time-is-kept": (
        PATHS,
        "                || probed.get(path).is_some_and(|probed_at| {\n",
        "                || probed.get(path).map_or(true, |probed_at| {\n",
    ),
    "session-cache-brings-the-miss-back": (
        PATHS,
        "            cache.retain(keep);\n",
        "            let _ = cache;\n",
    ),
    "file-opened-without-a-way-back": (
        APP,
        "self.workspace.open_over(",
        "self.workspace.open(",
    ),
    "way-back-is-the-closing-tab-itself": (
        TABS,
        "            .map(|(_, from)| from.clone());\n",
        "            .map(|(opened, _)| opened.clone());\n",
    ),
    "way-back-beats-the-tab-in-front": (
        TABS,
        "        group.active = [old_active, way_back]\n",
        "        group.active = [way_back, old_active]\n",
    ),
    "reopening-keeps-the-first-way-back": (
        TABS,
        "            self.opened_from.retain(|(opened, _)| *opened != tab);\n",
        "",
    ),
    "closed-tab-keeps-its-way-back": (
        TABS,
        "            .retain(|(opened, from)| shown(opened) && shown(from));\n",
        "            .retain(|(opened, from)| shown(opened) || shown(from));\n",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
