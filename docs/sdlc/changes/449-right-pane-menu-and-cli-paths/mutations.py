#!/usr/bin/env python3
"""Mutation sweep for change 449: right-pane file context menu and CLI path detection."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

R1_MATRIX = "r1_right_pane_file_actions_matrix"
R1_LABELS = "r1_right_pane_context_menu_localization_and_surfaces"
R1_BEHAVIOR = "r1_apply_right_pane_file_action_behavior"
R2_TARGETS = "r2_terminal_targets_enhanced_recognition"
R2_WRAP = "r2_wrapped_terminal_lines_and_grid_hover"
R2_CWD = "r2_resolve_terminal_session_path_with_cwd_and_split_panes"
R2_DISPATCH = "r2_open_clicked_terminal_target_for_dispatch_and_context_menu"

TESTS = [
    R1_MATRIX,
    R1_LABELS,
    R1_BEHAVIOR,
    R2_TARGETS,
    R2_WRAP,
    R2_CWD,
    R2_DISPATCH,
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

UI_FILES = ROOT / "src/ui/files.rs"
APP = ROOT / "src/app.rs"
UI_TERMINAL = ROOT / "src/ui/terminal.rs"
TERM_ENGINE = ROOT / "src/terminal/engine.rs"
TERM_PATHS = ROOT / "src/app/terminal_paths.rs"

MUTATIONS = {
    "missing-open-in-new-window-action": (
        UI_FILES,
        "    actions.push(RightPaneFileAction::OpenInNewWindow);\n",
        "",
        R1_MATRIX,
    ),
    "missing-open-in-split-action": (
        UI_FILES,
        "    actions.push(RightPaneFileAction::OpenInSplit);\n",
        "",
        R1_MATRIX,
    ),
    "wrong-right-pane-new-window-label": (
        UI_FILES,
        '                    tr("新しいウィンドウで開く"),\n',
        '                    tr("Operon で開く"),\n',
        R1_LABELS,
    ),
    "detached-window-not-created": (
        APP,
        "        self.detached_documents.push(DetachedDocumentWindow {\n"
        "            id,\n"
        "            viewport_id,\n"
        "            view: default_view,\n"
        "            jump_line: line,\n"
        "            focus_line: line,\n"
        "            cursor_line_cache: None,\n"
        "            focus_requested: true,\n"
        "        });\n",
        "        let _ = (id, viewport_id, default_view, line);\n",
        R1_BEHAVIOR,
    ),
    "file-url-prefix-not-stripped": (
        UI_TERMINAL,
        '    if let Some(rest) = path.strip_prefix("file://localhost/") {\n',
        '    if let Some(rest) = path.strip_prefix("file://disabled-localhost/") {\n',
        R2_TARGETS,
    ),
    "wrapped-row-does-not-join-continuation": (
        TERM_ENGINE,
        "        const MAX_WRAP_EXTENSION: usize = 8;\n",
        "        const MAX_WRAP_EXTENSION: usize = 0;\n",
        R2_WRAP,
    ),
    "live-cwd-ignored-for-relative-path": (
        UI_TERMINAL,
        "    if let Some(cwd_dir) = cwd.filter(|c| Some(*c) != worktree && Some(*c) != project_root) {\n",
        "    if let Some(cwd_dir) = cwd.filter(|_| false) {\n",
        R2_CWD,
    ),
    "terminal-type-dispatch-skips-external-open": (
        TERM_PATHS,
        '                    tr("ブラウザで開く"),\n'
        "                    Some(resolved),\n"
        "                    move || open_html_in_browser(&owned),\n",
        '                    tr("既定のアプリで開く"),\n'
        "                    Some(resolved),\n"
        "                    move || open_html_in_browser(&owned),\n",
        R2_DISPATCH,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
