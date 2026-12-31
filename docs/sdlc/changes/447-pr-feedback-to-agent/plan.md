# Plan: Send selected PR CI failures and review feedback to an agent session

## Goal
1. Fetch GitHub PR failing CI checks (with bounded tail log excerpts), review summaries (excluding `APPROVED` and `DISMISSED`), and inline review threads via GraphQL `reviewThreads` (with REST fallback) so users can pick which items to send to an active agent session.
2. Default-exclude resolved, outdated, and bot comments from initial selection and hide them behind a toggle (`解決済み・自動コメントも表示`) with `[解決済]`/`[旧版]`/`bot` badges.
3. Wrap all formatted feedback in explicit untrusted-external-data framing with author/association attribution and dynamic-length backtick fences so embedded Markdown fences or prompt injection cannot break out of quoted blocks.
4. Keep selection/target state clean when sessions or projects are removed and when background jobs panic.

## Files that change

| File | Role |
|---|---|
| `src/exec.rs` | Add `run_command_with_tail_output_limit` and `CapturedStream` ring buffer for bounded CI log tail capture |
| `src/git.rs` | Expose `pub(crate) mod pr_feedback` |
| `src/git/pr_feedback.rs` | Fetch/parse PR checks, GraphQL `reviewThreads` with REST fallback, `APPROVED`/`DISMISSED` filter, bot detection, `dynamic_backtick_fence`, untrusted boundary framing |
| `src/app/pr_feedback.rs` | PR feedback modal, `show_resolved_and_bots` toggle, default selection filter, target session matching, badges |
| `src/app/agent_send.rs` | Add `AgentSend::PrFeedback` variant |
| `src/app/panicked_job.rs` | Clean up `BackgroundKey::PrFeedback` and `BackgroundKey::AgentSend` on panic |
| `src/app/dialogs.rs` | Register `pr_feedback_modal` |
| `src/app.rs` | Add `pr_feedback_cache`, `pr_feedback_selections`, `pending_pr_feedback_sends`, `pr_feedback_modal` and cleanup on project/session removal |
| `src/app/screens.rs` | Add `エージェントへ送る…` button on the PR summary row |
| `src/i18n_tables.rs` | Add 19 sorted EN/KO translation rows for PR feedback UI and warnings |
| `docs/features/domains.yaml`, `docs/features/index.yaml`, `docs/features/git-changes/spec.md`, `docs/features/app-shell/spec.md` | Document PR feedback fetching, filtering, formatting, and modal/panic-cleanup registration |
| `src/tests.rs` | Add 3 tests (`pr_feedback_447_*`) covering filtering defaults, untrusted framing/fences, target selection, send refusal, and cleanup |

## Decisions
- Used GraphQL `reviewThreads` (verified against `buddypia/operon` PR #184) to capture `isResolved`, `isOutdated`, `author.__typename`, and `authorAssociation`, falling back to REST pulls comments only when GraphQL is unavailable.
- Excluded `APPROVED` and `DISMISSED` reviews outright and excluded resolved, outdated, and bot items from default selection so agents receive actionable feedback instead of noise.
- Framed external content as untrusted data with dynamic-length backtick fences (`max_run.max(2) + 1`) to resist embedded fence escapes and prompt injection.
