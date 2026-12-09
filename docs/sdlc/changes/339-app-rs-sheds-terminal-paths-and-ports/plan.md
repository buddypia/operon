# Plan: app.rs sheds terminal paths and ports

- **Spec**: n/a (`refactor` route: no behaviour changes)
- **Approved**: 2026-12-09 (the person's 「333 承認。他も承認するから全て進めて」, approvals.log)
- **Status**: approved

## The finding

`src/app.rs` is 9494 lines. `perf_322_r6_png_tree_and_palette_caches` holds it
under 9500, and the `largest_module_lines` band's diagnose tier is 9400. So any
change that has to touch `OperonApp` near the frame first has to find lines to
move. Change 337 moved its notice into `src/util.rs` for that reason (ec130c2).
The fixes queued behind this one (the hook Working state, a panicked job's UI
state, sends off the frame) all edit `app.rs`.

Two `impl OperonApp` blocks at the end of the file belong to modules that
already exist:

- The port scan, `request_port_scan`, `session_ports`, `port_origin` and
  `stop_port`, about 120 lines. `src/app/ports_view.rs` already draws what
  those functions return.
- Opening what a session's output names, `resolve_terminal_paths`,
  `navigate_to_file`, `resolve_session_terminal_file`,
  `resolve_session_terminal_path`, `open_terminal_target` and
  `open_terminal_target_external`, about 320 lines.
  `src/app/terminal_paths.rs` already holds the resolver and the menu they use.

## The fix

Move both blocks verbatim, doc comments included, to the end of those modules.
Child modules of `app` read `OperonApp`'s private fields, so no visibility
changes. After the move, only `src/tests.rs` uses the `terminal_paths::*`
re-export in `app.rs`, so it becomes `#[cfg(test)]`, the same as the
`terminal_output` re-export above it. `app.rs` goes from 9494 to 9053 lines.

## Files that change

- `src/app.rs`, `src/app/ports_view.rs`, `src/app/terminal_paths.rs`
- `CHANGELOG.md`, and this change's records

## Verification

- These tests pass unchanged, which shows the moved functions behave the same
  in their new files:
  - the 61 tests that read `src/app.rs`, `ports_view.rs` or
    `terminal_paths.rs` as source;
  - the `open_terminal_target`, `terminal_path` and `port` behaviour tests;
  - `perf_322_r6_png_tree_and_palette_caches`.
- `mutations.py` breaks one line in each new home, the own/elsewhere split of
  a session's ports and the cache of a resolved path. A test catches each one,
  so the tests still guard the code where it now lives.

## Risks

- A source-reading test may look for one of the moved lines in `app.rs`. The
  61 tests that read these files run before the commit.
- The other branches in flight edit `app.rs`, so they merge main after this
  lands.

## What this change does not do

- It does not split `src/app/screens.rs` (9409, also under the cap) or
  `src/tests.rs`. Whether to split `tests.rs` is the person's policy decision.
