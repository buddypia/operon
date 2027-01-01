# Plan: Block Antigravity CLI edit_file and write_file on main

## Goal
1. Add `edit_file` and `write_file` to the file-edit `PreToolUse` matcher in `.claude/hooks.json` so Antigravity CLI (`agy` 1.6.4+) file edits invoke `worktree-policy-guard` and `worktree-session-owner-guard`.
2. Add Antigravity 1.6.4+ tool names (`write_file`, `edit_file`, `read_file`) and argument field candidates (`Path`, `Content`, `Replacement`, `Target`, and `Edits` chunks fallback) in `.cli/lib/cli-adapter-utils.mjs` so normalized payloads expose `file_path`, `content`, `new_string`, and `old_string` to downstream guards.
3. Add an end-to-end regression test (`antigravity_460_edit_and_write_file_are_matched_and_blocked_on_main`) verifying `.claude/hooks.json` matcher parity, adapter normalization, and `_cli-dispatch.mjs` → `worktree-policy-guard.mjs` enforcement on `main` vs linked worktrees.

## Root-Cause Analysis
Antigravity CLI (`agy` 1.6.4+) emits `edit_file` (`{Path, Target, Replacement}` or `{Path, Edits: [{Target, Replacement}]}`), `write_file` (`{Path, Content}`), and `read_file` (`{Path}`), which bypassed Operon's `PreToolUse` edit guards through three gaps:
1. **Missing hook matchers**: `.claude/hooks.json` line 6 only matched `replace_file_content|write_to_file|multi_replace_file_content`, so `edit_file` and `write_file` never dispatched `worktree-policy-guard` or `worktree-session-owner-guard`.
2. **Incomplete tool-name maps**: `.cli/lib/cli-adapter-utils.mjs` `ANTIGRAVITY_TOOL_MAP` lacked `edit_file: 'Edit'` and `read_file: 'Read'`, and `CLAUDE_TO_CLI_MATCHERS` omitted `edit_file`, `write_file`, and `read_file`.
3. **Missing argument field candidates**: `ANTIGRAVITY_PATH_FIELD_CANDIDATES` lacked `'Path'`, `ANTIGRAVITY_CONTENT_FIELD_CANDIDATES` lacked `'Content'` and `'Replacement'`, `ANTIGRAVITY_OLD_CONTENT_FIELD_CANDIDATES` lacked `'Target'`, and `probeAntigravityChunks` only inspected `ReplacementChunks` without falling back to `Edits`.

## Files that change

| File | Role |
|---|---|
| `.claude/hooks.json` | Add `edit_file` and `write_file` to the `PreToolUse` file-edit matcher |
| `.cli/lib/cli-adapter-utils.mjs` | Register Antigravity 1.6.4+ tool names (`write_file`, `edit_file`, `read_file`), `CLAUDE_TO_CLI_MATCHERS` tokens, field candidates (`Path`, `Content`, `Replacement`, `Target`), and `Edits` chunk fallback |
| `src/tests.rs` | Add `antigravity_460_edit_and_write_file_are_matched_and_blocked_on_main` covering matcher tokens, adapter normalization, and end-to-end `_cli-dispatch.mjs` enforcement |

## Decisions
- Port only the Antigravity 1.6.4+ tool and field mappings from `naru/.cli/lib/cli-adapter-utils.mjs`; keep existing IDE tool names (`replace_file_content`, `write_to_file`, `multi_replace_file_content`, `view_file`) for backwards compatibility, and omit unrelated Grok/OpenCode changes.
- Verify through `_cli-dispatch.mjs` → `worktree-policy-guard.mjs` so the regression test exercises the exact dispatch path declared in `.claude/hooks.json`.

## What gets looser
- Nothing gets looser. This change strictly closes a bypass by routing Antigravity CLI `edit_file` and `write_file` calls through the existing `PreToolUse` worktree guards.

## Proof of completion
- `cargo fmt --check` and `cargo clippy --locked -- -D warnings` pass.
- `cargo test --locked antigravity_460_edit_and_write_file_are_matched_and_blocked_on_main` passes.
- Existing Antigravity and guard tests pass: `antigravity_hears_a_guard_only_in_the_shapes_it_reads`, `a_refused_run_command_reaches_antigravity_with_its_reason`, `every_antigravity_entry_runs_the_trunk_copy_of_its_guard`, and `every_hook_an_agent_cli_runs_is_gate_configuration`.
- `python3 docs/sdlc/changes/460-antigravity-edit-guard/mutations.py` kills all 4 mutants (removing `|edit_file`, removing `|write_file`, removing `edit_file: 'Edit',`, and removing `'Path',`).
