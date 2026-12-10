# Spec: unhobble Operon's agent harness and repo automation

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. One-shot read-only CLI helpers in `src/agents.rs` calibrate explicit reasoning effort and ephemerality: `commit_message_command` and `knowledge_judge_command` pass `low` effort, `ai_diff_review_command` passes `medium` effort (and is used by `OperonApp::request_ai_diff_review`), Claude invocations pass `--no-session-persistence`, Codex invocations pass `--ephemeral`, and `AI_REVIEW_TIMEOUT_SECONDS` is sized to 120s. Pinned by `unhobble_345_one_shot_commands_calibrate_effort_and_ephemerality`.
2. `ai_diff_review_prompt` and `build_fix_commit_failure_prompt` in `src/git.rs` state goals, completion criteria, and the actual `AI_REVIEW_TIMEOUT_SECONDS` budget without forced multi-section boilerplate scaffolds, clean-section verification rituals, or booster words. Pinned by `unhobble_345_prompts_surface_budget_and_avoid_ritual_scaffolds`.
3. `AgentEntry` records optional `working_since` (Unix epoch seconds kept in lockstep by `track_working`) and `context_percent` (from `SessionMeter::context_percent()`), and `Operon agents list --json` exposes computed `working_seconds` and `context_percent` without causing periodic snapshot rewrites or breaking legacy snapshot deserialization. Pinned by `unhobble_345_agents_list_json_surfaces_working_seconds_and_context_percent`.
4. `scripts/report-harness-issue.sh` appends validated JSONL anomaly records to `$HARNESS_ISSUE_LOG`, and `scripts/run-evals.sh` exports `EVAL_TIMEOUT_SECONDS` and `HARNESS_ISSUE_LOG`, surfaces the hard time budget via `--append-system-prompt`, and reports logged issue counts in the eval summary. Pinned by `unhobble_345_report_harness_issue_and_eval_runner_budget`.
5. `.github/workflows/claude-review.yml` calibrates `--effort` (`high` on PR review, `medium` on `@claude` responses), surfaces the 40-turn hard budget in the review prompt, and instructs unattended anomaly reporting under `Environment / Harness Issues`. Pinned by `unhobble_345_claude_review_workflow_configures_effort_budget_and_anomaly_reporting`.
6. Live hooks, scripts, and configs carry no executable/runtime pointers to prose deleted in Change 332 (`.claude/skills/`, `docs/sdlc/README.md`, `docs/sdlc/lessons.md`, `approval.md`), and `.claude/config/pre-ship-review-panel-sections.json` adopts a compact Operon-native override (`override: true`, `line_budget: 50`) free of foreign-repo paths. Pinned by `unhobble_345_live_hooks_and_configs_have_no_stale_change_332_references`.

## Behaviour

- Commit message drafting and knowledge judging run read-only, ephemeral, at `low` effort across Claude, Codex, and Antigravity (`agy`).
- AI diff review runs read-only, ephemeral, at `medium` effort with a 120s hard ceiling and surfaces its time budget in the prompt.
- `Operon agents list --json` includes `"working_seconds"` (integer while `working`, `null` otherwise) and `"context_percent"` (`0..=100` when meter data exists, `null` otherwise).
- Unattended eval runs export `EVAL_TIMEOUT_SECONDS` and `HARNESS_ISSUE_LOG` and surface any recorded issues in `summary.txt`.
- Hook and script refusal messages point only to files that actually exist in the repository.

## Design

- Consolidate shared read-only helper CLI construction in `src/agents.rs::read_only_helper_command(agent, effort, prompt)` so `commit_message_command` (`low`) and `ai_diff_review_command` (`medium`) cannot drift.
- Store `working_since: Option<u64>` (constant for a turn) in `AgentSnapshot` rather than ticking elapsed seconds so `track_agent_snapshot`'s byte-equality guard avoids rewriting `agents-snapshot.json` every second; compute `working_seconds = now.saturating_sub(since)` inside `agents_list`.
- Keep `scripts/report-harness-issue.sh` bash-3.2 compatible with a `jq`-backed JSONL writer and an escaped fallback.

## Policy conformance

| Policy | Applies? | How satisfied |
|---|---|---|
| Local-first (no telemetry/cloud) | Yes | All CLI flags, meter reads, and JSONL issue logs stay strictly local. |
| Budgeted subprocesses (`src/exec.rs`) | Yes | No new subprocess spawns; existing budgeted wrappers unchanged. |
| Draw-path isolation | Yes | No filesystem or subprocess calls added on the UI draw path. |
| Backward-compatible local JSON | Yes | `AgentEntry` new fields use `#[serde(default, skip_serializing_if = "Option::is_none")]`. |
| High-risk `paused` surface (`gate-configuration`) | Yes | User explicitly directed applying `unhobbling-agent-harnesses.md` maximally; recorded in `approvals.log`. |

## Flagged concerns

- **CLI flag drift across Claude, Codex, and Antigravity**: Verified live against installed `claude --help`, `codex exec --help`, and `agy --help` on this machine before editing (`--effort`, `--no-session-persistence`, `--ephemeral`, `-c model_reasoning_effort=...`, `--sandbox --effort <level> --print`, `--append-system-prompt`).
- **Snapshot write amplification**: Storing raw `working_seconds` in `AgentSnapshot` would have rewritten `agents-snapshot.json` every second and broken `agents_309_snapshot_is_due_on_change_or_heartbeat_only`. Storing `working_since` (turn-start epoch) keeps the snapshot byte-identical during a turn while computing live elapsed seconds on read.

## Acceptance

- All 6 `unhobble_345_*` tests and existing `agents_309`, `eval_runner`, `judge_command`, `builds_a_read_only_draft`, `ai_diff_review`, and `builds_fix_commit` tests pass under `cargo test --locked`.
- `cargo fmt --check`, `cargo clippy --locked -- -D warnings`, `bash scripts/check-bands.sh`, `bash scripts/check-approvals.sh`, `bash scripts/check-readiness.sh`, `bash scripts/check-review.sh --index --all`, and `python3 docs/sdlc/changes/345-unhobble-agent-harnesses/mutations.py` all pass.

## Rejected alternatives

- Putting live `working_seconds` directly inside `AgentSnapshot`: rejected because it would force a disk rewrite every second and violate the snapshot stability invariant.
- Removing safety hard limits (`gate-commit.sh`, `gate-merge.sh`, `guard-bash.sh`, `run-bounded.sh`): rejected because `unhobbling-agent-harnesses.md` explicitly recommends keeping boundary-enforcing tools and safety hard limits while removing redundant rituals and stale prose.
