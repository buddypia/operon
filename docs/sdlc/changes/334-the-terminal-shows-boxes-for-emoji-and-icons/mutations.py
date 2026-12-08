#!/usr/bin/env python3
"""Change 334's mutation sweep: each claim of the fix, broken, must turn one of
its two guards red. The runner and its rules are scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path("/Users/a13973/dev/buddypia/operon/.worktrees/feature/nerd-font-glyph-fallback")

RUN_SECONDS = 1800

TESTS = [
    "the_system_font_fallback_answers_only_the_terminal",
    "the_terminal_draws_what_an_agent_status_line_prints",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

FALLBACK = ROOT / "src" / "font_fallback.rs"
MAIN = ROOT / "src" / "main.rs"

MUTATIONS = {
    # The claim: a terminal miss reaches the system cascade (emoji draw).
    "terminal-miss-never-reaches-the-system": (
        FALLBACK,
        "let mut insert = self.0.font_for(request)?;",
        "let mut insert = None::<FontInsert>?;",
    ),
    # The claim: only the terminal is answered (the UI keeps one face).
    "ui-miss-reaches-the-system-too": (
        FALLBACK,
        "if *request.family != egui::FontFamily::Monospace {",
        "if false {",
    ),
    # The claim: a found face joins Monospace and no other family.
    "found-face-joins-every-family-asked": (
        FALLBACK,
        ".retain(|entry| entry.family == egui::FontFamily::Monospace);",
        ".retain(|_| true);",
    ),
    # The claim: the provider is installed at all.
    "fallback-never-installed": (
        FALLBACK,
        "ctx.set_font_providers(vec![Arc::new(TerminalFontFallback(\n"
        "        egui_system_font_provider::SystemFontProvider::new(),\n"
        "    ))]);",
        "ctx.set_font_providers(Vec::new());",
    ),
    # The claim: Nerd Fonts icons are in the terminal's chain.
    "no-nerd-fonts-face-in-the-chain": (
        MAIN,
        "fonts_in_family.insert(0, TERMINAL_SYMBOLS_FACE.to_owned());",
        "let _ = TERMINAL_SYMBOLS_FACE;",
    ),
    # The claim: Nerd Fonts precedes egui's icons, which reuse Seti codepoints.
    "nerd-fonts-face-after-eguis-icons": (
        MAIN,
        "fonts_in_family.insert(0, TERMINAL_SYMBOLS_FACE.to_owned());",
        "fonts_in_family.push(TERMINAL_SYMBOLS_FACE.to_owned());",
    ),
    # The claim: the app, not only the test, installs the fallback at startup.
    "startup-skips-the-fallback": (
        MAIN,
        "install_terminal_font_fallback(&creation.egui_ctx);",
        "let _ = &creation.egui_ctx;",
    ),
    # The claim: eframe's fallback for every family stays off.
    "eframes-fallback-reaches-the-ui": (
        MAIN,
        "system_font_fallback: false,",
        "system_font_fallback: true,",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
