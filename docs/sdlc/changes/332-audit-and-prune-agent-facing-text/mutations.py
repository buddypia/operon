#!/usr/bin/env python3
"""The mutation sweep for change 332: every mechanical invariant promoted from
agent-facing prose into code/tests/scripts must turn red when violated.
Runner: scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

TESTS = [
    "draw_path_modules_never_spawn_processes_or_touch_filesystem",
    "drawing_code_uses_palette_roles_instead_of_color_literals",
    "every_subprocess_uses_the_budgeted_wrappers",
    "sqlite_queries_are_never_built_with_format",
    "main_configures_command_path_before_starting_threads",
    "write_outcome_is_must_use",
    "no_test_functions_outside_tests_rs",
    "with_test_language_isolates_parallel_threads_and_restores_on_panic",
    "approval_checker_rejects_fabricated_lesson_without_lessons_md",
]
CHECKS = [
    [
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "--",
        *TESTS,
    ]
]

WIDGETS = ROOT / "src/ui/widgets.rs"
TOAST = ROOT / "src/app/toast.rs"
STORE = ROOT / "src/store.rs"
HISTORY = ROOT / "src/history.rs"
MAIN = ROOT / "src/main.rs"
I18N = ROOT / "src/i18n.rs"
APPROVALS = ROOT / "scripts/check-approvals.sh"

MUTATIONS = {
    "draw-path module touches filesystem": (
        WIDGETS,
        "    ctx.all_styles_mut(|style| {",
        "    let _ = std::fs::metadata(\".\");\n    ctx.all_styles_mut(|style| {",
    ),
    "drawing module uses named Color32 literal instead of Palette": (
        TOAST,
        "        let show_warning = self.page.has_session_column() && self.durability_warning.is_some();",
        "        let _ = egui::Color32::RED;\n        let show_warning = self.page.has_session_column() && self.durability_warning.is_some();",
    ),
    "production module calls raw Command::status outside src/exec.rs": (
        STORE,
        "    pub(crate) fn accept_best_effort_dir_sync(self) {}",
        "    pub(crate) fn accept_best_effort_dir_sync(self) {\n        let _ = std::process::Command::new(\"true\").status();\n    }",
    ),
    "SQLite query assembled via format! binding": (
        HISTORY,
        "fn lock_handoff_archives() -> std::sync::MutexGuard<'static, ()> {",
        "fn lock_handoff_archives() -> std::sync::MutexGuard<'static, ()> {\n    let _sql = format!(\"SELECT {} FROM sessions\", 1);",
    ),
    "fn main() drops configure_command_path() call": (
        MAIN,
        "    let command_path_notice = configure_command_path();",
        "    let command_path_notice: Option<String> = None;",
    ),
    "WriteOutcome loses must_use attribute": (
        STORE,
        "    must_use = \"CommittedButNotSynced means the write committed on disk; handle both variants explicitly or call accept_best_effort_dir_sync() for auxiliary files\"",
        "    allow(dead_code)",
    ),
    "unit test added outside src/tests.rs": (
        I18N,
        "pub(crate) fn set_active_language(language: Language) {",
        "#[cfg(test)]\n#[test]\nfn stray_inline_test() {}\n\npub(crate) fn set_active_language(language: Language) {",
    ),
    "with_test_language mutates global ACTIVE_LANGUAGE instead of thread-local": (
        I18N,
        "    let previous = TEST_LANGUAGE_OVERRIDE.with(|cell| cell.replace(Some(language)));",
        "    set_active_language(language);\n    let previous = TEST_LANGUAGE_OVERRIDE.with(|cell| cell.replace(Some(language)));",
    ),
    "check-approvals.sh skips lesson validation when lessons.md is absent": (
        APPROVALS,
        "          if (index(lessons, \" \" substr(verdict, 8, 3) \" \") == 0)",
        "          if (0 && index(lessons, \" \" substr(verdict, 8, 3) \" \") == 0)",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
