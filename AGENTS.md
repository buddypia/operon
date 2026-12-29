# Operon

Single-crate Rust macOS app (`eframe`/`egui` 0.37).

- Verify with `cargo fmt --check`, `cargo clippy --locked -- -D warnings`, and `cargo test --locked <filter>`.
- Work in a worktree (`make wt.new BR=feature/<task>`); never commit on `main`.
- Keep a change's record with `python3 scripts/change.py {new,approve,verify,close,check}`; never type a digest into `verification.yaml` or an `approve` line into `approvals.log` (other verdicts are added by hand, as the header of `scripts/check-approvals.sh` says).
- Find where a change goes with `python3 scripts/find-code.py "<what should change>"` (any language; the sentence goes to an outside API, so nothing private), then confirm by reading.
- Put all `#[test]` functions in `src/tests.rs`.
- Try tmux by hand only as `bash scripts/suite-tmux.sh <command>` (the server is `tmux -L "$OPERON_SUITE_TMUX_SOCKET"`): the server is killed once the command is gone, as it is for `cargo test`. Never start a server with a bare `tmux -L <name>`.
- User-facing copy is Japanese via `tr`/`tf!` with sorted `EN_TABLE`/`KO_TABLE` rows in `src/i18n_tables.rs` (use `with_test_language` in tests).
- Record mid-work/post-generation issues, leftovers, and improvements via `python3 scripts/backlog.py add --title ... --kind problem|remaining|improvement --impact 1-10 --urgency 1-10 --confidence 1-10 --ease 1-10 [--moscow must|should|could|wont] --source <change> --body ...` (public repo: no secrets or private paths).
- Triage and execute backlog work via `python3 scripts/backlog.py board` (`--view moscow|matrix|status`, `--by hybrid|wsjf|ice|quadrant`), `show <N>`, `decide <N> --moscow ...`, `claim [N]`, and `done <N> --ref <sha>`.
- Comments still cite documents that commit b27e4b7 removed: REVIEW.md, the README and lessons of docs/sdlc, the skills, agents and rules of .claude, and the evals. Do not search for them; read one with `git show b27e4b7^:<path>`.
