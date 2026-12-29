# Plan: Hybrid prioritization framework and console decision board for backlog

## Goal
1. Replace Operon's ICE-only flat backlog ordering with a Hybrid Decision Framework combining Weighted Scoring (Impact 35%, Urgency 30%, Confidence 15%, Ease 20%), Cost of Delay / WSJF, MoSCoW (`must`, `should`, `could`, `wont`), 2×2 Impact–Effort Quadrant (`quick_win`, `major_bet`, `fill_in`, `defer`), and backward-compatible ICE.
2. Provide an actionable terminal console decision board (`board` with `moscow`, `matrix`, and `status` views plus `--by hybrid|wsjf|ice|quadrant`, `--kind`, `--unclaimed`, `--width`, `--no-color`, `--json`), a single-item decision card (`show`), and explicit MoSCoW triage (`decide`) directly in `scripts/backlog.py`.
3. Sync the new hybrid priority metadata cleanly into the HTML product map (`scripts/change-map.py` and `scripts/change-map/page.js`) with strict allowlist validation and escaping, and update `AGENTS.md` so AI sessions record mid-work/post-generation findings and execute from the decision board consistently.

## Files that change

| File | Role |
|---|---|
| `scripts/backlog.py` | Hybrid scoring engine (Weighted + WSJF + MoSCoW + 2×2 + ICE), `add`/`score`/`list`/`claim` extensions, new `board`/`show`/`decide` commands, CJK-safe console rendering, explicit `wont` auto-claim skip |
| `scripts/change-map.py` | Carry optional `priority`, `urgency`, `wsjf`, `moscow`, `moscow_source`, and `quadrant` fields through `read_backlog()` and `work_of()` with strict validation |
| `scripts/change-map/page.js` | Display `P<priority>`, MoSCoW, and 2×2 quadrant badges in board cards and list view with HTML escaping and legacy fallback |
| `AGENTS.md` | Document how AI sessions record findings with urgency/MoSCoW and use the console decision board |
| `src/tests.rs` | Update hybrid ordering and allowlist tests; add tests for hybrid metrics, `decide` and explicit `wont` skip, console `board`/`show` CJK alignment, and `change-map` metadata passthrough |

## Decisions
- **Hybrid Weighted + WSJF + MoSCoW + 2×2 + ICE over a single formula**: Pure ICE over-weights trivial cosmetic fixes relative to urgent high-impact work, while pure WSJF can over-amplify noisy effort estimates. Weighted Scoring (35/30/15/20) drives the default rank, WSJF surfaces cost-of-delay urgency, MoSCoW answers release/triage scope, the 2×2 matrix gives visual execution shape (Quick Win vs Major Bet), and ICE remains preserved for backward compatibility and `--by ice`.
- **Neutral fallback `U_eff = 5` for legacy ICE-only issues**: Existing backlog issues carry only `<!-- backlog ice: impact=.. confidence=.. ease=.. -->`. Defaulting effective urgency to 5 keeps them immediately rankable and visible on the board without rewriting live GitHub issues or breaking older markers.
- **Skip only explicit `moscow=wont` during auto-`claim`**: Items auto-classified as `wont` purely from low scores remain claimable at the bottom of the queue when nothing higher is left; only items explicitly parked via `--moscow wont` / `decide --moscow wont` are skipped by auto-`claim` (explicit `claim NUMBER` still works).
- **No artificial domain/area silos**: Items stay flat by `kind` (`problem`, `remaining`, `improvement`) and are organized on the console board by decision priority (MoSCoW), 2×2 execution shape, or workflow status.
- **Zero external dependencies and strict non-TTY safety**: `scripts/backlog.py` stays Python 3 standard library only, computes CJK display widths via `unicodedata.east_asian_width`, and emits ANSI color only when stdout is a TTY without `--no-color` or `NO_COLOR`.
