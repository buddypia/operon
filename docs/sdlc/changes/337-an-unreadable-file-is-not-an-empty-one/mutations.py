#!/usr/bin/env python3
"""Change 337's mutation sweep: undoing any one part of the fix — the Codex
config read that refuses instead of reading empty, the write through a link,
the backup made once, the move aside, or the words that say where a file went —
must turn a guard red. The runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

# A test build takes over twelve minutes on a loaded machine.
RUN_SECONDS = 2700

TESTS = [
    "a_codex_config_that_cannot_be_read_is_left_as_it_was",
    "a_linked_agent_config_is_written_through_its_link",
    "a_link_into_a_place_operon_cannot_write_still_installs",
    "an_agent_config_backup_keeps_the_original",
    "an_unusable_sidecar_is_set_aside_and_said",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

HOOKS = ROOT / "src/tmux/hooks.rs"
UTIL = ROOT / "src/util.rs"
APP = ROOT / "src/app.rs"

MUTATIONS = {
    # The claim: a Codex config that cannot be read is not read as empty.
    "codex-config-reads-as-empty": (
        HOOKS,
        "            .with_context(|| {\n"
        "                tf!(\n"
        '                    "{path} を読み取れないため、書き換えませんでした",\n'
        "                    path = config_path.display()\n"
        "                )\n"
        "            })?,\n",
        "            .unwrap_or_default(),\n",
    ),
    # The claim: a link is written where it points.
    "link-is-replaced": (
        HOOKS,
        "        Ok(metadata) if metadata.file_type().is_symlink() => {",
        "        Ok(metadata) if metadata.file_type().is_symlink() && false => {",
    ),
    # The claim: a link Operon cannot write through is still written, as before.
    "unwritable-link-fails-the-install": (
        HOOKS,
        "        if let Ok(written) = write_file_atomically(target, contents) {",
        "        if let Ok(written) = Ok::<_, ()>(write_file_atomically(target, contents)?) {",
    ),
    # The claim: the backup is made once, before Operon's first write.
    "backup-refreshed-every-write": (
        HOOKS,
        "    if path.exists() && !backup.exists() {",
        "    if path.exists() {",
    ),
    # The claim: an unusable sidecar is moved aside, not left for a save.
    "sidecar-stays-put": (
        UTIL,
        "    match fs::rename(path, &aside) {",
        "    match Err::<(), ()>(()) {",
    ),
    # The claim: what startup set aside reaches the notice.
    "startup-says-nothing": (
        APP,
        "        for aside in set_aside {\n",
        "        for aside in set_aside.into_iter().take(0) {\n",
    ),
    # The words: the notice names where the file went.
    "notice-hides-the-copy": (
        UTIL,
        "        path = aside.display()\n",
        '        path = { let _ = aside; "" }\n',
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
