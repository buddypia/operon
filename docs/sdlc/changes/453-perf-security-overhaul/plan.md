# Plan: Radical performance and security overhaul across host, viewer, remote E2EE, relay, PWA, and iOS

## Goal
1. Harden every local and remote security boundary (private `0700`/`0600` store and managed account directories, fail-closed API key resolution with stdin-delivered tmux secrets, strict external URL/Markdown/WebView scheme allowlists, hook/statusline env scrubbing and `lstatSync` ownership checks, git ref option-injection guards, prompt-template containment, bounded YAML/LaTeX/tar/SVG/image parsers, E2EE sequence/serialization/zeroization/redaction, `O_NOFOLLOW` remote file containment, APFS case-folded path blocking, `COOP`/`CORP` headers, `CF-Connecting-IP` rate-limit bucketing, and `SendPrompt` terminal guards).
2. Remove quadratic/N+1/hot-path bottlenecks across rendering, viewers, git, file scanning, CLI session discovery, SQLite/embedding knowledge indexing, remote polling, and relay Web Push dispatch without adding `unsafe` blocks, top-level modules, or dependencies.

## Files that change

| File | Role |
|---|---|
| `src/store.rs` | Create store parent dirs at `0700`, temp files at `0600`, and add `write_file_atomically_no_sync` for auxiliary caches |
| `src/sys.rs` | Allowlist external URLs and WebView navigations, enforce `nonPersistentDataStore` + JS-off local HTML preview, and fix completion block flags without adding `unsafe` |
| `src/agents/accounts.rs` | Create managed Plan dirs at `0700` and fail closed via `resolve_account_variables_with` |
| `src/tmux.rs` | Expand `MANAGED_TMUX_ENV_KEYS` and pass API keys via `tmux source-file -` (`tmux_set_environment_script`) instead of argv |
| `src/tmux/hooks.rs` | Bound hook listener worker pool, read `endpoint.env`, and scrub hook socket env in `statusline_script` |
| `src/tmux/opencode_hook.js` | Validate endpoint dir/file ownership, mode, and size via `lstatSync` before reading |
| `src/git.rs` | Guard branch/ref names against leading-`-` option injection, contain prompt templates, read `.git/HEAD` directly in `git_branch`, synthesize untracked diffs in pure Rust, and consolidate `read_git_changes` |
| `src/git/ports.rs` | Cache project worktree listings by `.git`/`.git/worktrees` mtime with short TTL |
| `src/git/pr_feedback.rs` | Resolve GitHub owner/repo from `git remote get-url origin` and parallelize CI log + inline comment fetches |
| `src/files.rs` | Add `visit_with_limits_typed` to reuse `DirEntry::file_type()` and prune excluded directories before path allocation |
| `src/cli.rs` | Parallelize native CLI provider discovery, add tail seek probe and byte pre-filter, and early-exit Codex discovery when `session_meta` cwd mismatches |
| `src/exec.rs` | Cache `on_path` resolutions per `(PATH, program)` |
| `src/history.rs` | Batch OpenCode `part` rows in one query with legacy schema fallback |
| `src/knowledge.rs` | Add SQLite tuning PRAGMAs, session indexes, slim `prune()`, and production `Exemplars` caching |
| `src/knowledge/embed.rs` | Reuse one `LlamaContext` per 64-text window with `clear_kv_cache()` (zero `unsafe`) and cache `SharedEmbedder` exemplars |
| `src/meter/plan_usage.rs` | Cache `PlanFacts` by `(path, mtime, len)` and write cache without redundant fsync |
| `src/markdown.rs` | Enforce O(N) inline parser closing-marker bitmask and expose `is_safe_markdown_url` |
| `src/viewer/structured.rs` | Replace recursive `YamlLoader` with iterative bounded `BoundedYamlReceiver` (no alias expansion) |
| `src/viewer/latex.rs` | Bound LaTeX recursion depth (`LATEX_MAX_DEPTH`) and token count (`LATEX_MAX_TOKENS`) |
| `src/viewer/archive.rs` | Clamp tar entry seeks to `file_len` and use bounded image decoding |
| `src/viewer/svg.rs` | Account for `<polyline>`/`<polygon>` vertices in `segs_budget` |
| `src/viewer/media_pdf.rs` | Provide async per-page text lookup and `search_revision` tracking |
| `src/util.rs` | Add `decode_image_bounded` (`8192x8192`, `64 MiB`) |
| `src/remote/config.rs` | Redact secrets in `Debug` and zeroize on `Drop` |
| `src/remote/crypto.rs` | Zeroize key/secret buffers, redact `PairingOffer` `Debug`, pre-expand `Aes256Gcm`, and add `key_bytes_are_zero` test helper |
| `src/remote/ui.rs` | Block APFS case-folded system/credential dirs and home dotfiles via `is_blocked_remote_project_path_with_home` |
| `src/remote/agent_view.rs` | Add clean-line fast path and expand secret redaction (multi-KV, JSON/YAML/TOML, HTTP headers, webhooks) |
| `src/remote/bridge.rs` | Enforce `O_NOFOLLOW` file opens, constant-time `pairing_code` checks, duplicate `client_id` rejection, `SendPrompt` terminal/control guards, shallow capture, hash-skip cache, and 2s inbox cache |
| `src/terminal/engine.rs` | Add `for_each_plain_line` helper |
| `src/terminal/manager.rs` | Expose `for_each_plain_line` |
| `src/terminal/render.rs` | Avoid cloning `input.events` outside pointer/focus events |
| `src/app.rs` | Wire bounded caches, `DiffHunkApplied` async result, and `O(N)` visible session sync while staying below 9,400 lines |
| `src/app/agent_snapshot.rs` | Use `write_file_atomically_no_sync` for snapshot cache |
| `src/app/browser.rs` | Set `local_preview` isolation, handle `file://` external opens, and cache HTML fallback summary |
| `src/app/file_viewer.rs` | Use bounded image decoding, total markdown asset budget, and `Arc<RenderedMarkdown>` |
| `src/app/meter_view.rs` | Compute meter tooltip lazily inside `on_hover_ui` |
| `src/app/screens.rs` | Remove duplicate timeline sync/clones and run diff hunk actions asynchronously |
| `src/app/session_activity.rs` | Cache canonicalized paths in `server_sessions_for` with TTL/cap |
| `src/app/terminal_output.rs` | Short-circuit unchanged terminal search and precompute normalized prompt turn keys |
| `src/app/terminal_paths.rs` | Swap active terminal path cache in O(1) and bound entries per session |
| `src/ui/file_viewer.rs` | Batch checkerboard rendering into one mesh, hoist hex page requests, and cache archive/PDF views |
| `src/ui/files.rs` | Measure tree labels on hover only and add `file_tree_rows_cached_rooted` |
| `src/ui/markdown_view.rs` | Guard links with `is_safe_markdown_url`, share `Arc<RenderedMarkdown>`, and cache inline LaTeX ASTs |
| `src/ui/session_tree.rs` | Use linear hash-map rank lookups for >16 items and rooted file-tree row cache |
| `src/i18n_tables.rs` | Add sorted EN/KO translations for the 5 new user-facing error strings |
| `relay/public/crypto.js` | Zeroize handshake `ikm`, enforce same-origin `parsePairingUri`, validate safe integer `seq`, and serialize tx/rx chains |
| `relay/public/app.js` | Serialize send/receive queues, pass `location.origin`, and prompt before overwriting an existing pairing |
| `relay/public/i18n.js` | Add `replacePairingConfirm` in ja/en/ko |
| `relay/src/index.ts` | Emit `COOP`/`CORP` headers, bypass auth only for static non-sensitive assets, and cache `jti` revocation for 5s |
| `relay/src/auth.ts` | Derive `clientIpHash` solely from `CF-Connecting-IP` |
| `relay/src/channel_do.ts` | Raise `AUTH_GLOBAL_MAX_FAILS` to 200 (60s cooldown), cache revoked JTIs, and parallelize Web Push wakeups |
| `relay/src/webpush.ts` | Cache VAPID keys (cap 8) and zeroize raw private key bytes |
| `relay/tests/crypto.test.mjs` | Test parallel `encryptBytes`, serialized `decryptBytes`, `MAX_SAFE_INTEGER`, and same-origin `parsePairingUri` |
| `relay/tests/auth.test.mjs` | Test `COOP`/`CORP`, ignored `X-Forwarded-For`, and global limit 200 behavior |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteCrypto.swift` | Enforce `UInt64.max` `sequenceOverflow` and zeroize derived/ephemeral key buffers |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/SecurityHardeningTests.swift` | Test `UInt64.max` throws `.sequenceOverflow` |
| `ios/OperonRemoteApp/Views/RemoteFilePreviewSheet.swift` | Protect preview temp files with `.completeFileProtection` and fail closed if content rule compilation yields `nil` |
| `ios/OperonRemoteApp/Views/RootView.swift` | Purge preview temp files on appear/background |
| `ios/OperonRemoteApp/RemoteConnectionManager.swift` | Purge preview temp files on startup |
| `docs/REMOTE_PROTOCOL.md` | Document updated rate-limit tuning and change 453 hardening |
| `src/tests.rs` | Add `sec_453_*`, `model_check_453_*`, and `perf_453_*` verification tests |

## Decisions
- Kept `PRAGMA user_version = 1` and `CREATE TABLE IF NOT EXISTS` in `src/knowledge.rs` because `chal2_b5_database_open_migration_layout_and_record_references_atomicity` asserts `user_version == 1` and expects `layout` recreation on reopen.
- Reused `LlamaContext` across up to 64 texts per `embed_window` call with `clear_kv_cache()` instead of storing a self-referential context inside `LoadedModel`, preserving zero new `unsafe` blocks.
- Set `AUTH_GLOBAL_MAX_FAILS = 200` with `AUTH_GLOBAL_COOLDOWN_SEC = 60` in `relay/src/channel_do.ts` (while keeping per-IP `5 / 900s`) so noisy distributed failures do not lock out legitimate logins.
- Enforced fail-closed `resolve_account_variables_with` on the background launch path while keeping UI-thread `account_ready_to_launch` free of Keychain subprocess calls.
- Kept zero new dependencies, zero new `unsafe` blocks (`8`), zero new top-level modules (`28`), and `src/app.rs` (`9375` lines) below `9400`.
