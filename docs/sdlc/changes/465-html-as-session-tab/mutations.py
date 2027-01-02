#!/usr/bin/env python3
"""Mutation sweep for change 465: HTML and web pages are workspace tabs."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TAB = "browser_465_html_opens_closes_and_reopens_as_a_session_tab"
KEYS = "browser_465_keys_act_on_the_page_in_front"
OWNER = "browser_465_a_page_stays_with_its_project"
NATIVE = "browser_465_a_native_view_hands_back_the_tab_keys"
SMALL = "browser_465_a_small_pane_keeps_its_page_and_find_bar_inside"

TESTS = [TAB, KEYS, OWNER, NATIVE, SMALL]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

APP = ROOT / "src/app/browser.rs"
ORDER = ROOT / "src/app/session_order.rs"
KEYMAP = ROOT / "src/app/keymap.rs"
SYS = ROOT / "src/sys.rs"
VIEW = ROOT / "src/ui/file_viewer.rs"
SCREENS = ROOT / "src/app/screens.rs"
STATE = ROOT / "src/viewer/browser.rs"

MUTATIONS = {
    "a-closed-page-does-not-return-to-its-session": (
        APP,
        "        self.workspace.open_over(tab.clone());\n",
        "        self.workspace.opened_from.clear();\n        self.workspace.open(tab.clone());\n",
        TAB,
    ),
    "closing-the-tab-leaves-the-page-running": (
        ORDER,
        "            self.close_browser_tab(*id);\n",
        "            let _ = id;\n",
        TAB,
    ),
    "page-chords-act-while-a-session-is-in-front": (
        KEYMAP,
        "                .then(|| self.focus_front_browser_tab())\n",
        "                .then(|| self.browser.active().map(|page| page.id))\n",
        KEYS,
    ),
    "the-bar-wraps-in-a-wide-pane": (
        VIEW,
        "ui.available_size_before_wrap().x - 228.0",
        "ui.available_width() - 228.0",
        KEYS,
    ),
    "the-find-bar-runs-past-a-narrow-pane": (
        VIEW,
        "        if tab.find_open {\n            ui.horizontal_wrapped(",
        "        if tab.find_open {\n            ui.horizontal(",
        SMALL,
    ),
    "a-page-covers-the-pane-below": (
        SCREENS,
        "                request.rect = request.rect.intersect(*rect);\n",
        "                let _ = (request, rect);\n",
        SMALL,
    ),
    "one-tab-for-a-file-across-projects": (
        STATE,
        "            tab.project == project\n                && (tab.current_url == file_url",
        "            project == project\n                && (tab.current_url == file_url",
        OWNER,
    ),
    "control-tab-stays-in-the-page": (
        SYS,
        "        return !modifiers.alt && key == Some(egui::Key::Tab);\n",
        "        return false;\n",
        NATIVE,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
