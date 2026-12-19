#!/usr/bin/env python3
"""Change 369's mutation sweep: core invariants of opt-in hook settings,
CwdChanged/WorktreeCreate safety, StatusLine WrapExisting restoration, and
manual tab name protection are each guarded. Undoing any one must turn a test red.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 2700

TESTS = [
    "fresh_install_hook_settings_default_to_opt_in_while_legacy_file_stays_enabled",
    "hook_events_include_cwd_changed_for_claude_and_grok_and_never_worktree_create",
    "statusline_wrap_existing_preserves_user_output_forwards_telemetry_and_restores_on_remove",
    "branch_and_worktree_auto_rename_respects_manual_names_and_mainline_branches",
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

HOOKS = ROOT / "src/tmux/hooks.rs"
GIT = ROOT / "src/git.rs"

MUTATIONS = {
    "fresh-install-defaults-enabled": (
        HOOKS,
        "            enabled: false,\n            codex_trust_keys: Vec::new(),\n            setup_completed: false,",
        "            enabled: true,\n            codex_trust_keys: Vec::new(),\n            setup_completed: false,",
    ),
    "claude-registers-worktree-create": (
        HOOKS,
        '            ("PostCompact", false),\n            ("CwdChanged", false),',
        '            ("PostCompact", false),\n            ("WorktreeCreate", false),',
    ),
    "wrap-existing-drops-restore": (
        HOOKS,
        '            if let Some(original) = saved_original {\n                settings.insert("statusLine".to_owned(), original);',
        '            if let Some(_original) = saved_original {\n                settings.remove("statusLine");',
    ),
    "auto-rename-ignores-manual-name": (
        GIT,
        "pub(crate) fn session_eligible_for_auto_rename(session: &Session) -> bool {\n    session.auto_named",
        "pub(crate) fn session_eligible_for_auto_rename(session: &Session) -> bool {\n    true || session.auto_named",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
