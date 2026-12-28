#!/usr/bin/env python3
"""Mutation sweep for change 416: crash recovery across plain terminals and worktree moves."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TESTS = [
    "crash_416_worktree_sync_preserves_native_session_cwd_and_resumes_from_original_dir",
    "crash_416_plain_terminal_cd_tracking_and_home_boundary",
    "crash_416_process_args_parsers_and_same_provider_relaunch",
    "crash_416_claude_registry_tmux_priority_and_hook_cwd_semantics",
    "crash_416_manual_cli_recovery_across_claude_codex_antigravity_and_opencode",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "worktree-sync-drops-native-session-cwd": (
        ROOT / "src/app/meter_view.rs",
        "session.native_session_cwd = session.worktree_path.clone();",
        "session.native_session_cwd = None;",
        "crash_416_worktree_sync_preserves_native_session_cwd_and_resumes_from_original_dir",
    ),
    "resume-launch-ignores-native-session-cwd": (
        ROOT / "src/tmux.rs",
        "if is_native_resume_command(&session.agent_command) {",
        "if false {",
        "crash_416_worktree_sync_preserves_native_session_cwd_and_resumes_from_original_dir",
    ),
    "allowed-path-prefix-matches-home": (
        ROOT / "src/git.rs",
        "if home_directory().is_some_and(|home| normalize(&home) == normalized_project) {",
        "if false {",
        "crash_416_plain_terminal_cd_tracking_and_home_boundary",
    ),
    "process-args-accepts-leading-dash-flag": (
        ROOT / "src/agents.rs",
        "(!value.starts_with('-') && is_safe_cli_session_id(value)).then(|| value.to_owned())",
        "is_safe_cli_session_id(value).then(|| value.to_owned())",
        "crash_416_process_args_parsers_and_same_provider_relaunch",
    ),
    "claude-registry-ignores-tmux-priority": (
        ROOT / "src/cli.rs",
        "if let Some(tmux_name) = tmux_name.filter(|name| !name.is_empty()) {",
        "if let Some(tmux_name) = Option::<&str>::None {",
        "crash_416_claude_registry_tmux_priority_and_hook_cwd_semantics",
    ),
    "opencode-recovery-skips-ms-normalization": (
        ROOT / "src/cli.rs",
        "if secs > 100_000_000_000 {",
        "if false {",
        "crash_416_manual_cli_recovery_across_claude_codex_antigravity_and_opencode",
    ),
    "opencode-recovery-allows-ambiguous-ties": (
        ROOT / "src/cli.rs",
        "        [(first_distance, session), (second_distance, _), ..]\n            if first_distance < second_distance =>\n        {\n            Ok(Some(session.clone()))\n        }\n        _ => Err(tr(\n            \"この管理セッションに一致する OpenCode 履歴が複数あります。",
        "        [(first_distance, session), (second_distance, _), ..]\n            if first_distance <= second_distance =>\n        {\n            Ok(Some(session.clone()))\n        }\n        _ => Err(tr(\n            \"この管理セッションに一致する OpenCode 履歴が複数あります。",
        "crash_416_manual_cli_recovery_across_claude_codex_antigravity_and_opencode",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
