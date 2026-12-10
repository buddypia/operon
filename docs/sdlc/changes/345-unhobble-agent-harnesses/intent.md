# Intent: unhobble Operon's agent harness and repo automation

- **Status**: approved
- **Opened**: 2026-12-10

## Problem

The person asked: `/goal /Users/a13973/Downloads/unhobbling-agent-harnesses.md 최대한 적용해줘.`

Following Change 332's prose audit, both Operon's own agent-harness code (`src/`) and its repository automation still carried several anti-patterns identified in Lance Martin's "Unhobbling agent harnesses" (2026-12-08):

1. One-shot headless LLM calls (`commit_message_command`, `ai_diff_review_command`, `knowledge_judge_command`) did not calibrate reasoning `effort` per task depth, and `commit_message_command` lacked `--no-session-persistence` / `--ephemeral`, leaving transient helper sessions on disk.
2. `request_ai_diff_review` reused `commit_message_command` under an undersized 45-second timeout (`AI_REVIEW_TIMEOUT_SECONDS = 45`) and forced a rigid 4-section boilerplate scaffold ("explicitly say so under the relevant sections" even when clean) without surfacing the time budget.
3. `build_fix_commit_failure_prompt` prescribed a fixed 5-step process checklist and mandated reply structure instead of stating the goal, failure output, and completion criteria.
4. `Operon agents list --json` did not surface elapsed working time (`working_seconds`) or context fullness (`context_percent`), depriving coordinating agents of time and context-budget signals.
5. Unattended harnesses (`.github/workflows/claude-review.yml` and `scripts/run-evals.sh`) did not calibrate `--effort`, did not surface their hard turn/time limits to the agent, and lacked a dedicated anomaly-reporting channel (`scripts/report-harness-issue.sh`).
6. Live hooks, scripts, and configs still printed runtime pointers to prose files deleted in Change 332 (`.claude/skills/`, `docs/sdlc/README.md`, `docs/sdlc/lessons.md`, `approval.md`), and `.claude/config/pre-ship-review-panel-sections.json` carried an unadopted 16-section foreign-repo template.

## Who feels it, and when

- Operon users running one-shot commit drafts, AI diff reviews, and knowledge curation on always-on-thinking frontier models (higher latency, unnecessary token spend, 45s diff-review timeouts, and polluted CLI session histories).
- Coordinating agents using `Operon agents list --json` without elapsed working time or context-window utilization.
- Contributors and unattended CI/eval runs hitting dead pointers to removed prose docs or silent environment anomalies.

## Desired outcome

1. One-shot headless CLI helpers calibrate explicit `effort` (`low` for commit drafts and knowledge judging; `medium` for AI diff review), pass ephemeral/no-persistence flags where supported, and size `AI_REVIEW_TIMEOUT_SECONDS` to 120s.
2. Built-in prompts (`ai_diff_review_prompt`, `build_fix_commit_failure_prompt`) communicate goal, completion criteria, and actual time budget without forced boilerplate scaffolds, verification rituals, or booster words.
3. `Operon agents list --json` surfaces `working_seconds` (derived from a byte-stable `working_since` epoch timestamp) and `context_percent` (from `SessionMeter::context_percent()`).
4. Unattended harnesses (`.github/workflows/claude-review.yml`, `scripts/run-evals.sh`) calibrate `--effort`, surface turn/time budgets, and provide a structured anomaly-reporting tool (`scripts/report-harness-issue.sh`).
5. Live hooks, scripts, and `.claude/config/pre-ship-review-panel-sections.json` carry no stale Change 332 references or foreign-repo boilerplate.

## Constraints this change inherits

- macOS only; Rust `eframe`/`egui` 0.37 immediate-mode GUI.
- Local-first; zero new crates; zero new `unsafe` blocks; zero per-frame disk I/O.
- Backward-compatible `AgentSnapshot` JSON deserialization (`#[serde(default)]`).
- Every new invariant is pinned in `src/tests.rs` and verified by `mutations.py`.

## Systems likely affected

`src/agents.rs`, `src/config.rs`, `src/git.rs`, `src/app.rs`, `src/app/working_time.rs`, `src/app/agent_snapshot.rs`, `src/tmux/control.rs`, `src/tests.rs`, `.github/workflows/claude-review.yml`, `scripts/report-harness-issue.sh`, `scripts/run-evals.sh`, `scripts/check-approvals.sh`, `scripts/check-bands.sh`, `scripts/scan-notice.sh`, `.claude/hooks/guard-stage.sh`, `.claude/hooks/gate-stop.sh`, `.claude/hooks/guard-bash.sh`, `.claude/config/worktree-policy.json`, `.claude/config/pre-ship-review-panel-sections.json`, `.claude/scripts/create-pr/ops.mjs`.
