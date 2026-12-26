# Plan: No tracked file names a private repository

## Goal
1. Someone who reads this public repository finds no name of a private repository in it. Change 400 replaced those it knew of. Compared with the list of private repositories and of the checkouts on the owner's Mac, 21 mentions were left.

## Files that change

| File | Role |
|---|---|
| `src/tests.rs` | The project of the palette's tests and the MCP servers of two captured Codex screens have neutral names. |
| `.cli/lib/apply-patch-paths.mjs` | One comment says "another repository". No code changes. |
| `docs/sdlc/changes/130-recurring-friction/report.md` | The same, in prose. |
| `docs/sdlc/changes/135-guard-judges-other-repos/state.yaml` | The same. |
| `docs/sdlc/changes/139-sessions-hard-to-find-and-answer/screen.md` | Neutral names of the same width in the drawing. |
| `docs/sdlc/changes/176-antigravity-throws-away-what-a-guard-says/state.yaml` | The same, in prose. |
| `docs/sdlc/changes/301-status-hook-blocks-every-tool-call/state.yaml` | The same. |
| `docs/sdlc/changes/304-branch-push-refused-from-main-and-worktree/approvals.log` | Where an approval was relayed from. The owner's words, their translation and the digest stay. |

## Decisions
- `scripts/check-public.py` needs no change. It already refuses the words of `git config operon.privateWord` in any case; the owner's clone had none registered, and gets them once this has landed. No list goes into the repository: it would be the leak.
- Git's history keeps the names. Rewriting it would break every clone and every digest in these records.
- `.cli` is on the surface gate-configuration, so this comment asks for the evidence of a guard. The sweep breaks the palette, the one place where a renamed word decides what a test sees; the names in the Codex screens stand in a line no assertion reads.
