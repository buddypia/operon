#!/usr/bin/env python3
"""Mutation sweep for change 448: rich file viewer, Markdown extensions, and built-in browser."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

PERF_32MB = "perf_rich_viewer_32mb_250k_lines_streaming_scroll_and_lru_cap"
ACCEPT_R2 = "acceptance_r2_markdown_gfm_live_split_images_mermaid_and_latex"
ACCEPT_R3 = "acceptance_r3_browser_local_html_navigation_history_find_and_native_smoke"
REG_TARGZ = "regression_gate2_targz_trailing_entry_past_8mb_and_bomb_cap"
MODEL_448 = "model_check_448_file_open_outcome_and_editor_view_invariants"
WATCH_STAMP = "m5_watch_stamp_skips_unchanged_paged_hex_and_image_files"
R2_DISPATCH = "r2_open_clicked_terminal_target_for_dispatch_and_context_menu"

TESTS = [
    PERF_32MB,
    ACCEPT_R2,
    ACCEPT_R3,
    REG_TARGZ,
    MODEL_448,
    WATCH_STAMP,
    R2_DISPATCH,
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

STREAMING = ROOT / "src/viewer/streaming.rs"
MERMAID = ROOT / "src/viewer/mermaid.rs"
BROWSER = ROOT / "src/viewer/browser.rs"
ARCHIVE = ROOT / "src/viewer/archive.rs"
MODELS = ROOT / "src/models.rs"
SYS = ROOT / "src/sys.rs"
GIT = ROOT / "src/git.rs"
TERM_PATHS = ROOT / "src/app/terminal_paths.rs"

MUTATIONS = {
    "streaming-chunk-lru-cap-disabled": (
        STREAMING,
        "        while self.order.len() > STREAMING_MAX_CACHED_CHUNKS {\n",
        "        while self.order.len() > usize::MAX {\n",
        PERF_32MB,
    ),
    "mermaid-flowchart-dispatch-broken": (
        MERMAID,
        '    if lower.starts_with("flowchart") || lower.starts_with("graph") {\n',
        '    if lower.starts_with("flowchart-disabled") || lower.starts_with("graph-disabled") {\n',
        ACCEPT_R2,
    ),
    "browser-javascript-href-allowed": (
        BROWSER,
        '    !(lower.starts_with("javascript:")\n',
        '    !(lower.starts_with("javascript-disabled:")\n',
        ACCEPT_R3,
    ),
    "archive-inflation-ratio-uncapped": (
        ARCHIVE,
        "const MAX_INFLATION_RATIO: u64 = 100;\n",
        "const MAX_INFLATION_RATIO: u64 = 100_000_000;\n",
        REG_TARGZ,
    ),
    "models-raw-text-drops-structured": (
        MODELS,
        "            | Self::Structured { text, .. }\n"
        "            | Self::Tabular { text, .. }\n"
        "            | Self::DiffDoc { text, .. } => Some(text.as_str()),\n"
        "            Self::Image { .. }\n",
        "            | Self::Tabular { text, .. }\n"
        "            | Self::DiffDoc { text, .. } => Some(text.as_str()),\n"
        "            Self::Structured { .. }\n"
        "            | Self::Image { .. }\n",
        MODEL_448,
    ),
    "sys-pdf-search-bridge-returns-empty": (
        SYS,
        '    out.unwrap_or_else(|| Err(anyhow!("PDFKit search bridge unavailable")))\n',
        "    let _ = out;\n    Ok(Vec::new())\n",
        ACCEPT_R3,
    ),
    "git-watch-stamp-fast-path-bypassed": (
        GIT,
        "        if current_stamp == expected_stamp {\n",
        "        if false && current_stamp == expected_stamp {\n",
        WATCH_STAMP,
    ),
    "terminal-html-browser-label-wrong": (
        TERM_PATHS,
        '                    tr("ブラウザで開く"),\n'
        "                    Some(resolved),\n"
        "                    move || open_html_in_browser(&owned),\n",
        '                    tr("既定のアプリで開く"),\n'
        "                    Some(resolved),\n"
        "                    move || open_html_in_browser(&owned),\n",
        R2_DISPATCH,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
