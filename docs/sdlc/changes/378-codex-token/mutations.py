"""Detect a marker added to new launches or a cleanup that stops after one."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

agents = ROOT / "src/agents.rs"
checks = [["cargo", "test", "--locked", "codex_launch_goal_never_appends_or_replays_tracking_tokens"]]
mutations = {
    "append-marker": (
        agents,
        "    goal.to_owned()\n}",
        '    format!("{goal} marker")\n}',
    ),
    "peel-only-once": (
        agents,
        "            goal = before;",
        "            goal = before;\n            break;",
    ),
}
mutation_sweep.main(1800, checks, mutations)
