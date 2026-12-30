# Plan: 会話パネルを依頼と AI の返答だけにし、どちらもタップで移動できるようにする

## Goal
1. The 会話 panel lists what the person asked and, under each request, the last message the agent wrote to it. No tool call, tool result, reasoning, compaction summary, `!` command or note of the CLI is listed.
2. A click on a request goes to the request in the terminal, and a click on a reply goes to the reply, on the normal screen and in a full-screen CLI.
3. A transcript of any size is listed, and what it gains is read without reading the rest again.

## Files that change

| File | Role |
|---|---|
| `src/history.rs` | `transcript_speech` keeps what the two sides said; `SpokenTranscript::read_on` reads a transcript on from where the last read ended |
| `src/app.rs` | `PromptTurn.reply`, and the background result that carries what was read |
| `src/app/terminal_output.rs` | Merges replies into the turns; `reply_line` and `show_prompt_reply` go to one |
| `src/terminal/jump.rs` | `PromptJump::with_reply` finds the reply in a full-screen CLI; `ReplyStart` knows a message by its first line |
| `src/app/screens.rs` | Draws the reply in the card of its request and takes the click on it |
| `src/prelude.rs` | `Seek` and `SeekFrom` for the application, not for the tests alone |
| `src/i18n_tables.rs` | The notice speaks of a message, which may be a reply |
| `docs/features/terminal-pane/spec.md` | Requirement 19 |
| `docs/features/history-handoff/spec.md` | Says that a restore is as it was |
| `docs/MANUAL.md`, `docs/MANUAL.ja.md`, `docs/MANUAL.ko.md` | What the panel has |
| `src/tests.rs` | `timeline_438_*` |

## Decisions
- One reply a request, the last. What the agent writes between tool calls is progress, and listing it would bring back the noise this change removes.
- The filter is the panel's own and not a change to `TRANSCRIPT_VOCABULARY`: a restore needs the tool results and the summaries that the panel does not.
- The panel keeps turns, not text. `read_transcript_conversation` refuses a transcript with more than 20 MB of text, so a long session had nothing from its transcript, and it read the whole file again for each line added. Measured on real transcripts in a debug build: 134 MB in 2.2 s the first time, 0.12 ms the next.
- In a full-screen CLI the reply is looked for upwards from the next request, with the wheel alone. Where the CLI does not show it, the move ends at the request.
- OpenCode and Grok Build have no transcript that Operon reads. Their cards have the request alone, rather than a reply guessed from the screen.
