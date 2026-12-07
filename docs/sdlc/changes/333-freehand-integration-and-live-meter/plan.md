# Plan: integrate Freehand and add a live local runtime meter

- **Spec**: `./spec.md`
- **Status**: approved

## Files that change

| File | Change |
|---|---|
| `assets/agent-icons/freehand.png` | normalized 128×128 Freehand macOS icon |
| `assets/agent-icons/SOURCES.md`, `THIRD_PARTY_NOTICES.md` | Freehand icon attribution |
| `DESIGN.md`, `src/theme.rs`, `src/glyphs.rs` | `agent-freehand` WCAG AA tokens and `AGENT_ICON_FREEHAND` |
| `src/config.rs`, `src/store.rs`, `src/main.rs`, `src/util.rs` | `AGENTS`, `ToolStatus.freehand`, meter constants, `mod meter`, Arena branch suffix |
| `src/agents.rs`, `src/knowledge.rs` | Freehand launch/resume/options and safe read-only judge routing |
| `src/cli.rs`, `src/history.rs`, `src/transcript.rs` | `CliProvider::Freehand`, session discovery/recovery/search, journal vocabulary and handoff |
| `src/tmux.rs`, `src/tmux/hooks.rs` | Freehand screen grammar, foreground process detection, and `~/.freehand/config.json` hooks |
| `src/meter.rs` | local runtime meter, pricing/context tables, bounded readers, cache, and 7-day aggregation |
| `src/app/meter_view.rs`, `src/app.rs`, `src/app/screens.rs`, `src/app/launch_menu.rs`, `src/app/session_order.rs`, `src/app/relaunch.rs`, `src/ui/widgets.rs` | background meter refresh, session header meter badge, Home 7-day efficiency card, Freehand UI slots |
| `src/i18n_tables.rs` | sorted EN/KO translations for Freehand and runtime meter strings |
| `src/tests.rs` | `freehand_333_*` tests and updated 4-CLI invariant assertions |
| `docs/features/domains.yaml`, `docs/features/index.yaml` | claim `src/meter.rs` and `src/app/meter_view.rs` |
| `docs/features/app-shell/spec.md` | register `mod meter;` in crate module list |
| `docs/features/home/spec.md` | 7-day cross-agent efficiency card on Home |
| `docs/features/knowledge/spec.md` | route Freehand sessions to read-only knowledge judge CLIs |
| `docs/features/local-data/spec.md` | `ToolStatus.freehand` detection |
| `docs/features/new-session/spec.md` | Freehand launch options, Arena support, and read-only drafter exemption |
| `docs/features/session-column/spec.md` | Freehand CLI filter slot |
| `docs/features/status-detection/spec.md` | Freehand lifecycle hooks and local runtime meter |
| `docs/features/terminal-pane/spec.md` | Freehand `+` menu choice and session header runtime meter |
| `docs/features/history-handoff/spec.md` | Freehand session discovery, transcript vocabulary, and bidirectional handoff |
| `README.md`, `README.ko.md`, `README.ja.md`, `CHANGELOG.md` | document Freehand support and local runtime meter |

## Order of work

1. Add normalized Freehand icon, theme tokens, `CliProvider::Freehand`, launch/resume options, hooks, discovery, transcript parser, and handoff.
2. Add `src/meter.rs` and `src/app/meter_view.rs` with zero draw-path filesystem I/O and background refresh.
3. Update feature catalogue, specs, translations, docs, and `src/tests.rs`; verify `cargo fmt --check`, `cargo clippy --locked -- -D warnings`, `cargo test --locked`, `mutations.py`, `check-bands.sh`, `check-approvals.sh`, and `check-review.sh`.
