# Plan: The keyboard and the input method are read by Operon, not winit

- **Spec**: `./spec.md`
- **Status**: approved

## Files that change

| File | Change |
|---|---|
| `src/text_input.rs` | New. `KeyStroke`, `TextInput`, the thread-local queue (`with`, `drain_into`, `set_ime_allowed`, `keyboard_installed`) and `enters_the_ime_owns`. No `unsafe` |
| `src/sys.rs` | Paused surface `unsafe-and-path`. Eight `unsafe extern "C"` method bodies, `install_text_input_impl`, and the safe `install_text_input` with the one new `unsafe` block and its `// SAFETY:` argument |
| `src/main.rs` | Paused surface `unsafe-and-path`. `mod text_input;` and the call to `install_text_input` in the creation closure, with one line on standard error when it returns false |
| `src/app.rs` | `raw_input_hook` appends the queued events; `ui` ends by recording whether a field asked for the input method |
| `src/terminal/engine.rs` | `terminal_vt_events` asks `enters_the_ime_owns` |
| `src/ui/terminal.rs` | `terminal_input_events` and `find_bar_step` ask `enters_the_ime_owns` |
| `src/app/waiting_reply.rs` | `reply_enter_sends` asks `enters_the_ime_owns` |
| `src/tests.rs` | Nine `text_input_366_*` tests and their helpers |
| `docs/features/app-shell/spec.md` | Behaviour 15, the code entry and the inherited decision |
| `docs/features/terminal-pane/spec.md` | The inherited decision about which Enter is sent |
| `docs/features/needs-you/spec.md` | Requirement 7 names `enters_the_ime_owns` |
| `docs/features/index.yaml` | `app-shell` claims `src/text_input.rs` and `src/sys.rs` |
| `docs/features/domains.yaml` | `shell` owns `src/text_input.rs` |
| `docs/sdlc/bands.yaml` | **Proposed, not made**: re-base `unsafe_blocks` from `max 3 4 5 6` to `max 6 7 8 9`, with a comment naming the six blocks. Made only on the person's word |

## Order of work

1. Write the contract in `src/text_input.rs` and the nine tests that drive it with the calls AppKit sends.
2. Write the AppKit half in `src/sys.rs`, wire it in `src/main.rs` and `src/app.rs`, and move the four Enter counts to `enters_the_ime_owns`.
3. Record the feature specs, sweep the guards by mutation, and stop for the person: the plan's approval, the band, and the check with real input methods in the running application.

## Proof of completion

- `cargo fmt --check`
- `cargo clippy --locked -- -D warnings`
- `ulimit -n 4096 && cargo test --locked`
- `python3 docs/sdlc/changes/366-keyboard-read-by-operon/mutations.py`
- `bash scripts/check-bands.sh`
- `bash scripts/check-readiness.sh docs/sdlc/changes/366-keyboard-read-by-operon`
- `bash scripts/check-approvals.sh docs/sdlc/changes/366-keyboard-read-by-operon`
- `bash scripts/check-review.sh --index`
- In the built application: 「한.」, 「한?」, a space, 「한」 then Enter with the Korean input source; a conversion confirmed with Enter with the Japanese one.

## Departures from the plan

- The person approved this plan with 「承認」 on 2026-12-18 (UTC), in answer to
  the report that named the plan, the re-base of `unsafe_blocks`, and committing
  and publishing the branch. The re-base in `docs/sdlc/bands.yaml` was made
  after that word, as the table's last row required, and
  `bash scripts/check-bands.sh` then exits 0.
- Main had moved fourteen commits while the plan waited. The worktree was
  fast-forwarded to `bb53f48` before the first commit; `src/tests.rs` took
  main's additions with the nine tests appended after them, and no other file
  of this change met main's.
- The check with real input methods in the built application was the
  person's. They were asked to type Korean and Japanese in the built
  application and to say whether to merge, and answered 「承認」 on 2026-12-19;
  `state.yaml` records that word and what it answered. The session itself drove
  no real input method.
- The change was opened as 366. Main took 366 for `366-multi-account-profiles`
  while this one waited, and `change_directory_numbers_are_unique` makes the
  second lander move, so this is 367: the directory is
  `docs/sdlc/changes/367-keyboard-read-by-operon` and the tests are
  `text_input_367_*`. The plan above is left as it was judged, so its four
  lines that say 366 name this change. The move was made in the merge of main
  (`1ca480e`), where `src/tests.rs` again took main's additions with the nine
  tests appended after them.
