# Third-party notices

Operon's own source code is released under the [MIT License](LICENSE). The
items below are bundled in this repository, or linked into the binary, under
their own terms. The MIT License does **not** apply to them.

## Bundled assets

| Path | What | License |
| --- | --- | --- |
| `assets/fonts/Sarasa*.ttf` | [Sarasa Gothic](https://github.com/be5invis/Sarasa-Gothic) | SIL Open Font License 1.1 — [`assets/fonts/LICENSE-SARASA.txt`](assets/fonts/LICENSE-SARASA.txt) |
| `assets/fonts/SymbolsNerdFontMono-Regular.ttf` | [Nerd Fonts](https://github.com/ryanoasis/nerd-fonts) Symbols Nerd Font Mono v3.5.1, the terminal's icon fallback | MIT, with each aggregated icon set under its own license (CC BY 4.0, Apache 2.0, OFL 1.1, MIT) — [`assets/fonts/LICENSE-NERD-FONTS.txt`](assets/fonts/LICENSE-NERD-FONTS.txt) |
| Phosphor Regular (via `egui-phosphor` on Mac and `assets/fonts/Phosphor.ttf` in the iOS app) | [Phosphor Icons](https://phosphoricons.com) | MIT — [`assets/fonts/LICENSE-PHOSPHOR.txt`](assets/fonts/LICENSE-PHOSPHOR.txt) |
| egui's default fonts (crate `epaint_default_fonts`), linked into the Mac binary | Ubuntu Light, Hack, and egui-icons (five glyphs of emoji-icon-font) | Ubuntu Font Licence 1.0; MIT with the Bitstream Vera licence (Hack); MIT (egui-icons) |
| `assets/agent-icons/*.png` | Application icons of Claude Code, Codex CLI, Antigravity CLI, OpenCode, and Grok Build | **Not covered by the MIT License.** Trademarks and artwork of their respective owners (Anthropic, OpenAI, Google, Anomaly, xAI), shown only to identify the tool a session launches. See [`assets/agent-icons/SOURCES.md`](assets/agent-icons/SOURCES.md). |

Operon is an independent project. It is not affiliated with, endorsed by, or
sponsored by Anthropic, OpenAI, Google, Anomaly, or xAI. "Claude", "Codex",
"ChatGPT", "Antigravity", "OpenCode", "Grok", and "Grok Build" are trademarks
of their respective owners.

## Rust dependencies

Apart from `epaint_default_fonts` (above), whose licence expression also names
OFL-1.1 and Ubuntu-font-1.0, every crate in `Cargo.lock` is licensed under MIT,
Apache-2.0, BSD-2/3-Clause, ISC, Zlib, Unicode-3.0, BSL-1.0, CC0-1.0, Unlicense,
0BSD, or MPL-2.0 (or an `OR` combination of these). None is copyleft in a way that
constrains distributing Operon under the MIT License. To list them:

```sh
cargo metadata --format-version 1 --locked \
  | python3 -c "import json,sys; [print(p['name'], p['version'], p['license']) for p in json.load(sys.stdin)['packages']]"
```
