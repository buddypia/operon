#!/usr/bin/env python3
"""Mutation sweep for change 473: consistent terminal URL tap / right-click action menu."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

GRID = "terminal_url_473_grid_tap_opens_url_menu_for_plain_osc8_wrapped_and_mouse_cli"
MENU = "terminal_url_473_menu_renders_actions_fallback_pane_and_context_menu"

TESTS = [GRID, MENU]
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

RENDER = ROOT / "src/terminal/render.rs"
PATHS = ROOT / "src/app/terminal_paths.rs"
UI_TERM = ROOT / "src/ui/terminal.rs"

MUTATIONS = {
    "plain-click-ignores-url-links-in-grid": (
        RENDER,
        "            if plain_click {\n"
        "                if let Some(kind) = paint.hovered_target.clone() {\n",
        "            if plain_click {\n"
        "                if let Some(kind @ TerminalTargetKind::Path { .. }) = paint.hovered_target.clone() {\n",
        GRID,
    ),
    "mouse-tracking-cli-swallows-url-tap": (
        RENDER,
        "                let on_link = paint.hovered_target.is_some();\n",
        "                let on_link =\n"
        "                    matches!(paint.hovered_target, Some(TerminalTargetKind::Path { .. }));\n",
        GRID,
    ),
    "url-menu-drops-url-targets-on-open": (
        PATHS,
        "                self.terminal_url_menu = Some((session_id, trimmed.to_owned()));\n",
        "                let _ = (session_id, trimmed);\n",
        MENU,
    ),
    "url-menu-primary-label-says-the-wrong-words": (
        PATHS,
        '            Self::OpenInOperonBrowser => tr("Operon ブラウザで開く"),\n',
        '            Self::OpenInOperonBrowser => tr("閉じる"),\n',
        MENU,
    ),
    "url-boundary-swallows-cjk-brackets-and-box-drawing": (
        UI_TERM,
        "            if ch.is_whitespace() || !is_utf8_path_char(ch) {\n",
        "            if ch.is_whitespace() || (is_file && !is_utf8_path_char(ch)) {\n",
        GRID,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
