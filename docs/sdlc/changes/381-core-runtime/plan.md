# Plan: The core runtime waits on nothing it does not need

- **Spec**: `./spec.md`
- **Status**: approved

## Files that change

| File | Change |
|---|---|
| `src/tmux/connection.rs` | New: the open connection, what is asked over it, which servers get one, and when a child answers |
| `src/tmux/observer.rs` | New: which sessions a poll reads again, and the last screen of one that ended |
| `src/tmux.rs` | Every question goes through `run_tmux`; the poll moves to the observer; no watcher on an old server |
| `src/tmux/hooks.rs` | Hooks start `/bin/bash --posix`; a new enough Claude Code starts the script with no shell in between; the usage reader's command is quoted for Claude Code and Antigravity |
| `src/terminal/manager.rs` | Threads per pane for writing, reading and history; prefixes; repaint pacing; input passed on before a pane is let go of |
| `src/terminal/engine.rs` | History that follows tmux's, with the view and the selection found again by their text; key encoding, paste encoding |
| `src/terminal/render.rs`, `src/ui/terminal.rs` | Rows laid out again only when they changed; keys a pane is sent |
| `src/text_input.rs` | Who a composition belongs to, and a frame of its own for a chord that moves the keyboard |
| `src/exec.rs` | tmux and git by path, streams with piped input, a terminal's client ended at once, how much of a terminal's input is unread |
| `src/meter.rs`, `src/app/meter_view.rs`, `src/cli.rs` | Read on from where the last reading stopped; the branch when its hint changed, a turn ended or the last look is 30 s old |
| `src/git.rs` | A rollback point's number comes from the refs, so none replaces an earlier one |
| `src/app.rs`, `src/app/screens.rs`, `src/app/session_order.rs`, `src/app/agent_snapshot.rs`, `src/app/launch_projects.rs`, `src/app/terminal_output.rs`, `src/app/waiting_reply.rs`, `src/app/working_time.rs` | Wake when something is due; list rows in view only, and the waiting ones without a search for each; the find bar inside its pane; a drop or a paste after what is half typed |
| `src/app/relaunch.rs` | The terminal of a hung CLI is ended in the background, then the session is restored |
| `src/app/project_groups.rs`, `src/app/project_rename.rs` | An Escape that ends a conversion ends nothing else |
| `src/remote.rs`, `src/remote/ui.rs` | The phone is told what changed at most every 250 ms, and of the answer to its own request at once |
| `src/i18n_tables.rs` | One message in Korean and English |
| `src/tests.rs` | The tests named in the spec, and the ones there that had to follow the code |
| `CHANGELOG.md`, `docs/features/domains.yaml`, `docs/features/index.yaml` | The behaviour, and the two new modules in the map |
| `docs/features/status-detection/spec.md`, `docs/features/terminal-pane/spec.md`, `docs/features/app-shell/spec.md`, `docs/features/session-column/spec.md`, `docs/features/needs-you/spec.md`, `docs/features/session-lifecycle/spec.md`, `docs/features/worktrees/spec.md`, `docs/features/settings/spec.md`, `docs/features/project-list/spec.md` | What each feature does now |

## Order of work

1. Measure the running application and list what it starts, waits for and draws again.
2. The connection, then the observer on top of it.
3. The pane's threads, its history, and its keys.
4. What is drawn, and when the window wakes.
5. Transcripts and branches.
6. Input methods: ownership of a composition, checked with the real Korean and Japanese input methods.
7. Rounds of independent review until one finds nothing that matters, each finding reproduced before it is fixed.
8. The same tests on older tmux releases.

## Proof of completion

- `cargo fmt --check`
- `cargo clippy --locked -- -D warnings`
- `cargo test --locked`
- `python3 docs/sdlc/changes/381-core-runtime/mutations.py`
- `cargo test --locked -- runtime_381` with tmux 3.6a, built with the address sanitizer, first on the `PATH`, several times over: the tests pass and its server stays up. The same on 3.2a, where only Ctrl+Enter may fail
- The release build and the one of the base commit side by side, a terminal on screen, with 12 sessions (4 writing) and 40 (8 writing): processor time of the application and its children, and process starts per second
- In the release build, through the real Korean and Japanese input methods and the ABC layout: a terminal pane, the command palette and the text of a new session, read back from the program or the store
- `bash scripts/check-bands.sh`
- `bash scripts/check-readiness.sh docs/sdlc/changes/381-core-runtime`
- `bash scripts/check-approvals.sh docs/sdlc/changes/381-core-runtime`
- `bash scripts/check-review.sh --index`

## Departures from the plan

- Not planned: servers older than tmux 3.7 get no control client. Running the tests on 3.6a took the whole server down now and then; the sanitizer named two null pointers in tmux itself, both guarded from 3.7 on.
- Not planned: `assume-paste-time`. On 3.6a a Ctrl+B typed right after a committed syllable arrived twice, every time; with the option at 0 it arrives once.
- The wait for a pane's last input was first a fixed 2 seconds. On a loaded machine it cut a 1.7 MB paste at 1.2 MB, so it now lasts as long as the input is going in, and 10 seconds without any progress end it: 2 were still too few when the machine ran 140 processes at once.
- Found while proving the order of input: until tmux's client had made its terminal raw, a Return arrived as a line feed and Ctrl+C ended the client. What is typed now waits for the client's first drawing.
- Found the same way: for the first moments after a session is shown its input goes by `send-keys`, which could pass, or be passed by, what the new pane was given. Each now waits for the other.
- Found in review: a client that stepped onto the connection's session with tmux's own next or previous key was let go, which threw the person out of tmux. It is now sent on. A hook runs for the client used last and not for the one it is about, so the hook names that one.
- Found in review: an Operon that did not end in order lost a session's own prefix, and one the person had set to `None` was given back to them. The session now remembers what was taken off it.
- Found on 3.6a under load: a long paste in Korean lost a syllable now and then. tmux drops a character whose second part is not there within its `escape-time`, 10 ms, and a write that does not fit into the terminal is read up to where it stopped. Input now goes in whole characters and keys, which holds on every version and for a person who set `escape-time` to 0.
- Letting go of a pane first asked tmux two questions to know that it had read everything. That took two processes and failed when they could not start in time. The kernel says how much is unread.
- Found in review: two mutations were red for another reason than their own, one of them because it did not compile. Both were mended, and each line of the sweep was read for the test it names.
- Found by the full suite on a loaded machine: what was typed before a pane was there had piled up past 16 KB, and tmux refused it ("command too long"). A first prompt of some five thousand Korean or Japanese characters never started its agent for the same reason, before this change too. Such a command now goes in through standard input.
- Found by running the tests in four processes at once: tmux also refuses more than a thousand arguments with the same words, which some hundred and thirty separate keys are while a busy machine is still sending the ones before. That goes in through standard input too.
- Found the same way: a `tmux` process took more than 10 seconds to start while its server was idle, because this machine was slow to let new programs run. A limit of 3 to 10 seconds then lost what was typed, left a session's prefix off, or left a terminal running that was to be ended. Where giving up would lose something and nobody waits, tmux now has 30 seconds. A review found that quitting then waited as long, so the end of the app gives up after 10 seconds without progress.
- Found in review: a paste was put into its form when the key was pressed. In the moment a pane opens its program's modes are not known yet, so a paste of several lines arrived as several Returns. It is now put into its form when it is written.
- Found in review: restoring a session whose CLI hangs ended its terminal on the frame, up to five seconds for each when tmux is slow to answer. It was so before this change; it now happens in the background, as does reading an account's key from the keychain when a session starts. What still waits on a click is listed in the spec.
- Found by the sweep's first look on a loaded machine: a client that came to the connection's session stayed there. tmux gives up on a format after 100 ms, and the hook that said where to go took 22 ms of work with 200 sessions and ten clients: 14 of 769 arrivals were left with 60 sessions, 24 of 76 with 200. The hooks are gone. tmux's own notifications tell the connection of an arrival, and Operon asks who is there, sends them on and looks again until nobody is.
- Found while looking for what else that limit can cut: a line of the pane listing without its session's name was passed over, so its session read as gone, which starts a running agent again. It was so before this change. In 2.4 million lines at load 900 none was cut, so it is rare; such a listing is now no answer. The evaluator of the spec then found that a poll without an answer, as when tmux takes too long, dropped every quote and every turn being followed, so a turn that ended across it was never announced. That too was so before this change; such a poll now changes nothing. While tmux stays silent, what a row last said therefore stays on it, as the terminal itself does.
- What had passed for a slow machine was mostly `/bin/sh`: there it took 4 to 10 seconds to start and 37 at worst, `/bin/bash` 0.2. Operon starts it nowhere any more, since the hooks name bash; the tests of this change now do too, and take 80 to 100 seconds together instead of 150 to 300.
- Found by asking who else starts `/bin/sh`: Claude Code gives a hook's command to `sh -c`, so naming bash inside the command had spared one start of two. With `args` it starts the script itself; the same hook took 4.3 seconds (median of 12) through the shell on this machine and 0.27 without. An older Claude Code would take the path up to its first space for a program, so the version of every `claude` on the path is looked at first, without starting it. A copy that a project or an editor brings along is not on the path; an older one of those would no longer run Operon's hook. Two other programs run the hooks in Claude Code's settings file: Grok Build 2.0.25 documents `args`, and Cursor 3.33 joins the two into a quoted line, as its code reads. A script that is gone is then reported by Claude Code as a hook that could not start, and the turn goes on; before, it was passed over in silence. Each start of Operon writes the scripts again, and used to make them executable only once they were in place; now they arrive that way.
- Found beside it: the usage reader's command was the bare path, `Application Support` and all, for Claude Code and for Antigravity, so in the default data directory it never ran, before this change too, and a status line of the person's own that Operon was asked to wrap went with it. Antigravity's documentation says it runs the command with `sh -c`; it was not run here. Whoever had mended the line by hand, or built one around the reader, would have lost it to the next start or to turning the hooks off, since any line with the reader's path in it was taken for Operon's; now only Operon's exact words are. The test that ran it had handed the path to the shell as a file's name; it now runs the command as Claude Code does.
- The first Korean syllable that comes apart (see the spec's flagged concerns) turned out to need `src/sys.rs`, a paused surface, and was left out of this change.
