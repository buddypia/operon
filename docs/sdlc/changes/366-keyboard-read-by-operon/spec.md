# Spec: The keyboard and the input method are read by Operon, not winit

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. Text the input method inserts after it has committed a syllable in the same press is typed: `insertText("한")`, `setMarkedText("")`, `insertText(".")` gives the commit 「한」 and then the text `.`, and no key event. Pinned by `text_input_366_punctuation_after_a_korean_syllable_is_typed`.
2. A space typed with nothing composing — `setMarkedText(" ")`, `insertText(" ")`, `setMarkedText("")` — is one space: one commit, no key event, and no pre-edit for the mark that was already committed. Pinned by `text_input_366_a_space_with_nothing_composing_is_one_space`.
3. A press the input method hands back through `doCommandBySelector:` is the application's key, and one it keeps is not: Enter after a Korean syllable commits the syllable and is sent, Enter that confirms a conversion is not a key at all, and `enters_the_ime_owns` counts no Enter for the input method once Operon reads the keyboard. Pinned by `text_input_366_a_key_the_input_method_hands_back_is_the_applications`.
4. Plain typing reads as it did through winit: the key event, then the text; keys that type nothing are a key alone; a control code is a key and not text; a release is a key with `pressed: false`. Pinned by `text_input_366_plain_typing_reads_as_key_then_text`.
5. ⌘X, ⌘C and ⌘V are `Cut`, `Copy` and `Paste` rather than keys, whether or not a field asks for the input method; a paste carries `\r\n` as `\n`, nothing to paste is no event, and ⇧⌘V is a key. Pinned by `text_input_366_clipboard_chords_are_their_own_events`.
6. A press names its key as winit named it: by what the layout types, by what it types without ⌃ or ⌘ under those, and by its position when the layout names no key egui knows (ㅊ is where C is). Pinned by `text_input_366_a_stroke_names_its_key_as_winit_named_it`.
7. While no field asks for the input method a press is a key and the text it types, with no input method consulted; when a field stops asking while text is marked, the pre-edit is cleared and the input method is told once to drop what it holds. Pinned by `text_input_366_without_a_field_a_key_is_a_key`.
8. Marked text is reported to egui in characters and to AppKit in UTF-16 units, so a pre-edit holding a character outside the basic plane has the right selection and `markedRange`. Pinned by `text_input_366_marked_text_is_reported_in_characters`.
9. Text inserted with no key behind it — the emoji picker, dictation, a held key's accent menu — is typed. Pinned by `text_input_366_text_with_no_key_behind_it_is_typed`.

## Behaviour

- `install_text_input` runs once, in the creation closure of `eframe::run_native`, after the fonts. It looks through the application's windows for a content view that answers `setMarkedText:selectedRange:replacementRange:`, walks from its class up to the class named exactly `WinitView` (with accesskit the view's own class is a subclass of it), and replaces the eight methods only when all eight are found there. Otherwise it replaces nothing, returns false, and `main` writes one line to standard error; the keyboard is then read through winit as before.
- `keyDown:` reads the pasteboard first when the press is ⌘V, tells the input method to discard a composition whose field went away, and then either hands the event to `interpretKeyEvents:` (a field asked for the input method on the last frame) or reports the press directly. `OperonApp::ui` records at the end of each frame whether a field asked (`output.ime.is_some()`).
- What the callbacks produce is queued on the main thread and appended to the next frame's events by `OperonApp::raw_input_hook`, after the pointer events winit produced; each callback asks for a repaint.
- `firstRectForCharacterRange:`, `flagsChanged:`, `cancelOperation:` (⌘.), and every mouse and window method stay winit's. winit still tells egui the modifier state, so chords read from `Modifiers` are unchanged.
- The four places that let an Enter pass or not after a conversion (`terminal_vt_events`, `terminal_input_events`, `find_bar_step`, `reply_enter_sends`) ask `enters_the_ime_owns` instead of counting commits themselves. Through winit, and in the suite's hand-built frames, the answer is the count it always was.

## Design

- **NEW** `src/text_input.rs`: `KeyStroke` (a press as `NSEvent` reported it, with `from_appkit` and `clipboard_chord`), `TextInput` (the contract, with no AppKit in it: `begin_press`, `set_marked_text`, `insert_text`, `unmark_text`, `do_command`, `end_press`, `press_without_ime`, `release`, `set_ime_allowed`, `take_discard`), the thread-local instance behind `with`, `drain_into`, `set_ime_allowed`, `keyboard_installed`, and `enters_the_ime_owns`. No `unsafe`.
- **EXTEND** `src/sys.rs`: eight `unsafe extern "C"` method bodies that turn their arguments into strings and ranges and call `text_input::with`, `install_text_input_impl` (the class lookup and `class_replaceMethod`), and the safe `install_text_input`, which holds the one new `unsafe` block and its `// SAFETY:` argument.
- **EXTEND** `src/main.rs`: `mod text_input;` and the call in the creation closure.
- **EXTEND** `src/app.rs`: `raw_input_hook` and the end-of-frame `set_ime_allowed`.
- **EXTEND** `src/terminal/engine.rs`, `src/ui/terminal.rs`, `src/app/waiting_reply.rs`: the commit count becomes a call to `enters_the_ime_owns`.

## Policy conformance

| Policy | Applies? | How satisfied |
| --- | --- | --- |
| Local-first, zero runtime network | Yes | Nothing here opens a socket; the pasteboard is read only on ⌘V, as egui-winit read it. |
| Approval gate on `unsafe-and-path` | Yes | `src/main.rs` and `src/sys.rs` change; the plan stays `draft` and the state `awaiting-user` until a person approves it in `approvals.log`. |
| Approval gate on `dependencies` | No | `Cargo.toml` and `Cargo.lock` are untouched; winit is neither patched nor forked. |
| `unsafe_blocks` control band | Yes | One new block (5 to 6, the `propose` tier); the intent declares the answer and the plan proposes the re-base for the person to decide. |
| Draw-path isolation (`src/app/*`, `src/ui/*`) | Yes | The draw path gains two calls into `text_input`, neither of which spawns a process or touches a file. |
| Tests in `src/tests.rs`, copy in Japanese | Yes | The nine tests are in `src/tests.rs`; no user-facing copy is added. |

## Flagged concerns

- **`unsafe_blocks` reaches `propose`**: installing methods on an Objective-C class cannot be written without `unsafe`, so the count of 6 is the design and not an accident of it. `bash scripts/check-bands.sh` exits 1 until `docs/sdlc/bands.yaml` is re-based to `max 6 7 8 9`, and that edit is left unmade because moving a threshold so that one's own change passes is the person's decision.
- **No real input method was driven**: the suite and a scratch harness send the calls AppKit would send; neither typed through Apple's Korean or Japanese input method on this machine (macOS 26.7), and the call order in the intent was measured elsewhere on 14.7.1. The contract does not depend on the order, which is the point of it, but the first proof in the running application is still owed: 「한.」「한?」, a space, 「한」 then Enter, and a Japanese conversion confirmed with Enter.
- **The Enter that confirms a Japanese conversion**: requirement 3 rests on the input method not calling `doCommandBySelector:` for an Enter it used to confirm, which is what `NSTextView` relies on. If an input method did call it, that Enter would be sent to the agent; winit's reading swallowed it by a heuristic instead. The check above settles it, and `enters_the_ime_owns` is the one place to change.
- **Methods are replaced on a class winit owns**: `WinitView` and its eight selectors are winit internals, pinned by `Cargo.lock` at 0.30.13. A winit that renames the class or drops a selector makes `install_text_input` return false and the keyboard falls back to winit's reading, bug included, with one line on standard error; a winit upgrade must therefore re-run the check in the running application.
- **The AppKit half has no test in the suite**: the method bodies in `src/sys.rs` need a live window. They were exercised once by a scratch program that built the same code into a hidden, inactive eframe window and sent the view each message: install true on `AccessKitSubclassOfWinitView`, the Korean period sequence gave the commit then the text, and keys, chords, pre-edit, `markedRange` and the discard after a lost field read as specified. That program is not part of the repository.

## Acceptance

- The nine `text_input_366_*` tests pass, with the existing input-method tests (`terminal_input_events_handles_ime_preedit_and_commit_enter_suppression`, `terminal_359_vt_events_detects_copy_and_preserves_ime_enter_suppression`, `the_find_bar_steps_on_enter_but_not_on_a_conversions_enter`, `reply_279_enter_that_confirms_a_conversion_does_not_send`) unchanged and green.
- `cargo fmt --check`, `cargo clippy --locked -- -D warnings`, `cargo test --locked` and `python3 docs/sdlc/changes/366-keyboard-read-by-operon/mutations.py` (13 of 13 caught) pass.
- In the built application, with the Korean input source: 「한.」 and 「한?」 keep their punctuation, a space is one space, 「한」 then Enter sends; with the Japanese one, the Enter that confirms a conversion does not send.

## Rejected alternatives

- **Patch winit (a fork of 0.30.13, about thirty lines)**: the smallest diff, and the patch was written, but it edits `Cargo.toml` and `Cargo.lock` (a paused surface), leaves the state machine that produced the bug in charge of every other input source, and has to be carried until upstream's backport lands.
- **Drop winit and eframe for an AppKit host of Operon's own**: thousands of lines and a reimplementation of what eframe gives, for no gain on this bug over replacing eight methods.
- **Another interface toolkit**: a rewrite of about 85,000 lines of egui code, and a terminal pane needs its own `NSTextInputClient` answers under any of them.
