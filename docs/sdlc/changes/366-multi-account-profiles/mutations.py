#!/usr/bin/env python3
"""Change 366's mutation sweep: each core invariant of multi-CLI Plan/API
accounts and project/group locked bindings is guarded. Undoing any one of them
must turn a test red.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 2700

TESTS = [
    "all_clis_support_plan_and_api_accounts",
    "project_and_group_account_bindings_resolve_and_enforce_lock",
    "managed_plan_profile_dir_and_login_command",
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

ACCOUNTS = ROOT / "src/agents/accounts.rs"

MUTATIONS = {
    "plan-account-forgets-api-key-unset": (
        ACCOUNTS,
        '    match account.agent.as_str() {\n        "claude" => vec![CLAUDE_API_KEY_ENV],',
        '    match account.agent.as_str() {\n        "claude" => Vec::new(),',
    ),
    "locked-binding-allows-wrong-account": (
        ACCOUNTS,
        "        if !binding.locked || binding.account == chosen {\n            return Ok(());\n        }",
        "        if !binding.locked || binding.account == chosen || true {\n            return Ok(());\n        }",
    ),
    "project-binding-loses-precedence": (
        ACCOUNTS,
        "        self.binding_for(AccountBindingScope::Project(project_id), agent)\n            .or_else(|| {",
        "        None.or_else(|| {",
    ),
    "opencode-drops-xdg-state": (
        ACCOUNTS,
        '            (\n                OPENCODE_STATE_ENV,\n                account.path.join("state").display().to_string(),\n            ),',
        '            (\n                OPENCODE_STATE_ENV,\n                String::new(),\n            ),',
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
