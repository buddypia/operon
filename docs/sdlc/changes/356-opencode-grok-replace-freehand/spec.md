# Spec: support OpenCode and Grok Build, and remove Freehand

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. Grok Build launches with `--model`, `--effort`, `--permission-mode` or
   `--always-approve` (never both), is given `--session-id <uuid>` at launch,
   resumes with `grok --resume <id>` carrying the same options, refuses the
   options Operon owns, and opens a visible terminal for its folder-trust
   question. Pinned by `grok_356_launch_allocate_and_resume_carry_options`.
2. OpenCode takes its first request through `--prompt`, refuses a model at
   launch (its TUI has none; the field is hidden), is given `-s ses_…` at launch
   and resumes with `--session <id>` only once its database holds the
   conversation. Pinned by `opencode_356_launch_allocate_and_resume`,
   `opencode_356_resume_reads_the_session_from_its_database`, and
   `cli_session_ids_allow_underscores_and_nothing_a_shell_reads`.
3. Grok Build's hooks are written to `~/.grok/hooks/operon-status.json` (a file
   of Operon's own) and removed by deleting it; Claude's script answers and
   stands aside when Grok Build runs it; Grok events map to working, waiting and
   idle. Pinned by `grok_356_hooks_install_into_a_file_of_their_own_and_remove_cleanly`,
   `grok_356_claude_script_stands_aside_in_a_grok_pane`, and
   `grok_356_hook_events_map_to_activity`.
4. Both CLIs' working footers keep a row working. Pinned by
   `opencode_and_grok_356_working_footers_read_as_working`.
5. Both ship a decodable 128×128 official mark and readable palette tokens, and
   Freehand appears nowhere. Pinned by
   `every_launchable_agent_ships_a_decodable_mark`, `every_theme_stays_readable`,
   `design_md_documents_exactly_what_the_app_paints`, and
   `every_supported_cli_can_restore_its_conversation_into_every_cli`.

## Behaviour

- OpenCode and Grok Build are handoff destinations, not sources, and have no
  runtime meter: neither keeps a local transcript file Operon can read.

## Design

- **EXTEND** the provider table: `CliProvider::Freehand` becomes `OpenCode` and
  `Grok`, and every exhaustive match is answered for both, so the compiler
  lists every place a CLI is named.
- Launch options come from the CLIs' own `--help` on this machine (OpenCode
  2.5.1, Grok Build 2.0.21) and their docs as of 2026-12-17, not from memory.
- Grok Build reads Claude Code's hook shape, so its file reuses
  `install_event_groups`. It also runs Claude Code's settings-file hooks, so
  Claude's script leaves when `GROK_HOOK_EVENT` is set.
- OpenCode resumes are checked against its SQLite database, opened read-only
  with the crate already in `Cargo.lock`.

## Policy conformance

| Policy | Applies? | How satisfied |
| --- | --- | --- |
| Local-first, no new crates | Yes | Nothing runs over the network; `rusqlite` was already a dependency. |
| Another product's settings | Yes | Grok hooks go in a file of Operon's own and removal deletes only that file; OpenCode's config is not touched. |
| Draw-path isolation | Yes | The database lookup runs in the resume path, never in a draw. |
| Third-party marks | Yes | Official icons, attributed in `SOURCES.md` and `THIRD_PARTY_NOTICES.md`. |

## Flagged concerns

- **Freehand records in an existing store**: Freehand never shipped, so no
  migration is written; an unknown agent falls back to the Other slot as any
  removed CLI does.
- **OpenCode plugins**: two probes of OpenCode 2.5.1 did not load a plugin
  through project or CLI config, so state comes from the screen rather than
  from a plugin that might silently never run.
- **Grok trust prompt**: its options carry no cursor glyph, so Operon does not
  answer it; the terminal is opened for the person instead.

## Acceptance

- Every test named in Requirements passes, and `cargo fmt --check`,
  `cargo clippy --locked -- -D warnings`, `cargo test --locked` and
  `bash scripts/check-bands.sh` pass.
- `grep -rni freehand src` finds nothing.

## Rejected alternatives

- Keeping Freehand beside the new CLIs: the person asked for it to go.
- An OpenCode plugin for state: not loaded in two probes on the installed
  version (see Flagged concerns).
- Reading Grok Build hooks only through Claude Code's settings file: it would
  depend on a Grok setting the person can turn off and report Grok panes as
  Claude.
