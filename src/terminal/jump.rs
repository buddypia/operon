//! Moves a full-screen CLI to one prompt of its own conversation (change 402).
//!
//! Such a CLI draws on the alternate screen and keeps the conversation itself,
//! so tmux and this app hold no older row to scroll to. What moves it is what
//! moves it for a person: the wheel, and a click on the prompt that Claude Code
//! and Codex pin to the top of the screen, which takes them to that prompt.
//! `PromptJump` reads the screen after each move and says what to send next,
//! and nothing it sends is a key: whatever is half typed stays as it is.

use crate::*;
use std::sync::atomic::AtomicU16;

/// How long the screen may take to answer the wheel before the conversation is
/// taken to have no more rows that way.
const JUMP_PATIENCE: Duration = Duration::from_millis(1200);
/// The same for a click. One on a prompt that is not pinned but only happens to
/// be in the top row does nothing, and this is what it costs. Also how long a
/// screen that shares nothing with the last one may still be half drawn.
const JUMP_CLICK_PATIENCE: Duration = Duration::from_millis(600);
/// The same at the end of the conversation, where the wheel does nothing.
const JUMP_END_PATIENCE: Duration = Duration::from_millis(250);
/// Notches in one step of a CLI whose pinned prompt can be clicked: enough to
/// bring the next one up, too few to scroll past anything unseen.
const JUMP_NOTCHES: usize = 3;
/// Notches in one step towards the end of the conversation.
const JUMP_NOTCHES_TO_END: usize = 100;

/// How often a jump starts over from the end after the CLI went nobody knows
/// how far. Claude Code 2.1.358 reads older prompts in by tens, and the first
/// time it does, one step of the wheel goes past all ten.
const JUMP_RETRIES: usize = 2;

/// Text further to the right than this is beside the conversation.
const JUMP_WIDEST_INDENT: usize = 40;

/// One row of a screen, with the column each character stands in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct JumpRow {
    pub(crate) text: String,
    pub(crate) columns: Vec<u16>,
}

/// What a terminal shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct JumpScreen {
    pub(crate) rows: Vec<JumpRow>,
    pub(crate) width: u16,
}

/// What to do for a jump next.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum JumpStep {
    /// Send this and look at the screen once it has changed.
    Wheel(Vec<u8>),
    /// The same, but straight to the pane, around the client that shows it: of
    /// two clicks within 300 ms, tmux makes a double click for the program,
    /// which selects a word and may put it on the clipboard.
    Click(Vec<u8>),
    /// Look again: the screen has not answered yet.
    Look,
    /// The prompt is on screen.
    Landed,
    /// The CLI's conversation does not show it, and is at its end.
    Lost,
}

/// How a CLI draws its conversation.
#[derive(Debug, Clone, Copy)]
struct Look {
    /// What stands in front of a prompt.
    mark: char,
    /// How many rows at the top a pinned prompt and the like may cover.
    covered: usize,
    /// A click on the pinned prompt goes to it, and a label leads back to the
    /// end whenever the conversation is not there.
    opens: bool,
}

impl Look {
    fn of(provider: CliProvider) -> Option<Self> {
        let (mark, covered, opens) = match provider {
            CliProvider::Claude => ('❯', 1, true),
            CliProvider::Codex => ('›', 1, true),
            // A click on Grok's pinned prompt selects it and moves nothing.
            CliProvider::Grok => ('❯', 7, false),
            // OpenCode pins nothing, and a click on a prompt opens a menu that
            // can undo it.
            CliProvider::OpenCode => ('┃', 1, false),
            // Antigravity writes to the normal screen, whose history tmux keeps.
            CliProvider::Gemini => return None,
        };
        Some(Self {
            mark,
            covered,
            opens,
        })
    }

    /// A row without what stands around the conversation: the frame of a
    /// selected prompt, the time it was sent, a side bar.
    fn conversation(row: &JumpRow) -> &str {
        let text = row.text.trim_start_matches([' ', '│']);
        if row.text.len() - text.len() > JUMP_WIDEST_INDENT {
            return "";
        }
        text.split_once("   ").map_or(text, |(text, _)| text)
    }

    /// The prompt whose first row this is, empty in an empty input field.
    fn prompt(self, row: &JumpRow) -> Option<&str> {
        let text = if self.opens {
            let trimmed = row.text.trim_start_matches(' ');
            if row.text.len() - trimmed.len() > 4 {
                return None;
            }
            trimmed
        } else {
            Self::conversation(row)
        };
        Some(text.strip_prefix(self.mark)?.trim())
    }

    /// Where the conversation ends and the input field begins.
    fn end_of_conversation(self, screen: &JumpScreen) -> usize {
        let is_marked = |row: &&JumpRow| self.prompt(row).is_some();
        let upwards = || screen.rows.iter().rev();
        let below = upwards().take_while(|row| !is_marked(row)).count();
        match upwards().skip(below).take_while(is_marked).count() {
            0 => screen.rows.len(),
            field => screen.rows.len() - below - field,
        }
    }

    /// How many rows the conversation of `before` stands further down in
    /// `after`. `None` when they have too little in common to say.
    fn rows_moved(self, before: &JumpScreen, after: &JumpScreen) -> Option<usize> {
        let end = self.end_of_conversation(before);
        let end = end.min(self.end_of_conversation(after));
        let read = |screen: &JumpScreen| -> Vec<String> {
            let rows = screen.rows.get(self.covered..end).unwrap_or_default();
            let text = rows.iter().map(|row| Self::conversation(row).to_owned());
            text.collect()
        };
        let (before, after) = (read(before), read(after));
        if before == after {
            return Some(0);
        }
        // Each row that is where it would be counts for a distance, each that
        // is not counts against it.
        let fits = |moved: usize| -> isize {
            let rows = before.iter().zip(&after[moved..]);
            let told = rows.filter(|(row, _)| !row.is_empty());
            told.map(|(row, now)| if row == now { 1 } else { -1 }).sum()
        };
        let best = (0..after.len()).rev().max_by_key(|moved| fits(*moved))?;
        (fits(best) > 0).then_some(best)
    }
}

/// One prompt as it was sent.
struct SentPrompt {
    /// Without line ends, as a pinned prompt is written.
    whole: String,
    first_line: String,
    /// Longer than what was kept of it.
    is_cut: bool,
}

impl SentPrompt {
    fn new(prompt: &str) -> Self {
        let first_line = prompt.lines().find(|line| !line.trim().is_empty());
        Self {
            whole: one_line(prompt),
            first_line: one_line(first_line.unwrap_or_default()),
            is_cut: prompt.chars().count() >= PROMPT_TURN_CHARS,
        }
    }

    /// Whether a row shows this prompt as `shown`. `fills` says that the row had
    /// no room for more of it.
    fn is_shown_as(&self, shown: &str, fills: bool) -> bool {
        if shown == self.whole || shown == self.first_line {
            return true;
        }
        let start = shown.strip_suffix('…').map(str::trim_end);
        (fills || start.is_some_and(|start| !start.is_empty()))
            && self.whole.starts_with(start.unwrap_or(shown))
            || self.is_cut && shown.starts_with(&self.whole)
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Enough of a line to tell it from others.
const REPLY_START_CHARS: usize = 24;
/// The least of a line that a narrow pane may leave in its first row.
const REPLY_ROW_CHARS: usize = 12;

/// A line without its Markdown and without what a CLI draws in front of it, so
/// that a message reads the same in the transcript and on the screen.
pub(crate) fn plain_line(line: &str) -> String {
    let marks = |char: char| char.is_whitespace() || "│⏺●•#>".contains(char);
    one_line(&line.trim_start_matches(marks).replace(['*', '`'], ""))
}

/// A reply as the 会話 panel quotes it: its lines as one, without Markdown.
pub(crate) fn reply_excerpt(reply: &str) -> String {
    let lines = reply.lines().map(plain_line);
    let told = lines.filter(|line| line.chars().any(char::is_alphanumeric));
    told.collect::<Vec<_>>().join(" ")
}

/// How the first line of a message begins, wherever a CLI draws it.
pub(crate) struct ReplyStart(String);

impl ReplyStart {
    /// `None` when no line of the message has a word in it.
    pub(crate) fn new(reply: &str) -> Option<Self> {
        let lines = reply.lines().filter(|line| !line.starts_with("```"));
        let mut lines = lines.map(Self::read);
        let first = lines.find(|line| line.chars().any(char::is_alphanumeric))?;
        Some(Self(first))
    }

    /// Up to a gap, after which a CLI writes something else.
    fn read(line: &str) -> String {
        let line = line.trim_start();
        plain_line(line.split_once("   ").map_or(line, |(line, _)| line))
    }

    pub(crate) fn is_shown_in(&self, row: &str) -> bool {
        let shown = Self::read(row);
        if shown == self.0 {
            return true;
        }
        let start = self.0.char_indices().nth(REPLY_START_CHARS);
        start.is_some_and(|(end, _)| shown.starts_with(&self.0[..end]))
            || shown.chars().count() >= REPLY_ROW_CHARS && self.0.starts_with(&shown)
    }
}

/// What was asked for last, and so what the next screen is the answer to.
enum Asked {
    Nothing,
    ToTheEnd,
    Up,
    ToPinned(String),
    NearTheTop,
}

pub(crate) struct PromptJump {
    look: Look,
    sgr: bool,
    prompts: Vec<SentPrompt>,
    /// `None` for the end of the conversation.
    target: Option<usize>,
    /// The last message of the target's answer, when that is where to go.
    reply: Option<ReplyStart>,
    gave_up: bool,
    retries: usize,
    /// The prompts from here on are below what was read so far.
    passed: usize,
    /// The rows above this one, down from `look.covered`, are still to be read.
    unread: usize,
    asked: Asked,
    /// The screen when it was asked for.
    before: JumpScreen,
    notches: usize,
    /// The most rows one notch went.
    pace: usize,
}

impl PromptJump {
    /// To the prompt `target` of `prompts`, or to the end of the conversation.
    /// `None` when nothing is known of how the CLI draws it.
    pub(crate) fn new(
        provider: CliProvider,
        prompts: &[&str],
        target: Option<usize>,
    ) -> Option<Self> {
        Some(Self {
            look: Look::of(provider)?,
            sgr: true,
            prompts: prompts.iter().map(|sent| SentPrompt::new(sent)).collect(),
            target,
            reply: None,
            gave_up: false,
            retries: JUMP_RETRIES,
            passed: prompts.len(),
            unread: 0,
            asked: Asked::Nothing,
            before: JumpScreen::default(),
            notches: JUMP_NOTCHES,
            pace: 1,
        })
    }

    pub(crate) fn with_sgr(mut self, sgr: bool) -> Self {
        self.sgr = sgr;
        self
    }

    /// To the message `reply` that ends the answer to the target. To the target
    /// itself when the CLI shows no such message.
    pub(crate) fn with_reply(mut self, reply: &str) -> Self {
        self.reply = ReplyStart::new(reply);
        self
    }

    /// The next step, from the screen as it is `waited` after the last one.
    pub(crate) fn next(&mut self, screen: JumpScreen, waited: Duration) -> JumpStep {
        match std::mem::replace(&mut self.asked, Asked::Nothing) {
            Asked::Nothing => self.start(screen),
            Asked::ToTheEnd => self.gone_to_the_end(screen, waited),
            Asked::Up => self.gone_up(screen, waited),
            Asked::ToPinned(prompt) => self.gone_to_pinned(prompt, screen, waited),
            Asked::NearTheTop => JumpStep::Landed,
        }
    }

    fn start(&mut self, screen: JumpScreen) -> JumpStep {
        if self.is_below_the_target(&screen) {
            return self.go_up(screen);
        }
        self.go_to_the_end(screen)
    }

    /// Whether the top row says that the target is further up, as a pinned
    /// prompt that was sent once can. Takes note of where that is.
    fn is_below_the_target(&mut self, screen: &JumpScreen) -> bool {
        if !self.look.opens || label_to_the_end(screen).is_none() {
            return false;
        }
        let alike: Vec<usize> = self.turns_shown(screen, 0, self.prompts.len()).collect();
        let below = self.target.zip(alike.first().copied());
        // Within the answer to the target, its last message may be further down.
        let is_below = alike.len() == 1
            && below.is_some_and(|(target, only)| {
                only > target || only == target && self.reply.is_none()
            });
        if is_below {
            self.passed = alike[0] + 1;
            self.unread = self.look.covered;
        }
        is_below
    }

    fn go_to_the_end(&mut self, screen: JumpScreen) -> JumpStep {
        if !self.look.opens {
            let down = wheel(&screen, false, JUMP_NOTCHES_TO_END, self.sgr);
            return self.ask(Asked::ToTheEnd, screen, down);
        }
        match label_to_the_end(&screen) {
            Some(label) => self.ask(Asked::ToTheEnd, screen, click(label, self.sgr)),
            None => self.read_from_the_end(screen),
        }
    }

    fn gone_to_the_end(&mut self, screen: JumpScreen, waited: Duration) -> JumpStep {
        if self.look.opens {
            if label_to_the_end(&screen).is_some() && waited < JUMP_PATIENCE {
                return self.look_again(Asked::ToTheEnd);
            }
            return self.read_from_the_end(screen);
        }
        match self.look.rows_moved(&screen, &self.before) {
            Some(0) if waited < JUMP_END_PATIENCE => self.look_again(Asked::ToTheEnd),
            // An answer that is being written moves it a little.
            Some(moved) if moved < screen.rows.len() / 2 => self.read_from_the_end(screen),
            _ => self.go_to_the_end(screen),
        }
    }

    fn read_from_the_end(&mut self, screen: JumpScreen) -> JumpStep {
        if self.gave_up {
            return JumpStep::Lost;
        }
        if self.target.is_none() {
            return JumpStep::Landed;
        }
        self.passed = self.prompts.len();
        self.unread = self.look.end_of_conversation(&screen);
        self.read(screen)
    }

    fn gone_up(&mut self, screen: JumpScreen, waited: Duration) -> JumpStep {
        match self.look.rows_moved(&self.before, &screen) {
            Some(0) if waited < JUMP_PATIENCE => return self.look_again(Asked::Up),
            None if waited < JUMP_CLICK_PATIENCE => return self.look_again(Asked::Up),
            Some(0) => {
                // Nothing is further up, so nothing covers the first rows.
                return match self.read_rows(&screen, 0) {
                    Some(row) => self.land(&screen, row),
                    None => self.give_up(screen),
                };
            }
            Some(moved) => {
                self.unread += moved;
                self.pace = self.pace.max(moved.div_ceil(self.notches));
                if !self.look.opens || self.is_in_the_answer() {
                    self.notches *= 2;
                }
            }
            None if self.is_below_the_target(&screen) => return self.go_up(screen),
            None if self.retries > 0 => {
                self.retries -= 1;
                return self.go_to_the_end(screen);
            }
            None => self.unread = self.look.end_of_conversation(&screen),
        }
        self.read(screen)
    }

    fn gone_to_pinned(&mut self, prompt: String, screen: JumpScreen, waited: Duration) -> JumpStep {
        // Codex leaves a row above it.
        let at = screen.rows.iter().take(2).position(|row| {
            let shown = self.look.prompt(row).map(one_line).unwrap_or_default();
            !shown.is_empty() && prompt.starts_with(shown.trim_end_matches('…'))
        });
        let moved = self.look.rows_moved(&self.before, &screen) != Some(0);
        if !(moved && at.is_some()) && waited < JUMP_CLICK_PATIENCE {
            return self.look_again(Asked::ToPinned(prompt));
        }
        if Some(self.passed) == self.target {
            return JumpStep::Landed;
        }
        self.unread = at.unwrap_or(0);
        self.go_up(screen)
    }

    /// Reads what came into view, and goes on from there.
    fn read(&mut self, screen: JumpScreen) -> JumpStep {
        if let Some(row) = self.read_rows(&screen, self.look.covered) {
            return self.land(&screen, row);
        }
        self.unread = self.look.covered;
        let pinned = screen.rows.first().and_then(|row| self.look.prompt(row));
        let pinned = pinned.map(one_line).filter(|pinned| !pinned.is_empty());
        if let (Some(pinned), true) = (pinned, self.look.opens) {
            self.pass(&screen, 0);
            if self.reply.is_some() && Some(self.passed) == self.target {
                // Its last message is on the way there: a click would skip it.
                self.passed += 1;
                return self.go_up(screen);
            }
            if !self.is_past_the_target() {
                let column = column_to_click(screen.width);
                return self.ask(
                    Asked::ToPinned(pinned),
                    screen,
                    click((column, 0), self.sgr),
                );
            }
        }
        if self.is_past_the_target() {
            return self.give_up(screen);
        }
        self.go_up(screen)
    }

    /// Reads the rows from `top` to `unread`, the last one first, up to the
    /// target. The row it is in.
    fn read_rows(&mut self, screen: &JumpScreen, top: usize) -> Option<usize> {
        for row in (top..self.unread.min(screen.rows.len())).rev() {
            let is_shown = |reply: &ReplyStart| reply.is_shown_in(&screen.rows[row].text);
            if self.is_in_the_answer() && self.reply.as_ref().is_some_and(is_shown) {
                return Some(row);
            }
            self.pass(screen, row);
            if Some(self.passed) == self.target {
                return Some(row);
            }
        }
        None
    }

    /// Takes note of the prompt a row shows.
    fn pass(&mut self, screen: &JumpScreen, row: usize) {
        let turn = self.turns_shown(screen, row, self.passed).next();
        let last = self.turns_shown(screen, row, self.prompts.len()).next();
        // A request sent again since may be one that the list does not have,
        // which does not say that the target is further down.
        if turn == last || turn >= self.target {
            self.passed = turn.unwrap_or(self.passed);
        }
    }

    /// Whether a reply is looked for and what is above is the target's answer.
    fn is_in_the_answer(&self) -> bool {
        self.reply.is_some() && self.target.is_some_and(|target| self.passed == target + 1)
    }

    fn is_past_the_target(&self) -> bool {
        self.target.is_some_and(|target| self.passed < target)
    }

    /// The target is in `row`: has it near the top, with its answer in view.
    fn land(&mut self, screen: &JumpScreen, row: usize) -> JumpStep {
        let notches = row.saturating_sub(self.look.covered + 1) / self.pace;
        if self.look.opens && self.reply.is_none() || notches == 0 {
            return JumpStep::Landed;
        }
        let down = wheel(screen, false, notches, self.sgr);
        self.ask(Asked::NearTheTop, JumpScreen::default(), down)
    }

    fn give_up(&mut self, screen: JumpScreen) -> JumpStep {
        self.gave_up = true;
        self.go_to_the_end(screen)
    }

    fn go_up(&mut self, screen: JumpScreen) -> JumpStep {
        // Half of the conversation stays in view, to tell how far it went.
        let half = self.look.end_of_conversation(&screen) / 2;
        self.notches = self.notches.min(half / self.pace).max(1);
        let up = wheel(&screen, true, self.notches, self.sgr);
        self.ask(Asked::Up, screen, up)
    }

    fn ask(&mut self, asked: Asked, screen: JumpScreen, step: JumpStep) -> JumpStep {
        self.asked = asked;
        self.before = screen;
        step
    }

    fn look_again(&mut self, asked: Asked) -> JumpStep {
        self.asked = asked;
        JumpStep::Look
    }

    /// The turns before `end` whose prompt a row may show, the last one first:
    /// the same request is often sent again, and only the order tells which.
    fn turns_shown<'a>(
        &'a self,
        screen: &JumpScreen,
        row: usize,
        end: usize,
    ) -> impl Iterator<Item = usize> + 'a {
        let row = &screen.rows[row];
        let prompt = self.look.prompt(row).unwrap_or(&row.text[..0]);
        // One that ends in the left half of the screen is all there.
        let after = prompt.as_ptr() as usize + prompt.len() - row.text.as_ptr() as usize;
        let last = row.text[..after].chars().count().saturating_sub(1);
        let fills = row.columns.get(last).copied().unwrap_or_default() >= screen.width / 2;
        let shown = one_line(prompt);
        (0..end)
            .rev()
            .filter(move |turn| !shown.is_empty() && self.prompts[*turn].is_shown_as(&shown, fills))
    }
}

/// Where Claude Code (`Jump to bottom (click) ↓`) and Codex (`↓ Back to
/// bottom`) lead back to the end of the conversation, while it is not there.
fn label_to_the_end(screen: &JumpScreen) -> Option<(u16, u16)> {
    let lower_half = screen.rows.iter().enumerate().skip(screen.rows.len() / 2);
    lower_half.rev().find_map(|(at, row)| {
        let arrow = row.text.chars().position(|char| char == '↓')?;
        let around = row.text.chars().skip(arrow.saturating_sub(24)).take(48);
        let is_label = around.collect::<String>().contains("ottom");
        is_label.then(|| (row.columns[arrow], at as u16))
    })
}

/// Another column than the last jumps clicked in: a second click on one cell is
/// a double click to Claude Code, which selects a word and copies it.
fn column_to_click(width: u16) -> u16 {
    static CLICKS: AtomicU16 = AtomicU16::new(0);
    let columns = (width / 4).clamp(2, 12) - 1;
    2 + 4 * (CLICKS.fetch_add(1, Ordering::Relaxed) % columns)
}

/// A click on a cell, in SGR or legacy X10/normal mouse encoding.
fn click((column, row): (u16, u16), sgr: bool) -> JumpStep {
    let (x, y) = (column + 1, row + 1);
    if sgr {
        JumpStep::Click(format!("\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m").into_bytes())
    } else {
        let byte = |value: u16| (value.min(223) + 32) as u8;
        let mut bytes = vec![0x1b, b'[', b'M', byte(0), byte(x), byte(y)];
        bytes.extend_from_slice(&[0x1b, b'[', b'M', byte(3), byte(x), byte(y)]);
        JumpStep::Click(bytes)
    }
}

fn wheel(screen: &JumpScreen, up: bool, notches: usize, sgr: bool) -> JumpStep {
    let button: u16 = if up { 64 } else { 65 };
    let (x, y) = (screen.width / 4 + 1, screen.rows.len() as u16 / 3 + 1);
    if sgr {
        let notch = format!("\x1b[<{button};{x};{y}M");
        JumpStep::Wheel(notch.repeat(notches).into_bytes())
    } else {
        let byte = |value: u16| (value.min(223) + 32) as u8;
        let notch = [0x1b, b'[', b'M', byte(button), byte(x), byte(y)];
        JumpStep::Wheel(notch.repeat(notches))
    }
}
