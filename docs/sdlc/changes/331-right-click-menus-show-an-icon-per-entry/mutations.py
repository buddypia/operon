#!/usr/bin/env python3
"""The mutation sweep for change 331: the session column's and the session
tab's menus lead each entry with its icon.
Runner: scripts/mutation_sweep.py."""
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["menu_331_"]
# Incremental rebuilds keep the sweep inside the CI ceiling (change 270).
os.environ["CARGO_INCREMENTAL"] = "1"
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

SCREENS = ROOT / "src/app/screens.rs"
ADD = ROOT / "src/app/column_add.rs"
WIDGETS = ROOT / "src/ui/widgets.rs"

MUTATIONS = {
    # R1: the row's rename entry shows the pin.
    "row-rename-icon": (
        SCREENS,
        '                                    if menu_item(ui, palette, ICON_EDIT, tr("名前を変更"), false)\n',
        '                                    if menu_item(ui, palette, ICON_PIN, tr("名前を変更"), false)\n',
    ),
    # R1: a pinned row's entry keeps the plain pin.
    "row-unpin-icon": (
        SCREENS,
        '                                        (ICON_UNPIN, tr("ピン留めを外す"))',
        '                                        (ICON_PIN, tr("ピン留めを外す"))',
    ),
    # R1: the close entry shows the edit pencil.
    "row-close-icon": (
        SCREENS,
        '&& menu_item(ui, palette, ICON_CLOSE, tr("閉じる"), false)\n',
        '&& menu_item(ui, palette, ICON_EDIT, tr("閉じる"), false)\n',
    ),
    # R1: the move submenu's title loses its arrow.
    "move-title-icon": (
        SCREENS,
        'menu_item_text(ICON_MOVE, tr("プロジェクトへ移動"), palette.link)',
        'menu_item_text(ICON_PROJECT, tr("プロジェクトへ移動"), palette.link)',
    ),
    # R1: 「未分類」 in the submenu looks like a project.
    "submenu-unsorted-icon": (
        SCREENS,
        "                                                ICON_UNSORTED\n",
        "                                                ICON_PROJECT\n",
    ),
    # R1: the tab's menu keeps the plain pin when pinned.
    "tab-unpin-icon": (
        SCREENS,
        '(ICON_UNPIN, tr("ピン留めを外す")) } else',
        '(ICON_PIN, tr("ピン留めを外す")) } else',
    ),
    # R1: the tab's rename entry shows the pin.
    "tab-rename-icon": (
        SCREENS,
        'if menu_item(ui, palette, ICON_EDIT, tr("名前を変更"), false).clicked() {',
        'if menu_item(ui, palette, ICON_PIN, tr("名前を変更"), false).clicked() {',
    ),
    # R1: the unpinned tab's pin entry shows the pencil.
    "tab-pin-icon": (
        SCREENS,
        'else { (ICON_PIN, tr("ピン留め")) };',
        'else { (ICON_EDIT, tr("ピン留め")) };',
    ),
    # R1: the tab's close entry shows the pencil.
    "tab-close-icon": (
        SCREENS,
        'if !pinned && menu_item(ui, palette, ICON_CLOSE, tr("閉じる"), false).clicked()',
        'if !pinned && menu_item(ui, palette, ICON_EDIT, tr("閉じる"), false).clicked()',
    ),
    # R2: starting a session shows the trash.
    "project-start-icon": (
        SCREENS,
        "                                                        ICON_START,\n",
        "                                                        ICON_DELETE,\n",
    ),
    # R2: removal is not red.
    "project-delete-not-danger": (
        SCREENS,
        '                                                        tr("プロジェクトを削除"),\n                                                        true,',
        '                                                        tr("プロジェクトを削除"),\n                                                        false,',
    ),
    # R2: removal shows the start arrow.
    "project-delete-icon": (
        SCREENS,
        "                                                        ICON_DELETE,\n",
        "                                                        ICON_START,\n",
    ),
    # R3: adding a project shows the plain +.
    "add-project-icon": (
        ADD,
        "ColumnAdd::Project => ICON_ADD_PROJECT,",
        "ColumnAdd::Project => ICON_ADD,",
    ),
    # R3: the scan entry shows the +.
    "scan-icon": (
        ADD,
        "ColumnAdd::Scan => ICON_SEARCH,",
        "ColumnAdd::Scan => ICON_ADD,",
    ),
    # R3: the add items ignore their icon.
    "add-items-ignore-icon": (
        ADD,
        "menu_item(ui, palette, choice.icon(), choice.label(), false)",
        "menu_item(ui, palette, ICON_ADD, choice.label(), false)",
    ),
    # R2/R3: the helper ignores danger.
    "helper-ignores-danger": (
        WIDGETS,
        "let ink = if danger { palette.danger } else { palette.link };",
        "let ink = if danger { palette.link } else { palette.link };",
    ),
    # R4: the helper drops the icon atom.
    "helper-drops-icon": (
        WIDGETS,
        "        RichText::new(icon).color(ink),\n",
        "        RichText::new(\"\").color(ink),\n",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
