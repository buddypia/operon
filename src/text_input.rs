//! The keyboard and the input method, read by Operon itself (change 367).
//!
//! winit answers AppKit's `NSTextInputClient` calls with a state machine that
//! decides from the state it is in whether a call belongs to a composition, and
//! two of those decisions are wrong for the Korean input method. `insertText:`
//! is a commit only while text is marked, so the `.` that follows the syllable
//! it has just committed is dropped; and a space typed with nothing composing
//! arrives as mark, insert, unmark, which ends in the state where the key is
//! reported as well, so it is typed twice.
//!
//! This is the same contract `NSTextView` keeps instead, with no state that can
//! disagree with the call in hand: every `insertText:` is text exactly once,
//! every `setMarkedText:` is the pre-edit, and a key is the application's only
//! when the input method hands it back (`doCommandBySelector:`) or never took
//! part in it. Nothing here depends on the order the calls arrive in.
//!
//! The half with no AppKit in it lives here so the suite can drive it; the
//! methods that feed it are in `src/sys.rs`.

use crate::prelude::*;
use std::cell::{Cell, RefCell};

const FLAG_SHIFT: u64 = 1 << 17;
const FLAG_CONTROL: u64 = 1 << 18;
const FLAG_OPTION: u64 = 1 << 19;
const FLAG_COMMAND: u64 = 1 << 20;

/// ⌘X, ⌘C and ⌘V, which egui is told about as events of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClipboardChord {
    Cut,
    Copy,
    Paste,
}

/// One key going down or up, as `NSEvent` reported it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct KeyStroke {
    /// The key the layout names, or the one at that position when the layout
    /// names none egui knows (ㅊ on a Korean layout is still where C is).
    pub(crate) key: Option<egui::Key>,
    pub(crate) physical_key: Option<egui::Key>,
    pub(crate) modifiers: egui::Modifiers,
    /// What the key types by itself. Used only while no field is asking for the
    /// input method; otherwise the text is whatever `insertText:` says.
    pub(crate) text: Option<String>,
}

impl KeyStroke {
    /// `characters` is `-[NSEvent characters]`, `unmodified` is
    /// `charactersIgnoringModifiers`, `flags` is `modifierFlags`.
    pub(crate) fn from_appkit(
        key_code: u16,
        characters: &str,
        unmodified: &str,
        flags: u64,
    ) -> Self {
        let command = flags & FLAG_COMMAND != 0;
        let modifiers = egui::Modifiers {
            alt: flags & FLAG_OPTION != 0,
            ctrl: flags & FLAG_CONTROL != 0,
            shift: flags & FLAG_SHIFT != 0,
            mac_cmd: command,
            command,
        };
        let physical_key = physical_key(key_code);
        // Under ⌃ or ⌘ `characters` is a control code or the chord's own
        // glyph, so the key is named by what it types without them.
        let named = if is_named_key(key_code) {
            None
        } else if modifiers.ctrl || modifiers.command {
            egui::Key::from_name(unmodified)
        } else {
            egui::Key::from_name(characters)
        };
        Self {
            key: named.or(physical_key),
            physical_key,
            modifiers,
            text: is_printable(characters).then(|| characters.to_owned()),
        }
    }

    pub(crate) fn clipboard_chord(&self) -> Option<ClipboardChord> {
        if !self.modifiers.command_only() {
            return None;
        }
        match self.key? {
            egui::Key::X => Some(ClipboardChord::Cut),
            egui::Key::C => Some(ClipboardChord::Copy),
            egui::Key::V => Some(ClipboardChord::Paste),
            _ => None,
        }
    }

    /// ⌃ and ⌘ chords are commands; what they would have typed is not text.
    fn is_command_chord(&self) -> bool {
        self.modifiers.ctrl || self.modifiers.command
    }
}

/// Text a field can take: not a control code, and not one of the private-use
/// code points AppKit reports for arrows and function keys.
fn is_printable(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|c| {
            let private_use = ('\u{e000}'..='\u{f8ff}').contains(&c)
                || ('\u{f0000}'..='\u{ffffd}').contains(&c)
                || ('\u{100000}'..='\u{10fffd}').contains(&c);
            !private_use && !c.is_ascii_control()
        })
}

/// Keys whose name is the key itself whatever `characters` says: Return's
/// `characters` is `\r`, an arrow's is a private-use code point.
fn is_named_key(key_code: u16) -> bool {
    matches!(
        key_code,
        0x24 | 0x30 | 0x31 | 0x33 | 0x35..=0x38 | 0x3a..=0x3e | 0x40 | 0x47 | 0x49 | 0x4a | 0x4c
            | 0x4f | 0x50 | 0x5a | 0x60..=0x65 | 0x67 | 0x69..=0x6b | 0x6d | 0x6f | 0x71..=0x7e
    )
}

/// The key at a position, by macOS virtual key code: winit's table for the
/// code and egui-winit's for the key, so a press reads as it did through them.
fn physical_key(key_code: u16) -> Option<egui::Key> {
    use egui::Key;
    Some(match key_code {
        0x00 => Key::A,
        0x01 => Key::S,
        0x02 => Key::D,
        0x03 => Key::F,
        0x04 => Key::H,
        0x05 => Key::G,
        0x06 => Key::Z,
        0x07 => Key::X,
        0x08 => Key::C,
        0x09 => Key::V,
        0x0a | 0x32 => Key::Backtick,
        0x0b => Key::B,
        0x0c => Key::Q,
        0x0d => Key::W,
        0x0e => Key::E,
        0x0f => Key::R,
        0x10 => Key::Y,
        0x11 => Key::T,
        0x12 | 0x53 => Key::Num1,
        0x13 | 0x54 => Key::Num2,
        0x14 | 0x55 => Key::Num3,
        0x15 | 0x56 => Key::Num4,
        0x16 | 0x58 => Key::Num6,
        0x17 | 0x57 => Key::Num5,
        0x18 => Key::Equals,
        0x19 | 0x5c => Key::Num9,
        0x1a | 0x59 => Key::Num7,
        0x1b | 0x4e => Key::Minus,
        0x1c | 0x5b => Key::Num8,
        0x1d | 0x52 => Key::Num0,
        0x1e => Key::CloseBracket,
        0x1f => Key::O,
        0x20 => Key::U,
        0x21 => Key::OpenBracket,
        0x22 => Key::I,
        0x23 => Key::P,
        0x24 | 0x4c => Key::Enter,
        0x25 => Key::L,
        0x26 => Key::J,
        0x27 => Key::Quote,
        0x28 => Key::K,
        0x29 => Key::Semicolon,
        0x2a => Key::Backslash,
        0x2b => Key::Comma,
        0x2c | 0x4b => Key::Slash,
        0x2d => Key::N,
        0x2e => Key::M,
        0x2f => Key::Period,
        0x30 => Key::Tab,
        0x31 => Key::Space,
        0x33 => Key::Backspace,
        0x35 => Key::Escape,
        0x36 => Key::SuperRight,
        0x37 => Key::SuperLeft,
        0x38 => Key::ShiftLeft,
        0x39 => Key::CapsLock,
        0x3a => Key::AltLeft,
        0x3b => Key::ControlLeft,
        0x3c => Key::ShiftRight,
        0x3d => Key::AltRight,
        0x3e => Key::ControlRight,
        0x3f => Key::Fn,
        0x40 => Key::F17,
        0x45 => Key::Plus,
        0x47 => Key::NumLock,
        0x49 => Key::AudioVolumeUp,
        0x4a => Key::AudioVolumeDown,
        0x4f => Key::F18,
        0x50 => Key::F19,
        0x5a => Key::F20,
        0x60 => Key::F5,
        0x61 => Key::F6,
        0x62 => Key::F7,
        0x63 => Key::F3,
        0x64 => Key::F8,
        0x65 => Key::F9,
        0x67 => Key::F11,
        0x69 => Key::F13,
        0x6a => Key::F16,
        0x6b => Key::F14,
        0x6d => Key::F10,
        0x6f => Key::F12,
        0x71 => Key::F15,
        0x72 => Key::Insert,
        0x73 => Key::Home,
        0x74 => Key::PageUp,
        0x75 => Key::Delete,
        0x76 => Key::F4,
        0x77 => Key::End,
        0x78 => Key::F2,
        0x79 => Key::PageDown,
        0x7a => Key::F1,
        0x7b => Key::ArrowLeft,
        0x7c => Key::ArrowRight,
        0x7d => Key::ArrowDown,
        0x7e => Key::ArrowUp,
        _ => return None,
    })
}

/// A press while the input method is being asked what it makes of it.
#[derive(Debug)]
struct Press {
    stroke: KeyStroke,
    /// What ⌘V pastes, read before the input method ran.
    pasted: Option<String>,
    /// Text was marked when the press arrived, or the press marked some: the
    /// key is the input method's unless it hands it back.
    composing: bool,
    /// The input method handed the key back: it is the application's.
    handed_back: bool,
    /// The press's key event is already written.
    key_written: bool,
}

/// What AppKit's text input calls and key events amount to, as egui events.
#[derive(Debug, Default)]
pub(crate) struct TextInput {
    /// The pre-edit text the input method is showing; empty when none.
    marked: String,
    press: Option<Press>,
    /// A field asked for the input method on the last frame.
    ime_allowed: bool,
    /// The field left while text was marked: the input method still holds it.
    discard_pending: bool,
    events: Vec<egui::Event>,
}

impl TextInput {
    pub(crate) fn ime_allowed(&self) -> bool {
        self.ime_allowed
    }

    /// Whether a field wants the input method, as of the frame just drawn.
    /// Without one, keys are keys: a composition has nowhere to show.
    pub(crate) fn set_ime_allowed(&mut self, allowed: bool) {
        if self.ime_allowed == allowed {
            return;
        }
        self.ime_allowed = allowed;
        if !allowed && !self.marked.is_empty() {
            self.marked.clear();
            self.discard_pending = true;
            self.events.push(preedit(String::new(), None));
        }
    }

    /// True once after a composition lost its field: the caller tells the
    /// input method to drop what it still holds, or the next field gets it.
    pub(crate) fn take_discard(&mut self) -> bool {
        std::mem::take(&mut self.discard_pending)
    }

    /// The marked text's length as AppKit counts it, for `markedRange`.
    pub(crate) fn marked_utf16_len(&self) -> usize {
        self.marked.encode_utf16().count()
    }

    /// A key went down and the input method is about to be asked about it.
    pub(crate) fn begin_press(&mut self, stroke: KeyStroke, pasted: Option<String>) {
        self.press = Some(Press {
            stroke,
            pasted,
            composing: !self.marked.is_empty(),
            handed_back: false,
            key_written: false,
        });
    }

    /// `setMarkedText:selectedRange:replacementRange:`. `selected` is the
    /// range in UTF-16 units inside `text`, as AppKit gives it.
    pub(crate) fn set_marked_text(&mut self, text: &str, selected: (usize, usize)) {
        if text.is_empty() && self.marked.is_empty() {
            // The Korean input method clears a mark it has already committed.
            return;
        }
        if let Some(press) = &mut self.press {
            press.composing = true;
        }
        self.marked = text.to_owned();
        let active = (!text.is_empty()).then(|| {
            let start = chars_before(text, selected.0);
            start..chars_before(text, selected.0.saturating_add(selected.1))
        });
        self.events.push(preedit(text.to_owned(), active));
    }

    /// `insertText:replacementRange:`. Text, once, whatever came before it.
    pub(crate) fn insert_text(&mut self, text: &str) {
        if !self.marked.is_empty() {
            // Control codes do not end a composition; the key is handed back.
            if text.chars().next().is_some_and(|c| c.is_control()) {
                self.do_command();
                return;
            }
            self.marked.clear();
            self.events
                .push(egui::Event::Ime(egui::ImeEvent::Commit(text.to_owned())));
            return;
        }
        let Some(press) = &mut self.press else {
            // No key behind it: the emoji picker, dictation, a held key's
            // accent menu.
            if is_printable(text) {
                self.events.push(egui::Event::Text(text.to_owned()));
            }
            return;
        };
        if !is_printable(text) || press.stroke.is_command_chord() {
            // ⌃C arrives as the control code it types: a key, not text.
            press.handed_back = true;
            return;
        }
        if !press.composing {
            write_press(&mut self.events, press);
        }
        self.events.push(egui::Event::Text(text.to_owned()));
    }

    /// `unmarkText`: the marked text is accepted as if it had been inserted.
    pub(crate) fn unmark_text(&mut self) {
        if !self.marked.is_empty() {
            let text = std::mem::take(&mut self.marked);
            self.events
                .push(egui::Event::Ime(egui::ImeEvent::Commit(text)));
        }
    }

    /// `doCommandBySelector:`: the input method did not want the key.
    pub(crate) fn do_command(&mut self) {
        if let Some(press) = &mut self.press {
            press.handed_back = true;
        }
    }

    /// The input method has said all it will about the press.
    pub(crate) fn end_press(&mut self) {
        let Some(mut press) = self.press.take() else {
            return;
        };
        if press.handed_back || !press.composing {
            write_press(&mut self.events, &mut press);
        }
    }

    /// A key went down with no field asking for the input method.
    pub(crate) fn press_without_ime(&mut self, stroke: KeyStroke, pasted: Option<String>) {
        let types = stroke.key.is_none() || stroke.clipboard_chord().is_none();
        let text = stroke
            .text
            .clone()
            .filter(|_| types && !stroke.is_command_chord());
        let mut press = Press {
            stroke,
            pasted,
            composing: false,
            handed_back: false,
            key_written: false,
        };
        write_press(&mut self.events, &mut press);
        if let Some(text) = text {
            self.events.push(egui::Event::Text(text));
        }
    }

    pub(crate) fn release(&mut self, stroke: &KeyStroke) {
        if let Some(key) = stroke.key {
            self.events.push(egui::Event::Key {
                key,
                physical_key: stroke.physical_key,
                pressed: false,
                repeat: false,
                modifiers: stroke.modifiers,
            });
        }
    }

    pub(crate) fn take_events(&mut self) -> Vec<egui::Event> {
        std::mem::take(&mut self.events)
    }
}

fn preedit(text: String, active_range_chars: Option<std::ops::Range<usize>>) -> egui::Event {
    egui::Event::Ime(egui::ImeEvent::Preedit {
        text,
        active_range_chars,
    })
}

/// How many characters of `text` lie before a UTF-16 offset into it.
fn chars_before(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    text.chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= utf16
        })
        .count()
}

/// The press as egui hears it, once: a clipboard chord as its own event, any
/// other key as a key.
fn write_press(events: &mut Vec<egui::Event>, press: &mut Press) {
    if std::mem::replace(&mut press.key_written, true) {
        return;
    }
    let Some(key) = press.stroke.key else {
        return;
    };
    match press.stroke.clipboard_chord() {
        Some(ClipboardChord::Cut) => events.push(egui::Event::Cut),
        Some(ClipboardChord::Copy) => events.push(egui::Event::Copy),
        Some(ClipboardChord::Paste) => {
            let text = press
                .pasted
                .take()
                .unwrap_or_default()
                .replace("\r\n", "\n");
            if !text.is_empty() {
                events.push(egui::Event::Paste(text));
            }
        }
        None => events.push(egui::Event::Key {
            key,
            physical_key: press.stroke.physical_key,
            pressed: true,
            // egui works this out from the presses it has seen.
            repeat: false,
            modifiers: press.stroke.modifiers,
        }),
    }
}

thread_local! {
    // AppKit and egui both run on the main thread, which is the only one that
    // ever touches these.
    static TEXT_INPUT: RefCell<TextInput> = RefCell::new(TextInput::default());
    static REPAINT: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
    static OWNS_KEYBOARD: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` on the thread's text input. `None` when a call is already inside
/// it, which AppKit's callbacks must survive rather than panic through.
pub(crate) fn with<T>(f: impl FnOnce(&mut TextInput) -> T) -> Option<T> {
    TEXT_INPUT.with(|cell| cell.try_borrow_mut().ok().map(|mut input| f(&mut input)))
}

/// Operon's methods are on the view: from here on a key event exists only for
/// a key the input method did not keep.
pub(crate) fn keyboard_installed(ctx: &egui::Context) {
    REPAINT.with(|cell| *cell.borrow_mut() = Some(ctx.clone()));
    OWNS_KEYBOARD.set(true);
}

#[cfg(test)]
pub(crate) fn set_owns_keyboard(owns: bool) -> bool {
    OWNS_KEYBOARD.replace(owns)
}

/// Wakes the frame that will read what a callback just queued.
pub(crate) fn request_repaint() {
    REPAINT.with(|cell| {
        if let Ok(ctx) = cell.try_borrow() {
            if let Some(ctx) = ctx.as_ref() {
                ctx.request_repaint();
            }
        }
    });
}

/// Moves what the keyboard produced since the last frame into this one's
/// events, after the pointer's.
pub(crate) fn drain_into(events: &mut Vec<egui::Event>) {
    if let Some(mut queued) = with(TextInput::take_events) {
        events.append(&mut queued);
    }
}

/// Tells the keyboard whether a field asked for the input method this frame.
pub(crate) fn set_ime_allowed(allowed: bool) {
    with(|input| input.set_ime_allowed(allowed));
}

/// How many Enter presses among `events` belong to the input method rather
/// than the person.
///
/// None once Operon reads the keyboard itself: an Enter that confirmed a
/// conversion never becomes a key event, so one that did arrive is a press the
/// input method handed back — the Korean one commits the syllable and passes
/// Enter on, as it does in every native field. Without that (winit's reading,
/// and the suite's hand-built frames) each conversion confirmed in the frame
/// is taken to own one Enter, wherever it falls (lesson 016).
pub(crate) fn enters_the_ime_owns(events: &[egui::Event]) -> usize {
    if OWNS_KEYBOARD.get() {
        return 0;
    }
    events
        .iter()
        .filter(|e| matches!(e, egui::Event::Ime(egui::ImeEvent::Commit(text)) if !text.is_empty()))
        .count()
}
