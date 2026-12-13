# Plan: production performance and resource optimization

- **Spec**: n/a (`refactor` route — all user-facing behaviour, copy, layout, and durability semantics remain unchanged)
- **Approved**: 2026-12-13 (user's 「최대한 최적화/효율화 시켜줘.」 and 「승인」, approvals.log)
- **Status**: approved

## Summary

Profile-driven runtime CPU, frame-cache, memory, SQLite, subprocess, and font-loading optimizations across Operon's core hot paths with zero new crate dependencies (`Cargo.toml` and `Cargo.lock` untouched) and zero new `unsafe` blocks.

## Files that change

| File | Change |
|---|---|
| `src/util.rs` | Add `FastHasher`, `UnorderedHash`, and `mix_unordered_u64` for zero-allocation steady-frame fingerprinting. |
| `src/app/screens.rs` | Skip empty-query scan/doc hashing in `compute_palette_fingerprint`, hash `keymap.chord_for` without `String` allocations, and hash active doc slice via `FastHasher`. |
| `src/app/session_order.rs` | Replace per-frame sorted `Vec<Uuid>` allocations in workspace sync and sidebar fingerprints with zero-alloc `UnorderedHash`. |
| `src/ui/diff.rs` | Replace per-frame sorted `Vec` allocations and SipHash in `diff_files_fingerprint` with `FastHasher` and `UnorderedHash`. |
| `src/ui/files.rs` | Compute `FileTreeRowCache::ensure` fingerprint with zero heap allocations and build `expanded_set` only on cache miss. |
| `src/ui/markdown_view.rs` | Cache `Bullet`, `Quote`, and `Table` cell galleys (keyed with cell `available_width`) and consolidate `layout_cache.lock()` acquisitions. |
| `src/ui/syntax.rs` | Cache `syntect::highlighting::Theme` in `thread_local!` `THEME_CACHE` and build gutter line numbers in a single pre-sized buffer. |
| `src/ui/terminal.rs` | Share `CachedTerminalLine` via `Arc` in incremental updates, parse SGR parameters on a stack `[u16; 16]` buffer with stream-ordered mixed `;`/`:` flush, scan `0x1b` byte slices, and eliminate `Vec<char>` allocations in `terminal_search_matches` and `terminal_targets`. |
| `src/app/terminal_output.rs` | Use fast 64-bit output hashing and capacity-reusing snapshot cache while keeping `app.session_output: HashMap<Uuid, String>`. |
| `src/knowledge.rs` | Lazily load and incrementally maintain `source_vectors` in `run_project`, stream zero-alloc `cosine_blob` + `BinaryHeap` top-K + `prepare_cached` hydration in search, batch `record_references` in a transaction, and add `PRAGMA synchronous=NORMAL` + `PRAGMA user_version` guard for column migration. |
| `src/knowledge/embed.rs` | Add zero-alloc `cosine_blob` and persist `LlamaBatch<'static>` on `LoadedModel`. |
| `src/knowledge/map.rs` | Flatten `centred` matrix and reuse scratch buffers in `principal_plane`. |
| `src/app/knowledge.rs` | Eliminate redundant per-frame UI clones. |
| `src/exec.rs` | Replace channel `.to_vec()` stream forwarding and 1 ms `poll_pause` floor with shared `Mutex`+`Condvar` stream capture while preserving grandchild grace, timeouts, output limits, and cancellation. |
| `src/tmux.rs` | Parse `TmuxPanes::observation` directly over pane lines without intermediate join and eliminate per-row `Vec`/`String` churn in `parse_ps_cpu_centis` and `parse_extended_ps_rows`. |
| `src/git.rs` | Operate on `&str` token slices with stack buffers in `changed_spans` and `longest_common_subsequence`. |
| `src/main.rs` | Register only active Sarasa font faces in `configure_macos_fonts` (-49.5 MiB `font_data`) and cache `/System/Library/Fonts/{SFNSMono,Apple Symbols}.ttf` bytes in `OnceLock`. |
| `src/tests.rs` | Add 6 `perf_*` benchmark/equivalence tests and 13 `chal1_`/`chal2_` boundary, differential, and concurrency regression tests. |

## Steps

1. Optimize frame-loop fingerprints, Markdown block/table cell caching, and Syntax theme/gutter formatting (M1).
2. Optimize terminal incremental line sharing, stack SGR parsing (preserving mixed `;`/`:` order), byte-slice ANSI scanning, and UTF-8 search/target extraction (M2).
3. Optimize Knowledge SQLite streaming cosine search, lazy `source_vectors`, batched `record_references`, `LlamaBatch` reuse, and flattened `principal_plane` (M3).
4. Optimize subprocess `Mutex`+`Condvar` capture, tmux/ps zero-alloc parsing, git diff word-level LCS slices, and macOS font registration/caching (M4).
5. Add `perf_*` and `chal1_`/`chal2_` tests, verify Before/After `--release` benchmarks, and run all repository gates and mutation checks (M5).

## Proof of completion

- `cargo fmt --check`
- `cargo clippy --locked -- -D warnings`
- `cargo test --locked`
- `bash scripts/check-bands.sh`
- `bash scripts/check-approvals.sh docs/sdlc/changes/347-production-perf-optimization`
- `python3 docs/sdlc/changes/347-production-perf-optimization/mutations.py`
- `bash scripts/check-review.sh --index --all`
- `bash scripts/check-landing.sh HEAD main`
