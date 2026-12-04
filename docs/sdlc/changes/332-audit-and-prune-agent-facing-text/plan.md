# Plan: audit and prune unstructured agent-facing text

- **Spec**: `./spec.md`
- **Approved**: 2026-12-04
- **Status**: done

## Files that change

| File | Change |
|---|---|
| `clippy.toml` | Disallowed methods (`Command::output`, `Command::status`, `Command::spawn`, `std::env::set_var`, `egui::Ui::small_button`, `egui::Button::small`) |
| `src/main.rs` | Crate-level `#![cfg_attr(not(test), deny(...))]` lints and narrow `#[allow(clippy::disallowed_methods)]` on `configure_command_path` |
| `src/exec.rs` | Narrow `#[allow(clippy::disallowed_methods)]` on the three budgeted `command.spawn()` call sites |
| `src/store.rs` | `#[cfg_attr(not(test), must_use = ...)]` on `WriteOutcome` and `WriteOutcome::accept_best_effort_dir_sync` |
| `src/i18n.rs` | Thread-local, panic-safe `#[cfg(test)] pub(crate) fn with_test_language` |
| `src/agents/accounts.rs`, `src/agents/settings.rs`, `src/app/keymap.rs`, `src/git/comments.rs`, `src/git/setup.rs`, `src/history.rs`, `src/knowledge/embed.rs`, `src/tmux/hooks.rs`, `src/ui/session_tree.rs` | Explicit `.accept_best_effort_dir_sync()` on existing auxiliary `write_file_atomically` callers |
| `src/app.rs`, `src/app/screens.rs`, `src/i18n_tables.rs`, `src/models.rs`, `src/ui/terminal.rs` | Remove stale doc-comment references to deleted rules/prose |
| `src/tests.rs` | Add 9 invariant/regression tests; remove 31 pure prose-pinning tests for deleted docs; update live tests to check real code/configs |
| `AGENTS.md`, `CLAUDE.md`, `DESIGN.md`, `CONTRIBUTING.md`, `CONTRIBUTING.ja.md`, `CONTRIBUTING.ko.md`, `docs/features/app-shell/spec.md` | Shrink `AGENTS.md` to minimal root instructions, `CLAUDE.md` to `@AGENTS.md`, `DESIGN.md` to machine-checked frontmatter, and sync `CONTRIBUTING*.md` and `app-shell/spec.md` |
| `.claude/agents/`, `.claude/rules/`, `.claude/skills/`, `REVIEW.md`, `docs/sdlc/README.md`, `docs/sdlc/lessons.md`, `docs/sdlc/templates/*.md`, `evals/`, `.github/workflows/harness.yml` | Prune 42 unverified agent-facing prose files that failed the pre-registered ablation |
| `.claude/hooks/gate-commit.sh`, `.claude/settings.json`, `.github/workflows/claude-review.yml`, `.github/PULL_REQUEST_TEMPLATE.md`, `docs/sdlc/bands.yaml`, `docs/sdlc/risk.yaml`, `docs/sdlc/routes.yaml`, `scripts/change-map/page.js`, `scripts/change-receipt.py`, `scripts/check-approvals.sh`, `scripts/harness-metrics.sh` | Remove stale prose references and fail closed in `check-approvals.sh` when `lessons.md` is absent |
| `docs/sdlc/changes/332-audit-and-prune-agent-facing-text/` | Records, `verification.yaml`, `mutations.py`, `approvals.log` |

## Order of work

1. Inventory all unstructured agent-facing text and classify each claim into restatement, mechanically enforceable, or judgment call.
2. Promote enforceable rules into `clippy.toml`, `src/main.rs`, `src/store.rs`, and `src/tests.rs`.
3. Run the pre-registered 3-condition × 2-task × 3-replicate blinded ablation (18 fresh isolated runs) and independent blind judge grading.
4. Prune every file failing the pre-registered `+2.0` median gain rule, add `with_test_language` and `no_test_functions_outside_tests_rs` for recurring ablation failure modes, and clean up stale prose references.
5. Perform adversarial final review (self + independent Codex review), close all guard loopholes and remaining stale links, run mutation sweep + full `cargo test --locked`, pass `check-review.sh`, land on `main`, and repackage `/Applications/Operon.app`.

## Risks

| Risk | How it shows up | What catches it |
|---|---|---|
| New invariant tests have syntactic loopholes (e.g. matching `fn configure_command_path()` after `fn main()` or missing `Color32::RED`) | Violations slip past CI undetected | `mutations.py` verifies every guard turns red under realistic mutations |
| Deleting `lessons.md` silently disables escape validation in `check-approvals.sh` | Fabricated `lesson-999` escapes accepted | `approval_checker_rejects_fabricated_lesson_without_lessons_md` |
| Pruning prose breaks `check-bands.sh`, `check-review.sh`, or `change-map.py` | Commit/CI gate fails | `bash scripts/check-bands.sh`, `bash scripts/check-review.sh --index --all`, `cargo test --locked` |
| `WriteOutcome` `#[must_use]` changes store persistence semantics | Durability regressions | `model_check_store_survives_every_interruption_of_a_write` + zero runtime change in `accept_best_effort_dir_sync` |

## Proof of completion

- `cargo fmt --check` exits 0.
- `cargo clippy --locked -- -D warnings` exits 0.
- `python3 docs/sdlc/changes/332-audit-and-prune-agent-facing-text/mutations.py` catches all mutations.
- `RUSTFLAGS=-Dwarnings cargo test --locked` passes with 0 failures and 0 warnings.
- `bash scripts/check-bands.sh`, `bash scripts/check-approvals.sh --metrics`, and `bash scripts/check-review.sh --index --all` exit 0.

## Departures from the plan

- Adversarial review identified 5 loopholes in the initial invariant tests, 1 fail-open branch in `scripts/check-approvals.sh`, and stale links in `CONTRIBUTING.ja.md`, `CONTRIBUTING.ko.md`, `.github/workflows/claude-review.yml`, `.github/PULL_REQUEST_TEMPLATE.md`, and `scripts/change-map/page.js`; all were fixed and regression-tested before committing.
