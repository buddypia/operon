# Intent: The keyboard and the input method are read by Operon, not winit

- **Status**: approved
- **Opened**: 2026-12-19

## Problem

The person asked:
- 「한글입력이 이상해.  한글입력중에 기호?나.을 넣고 스페이스를 누르면 .같은 기호가 안눌린 상태로 스페이스만2번되는 버그가 있는것 같아.  이거 네이티브가 아니라서 그런가?  근본적인 해결책을 찾아보고 나서 진행해줘.  리서치해서 데이터좀 찾아봐봐」
- 「winit를 안쓰는 방식은 없어? 근본적인 해결책으로 Operon전체의 코어 인프라를 바꿔도 좋아.」
- 「B」 (of four options: B keeps winit for the window, the pointer and the drawing, and replaces only the keyboard and the input method with Operon's own `NSTextInputClient` answers)

`winit 0.30.13` answers AppKit's `NSTextInputClient` calls with a state machine, and two of its decisions are wrong for Apple's Korean input method. `insertText:` is reported as a commit only while text is marked, so in `insertText("한")`, `setMarkedText("")`, `insertText(".")` the second insert is dropped: the `.` or `?` typed straight after a syllable never arrives. A space typed with nothing composing arrives as `setMarkedText(" ")`, `insertText(" ")`, `setMarkedText("")`, which winit reports as a commit and as a key that types, so it is typed twice. The call order was measured by another project on macOS 14.7.1 (pdfcraft pull requests 676 and 679); upstream fixed its handling on master only (winit pull request 4651), and the 0.30 backport (4650) is not merged.

## Who feels it, and when

- Anyone typing Korean into Operon — the terminal pane, the reply field of 要対応, the find bar, every text field: punctuation after a syllable is lost and spaces double.
- Anyone using another input source that inserts text winit's state machine does not expect (the emoji picker, dictation, Chinese punctuation), which reach the same code.

## Desired outcome

1. Punctuation typed straight after a Korean syllable is typed, once, after the syllable.
2. A space typed with nothing composing is one space.
3. Typing without an input method, key bindings, ⌘X ⌘C ⌘V, and Japanese conversion behave as they do today, including that the Enter which confirms a conversion is not sent.
4. Which Enter is the input method's is decided where the keyboard is read and no longer guessed per frame from the commits that happen to share it.
5. When winit's view is not the one this was written against, nothing is replaced and the keyboard keeps working through winit.

**Answers band**: unsafe_blocks

The answers to AppKit can only be installed through the Objective-C runtime, which is one more `unsafe` block: the count goes from 5 to 6, the `propose` tier. `plan.md` proposes the re-base; it is the person's to approve.

## Constraints this change inherits

- Work only in a worktree; never commit on `main`.
- `Cargo.toml` and `Cargo.lock` do not change: no new crate, and winit is not forked or patched.
- `src/main.rs` and `src/sys.rs` are the paused surface `unsafe-and-path`: a person approves the plan before it lands.
- Every `unsafe` block carries a `// SAFETY:` argument; all `#[test]` functions live in `src/tests.rs`.
- No user-facing copy changes; nothing is painted differently.

## Systems likely affected

`src/text_input.rs` (new), `src/sys.rs`, `src/main.rs`, `src/app.rs`, `src/terminal/engine.rs`, `src/ui/terminal.rs`, `src/app/waiting_reply.rs`, `src/tests.rs`, `docs/features/app-shell/spec.md`, `docs/features/terminal-pane/spec.md`, `docs/features/needs-you/spec.md`, `docs/features/index.yaml`, `docs/features/domains.yaml`, `docs/sdlc/bands.yaml`.
