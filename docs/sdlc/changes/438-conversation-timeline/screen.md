# Screen: a card of the 会話 panel has the request and the agent's last reply

- **Status**: approved by the person on 2026-12-30, from pictures of the card in the three themes

One surface changes, in Dark, Light and High-Contrast: the card of a turn in the right pane's 会話 tab (`src/app/screens.rs`, `ui_prompt_timeline`).

1. Under the request, one row of its own: the label `AI`, then the start of the last reply, three rows at most, without Markdown.
2. The row is filled with `control_hovered` and has the pointing hand while the pointer is over it. A click on it goes to the reply; a click anywhere else in the card goes to the request.
3. A request with no reply yet, and every request of OpenCode and Grok Build, has no such row: the card is as it was.
4. A tool result is no longer a card.
5. The notice of a message the CLI no longer shows: 「このメッセージは、CLI の画面に残っている会話にありません。」
