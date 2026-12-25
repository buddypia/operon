# Plan: 会話パネルのカードを押すと、フルスクリーン CLI 自身がその入力の位置へ移動する

## Goal
1. A click on a card of the 会話 panel has a full-screen CLI (Claude Code, Codex, Grok Build, OpenCode) show where that prompt was sent, also when the same request was sent several times.
2. What is half typed in the CLI stays, and whatever the person types or scrolls ends the move.
3. A prompt that the CLI no longer shows is reported, with the conversation at its end.
4. 「最新へ」 takes such a CLI to the end of its conversation from any distance.

## Files that change

| File | Role |
|---|---|
| `src/terminal/jump.rs` | New. Reads the screen and says what to send next: wheel, click, or nothing more. |
| `src/terminal/engine.rs` | Gives the rows of the live screen with the column of each character. |
| `src/terminal/manager.rs` | Runs a jump on a thread of its own, and ends it when a person sends something. |
| `src/terminal/mod.rs` | Declares the module. |
| `src/app/screens.rs` | A card starts a jump on the alternate screen, and scrolls the pane as before on the normal one. |
| `src/app/terminal_output.rs` | 「最新へ」 asks the same for the end of the conversation. |
| `src/app.rs` | Reports a prompt that was not found; lists the same request again once it was answered. |
| `src/i18n_tables.rs` | Translates that report. |
| `docs/features/terminal-pane/spec.md` | Describes the panel's cards and 「最新へ」. |
| `CHANGELOG.md` | Says what a person can do now. |
| `src/tests.rs` | A CLI of each kind in memory, and one in a real tmux pane. |

## Decisions
- The CLI moves itself, by the wheel and by a click on the prompt that it pins to the top. On the alternate screen tmux and Operon hold no older row, and a second copy of the conversation drawn by Operon would not be the CLI.
- No key is sent. The CLIs' own ways by key (transcript view, message picker) differ, can clear what is half typed, and some of them rewind the conversation.
- Clicks go to the pane with `send-keys`, around the attached client, and each to another column: tmux and Claude Code both make a double click of two quick ones, which copies a word to the clipboard.
- Requests with the same text are told apart by counting up from the end of the conversation. When a CLI goes nobody knows how far, the count starts over instead of being guessed.
- Antigravity writes to the normal screen, so its cards go on scrolling tmux's history.
