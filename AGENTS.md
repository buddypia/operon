# Operon

Single-crate Rust macOS app (`eframe`/`egui` 0.37).

- Verify with `cargo fmt --check`, `cargo clippy --locked -- -D warnings`, and `cargo test --locked <filter>`.
- Work in a worktree (`make wt.new BR=feature/<task>`); never commit on `main`.
- Put all `#[test]` functions in `src/tests.rs`.
- Try tmux by hand only as `bash scripts/suite-tmux.sh <command>` (the server is `tmux -L "$OPERON_SUITE_TMUX_SOCKET"`): the server is killed once the command is gone, as it is for `cargo test`. Never start a server with a bare `tmux -L <name>`.
- User-facing copy is Japanese via `tr`/`tf!` with sorted `EN_TABLE`/`KO_TABLE` rows in `src/i18n_tables.rs` (use `with_test_language` in tests).
