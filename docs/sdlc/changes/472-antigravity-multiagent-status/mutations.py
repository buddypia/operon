#!/usr/bin/env python3
"""Mutation sweep for change 472: keep Antigravity multi-agent sessions working."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

HOOKS = ROOT / "src/tmux/hooks.rs"
HOOK_OWNER = ROOT / "src/tmux/hook_owner.rs"
ACTIVITY = ROOT / "src/tmux/activity.rs"

SCREEN_TEST = "status_472_antigravity_active_subagents_and_swarms_read_as_working"
HOOK_TEST = "status_472_antigravity_subagent_and_swarm_hooks_keep_parent_working"
E2E_TEST = (
    "status_472_antigravity_child_hooks_never_mark_parent_needs_you_or_overwrite_identity"
)

TESTS = [SCREEN_TEST, HOOK_TEST, E2E_TEST]
CHECKS = [
    ["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]
]

MUTATIONS = {
    "antigravity-child-root-id-not-detected": (
        HOOKS,
        "    match (hook_root_conversation(payload), hook_conversation(payload)) {\n"
        "        (Some(root), Some(conversation)) => root != conversation,\n"
        "        _ => false,\n"
        "    }\n",
        "    false\n",
        HOOK_TEST,
    ),
    "antigravity-child-question-dropped": (
        HOOKS,
        '        CliProvider::Gemini => matches!(event.event.as_str(), "PreToolUse" | "PostToolUse"),\n',
        "        CliProvider::Gemini => false,\n",
        HOOK_TEST,
    ),
    "antigravity-child-root-routing-disabled": (
        HOOK_OWNER,
        "    let conversation = if child {\n"
        "        hook_root_conversation(&event.payload).or_else(|| hook_conversation(&event.payload))\n"
        "    } else {\n"
        "        hook_conversation(&event.payload)\n"
        "    };\n",
        "    let conversation = hook_conversation(&event.payload);\n",
        E2E_TEST,
    ),
    "antigravity-screen-ignores-active-agents": (
        ACTIVITY,
        "    Some(if hinted || running || agents {\n",
        "    Some(if hinted || running {\n",
        SCREEN_TEST,
    ),
    "antigravity-done-swarm-treated-as-working": (
        ACTIVITY,
        '    if lower.contains("✓ done") || lower.ends_with(" dismiss") {\n'
        "        return false;\n"
        "    }\n",
        "    let _ = lower;\n",
        SCREEN_TEST,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
