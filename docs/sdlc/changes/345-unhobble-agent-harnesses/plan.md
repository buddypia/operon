# Plan: unhobble Operon's agent harness and repo automation

- **Spec**: `./spec.md`
- **Approved**: 2026-12-10
- **Status**: done

## Files that change

| File | Change |
|---|---|
| `src/agents.rs` | Add `read_only_helper_command` and `ai_diff_review_command` (`medium`); calibrate `commit_message_command` and `knowledge_judge_command` to `low` effort with ephemeral flags |
| `src/config.rs` | Raise `AI_REVIEW_TIMEOUT_SECONDS` from 45s to 120s |
| `src/git.rs` | Unhobble `ai_diff_review_prompt` (surface time budget, drop 4-section scaffold and clean-section ritual) and `build_fix_commit_failure_prompt` (goal + completion criteria) |
| `src/app.rs` | Route `request_ai_diff_review` through `ai_diff_review_command`; add `working_since_epoch` field |
| `src/app/working_time.rs` | Maintain `working_since_epoch` in lockstep with `working_since` |
| `src/app/agent_snapshot.rs` | Populate optional `working_since` and `context_percent` on `AgentEntry` |
| `src/tmux/control.rs` | Add optional `working_since` / `context_percent` to `AgentEntry` and emit `working_seconds` / `context_percent` in `agents list --json` |
| `.github/workflows/claude-review.yml` | Add `--effort high` / `--effort medium`, surface 40-turn budget, instruct unattended anomaly reporting |
| `scripts/report-harness-issue.sh` | New unattended anomaly-reporting helper writing JSONL to `$HARNESS_ISSUE_LOG` |
| `scripts/run-evals.sh` | Export `EVAL_TIMEOUT_SECONDS` and `HARNESS_ISSUE_LOG`, surface time budget via `--append-system-prompt`, summarize reported harness issues, drop stale `lessons.md` reference |
| `.claude/hooks/guard-stage.sh`, `.claude/hooks/gate-stop.sh`, `.claude/hooks/guard-bash.sh`, `.claude/config/worktree-policy.json`, `.claude/scripts/create-pr/ops.mjs`, `scripts/check-approvals.sh`, `scripts/check-bands.sh`, `scripts/scan-notice.sh` | Remove stale runtime references to prose deleted in Change 332 |
| `.claude/config/pre-ship-review-panel-sections.json` | Adopt compact Operon-native override (`override: true`, `line_budget: 50`) |
| `docs/features/agents-cli/spec.md`, `docs/features/git-changes/spec.md`, `docs/features/new-session/spec.md`, `docs/features/status-detection/spec.md` | Document new effort/ephemeral helper contracts, 120s AI review budget, `working_since_epoch`, and `agents list --json` resource fields |
| `src/tests.rs` | Update 3 existing tests and add 6 `unhobble_345_*` invariant/regression tests |
| `docs/sdlc/changes/345-unhobble-agent-harnesses/` | Records, `verification.yaml`, `mutations.py`, `approvals.log` |

## Order of work

1. Verify installed `claude`, `codex`, and `agy` CLI flags in the worktree.
2. Unhobble one-shot commands, timeouts, and prompts in `src/agents.rs`, `src/config.rs`, `src/git.rs`, and `src/app.rs`.
3. Expose elapsed working seconds and context-window fullness in `Operon agents list --json` via `working_since_epoch`, `AgentEntry`, and `SessionMeter::context_percent()`.
4. Unhobble `.github/workflows/claude-review.yml`, `scripts/run-evals.sh`, `scripts/report-harness-issue.sh`, `.claude/config/pre-ship-review-panel-sections.json`, and stale hook/script references.
5. Add regression/invariant tests in `src/tests.rs`, write `mutations.py` and change 345 records, and pass all gates.

## Proof of completion

- `cargo fmt --check` exits 0.
- `cargo clippy --locked -- -D warnings` exits 0.
- `cargo test --locked` passes (including all 6 `unhobble_345_*` tests and existing suites).
- `python3 docs/sdlc/changes/345-unhobble-agent-harnesses/mutations.py` catches all mutations.
- `bash scripts/check-bands.sh`, `bash scripts/check-readiness.sh docs/sdlc/changes/345-unhobble-agent-harnesses`, `bash scripts/check-approvals.sh docs/sdlc/changes/345-unhobble-agent-harnesses`, and `bash scripts/check-review.sh --index --all` exit 0.

## Departures from the plan

- None.
