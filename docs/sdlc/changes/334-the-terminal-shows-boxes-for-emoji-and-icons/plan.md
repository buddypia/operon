# Plan: the terminal shows boxes for emoji and icons

- **Spec**: n/a (`bugfix` route — the bug report is below)
- **Approved**: 2026-12-08
- **Status**: approved

## The bug report

The person, with a screenshot of the Antigravity CLI's status line inside an
Operon terminal: 「これフォントの問題？cmuxなどターミナルでは文字化けしないんだけど、
operonで起動したら文字化けしてしまう。原因を突き詰めて恒久対応して」. After a first
draft that checked coverage of the status line's own emoji: 「そんな一部的な絵文字の
網羅性を検証は一時対応だよ。恒久対応して欲しい。」

The boxes stood where the status line prints 💎 🌿 🤖 🟢 ♊
(`~/.gemini/antigravity-cli/statusline_2line.c`).

## Root cause

Change 295 moved to egui 0.37. In 0.31 `FontDefinitions::default()` put
`NotoEmoji-Regular` and `emoji-icon-font` in the Monospace chain; 0.37 puts
them there only under the `monochrome_emoji_fonts` feature, which Operon does
not enable, and change 295 deliberately left eframe's `system_fonts` (the OS
fallback) off so the UI keeps a single Sarasa face. The terminal's chain was
left with Sarasa, Hack, Ubuntu Light, egui's five icons and SF Mono, and every
character none of them has — any emoji, any Nerd Fonts icon — became a box. A
terminal app does not keep such a list: it asks the system's font cascade
(CoreText on macOS) for any character its font lacks, which is why cmux shows
them.

Measured (fontTools over every face in the chain): of the status line's
missing marks, 🤖 and 🟢 are in no bundled face, not even egui's optional
emoji fonts, so turning that feature back on would have been the partial fix
the person rejected.

## The fix

1. **The system cascade, for the terminal only** (`src/font_fallback.rs`).
   `install_terminal_font_fallback` installs egui's `FontProvider`
   `egui_system_font_provider::SystemFontProvider` (fontique over CoreText)
   wrapped in `TerminalFontFallback`, which answers a Monospace miss and
   nothing else, and keeps the found face out of every other family. Startup
   installs it in the `run_native` creation closure and sets
   `system_font_fallback: false`, so eframe does not add its own provider for
   every family. The crate turns on epaint's `color_fonts`, which draws Apple
   Color Emoji's `sbix` bitmaps.
2. **Nerd Fonts icons from a bundled face.** A private-use codepoint means
   whatever the face that defines it says: asking the system for a face with
   U+F418 was measured to return Uchen and Wingdings 3. Terminal apps that draw
   Nerd Fonts icons out of the box (WezTerm, Ghostty) ship Symbols Nerd Font
   Mono; Operon bundles v3.5.1 (`assets/fonts/SymbolsNerdFontMono-Regular.ttf`,
   unmodified) and places it third in the Monospace chain, after the two
   Sarasa faces and before egui's icons, which reuse Seti codepoints
   (U+E61F, U+E624).

The UI chain is untouched: Sarasa UI J, Phosphor, Apple Symbols.

## Files that change

| File | Change |
|---|---|
| `src/font_fallback.rs` | new: `install_terminal_font_fallback`, `TerminalFontFallback`, `add_terminal_symbols_face`, `TERMINAL_SYMBOLS_FACE` |
| `src/main.rs` | module; the creation closure installs the fallback; `system_font_fallback: false`; the symbols face third in Monospace |
| `Cargo.toml`, `Cargo.lock` | `egui_system_font_provider = "0.37"`; new in the lock: egui_system_font_provider, fontique, objc2-core-text, parlance, poll-promise, roxmltree, sys-locale, unicode-script, yeslogic-fontconfig-sys (vello_cpu, for `color_fonts`, was already locked) |
| `assets/fonts/SymbolsNerdFontMono-Regular.ttf`, `assets/fonts/LICENSE-NERD-FONTS.txt`, `THIRD_PARTY_NOTICES.md` | the bundled face and its notices |
| `src/tests.rs` | `the_system_font_fallback_answers_only_the_terminal`, `the_terminal_draws_what_an_agent_status_line_prints` |
| `docs/features/app-shell/spec.md`, `docs/features/domains.yaml`, `docs/features/index.yaml` | the font chain and the new module |
| `docs/sdlc/changes/334-…/` | state, plan, approvals, mutations, verification |

## Order of work

1. Measure which faces cover which marks; find the 0.31 → 0.37 chain change.
2. The terminal-only provider; measure that the emoji resolve, two cells wide.
3. Measure private-use lookups through the system; bundle Nerd Fonts instead.
4. The two tests; `mutations.py` breaking each claim.

## Risks

| Risk | How it shows up | What catches it |
|---|---|---|
| A system face reaches the UI | a UI glyph from another face, the baseline drift change 295 removed | `the_system_font_fallback_answers_only_the_terminal`; the startup source check |
| Emoji misplace the grid | text after an emoji shifted | measured: Apple Color Emoji advances exactly two cells, asserted in the test |
| A full-em icon is wider than its one tmux column | text after a Nerd Fonts icon shifts one cell | accepted, as for Sarasa J's ↻ and ◕ today: snapping to the grid would overlap ↻ with the next character. A separate change if wanted |
| First lookup blocks | a pause when the first emoji appears | fontique enumerates on a background thread from startup; egui asks once per (family, character) |
| Licence of the bundled face | — | MIT plus each icon set's own licence, listed in `LICENSE-NERD-FONTS.txt`; Font Logos is marked "unlicensed" upstream, the same face WezTerm and Ghostty ship |

## Proof of completion

The named tests pass, `mutations.py` catches every mutation, the three gates
pass, CI green on the branch head, `/Applications/Operon.app` replaced after
landing.

## Departures from the plan
