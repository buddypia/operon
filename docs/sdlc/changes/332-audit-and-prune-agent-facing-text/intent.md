# Intent: audit and prune unstructured agent-facing text

- **Status**: approved
- **Opened**: 2026-12-04

## Problem

The person asked: "Audit all unstructured agent-facing text in this repo (AGENTS.md, skills, rules, architecture/spec markdown docs) and replace as much of it as possible with executable code, types, lints, and tests. Then prove empirically what text actually earns its context window." And after review, the person directed: 「批判的な思考に基づいて敵対的なレビューによる最終検証を行って問題や改善点を見つけたら直して進めて」.

At the start of this change, the repository carried 99 active agent-facing Markdown files (884 KB), including 7,972 bytes loaded unconditionally at every turn (`CLAUDE.md` + `AGENTS.md`), 280,644 bytes of skills/agents/review prose, 10,689 bytes of path-scoped rules, and 23,973 bytes of skill reference prose. Most rules either restated types/code already in `src/` or stated invariants that the compiler, Clippy, or tests can enforce directly without spending context window tokens.

## Who feels it, and when

Every coding session and contributor pays the context-window cost, maintenance drift, and conflicting-prose burden of keeping dozens of agent instruction files synchronized with Rust code and CI scripts.

## Desired outcome

1. Every mechanically enforceable rule from the audited prose is enforced directly by `clippy.toml`, crate-level lints in `src/main.rs`, `#[must_use]` on `WriteOutcome`, or invariant tests in `src/tests.rs`.
2. A pre-registered, blinded 3-condition ablation evaluation (A: full prose, B: domain-only prose, C: minimal root instructions only; 3 isolated replicates × 2 real tasks = 18 runs, graded blind by an independent judge plus automated probes) measures empirically whether any prose earns its context window.
3. Every agent-facing text file that fails the pre-registered prune rule (`median(larger) - median(smaller) >= +2.0` on a 0–10 rubric) is deleted, leaving a minimal `AGENTS.md` (with `CLAUDE.md` as `@AGENTS.md`) and machine-checked configs only.
4. Any recurring failure mode observed during the ablation is fixed in code/tests (`with_test_language` in `src/i18n.rs`, `no_test_functions_outside_tests_rs` in `src/tests.rs`), never by adding new prose.

## Constraints this change inherits

- macOS only; Rust `eframe`/`egui` 0.37 immediate-mode GUI.
- Zero user-visible app behaviour changes (pure refactor of enforcement, tests, and agent-facing text).
- Local-first; no new dependencies; no new `unsafe` blocks (`unsafe_blocks` remains 4).
- `docs/sdlc/routes.yaml` keeps its five positional columns for `refs/heads/main:scripts/check-review.sh`.

## Systems likely affected

`clippy.toml`, `src/main.rs`, `src/exec.rs`, `src/store.rs`, `src/i18n.rs`, `src/tests.rs`, auxiliary `write_file_atomically` callers (`src/agents/`, `src/app/`, `src/git/`, `src/history.rs`, `src/knowledge/embed.rs`, `src/tmux/hooks.rs`, `src/ui/session_tree.rs`), `AGENTS.md`, `CLAUDE.md`, `DESIGN.md`, `CONTRIBUTING*.md`, `.claude/`, `.github/`, `docs/sdlc/`, `scripts/`.

## Open questions

None: the user explicitly requested the full audit, mechanical enforcement, blinded ablation, pruning, and adversarial final review before landing.

## Not in scope

- Changing any user-facing application feature or UI layout.
- Rewriting historical `docs/sdlc/changes/` records.
