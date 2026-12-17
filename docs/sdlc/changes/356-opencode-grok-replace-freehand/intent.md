# Intent: support OpenCode and Grok Build, and remove Freehand

- **Status**: approved
- **Opened**: 2026-12-17

## Problem

Freehand (change 333, unreleased) shows up in the session list filter, the `+`
menu and the icon set, but it is not a CLI the person uses. Two CLIs they do
want to run beside Codex, Claude Code and Antigravity — OpenCode (`opencode`)
and xAI's Grok Build (`grok`) — cannot be launched, filtered, resumed or
recognised by Operon at all.

## Desired outcome

1. Freehand is gone from every surface: provider, launch menu, filter, icon,
   palette tokens, hooks, history, meter and copy.
2. OpenCode and Grok Build are built-in agents with their official icons,
   palette tokens, a filter slot each, launch options taken from their current
   CLIs, conversation IDs allocated at launch, resume by ID, Arena runs and
   handoff as a destination.
3. Grok Build's state comes from its lifecycle hooks; OpenCode's from the
   screen, since its hooks are code plugins rather than commands.

## Constraints this change inherits

- No new crates, no network calls at runtime.
- Japanese source copy with sorted EN/KO rows; WCAG AA palette tokens in all
  three themes; draw-path code stays free of I/O.
