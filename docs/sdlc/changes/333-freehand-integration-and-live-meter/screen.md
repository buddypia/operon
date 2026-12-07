# Screen: Freehand integration and live runtime meter

- **Status**: approved

## Layout additions

1. **Session pane header** (beside existing status chip, branch, and listening ports badge):
   - Compact muted readout: `· 48K (5%) · 92% cache · $0.42`
   - Shifts to `palette.warning` when context fullness reaches `>= 80%`.
   - Hover tooltip shows model, context ratio, calls/input/output tokens, prompt cache %, estimated API cost, and (for Freehand) self-pruned context edit count.
   - Omitted cleanly when no local usage reading exists.
2. **Home dashboard** (below status metric tiles, above recent sessions):
   - Compact neutral `card_frame` titled 「直近 7 日間のエージェント効率」 with muted subtitle 「ローカルログ集計（API 単価換算）」.
   - One row per active harness (`Freehand`, `Codex CLI`, `Claude Code`), leading with its 16×16 vendor icon, showing session count, input tokens, prompt cache hit % (`palette.success` at `>= 75%`), Freehand autonomous prune count (`palette.info` when `> 0`), and right-aligned total + per-session average USD cost.
   - Omitted cleanly when no local logs exist in the 7-day window.
3. **Session sidebar CLI filter, tab `+` menu, Launch sheet, Settings → Agents, Arena mode**:
   - Adds Freehand with its normalized 128×128 rounded-square icon (`assets/agent-icons/freehand.png`) and WCAG AA verified `agent-freehand` palette tokens (`#E879B9` dark, `#A6266E` light, `#FF99D6` high-contrast).
