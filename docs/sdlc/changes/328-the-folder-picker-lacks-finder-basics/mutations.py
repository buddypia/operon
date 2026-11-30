#!/usr/bin/env python3
"""The mutation sweep for change 328: the folder picker's modified times,
order, selection, keys, history, sidebar, hidden folders, and the sheet's
return after a cancelled Finder. Runner: scripts/mutation_sweep.py."""
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

TESTS = ["folder_328_", "folder_317_"]
# Incremental rebuilds keep twelve mutations inside the CI ceiling (change 270).
os.environ["CARGO_INCREMENTAL"] = "1"
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

FP = ROOT / "src/app/folder_picker.rs"

MUTATIONS = {
    # R1: a listing forgets when a folder changed.
    "no-modified-time": (
        FP,
        "                found.push(FolderEntry { name, modified });",
        "                found.push(FolderEntry { name, modified: None });",
    ),
    # R2: the date order ignores its direction.
    "date-direction-ignored": (
        FP,
        "                (Some(a), Some(b)) if sort.descending => b.cmp(&a),",
        "                (Some(a), Some(b)) if sort.descending => a.cmp(&b),",
    ),
    # R2, the claim "newest first": a new date column starts oldest first.
    "date-starts-oldest-first": (
        FP,
        "                descending: key == FolderSortKey::Modified,",
        "                descending: false,",
    ),
    # R2, the claim "kept while it runs": the order is reset on every open.
    "order-not-kept": (
        FP,
        "        self.folder_picker_view.sort = self.folder_picker_view.sort.toward(key);\n        let sort = self.folder_picker_view.sort;",
        "        let sort = self.folder_picker_view.sort.toward(key);",
    ),
    # R3: Enter opens the typed folder even with a row selected.
    "selection-not-opened": (
        FP,
        "        if let Some(path) = picker.selected_path() {\n            self.open_folder_from_picker(path);\n            return;\n        }",
        "",
    ),
    # R3: a click goes into the folder, as before change 328.
    "click-descends": (
        FP,
        "                                                        act = Some(FolderPickerAct::Select(index));",
        "                                                        act = Some(FolderPickerAct::Descend(index));",
    ),
    # R5: ↓ is not read.
    "down-key-ignored": (
        FP,
        "                } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {\n                    Some(FolderPickerAct::Move(1))",
        "                } else if false {\n                    Some(FolderPickerAct::Move(1))",
    ),
    # R6: a move is not remembered.
    "moves-not-remembered": (
        FP,
        "            picker.back.push(std::mem::take(&mut picker.input));\n            picker.forward.clear();",
        "            picker.forward.clear();",
    ),
    # R7: project places repeat a usual place.
    "places-repeat": (
        FP,
        "        if parent.as_os_str().is_empty() || places.iter().any(|place| place.path == parent) {",
        "        if parent.as_os_str().is_empty() {",
    ),
    # R8: hidden folders stay hidden whatever the choice.
    "hidden-choice-ignored": (
        FP,
        "                if name.starts_with('.') && !show_hidden && !needle.starts_with('.') {",
        "                if name.starts_with('.') && !needle.starts_with('.') {",
    ),
    # R9, the claim "back in the sheet": a cancelled Finder closes it.
    "finder-cancel-loses-the-sheet": (
        FP,
        "            picker.focus_field = true;\n            self.folder_picker = Some(picker);\n            return;",
        "            let _ = picker;\n            return;",
    ),
    # F1: the headings wait for the first listing.
    "headings-wait-for-listing": (
        FP,
        "            // The headings show while the first listing is still being read.\n            picker.rebuild_rows(sort);",
        "            let _ = sort;",
    ),
    # F2: 「戻る」 goes to the text already shown.
    "back-to-the-same-text": (
        FP,
        ".find(|text| *text != picker.input)\n        else {\n            return;\n        };\n        picker.forward.push",
        ".find(|_| true)\n        else {\n            return;\n        };\n        picker.forward.push",
    ),
    # R10: the new keys act during a question.
    "keys-act-during-question": (
        FP,
        "        let finder_key = if conversion || asking || picker.creating || escape || enter || tab {",
        "        let finder_key = if conversion || picker.creating || escape || enter || tab {",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
