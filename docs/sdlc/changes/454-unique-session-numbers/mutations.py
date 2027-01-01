#!/usr/bin/env python3
"""Mutation sweep for change 454 (unique-session-numbers)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TESTS = [
    "session_454_avoids_background_and_hidden_session_names",
    "session_reuses_closed_numbers",
    "session_253_numbered_defaults",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "next-session-name-ignores-closed-tabs": (
        ROOT / "src/app.rs",
        "    pub(crate) fn next_session_name(&self, project: Uuid) -> String {\n"
        "        self.unused_session_name(project, 1)\n"
        "    }",
        "    pub(crate) fn next_session_name(&self, project: Uuid) -> String {\n"
        "        let mut number = 1;\n"
        "        while self.store.sessions.iter().any(|session| {\n"
        "            session.project_id == project\n"
        "                && self.session_has_a_tab(session.id)\n"
        "                && session_name_number(&session.name) == Some(number)\n"
        "        }) {\n"
        "            number += 1;\n"
        "        }\n"
        '        tf!("セッション{p0}", p0 = number)\n'
        "    }",
    ),
    "next-session-name-ignores-ended-history": (
        ROOT / "src/app.rs",
        "    pub(crate) fn next_session_name(&self, project: Uuid) -> String {\n"
        "        self.unused_session_name(project, 1)\n"
        "    }",
        "    pub(crate) fn next_session_name(&self, project: Uuid) -> String {\n"
        "        let mut number = 1;\n"
        "        while self.store.sessions.iter().any(|session| {\n"
        "            session.project_id == project\n"
        "                && !matches!(\n"
        "                    session.status,\n"
        "                    SessionStatus::Exited\n"
        "                        | SessionStatus::Failed\n"
        "                        | SessionStatus::Cancelled\n"
        "                        | SessionStatus::Lost\n"
        "                )\n"
        "                && session_name_number(&session.name) == Some(number)\n"
        "        }) {\n"
        "            number += 1;\n"
        "        }\n"
        '        tf!("セッション{p0}", p0 = number)\n'
        "    }",
    ),
    "next-session-name-skips-deleted-reuse": (
        ROOT / "src/app.rs",
        "    pub(crate) fn next_session_name(&self, project: Uuid) -> String {\n"
        "        self.unused_session_name(project, 1)\n"
        "    }",
        "    pub(crate) fn next_session_name(&self, project: Uuid) -> String {\n"
        "        let count = self\n"
        "            .store\n"
        "            .sessions\n"
        "            .iter()\n"
        "            .filter(|session| session.project_id == project)\n"
        "            .count();\n"
        "        self.unused_session_name(project, count + 1)\n"
        "    }",
    ),
    "session-name-number-ignores-other-languages": (
        ROOT / "src/app.rs",
        "    Language::all().into_iter().find_map(|language| {",
        "    [Language::Ja].into_iter().find_map(|language| {",
    ),
    "session-name-number-skips-trim": (
        ROOT / "src/app.rs",
        "    let name = name.trim();\n",
        "",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
