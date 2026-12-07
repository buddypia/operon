# Intent: integrate Freehand and add a live local runtime meter

- **Status**: approved
- **Opened**: 2026-12-07

## Problem

The user requested analyzing `~/dev/oss/FreeHand` (arXiv:2612.02442) and fusing its highest-leverage capabilities into Operon for maximum performance, quality, velocity, efficiency, and cost-effectiveness.

Operon supervises Codex CLI, Claude Code, and Antigravity CLI, but:
1. Cannot launch, filter, hook, resume, search, hand off, or Arena-compare **Freehand** (`freehand`), which achieves higher task scores (+5.1 pts), 49% lower cost, and 17–62% faster execution on frontier models.
2. Shows zero live visibility into context window fullness, prompt-cache hit rate, token consumption, or estimated API cost per session or across agents over time — making cache regressions, context bloat, and harness cost differences invisible.

## Who feels it, and when

Every developer running parallel AI sessions in Operon who wants to run Freehand natively alongside Codex/Claude/Antigravity, hand off conversations across them, and see live context/cache/cost efficiency without leaving Operon.

## Desired outcome

1. Freehand (`freehand`) is a first-class built-in agent (`CliProvider::Freehand`) with launch/resume options, official 128×128 icon, WCAG AA palette tokens, quick-launch `+` menu, sidebar CLI filter, Settings readiness, and Arena parallel comparison.
2. Freehand lifecycle hooks (`on_session_start`, `pre_bash`, `post_bash`, `post_turn`) install/remove cleanly in `~/.freehand/config.json` without disturbing user hooks, and Freehand's screen grammar (`›`, `esc to interrupt`) works as fallback.
3. Freehand local sessions (`$FREEHAND_HOME/sessions/<id>/`) are discovered, searchable, recoverable, and support bidirectional cross-CLI handoff with Codex, Claude Code, and Antigravity.
4. A local-only, bounded-read, mtime-cached runtime meter (`src/meter.rs` + `src/app/meter_view.rs`) computes live context %, prompt-cache %, tokens, Freehand self-pruned context edits, and estimated API cost per session (Freehand, Codex, Claude Code) and renders a compact badge in the session header plus a 7-day cross-agent efficiency card on Home.
5. Freehand's unsandboxed nature is respected: it is excluded from read-only background commit-message drafting and knowledge judging, and opens a visible terminal for first-time folder trust prompts.

## Constraints this change inherits

- Local-first: zero network calls, zero telemetry, zero new crates.
- Zero new `unsafe` blocks (`unsafe_blocks` remains 4); zero unwrapped spawns.
- All draw-path code (`src/ui/`, `src/app/meter_view.rs`) stays free of filesystem/subprocess I/O and uses `Palette` roles only.
- Trilingual i18n (`EN_TABLE`/`KO_TABLE` sorted) and `DESIGN.md` WCAG AA contrast tests stay green.
