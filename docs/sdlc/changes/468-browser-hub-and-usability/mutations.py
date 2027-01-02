#!/usr/bin/env python3
"""Mutation sweep for change 468: Browser Hub, session outputs, tab fixes, and 2-pane split."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TABS = "browser_468_hub_tab_close_last_tab_middle_click_reopen_and_context_ops"
SHORTCUTS = "browser_468_hub_shortcuts_smart_address_bookmarks_and_persistence"
SPLIT = "browser_468_hub_two_pane_split_and_narrow_window_layout"
OUTPUTS = "browser_468_session_outputs_hub_aggregates_filters_and_handoffs"
TOOLBAR = "overlap_430_the_toolbar_says_less_before_it_runs_over_the_tabs"

TESTS = [TABS, SHORTCUTS, SPLIT, OUTPUTS, TOOLBAR]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

STATE = ROOT / "src/viewer/browser.rs"
APP = ROOT / "src/app/browser.rs"
VIEW = ROOT / "src/ui/file_viewer.rs"
TOPBAR = ROOT / "src/app/topbar.rs"
TERM = ROOT / "src/app/terminal_output.rs"

MUTATIONS = {
    "terminal-search-steals-cmd-f-on-browser-hub": (
        TERM,
        "        if self.dialog_is_open()\n            || self.page == Page::Settings\n            || self.page == Page::Browser\n",
        "        if self.dialog_is_open()\n            || self.page == Page::Settings\n",
        SHORTCUTS,
    ),
    "closing-last-hub-tab-leaves-empty-tabs": (
        STATE,
        '        if self.tabs.is_empty() {\n            self.tabs.push(BrowserTab::new(Uuid::nil(), "about:blank"));\n',
        '        if self.tabs.is_empty() {\n            self.active_tab = 0;\n',
        TABS,
    ),
    "close-other-tabs-drops-pinned-tabs": (
        STATE,
        "            .filter(|t| t.id != keep_id && !t.pinned)\n",
        "            .filter(|t| t.id != keep_id)\n",
        TABS,
    ),
    "middle-click-on-hub-tab-swallowed-by-selectable-labels": (
        VIEW,
        '                                                        .id_salt(("browser-hub-tab-btn", tab.id))\n'
        "                                                        .sense(egui::Sense::click()),\n"
        "                                                    |ui| {\n"
        "                                                        ui.style_mut()\n"
        "                                                            .interaction\n"
        "                                                            .selectable_labels = false;\n",
        '                                                        .id_salt(("browser-hub-tab-btn", tab.id))\n'
        "                                                        .sense(egui::Sense::click()),\n"
        "                                                    |ui| {\n"
        "                                                        ui.style_mut()\n"
        "                                                            .interaction\n"
        "                                                            .selectable_labels = true;\n",
        TABS,
    ),
    "smart-address-lets-dangerous-scheme-become-search": (
        STATE,
        "            if !is_port\n                && !before.is_empty()\n",
        "            if false\n                && !is_port\n                && !before.is_empty()\n",
        SHORTCUTS,
    ),
    "overlay-hides-on-simple-click-instead-of-drag": (
        APP,
        "        let pointer_dragging =\n"
        "            ctx.input(|i| i.pointer.is_decidedly_dragging()) || self.browser_hub_rt.split_dragging;\n",
        "        let pointer_dragging =\n"
        "            ctx.egui_is_using_pointer() || self.browser_hub_rt.split_dragging;\n",
        SPLIT,
    ),
    "two-pane-split-rects-overlap": (
        APP,
        "            let right_rect = egui::Rect::from_min_max(\n"
        "                egui::pos2(divider_rect.right(), content_rect.top()),\n"
        "                content_rect.max,\n"
        "            );\n",
        "            let right_rect = egui::Rect::from_min_max(\n"
        "                egui::pos2(content_rect.left(), content_rect.top()),\n"
        "                content_rect.max,\n"
        "            );\n",
        SPLIT,
    ),
    "session-outputs-kind-filter-is-ignored": (
        APP,
        "            if !kind_filter.matches(item.kind) {\n                continue;\n            }\n",
        "            if kind_filter == SessionOutputKindFilter::All && false {\n                continue;\n            }\n",
        OUTPUTS,
    ),
    "session-outputs-heading-says-the-wrong-words": (
        VIEW,
        '                    RichText::new(tr("セッションの成果物"))\n',
        '                    RichText::new(tr("閉じる"))\n',
        OUTPUTS,
    ),
    "narrow-topbar-browser-tab-overlaps-controls": (
        TOPBAR,
        "                            if full_browser_w + compact_right + 4.0 > ui.available_width() {\n",
        "                            if false && full_browser_w + compact_right + 4.0 > ui.available_width() {\n",
        TOOLBAR,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
