# Plan: Read OpenCode SQLite conversations safely and clarify Grok Build limits

## Goal
1. Scan OpenCode sessions and read full conversation turns directly from OpenCode's read-only local SQLite database (`OPENCODE_DB` or `~/.local/share/opencode/opencode.db`), supporting both `session_v2`/`session_message` and legacy `session`/`message`/`part` schemas for Handoff-from and incremental knowledge collection.
2. Bound discovery queries against multi-gigabyte cross-project databases (`WHERE directory = ?1 ORDER BY time_updated DESC LIMIT ?2` with `SELECT DISTINCT directory LIMIT 5000` and per-directory `canonicalize()` caching).
3. Classify SQLite read errors distinctly (`OpenCodeReadError::{TooLarge, NotFound, Transient}`) so `SQLITE_BUSY`, `SQLITE_LOCKED`, and transient I/O errors skip and retry on the next knowledge run instead of persisting `TooLarge` or `Unreadable`, and never silently drop rows with `rows.flatten()`.
4. Keep Grok Build as resume/destination-only, skip it in knowledge collection, refuse handoff-from with a clear localized reason, and display OpenCode DB status and Grok Build support status in Settings → エージェント and CLI session views.

## Files that change

| File | Role |
|---|---|
| `src/cli.rs` | `OpenCodeDbStatus`, `normalize_opencode_epoch`, `detect_opencode_db_status*`, directory-filtered `scan_opencode_cli_sessions_in`, `scan_grok_cli_sessions_in` |
| `src/history.rs` | `OpenCodeReadError`, `read_opencode_conversation_classified_in`, `read_opencode_conversation_in`, `read_opencode_session_stamp_in`, `opencode_db_path_for_session*`, `materialize_opencode_transcript`, Grok refusal |
| `src/knowledge.rs` | Skip Grok Build; use OpenCode session stamp and skip on `OpenCodeReadError::Transient` or busy stamp failure |
| `src/app.rs` | Track `opencode_db_status`, refuse Grok handoff-from, resolve OpenCode DB fallback for managed sessions, guard Claude registry correction to Claude only |
| `src/app/screens.rs` | Display OpenCode DB status and Grok Build non-support in Settings → エージェント and CLI sessions UI |
| `src/i18n_tables.rs` | Add 13 sorted EN/KO translation rows for OpenCode/Grok status and error messages |
| `README.md`, `README.ko.md`, `README.ja.md` | Mark OpenCode `Hand off from` as supported; keep Grok Build unsupported |
| `docs/MANUAL.md`, `docs/MANUAL.ko.md`, `docs/MANUAL.ja.md` | Update Section 6 cross-CLI handoff documentation |
| `docs/features/history-handoff/spec.md`, `docs/features/knowledge/spec.md`, `docs/features/settings/spec.md` | Record OpenCode SQLite and Grok Build behaviour |
| `src/tests.rs` | Port 3 tests (`opencode_174_*`, `grok_174_*`) and add 2 regression tests for directory filtering/limit and transient SQLite lock handling |

## Decisions
- Filtered OpenCode SQLite scans strictly by `directory = ?1` with SQL `LIMIT` and cached `canonicalize()` per distinct directory string to avoid full-table scans and per-row `realpath` overhead on multi-GB databases.
- Separated `OpenCodeReadError::Transient` from `TooLarge` and `NotFound` so busy/locked databases never permanently poison knowledge conversation state.
- Left Section 3 live Conversation panel docs unchanged because live panel parsing was not expanded in this change.
