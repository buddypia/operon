#!/usr/bin/env python3
"""The mutation sweep for change 347: every high-risk surface and key
optimization invariant across main.rs, exec.rs, tmux.rs, git.rs, ui/terminal.rs,
knowledge/embed.rs, ui/markdown_view.rs, and app/screens.rs must turn red when
reverted or broken.
Runner: scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

TESTS = [
    "chal1_b1_palette_diff_tree_sidebar_and_unordered_hash_probes",
    "chal1_b2_markdown_grid_resize_links_and_telemetry",
    "chal1_b4_sgr_mixed_semicolon_colon_order_bug",
    "chal1_b6_git_changed_spans_and_dynamic_fonts",
    "chal2_b5_cosine_blob_and_top_k_differential_equivalence",
    "chal2_b6_exec_concurrency_truncation_cancel_and_non_utf8",
    "chal2_b6_tmux_panes_and_extended_ps_edge_cases",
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

MAIN = ROOT / "src/main.rs"
EXEC = ROOT / "src/exec.rs"
TMUX = ROOT / "src/tmux.rs"
GIT = ROOT / "src/git.rs"
TERMINAL = ROOT / "src/ui/terminal.rs"
EMBED = ROOT / "src/knowledge/embed.rs"
MARKDOWN = ROOT / "src/ui/markdown_view.rs"
SCREENS = ROOT / "src/app/screens.rs"

MUTATIONS = {
    "main.rs registers unused Sarasa variants in font_data": (
        MAIN,
        '    for name in [\n        terminal_font.font_name(),\n        terminal_font.fallback_font_name(),\n        "sarasa-ui-j",\n    ] {',
        '    for name in [\n        "sarasa-mono-j",\n        "sarasa-mono-k",\n        "sarasa-term-j",\n        "sarasa-fixed-j",\n        "sarasa-ui-j",\n    ] {',
    ),
    "exec.rs skips stdout output-limit truncation flag": (
        EXEC,
        "        if retained < data.len() {\n            self.truncated = true;\n        }",
        "        if false && retained < data.len() {\n            self.truncated = true;\n        }",
    ),
    "tmux.rs treats alive pane as dead in parse_tmux_observation_lines": (
        TMUX,
        '        if dead != "1" {\n            return TmuxObservation {\n                state: TmuxState::Alive,',
        '        if dead == "2" {\n            return TmuxObservation {\n                state: TmuxState::Alive,',
    ),
    "git.rs disables middle LCS in changed_spans": (
        GIT,
        "    if old_middle.len() > DIFF_WORD_TOKEN_LIMIT || new_middle.len() > DIFF_WORD_TOKEN_LIMIT {",
        "    if true || old_middle.len() > DIFF_WORD_TOKEN_LIMIT || new_middle.len() > DIFF_WORD_TOKEN_LIMIT {",
    ),
    "terminal.rs skips flushing numeric SGR before colon subparameters": (
        TERMINAL,
        "            } else if len > 0 {\n                apply_numeric_sgr_parameters(&stack[..len], style, palette);\n                len = 0;\n            }",
        "            } else if false && len > 0 {\n                apply_numeric_sgr_parameters(&stack[..len], style, palette);\n                len = 0;\n            }",
    ),
    "embed.rs drops dimension check in cosine_blob": (
        EMBED,
        "    if blob.len() != EMBEDDING_DIMENSIONS * 4 || query.len() != EMBEDDING_DIMENSIONS {\n        return None;\n    }",
        "    if blob.len() < 4 || query.is_empty() {\n        return None;\n    }",
    ),
    "markdown_view.rs bypasses cached galley reuse on steady frames": (
        MARKDOWN,
        "        if *cached_width == width_bits {",
        "        if false && *cached_width == width_bits {",
    ),
    "screens.rs ignores command_search empty_query state in palette fingerprint": (
        SCREENS,
        "        let empty_query = self.command_search.trim().is_empty();",
        "        let empty_query = true;",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
