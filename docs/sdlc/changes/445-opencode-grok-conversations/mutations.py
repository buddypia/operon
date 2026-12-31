#!/usr/bin/env python3
"""Mutation sweep for change 445 (OpenCode SQLite conversations & Grok Build limits)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TESTS = [
    "opencode_174_scan_filters_by_directory_and_respects_limit",
    "opencode_174_transient_sqlite_error_is_not_marked_too_large",
    "grok_174_surfaces_unreadable_transcript_and_settings_disclosure",
    "opencode_174_scans_sessions_and_reads_conversation_turns_from_sqlite",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

CLI_RS = ROOT / "src/cli.rs"
HISTORY_RS = ROOT / "src/history.rs"

MUTATIONS = {
    "opencode-transient-classified-as-not-found": (
        HISTORY_RS,
        "    if is_transient_sqlite_error(&error) {\n        OpenCodeReadError::Transient(message)\n    } else {",
        "    if false && is_transient_sqlite_error(&error) {\n        OpenCodeReadError::Transient(message)\n    } else {",
        TESTS[1],
    ),
    "opencode-scan-ignores-directory-filter": (
        CLI_RS,
        '"SELECT id, directory, title, time_updated FROM session_v2 WHERE directory = ?1 ORDER BY time_updated DESC LIMIT ?2"',
        '"SELECT id, directory, title, time_updated FROM session_v2 WHERE ?1 IS NOT NULL ORDER BY time_updated DESC LIMIT ?2"',
        TESTS[0],
    ),
    "grok-handoff-not-refused": (
        HISTORY_RS,
        '        CliProvider::Grok => {\n            return Err(tr(',
        '        CliProvider::Grok => {\n            return Ok(source.path.clone());\n            #[allow(unreachable_code)]\n            return Err(tr(',
        TESTS[2],
    ),
    "opencode-epoch-skips-ms-normalization": (
        CLI_RS,
        "    if secs > 100_000_000_000 {\n        secs / 1_000\n    } else {",
        "    if false && secs > 100_000_000_000 {\n        secs / 1_000\n    } else {",
        TESTS[3],
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
