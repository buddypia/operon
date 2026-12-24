#!/usr/bin/env python3
"""Mutation sweep for change 391. Runner and rules: scripts/mutation_sweep.py.

The guard makes a real text document, marks it as AppKit does and hands it over
through a view of its own, so none of these needs a window or an input method.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["text_input_391_the_document_says_its_text_cannot_be_read_back"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

SYS = ROOT / "src/sys.rs"

MUTATIONS = {
    "the-mark-stays-on-the-document": (
        SYS,
        "    if !document.is_null() {\n        TSMRemoveDocumentProperty(",
        "    if document.is_null() {\n        TSMRemoveDocumentProperty(",
    ),
    "another-mark-is-taken-off": (
        SYS,
        'u32::from_be_bytes(*b"dapy")',
        'u32::from_be_bytes(*b"udoc")',
    ),
    "the-document-is-looked-for-before-it-is-made": (
        SYS,
        '    msg_send_0(context, sel_registerName(c"activate".as_ptr()));\n',
        '    msg_send_0(context, sel_registerName(c"inputContext".as_ptr()));\n',
    ),
    "the-window-keeps-the-mark": (
        SYS,
        "    withdraw_document_access(view);\n    true\n",
        "    let _ = view;\n    true\n",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
