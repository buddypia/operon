"""Change 384's mutation sweep: a project, a group or a session dropped past the
bottom of the session column lands last, in a full column too and below a group
that ends it, and a project just added is on screen whatever the column showed.
Each mutation undoes one part and must turn a test red.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
TESTS = ["column_384_"]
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
SCREENS = ROOT / "src/app/screens.rs"
ADD = ROOT / "src/app/column_add.rs"
MUTATIONS = {
    "past-the-bottom-is-nowhere": (
        ROOT / "src/ui/session_tree.rs",
        "    view.x_range().contains(pointer.x).then(|| {\n",
        "    view.contains(pointer).then(|| {\n",
    ),
    "history-list-past-the-bottom-is-nowhere": (
        SCREENS,
        "pointer.and_then(|pointer| column_drag_pos(pointer, view));",
        "pointer.filter(|pointer| view.contains(*pointer));",
    ),
    "no-room-below-the-last-row": (
        ROOT / "src/config.rs",
        "pub(crate) const COLUMN_TAIL_H: f32 = 24.0;",
        "pub(crate) const COLUMN_TAIL_H: f32 = 0.0;",
    ),
    "group-line-not-set-in": (
        ROOT / "src/app/project_groups.rs",
        "                    ColumnDrop::Group { .. } => PROJECT_GROUP_INDENT,\n",
        "                    ColumnDrop::Group { .. } => 0.0,\n",
    ),
    "filter-left-on": (
        ADD,
        "            self.clear_session_filters();\n        }\n        self.column_reveal",
        "        }\n        self.column_reveal",
    ),
    "filter-always-cleared": (
        ADD,
        "                .any(|session| self.session_matches_filters(session))\n",
        "                .any(|_| false)\n",
    ),
    "column-not-scrolled": (
        ADD,
        "        self.column_reveal = Some(project);\n",
        "",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
