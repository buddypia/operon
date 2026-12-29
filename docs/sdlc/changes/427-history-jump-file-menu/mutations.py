#!/usr/bin/env python3
"""Mutation sweep for change 427 (history prompt jump, file-type action menu, and E2EE remote file preview)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = [
    "history_jump_427_prompt_jump_indent_legacy_mouse_and_no_key_invariant",
    "terminal_file_menu_427_actions_for_in_project_and_external",
    "terminal_file_menu_427_default_browser_bundle_id_parsing",
    "remote_file_427_host_blocks_sensitive_files_and_symlinks_on_read_and_list",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    "prompt-jump-accepts-over-indented-prompt": (
        ROOT / "src/terminal/jump.rs",
        "if row.text.len() - trimmed.len() > 4 {",
        "if row.text.len() - trimmed.len() > 8 {",
        "history_jump_427_prompt_jump_indent_legacy_mouse_and_no_key_invariant",
    ),
    "external-image-offers-in-operon-preview": (
        ROOT / "src/app/terminal_paths.rs",
        "if is_image(path) && in_project {",
        "if is_image(path) {",
        "terminal_file_menu_427_actions_for_in_project_and_external",
    ),
    "https-browser-handler-ignored": (
        ROOT / "src/sys.rs",
        'if scheme.eq_ignore_ascii_case("https") {',
        "if false {",
        "terminal_file_menu_427_default_browser_bundle_id_parsing",
    ),
    "remote-sensitive-file-guard-disabled": (
        ROOT / "src/remote/bridge.rs",
        "std::path::Component::Normal(part) => is_sensitive_component(&part.to_string_lossy()),",
        "std::path::Component::Normal(_part) => false,",
        "remote_file_427_host_blocks_sensitive_files_and_symlinks_on_read_and_list",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
