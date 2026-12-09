# Plan: an unreadable file is not an empty one

- **Spec**: n/a (`bugfix` route — the finding is below)
- **Approved**: 2026-12-09 (the person's 「承認」, approvals.log)
- **Status**: approved

## The finding

A sweep for one pattern — a file read that fails reading as empty, followed by
a write of that empty over it — found it in two places that hold data nobody
else has a copy of.

1. **The person's Codex config.** Installing hooks reads `~/.codex/config.toml`
   with `fs::read_to_string(..).unwrap_or_default()`, adds its trust entries
   and writes the result back. A config that cannot be read, or holds one byte
   that is not UTF-8, read as empty, so the write replaced the person's model,
   profiles and MCP servers with Operon's few lines. On main the new test's
   install of a config holding one non-UTF-8 byte reports success, having
   written Operon's trust entries over it.
2. **Operon's own files beside the store.** The accounts, the recent launch
   settings, the hook switch, the session column's arrangement and the
   workspace layout each read a file that cannot be parsed as their default and
   leave it where it is; the next save writes that default over it. The store
   itself (`load_store_safely`) and the review notes
   (`load_diff_comments_reporting`) already move such a file aside and say so;
   these five did not, and nothing was said.

The same sweep found two smaller faults in how another product's settings are
written:

3. **A linked config stops being linked.** Every write goes through
   `write_file_atomically`, which renames a temporary file over the path. When
   the path is a link — a config kept in a dotfiles repository — the rename
   replaces the link with a plain file: the CLI still reads it, but the
   repository no longer hears about it, and the next sync can overwrite it.
4. **The backup is refreshed before every write.** `.operon.bak` was copied
   before each write, so after an install and a removal it held Operon's
   install rather than the person's file — the one copy that was meant to give
   their file back. A failed copy was ignored and the write went ahead.

## The fix

- `src/util.rs`: `read_sidecar_or_set_aside(path, max_bytes)` reads one of
  Operon's own files whole (bounded), parses it, and when it was read and is
  past its ceiling or not a `T`, renames it to `<name>.unreadable-<uuid>.json`
  and returns where. A missing or whitespace-only file is not set aside, nor is
  one that could not be opened or read: an I/O error says nothing about the
  bytes, and the next start may read them. A rename that fails leaves the bytes
  in place.
- The five loaders keep their names and results and gain a `_reporting` twin
  that also returns where a file went. `from_state` uses the twins and adds
  「Operon の設定ファイルを読めなかったため、{path} に退避しました。この設定は既定の内容から始まります。」
  to the startup notice, one per file.
- `src/tmux/hooks.rs`:
  - the Codex config: only `NotFound` is empty; any other read error, or bytes
    that are not UTF-8, stops the install with 「{path} を読み取れないため、書き換えませんでした」.
  - `written_path` and `write_settings_file`: a link is written where it
    points (`canonicalize`), and the mode is read from, and put back on, that
    target. A link that leads nowhere, or whose target cannot be written (a
    read-only store, as a Nix profile links its files), is written at the
    link's own path, as every write did before, so the install does not start
    failing where it used to work.
  - `keep_first_backup`: the backup is made once, when there is none, and a
    copy that fails stops the write.

The notices go through the existing notice slot; nothing is laid out or drawn
differently, so there is no screen to agree (`screen: n/a`).

## Files that change

| File | Change |
|---|---|
| `src/util.rs` | `read_sidecar_or_set_aside` |
| `src/agents/accounts.rs`, `src/agents/settings.rs`, `src/ui/session_tree.rs` | `_reporting` loaders over it; the plain loaders only the tests still call are `#[cfg(test)]`, and `load_workspace_layout` is gone |
| `src/tmux/hooks.rs` | `load_hook_settings_reporting`, the Codex read, `written_path`, `write_settings_file`, `keep_first_backup` |
| `src/app.rs` | `set_aside_notice`; `from_state` reports what was set aside |
| `src/i18n_tables.rs` | three strings in EN and KO |
| `src/tests.rs` | `a_codex_config_that_cannot_be_read_is_left_as_it_was`, `a_linked_agent_config_is_written_through_its_link`, `a_link_into_a_place_operon_cannot_write_still_installs`, `an_agent_config_backup_keeps_the_original`, `an_unusable_sidecar_is_set_aside_and_said` |
| `CHANGELOG.md` | Fixed entry |
| `docs/sdlc/changes/337-an-unreadable-file-is-not-an-empty-one/` | state, plan, verification, mutations |

## Risks

| Risk | How it shows up | What catches it |
|---|---|---|
| A file written by a newer Operon that this build cannot parse is set aside | its settings start from defaults, with a notice naming the copy | the same file used to be overwritten with no copy; serde ignores unknown fields, so only a changed type trips it |
| A sidecar read later than startup (a launch reading recent settings) sets a file aside with no notice | the copy is kept; only the words are missing | every loader is first called in `from_state`, which says it; a file that breaks mid-session is rarer than one that broke between runs |
| A backup made by an older build is already Operon's own install | `.operon.bak` stays that copy | no worse than before; the backup is now never replaced, so the next first-time install is kept |
| A Codex config Operon cannot read stops hook install for Codex | the hook row reports the error instead of installing | intended: the person's file is kept; the message names it |
| A link whose target is another link | `canonicalize` resolves the chain; the write lands on the final file | `a_linked_agent_config_is_written_through_its_link` |
| A link into a place Operon cannot write | the link is replaced, as before this change | `a_link_into_a_place_operon_cannot_write_still_installs` |
| A sidecar that cannot be opened at this start (EMFILE, a permission blip) | it reads as its default this run and stays in place | the same as before this change; only a read verdict moves a file |

## What this change does not do

- `cli.rs`'s backup trim, `keymap.rs` and `git/setup.rs` read failures the sweep
  also listed are either cosmetic or already report; they are left.
- The cancellation intents in `app.rs` are a log Operon rewrites from memory,
  not a person's settings; not set aside.
- No ceiling is added to the Codex config read; it had none before.

## Review

An independent review (three lenses, each finding verified by a second agent
trying to refute it) confirmed four defects in the first draft, all fixed:

- An open or read error moved a good file aside. Now only a read verdict
  (past the ceiling, or not a `T`) does.
- A link into a read-only place failed the install on every start, where it
  used to work. Now the write falls back to the link's own path.
- The new i18n rows were not in byte order (the insertion compared escaped
  source text). Moved; `every_translation_table_is_sorted_by_message_id` runs
  with the change's tests.
- The plain loaders had no caller outside the tests, which `clippy -D
  warnings` refuses. `#[cfg(test)]`, and `load_workspace_layout` removed.

Two were refuted: a Codex config read error leaves `hooks.json` written while
`config.toml` is not (before this change the config was overwritten, which is
worse, and the row reports the error); and a race between setting aside and a
save (a save writes atomically, so it never leaves an unparsable file to race
with).
## Departures from the plan

- The notice text lives in `src/util.rs` as `with_set_aside_notice`, beside `read_sidecar_or_set_aside`, not in `src/app.rs`: with 336 merged into main, the two changes together took `src/app.rs` to 9511 lines, and `perf_322_r6_png_tree_and_palette_caches` (change 322) holds it under 9500. CI caught it on the merged head. The helper also appends to the notice, so `src/app.rs` ends at 9494. The `notice-hides-the-copy` mutation moved with it and is still caught by `an_unusable_sidecar_is_set_aside_and_said`.
