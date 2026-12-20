"""Change 375's mutation sweep: each mutation undoes one of the safer defaults
and must turn its test red. None needs tmux.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
TESTS = [
    "safer_defaults_",
    "model_check_375_",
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
STORE = ROOT / "src/store.rs"
PROJECTS = ROOT / "src/app/launch_projects.rs"
RELAUNCH = ROOT / "src/app/relaunch.rs"
HOOKS = ROOT / "src/tmux/hooks.rs"
REMOTE = ROOT / "src/remote/config.rs"
MASK = ROOT / "src/remote/agent_view.rs"
PORTS = ROOT / "src/git/ports.rs"
HISTORY = ROOT / "src/history.rs"
MUTATIONS = {
    "fresh-store-trusts-folders": (
        STORE,
        "pub(crate) fn default_auto_approve_workspace_prompts() -> bool {\n    false\n}",
        "pub(crate) fn default_auto_approve_workspace_prompts() -> bool {\n    true\n}",
    ),
    "phone-project-left-unmarked": (
        PROJECTS,
        "            self.store.remote_added_projects.push(project_id);\n",
        "",
    ),
    "marked-projects-not-read": (
        RELAUNCH,
        "        .filter(|project| store.remote_added_projects.contains(&project.id))\n",
        "        .filter(|_| false)\n",
    ),
    "launch-never-matches-a-marked-folder": (
        RELAUNCH,
        "        .any(|root| normalize(root) == project_path)\n",
        "        .any(|_| false)\n",
    ),
    "endpoint-kept-when-refused": (
        HOOKS,
        "  [ \"$ep_ok\" = 1 ] || unset {HOOK_ENDPOINT_ENV}\n",
        "",
    ),
    "hook-directory-mode-unchecked": (
        HOOKS,
        "    elif [ -z \"$(command -p find \"$ep_dir\" -prune -perm 700 -print 2>/dev/null)\" ]; then\n      ep_ok=0\n",
        "",
    ),
    "nested-directory-taken-for-a-sibling": (
        HOOKS,
        "      ''|.|..|*\"/\"*) ;;\n",
        "",
    ),
    "phone-starts-with-chat-and-approve": (
        REMOTE,
        "    #[default]\n    ReadOnly,\n    ChatAndApprove,\n",
        "    ReadOnly,\n    #[default]\n    ChatAndApprove,\n",
    ),
    "stripe-test-key-shown-remotely": (
        MASK,
        "        (\"sk_test_\", 16),\n",
        "",
    ),
    "url-password-shown-remotely": (
        MASK,
        "    let after_url = redact_url_passwords(&after_env);\n",
        "    let after_url = after_env.clone();\n",
    ),
    "stripe-test-key-shown-in-ports": (
        PORTS,
        "    \"sk_test_\",\n",
        "    \"sk_test_unused\",\n",
    ),
    "handoff-turns-sent-unmasked": (
        HISTORY,
        "        .map(|(role, text)| (*role, redact_remote_secrets(text)))\n",
        "        .map(|(role, text)| (*role, text.clone()))\n",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
