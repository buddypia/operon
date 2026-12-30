#!/usr/bin/env python3
"""The mutation sweep a change copies. Put it in the change directory as
`mutations.py` and fill in the blocks below. The runner is
scripts/mutation_sweep.py, and its header holds the seven rules every sweep
keeps — read it before writing a mutation. Rule 4 is the one a copy forgets:
mutate the claim, not only the counter. Its line in the change's
verification.yaml is `empirical-mutation`, and CI runs the sweep itself.
"""
import sys
from pathlib import Path

# 1. WHERE. This checkout, found from this file: docs/sdlc/changes/<change>/ is
#    four levels down, and the sweep runs from anywhere.
ROOT = Path(__file__).resolve().parents[4]

# 2. HOW LONG one check may take before the sweep stops waiting for it. Two
#    orders of magnitude above a healthy run, because this bound is here to end
#    a hang and not to measure anything.
RUN_SECONDS = 1800

# 3. WHAT SAYS THE GUARDS ARE GREEN. One command per list; the first non-zero
#    exit ends the check. Name the guards rather than running the whole suite —
#    a sweep runs this once per mutation.
TESTS = [
    "terminal_439_detects_well_known_dotfiles_extensionless_and_unknown_paths",
    "terminal_439_classifies_well_known_files_as_code_and_unknown_as_other",
    "terminal_439_resolves_and_opens_dotfile_and_unknown_file_end_to_end",
    "terminal_439_open_path_falls_back_to_finder_when_default_app_fails",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

UI_TERMINAL = ROOT / "src/ui/terminal.rs"
FILES = ROOT / "src/files.rs"
TERMINAL_PATHS = ROOT / "src/app/terminal_paths.rs"

MUTATIONS = {
    "dotfiles-are-no-longer-detected-as-paths": (
        UI_TERMINAL,
        "    if let Some(rest) = base.strip_prefix('.') {\n",
        "    if let Some(rest) = base.strip_prefix('.').filter(|_| false) {\n",
        "terminal_439_detects_well_known_dotfiles_extensionless_and_unknown_paths",
    ),
    "extensionless-slash-paths-are-rejected": (
        UI_TERMINAL,
        "    if has_slash {\n        return base.chars().any(char::is_alphabetic);\n    }\n",
        "    if has_slash {\n        return false;\n    }\n",
        "terminal_439_detects_well_known_dotfiles_extensionless_and_unknown_paths",
    ),
    "well-known-filenames-drop-code-or-text-classification": (
        FILES,
        "    if is_well_known_text_filename(&name) {\n        return TerminalFileKind::CodeOrText;\n    }\n",
        "    if false && is_well_known_text_filename(&name) {\n        return TerminalFileKind::CodeOrText;\n    }\n",
        "terminal_439_classifies_well_known_files_as_code_and_unknown_as_other",
    ),
    "existing-file-does-not-fall-back-to-finder": (
        TERMINAL_PATHS,
        "        Err(err) if path.exists() => reveal_in_finder(path).with_context(|| format!(\"{err:#}\")),\n",
        "        Err(err) if false && path.exists() => reveal_in_finder(path).with_context(|| format!(\"{err:#}\")),\n",
        "terminal_439_open_path_falls_back_to_finder_when_default_app_fails",
    ),
    "missing-file-calls-finder-on-open-failure": (
        TERMINAL_PATHS,
        "        Err(err) if path.exists() => reveal_in_finder(path).with_context(|| format!(\"{err:#}\")),\n",
        "        Err(err) if true || path.exists() => reveal_in_finder(path).with_context(|| format!(\"{err:#}\")),\n",
        "terminal_439_open_path_falls_back_to_finder_when_default_app_fails",
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
