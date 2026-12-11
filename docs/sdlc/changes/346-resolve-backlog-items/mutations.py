#!/usr/bin/env python3
"""The mutation sweep for change 346: every root-cause fix across backlog/gates,
product map, folder picker persistence & scan, live PATH reload, and hung CLI
detection must turn red when reverted.
Runner: scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

TESTS = [
    "every_change_from_346_records_remaining_work",
    "backlog_346_remaining_work_gate_blocks_done_without_record",
    "backlog_346_duplicate_open_titles_converge_on_list_and_claim",
    "backlog_346_concurrent_move_here_has_exactly_one_winner",
    "backlog_346_multi_commit_branch_digest_is_shown_and_accepted",
    "backlog_346_widget_catalog_renders_in_all_three_themes_and_map",
    "backlog_346_product_map_renders_hostile_strings_without_injecting_dom",
    "backlog_346_change_map_page_never_writes_to_checkout_root",
    "backlog_346_hung_cli_detection_and_safe_auto_restore",
    "backlog_346_recheck_tools_reloads_login_shell_path_without_restart",
    "model_check_backlog_346_folder_picker_view_survives_saves_downgrades_and_relaunches",
    "backlog_346_column_scan_opens_picker_and_imports_workspace",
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

BACKLOG = ROOT / "scripts/backlog.py"
CHECK_REVIEW = ROOT / "scripts/check-review.sh"
GATE_MERGE = ROOT / ".claude/hooks/gate-merge.sh"
STORE = ROOT / "src/store.rs"
FOLDER_PICKER = ROOT / "src/app/folder_picker.rs"
MAIN = ROOT / "src/main.rs"
RELAUNCH = ROOT / "src/app/relaunch.rs"

MUTATIONS = {
    "backlog.py move_here skips winner verification": (
        BACKLOG,
        '    if not contenders or contenders[0]["id"] != mine["id"]:',
        '    if False:',
    ),
    "backlog.py list drops duplicate convergence": (
        BACKLOG,
        "    items = dedupe_open_items(items)\n    reads = 0",
        "    reads = 0",
    ),
    "gate-merge.sh stops checking remaining on done changes >= 346": (
        GATE_MERGE,
        '      if [ -n "$change_number" ] && [ "$((10#$change_number))" -ge 346 ]; then',
        '      if false; then',
    ),
    "check-review.sh drops multi-commit branch_digest acceptance": (
        CHECK_REVIEW,
        '    && [ "$recorded_digest" != "$digest" ] && [ "$recorded_digest" != "$legacy_digest" ] && { [ -z "$branch_digest" ] || [ "$recorded_digest" != "$branch_digest" ]; }; then',
        '    && [ "$recorded_digest" != "$digest" ] && [ "$recorded_digest" != "$legacy_digest" ]; then',
    ),
    "store.rs drops lenient_folder_picker_view fallback": (
        STORE,
        "        .and_then(|v| serde_json::from_value::<FolderSortKey>(v.clone()).ok())\n                .unwrap_or_default();",
        "        .and_then(|v| serde_json::from_value::<FolderSortKey>(v.clone()).ok())\n                .unwrap_or(FolderSortKey::Modified);",
    ),
    "folder_picker.rs choose_workspace_folder stops opening WorkspaceScan picker": (
        FOLDER_PICKER,
        "    pub(crate) fn choose_workspace_folder(&mut self) {\n        self.open_folder_picker(FolderPickerTarget::WorkspaceScan);\n    }",
        "    pub(crate) fn choose_workspace_folder(&mut self) {\n    }",
    ),
    "main.rs refresh_command_path_with skips updating runtime PATH": (
        MAIN,
        "    let (paths, notice) = resolve_command_path(false, started_with, fixed, read);\n    if let Ok(path) = std::env::join_paths(paths) {\n        set_command_path(Some(path));\n    }\n    notice\n}",
        "    let (_paths, notice) = resolve_command_path(false, started_with, fixed, read);\n    notice\n}",
    ),
    "relaunch.rs evaluate_session_hang ignores active child process": (
        RELAUNCH,
        "    let active_child = signal.process.is_some_and(|p| p.has_active_child);",
        "    let active_child = false;",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
