"""Change 372's mutation sweep: a 会話 card scrolls to its prompt's text, not
to the line recorded at send time. Undoing the text match, or the nearest-copy
choice, must turn the test red. None needs tmux.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
TESTS = [
    "prompt_turn_line_finds_the_prompt_after_the_buffer_moved",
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
MUTATIONS = {
    "first-copy-instead-of-nearest": (
        SCREENS,
        "        .min_by_key(|index| index.abs_diff(recorded))\n",
        "        .min()\n",
    ),
    "whitespace-not-collapsed": (
        SCREENS,
        "        .filter(|(_, line)| collapse(line).contains(needle))\n",
        "        .filter(|(_, line)| line.contains(needle))\n",
    ),
    "blank-lines-not-skipped": (
        SCREENS,
        "    let first_line = prompt.lines().find(|line| !line.trim().is_empty())?;\n",
        "    let first_line = prompt.lines().next()?;\n",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
