#!/usr/bin/env python3
"""Mutation sweep for change 462 (core performance optimizations M1-M5)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TESTS = [
    "perf_100x_m1_equivalence",
    "perf_100x_m2_equivalence",
    "perf_100x_m3_equivalence",
    "perf_100x_m4_equivalence",
    "perf_100x_m5_equivalence",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "codex-session-id-null-falls-back-to-id": (
        ROOT / "src/cli.rs",
        "            out.session_id = if saw_session_id { session_id } else { id };",
        "            out.session_id = if saw_session_id { session_id.or(id) } else { id };",
        "perf_100x_m1_equivalence",
    ),
    "nested-wrapper-tag-skips-sequential-fallback": (
        ROOT / "src/history.rs",
        "                    if contains_any_open_tag(inner_body, tags) {",
        "                    if contains_any_open_tag(inner_body, tags) && false {",
        "perf_100x_m2_equivalence",
    ),
    "codex-total-input-tokens-off-by-one": (
        ROOT / "src/meter.rs",
        "                if let Some(count) = total.input_tokens {\n                    self.meter.input_tokens = count;\n                }",
        "                if let Some(count) = total.input_tokens {\n                    self.meter.input_tokens = count.saturating_add(1);\n                }",
        "perf_100x_m3_equivalence",
    ),
    "knowledge-search-ignores-open-transaction": (
        ROOT / "src/knowledge.rs",
        "    if database.connection.is_autocommit() {",
        "    if true {",
        "perf_100x_m4_equivalence",
    ),
    "carried-launch-cache-forces-japanese-language": (
        ROOT / "src/agents.rs",
        "    let language = crate::i18n::active_language();",
        "    let language = Language::Ja;",
        "perf_100x_m5_equivalence",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
