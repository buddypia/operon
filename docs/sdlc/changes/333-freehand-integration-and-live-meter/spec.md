# Spec: integrate Freehand and add a live local runtime meter

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. Freehand (`freehand`) is supported end-to-end as `CliProvider::Freehand`: launch command builder (`--model`, `--effort`, `--provider`), option-preserving native resume (`freehand --resume <id>`), owned-flag rejection (`-p`, `--print`, `-c`, `--continue`, `--fork`, `--json`), official 128×128 rounded-square icon (`assets/agent-icons/freehand.png`), WCAG AA `agent-freehand` palette tokens across all three themes, tab-strip `+` menu, sidebar CLI filter, Settings tool readiness, Arena mode, and safe exemption from read-only commit-message drafting and background knowledge judging. Pinned by `freehand_333_launch_and_resume_preserve_all_options`, `every_launchable_agent_ships_a_decodable_mark`, `every_theme_stays_readable`, and `builds_a_read_only_draft_command_for_every_agent_operon_launches`.
2. Operon registers and cleanly removes non-blocking status hooks (`on_session_start`, `pre_bash`, `post_bash`, `post_turn`) in `~/.freehand/config.json` while preserving foreign user hooks and settings, and maps all four events to `AgentActivity` readings. Pinned by `freehand_333_hooks_install_remove_and_report_activity` and `removing_hooks_restores_each_settings_file_to_its_foreign_entries`.
3. Freehand sessions under `$FREEHAND_HOME/sessions/<id>/` are discovered per project, searchable, recoverable, parse cleanly via sorted `TRANSCRIPT_VOCABULARY` rules (`<context>` stripped, 0 unclassified records), and support bidirectional cross-CLI handoff. Pinned by `freehand_333_session_discovery_transcript_and_handoff`, `the_transcript_vocabulary_is_well_formed`, and `every_supported_cli_can_restore_its_conversation_into_every_cli`.
4. A zero-network, bounded-read, cached local runtime meter (`src/meter.rs`) computes model pricing, context fullness %, prompt-cache hit %, Freehand self-pruned context edit counts, and 7-day cross-agent efficiency summaries across Freehand, Codex CLI, and Claude Code. Pinned by `freehand_333_runtime_meter_reads_freehand_codex_and_claude_and_aggregates`.
5. The session header renders the live runtime meter badge (warning ink at ≥80% context fullness, localized tooltip breakdown) and Home renders the 7-day cross-agent efficiency card via `src/app/meter_view.rs` using `Palette` roles with zero draw-path filesystem I/O. Pinned by `freehand_333_ui_renders_session_meter_and_home_efficiency_card`, `draw_path_modules_never_spawn_processes_or_touch_filesystem`, and `drawing_code_uses_palette_roles_instead_of_color_literals`.

## Behaviour

- Background polling refreshes per-session meters and 7-day cross-agent stats every 10s focused / 30s unfocused without blocking frames.
- Unchanged transcript files incur zero re-reads via `(len, mtime_ns)` fingerprinting.
- Sessions with no local usage logs yet display nothing (no placeholder clutter).

## Design

Placement verdict: **EXTEND** existing provider/hook/history architecture (`src/cli.rs`, `src/agents.rs`, `src/tmux.rs`, `src/tmux/hooks.rs`, `src/history.rs`, `src/transcript.rs`, `src/store.rs`, `src/theme.rs`, `src/glyphs.rs`) and **ADD** dedicated `src/meter.rs` + `src/app/meter_view.rs` submodules to keep `src/app.rs` and `src/app/screens.rs` within the module-size band. Route `feature`.
