#!/usr/bin/env python3
"""Mutation sweep for change 453 (performance and security overhaul)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TESTS = [
    "sec_453_store_and_managed_plan_dir_private_permissions",
    "sec_453_external_url_markdown_and_webview_scheme_allowlists",
    "sec_453_remote_file_containment_nofollow_and_sensitive_extensions",
    "sec_453_remote_project_path_blocks_case_folded_and_sensitive_dirs",
    "sec_453_account_resolution_fail_closed_and_tmux_secret_stdin",
    "sec_453_git_ref_injection_and_prompt_template_containment",
    "perf_453_codex_discovery_early_exits_on_mismatched_cwd",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "store-temp-mode-0644": (
        ROOT / "src/store.rs",
        "options.mode(0o600);",
        "options.mode(0o644);",
        "sec_453_store_and_managed_plan_dir_private_permissions",
    ),
    "store-parent-dir-not-private": (
        ROOT / "src/store.rs",
        "        create_private_directory(parent)?;",
        "        fs::create_dir_all(parent)?;",
        "sec_453_store_and_managed_plan_dir_private_permissions",
    ),
    "external-url-allows-any-scheme": (
        ROOT / "src/sys.rs",
        'lower.starts_with("http://") || lower.starts_with("https://")',
        "true",
        "sec_453_external_url_markdown_and_webview_scheme_allowlists",
    ),
    "webview-local-preview-allows-http": (
        ROOT / "src/sys.rs",
        "if local_preview && next_is_http {\n        return false;\n    }",
        "if false {\n        return false;\n    }",
        "sec_453_external_url_markdown_and_webview_scheme_allowlists",
    ),
    "remote-file-drops-o-nofollow": (
        ROOT / "src/remote/bridge.rs",
        "libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK",
        "libc::O_CLOEXEC | libc::O_NONBLOCK",
        "sec_453_remote_file_containment_nofollow_and_sensitive_extensions",
    ),
    "remote-project-drops-case-folding": (
        ROOT / "src/remote/ui.rs",
        "let mut s = path.to_string_lossy().to_ascii_lowercase();",
        "let mut s = path.to_string_lossy().into_owned();",
        "sec_453_remote_project_path_blocks_case_folded_and_sensitive_dirs",
    ),
    "tmux-env-allows-control-chars": (
        ROOT / "src/tmux.rs",
        "if value.contains('\\n') || value.contains('\\r') || value.contains('\\0') {",
        "if false {",
        "sec_453_account_resolution_fail_closed_and_tmux_secret_stdin",
    ),
    "prompt-template-bypasses-containment": (
        ROOT / "src/git.rs",
        "                    let Ok(resolved) = resolve_project_file(project, &rel) else {\n                        continue;\n                    };",
        "                    let _ = rel;\n                    let resolved = path.clone();",
        "sec_453_git_ref_injection_and_prompt_template_containment",
    ),
    "codex-discovery-disables-early-exit": (
        ROOT / "src/cli.rs",
        "if !matches_cwd(found_cwd) {",
        "if false {",
        "perf_453_codex_discovery_early_exits_on_mismatched_cwd",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
