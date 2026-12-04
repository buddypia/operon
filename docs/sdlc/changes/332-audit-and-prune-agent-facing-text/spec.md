# Spec: replace agent-facing prose with executable checks and prune unverified text

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. Crate-level lints (`src/main.rs`) and `clippy.toml` reject `unwrap_used`, `panic`, `todo`, `unimplemented`, `dbg_macro`, `undocumented_unsafe_blocks`, and disallowed methods (`Command::output`, `Command::status`, `Command::spawn`, `std::env::set_var`, `egui::Ui::small_button`, `egui::Button::small`) in non-test builds, with narrowly scoped `#[allow(clippy::disallowed_methods)]` only on the three budgeted spawn sites in `src/exec.rs` and `configure_command_path` in `src/main.rs`. Pinned by `every_subprocess_uses_the_budgeted_wrappers`, `main_configures_command_path_before_starting_threads`, and `cargo clippy --locked -- -D warnings`.
2. `WriteOutcome` in `src/store.rs` carries `#[cfg_attr(not(test), must_use = ...)]` so callers cannot silently discard `CommittedButNotSynced`; existing auxiliary `Result<()>` callers explicitly opt in via `WriteOutcome::accept_best_effort_dir_sync(self)`. Pinned by `write_outcome_is_must_use` and `model_check_store_survives_every_interruption_of_a_write`.
3. Frame-rate drawing modules (`src/ui/` and frame-rate `src/app/` modules) never spawn subprocesses or perform direct filesystem I/O (with `fs::File::open` permitted only in `src/ui/session_tree.rs` startup/save loaders), and drawing code uses `Palette` roles rather than `Color32::from_*` or named `Color32::*` literals (except `Color32::TRANSPARENT`, `src/ui/terminal.rs`, and `src/ui/syntax.rs`). Pinned by `draw_path_modules_never_spawn_processes_or_touch_filesystem` and `drawing_code_uses_palette_roles_instead_of_color_literals`.
4. Production SQLite queries across all of `src/` are never constructed with `format!`, whether inline at a rusqlite call or in an intermediate binding. Pinned by `sqlite_queries_are_never_built_with_format`.
5. `fn main()` calls `configure_command_path()` inside its own body before `eframe::run_native` or any `thread::spawn`/`scope`/`Builder`, and `std::env::set_var` appears exactly once in production code (`src/main.rs`). Pinned by `main_configures_command_path_before_starting_threads`.
6. Recurring ablation failure modes are eliminated in code: all `#[test]` functions reside solely in `src/tests.rs` (`no_test_functions_outside_tests_rs`), and `crate::i18n::with_test_language` provides thread-local, panic-safe language overrides so parallel tests never race on `ACTIVE_LANGUAGE` (`with_test_language_isolates_parallel_threads_and_restores_on_panic`).
7. Unstructured prose that failed the pre-registered blinded ablation (`C` median 9.29 > `A` median 9.16 > `B` median 9.04; `A - B = +0.12 < +2.00`, `B - C = -0.25 < +2.00`) is removed (`.claude/rules/`, `.claude/skills/`, `.claude/agents/`, `REVIEW.md`, `docs/sdlc/README.md`, `docs/sdlc/lessons.md`, `docs/sdlc/templates/*.md`, `evals/`, `.github/workflows/harness.yml`, and the prose body of `DESIGN.md`), leaving minimal `AGENTS.md`, single-line `CLAUDE.md` (`@AGENTS.md`), and machine-checked YAML frontmatter in `DESIGN.md`.
8. When `docs/sdlc/lessons.md` is absent, `scripts/check-approvals.sh` still fails closed on escapes citing unknown `lesson-NNN` identifiers while preserving historical `lesson-104` and real change directories. Pinned by `approval_checker_rejects_fabricated_lesson_without_lessons_md` and `the_approval_checker_refuses_an_escape_it_cannot_trace`.

## Behaviour

- Zero changes to runtime application UI, store format, or CLI behaviour.
- `cargo clippy --locked -- -D warnings` enforces the newly promoted lints on every build and commit.
- `scripts/check-bands.sh` passes with `always_loaded_bytes` reduced from 7,972 B to 460 B (-94.2%) and `steering_bytes` reduced from 280,644 B to 13,119 B (-95.3%).
- `scripts/change-map/page.js`, `CONTRIBUTING*.md`, `.github/workflows/claude-review.yml`, and `.github/PULL_REQUEST_TEMPLATE.md` contain no broken links to deleted prose files.

## Design

Placement verdict: **EXTEND** existing enforcement (`src/main.rs`, `src/store.rs`, `src/i18n.rs`, `src/tests.rs`, `scripts/check-approvals.sh`) and add `clippy.toml`. Route `refactor`.
