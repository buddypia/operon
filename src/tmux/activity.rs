//! What a CLI's visible screen says it is doing (change 433).
//!
//! Every supported CLI draws its composer last, so the answer is read from
//! where the composer is: the row above it carries the running turn's spinner,
//! the rows below it the key hints, and a question takes its place. Words that
//! merely stand somewhere on the screen decide nothing — the same `esc to
//! cancel` closes a question in Claude Code and stops a turn in Antigravity
//! CLI, and a hint goes away the moment the person starts typing.
//!
//! The shapes were recorded off running CLIs on 2026-12-29 and 30: Claude Code
//! 2.1.358, Antigravity CLI 1.6.5, Codex 0.180, OpenCode 2.5.1 and Grok Build
//! 2.0.31.

use crate::*;

/// What one visible screen says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScreenState {
    /// A turn is running.
    Working,
    /// A question only a person can answer is up.
    Asking,
    /// The composer is up and nothing runs.
    Ready,
    /// So it is, and the turn that ran last was stopped by the person.
    Stopped,
    /// The part that would tell is covered — a menu, a transcript view, a
    /// scrolled-back screen — so whatever was known before still stands.
    Hidden,
    /// No CLI this can read.
    Unknown,
}

impl ScreenState {
    /// The activity this is evidence for. A screen nobody can read counts as
    /// idle, so a CLI that renames its hints goes quiet instead of announcing
    /// completions that did not happen.
    pub(crate) fn activity(self) -> Option<AgentActivity> {
        match self {
            Self::Working => Some(AgentActivity::Working),
            Self::Asking => Some(AgentActivity::AwaitingInput),
            Self::Ready | Self::Stopped | Self::Unknown => Some(AgentActivity::Idle),
            Self::Hidden => None,
        }
    }

    /// Whether the composer is up with nothing running over it.
    pub(crate) fn at_rest(self) -> bool {
        matches!(self, Self::Ready | Self::Stopped)
    }
}

/// Reads one screen as the CLI the session runs draws it.
pub(crate) fn read_screen_state(agent: &str, screen: &str) -> ScreenState {
    let rows: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let tail = agent_status_tail(screen);
    let provider = cli_provider_for_agent(agent);
    let drawn = match provider {
        Some(provider) => read_as(provider, &rows),
        None => read_as_any(&rows, &tail),
    };
    drawn.unwrap_or_else(|| read_wording(provider, &tail))
}

/// Why a message sent now would not start a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Withheld {
    Working,
    Asking,
    /// Something else would take the keys.
    Covered,
}

/// Looked at just before a message is sent to an agent believed to be at rest:
/// what is known of it is up to a poll old.
pub(crate) fn withholds_message(agent: &str, screen: &str) -> Option<Withheld> {
    match read_screen_state(agent, screen) {
        ScreenState::Working => Some(Withheld::Working),
        ScreenState::Asking => Some(Withheld::Asking),
        ScreenState::Hidden => (!only_scrolled_back(agent, screen)).then_some(Withheld::Covered),
        ScreenState::Ready | ScreenState::Stopped => {
            starts_another_session(screen).then_some(Withheld::Covered)
        }
        ScreenState::Unknown => None,
    }
}

/// Whether all that hides the turn is that the conversation is scrolled back:
/// Claude Code's composer stays where it is, and takes what is typed.
fn only_scrolled_back(agent: &str, screen: &str) -> bool {
    let rows: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let claude = cli_provider_for_agent(agent) == Some(CliProvider::Claude);
    let composer = framed_composer(&rows, &CLAUDE_PROMPTS).filter(|_| claude);
    composer.is_some_and(|(top, bottom)| {
        let (above, below) = (&rows[..top], &rows[bottom + 1..]);
        says_over_claude(above, &SCROLLED_BACK)
            && claude_agents(below).is_none()
            && claude_sessions(above, below).is_none()
    })
}

/// Reads the screen of a command of the person's own, which may be one of the
/// CLIs behind a wrapper, or another whose composer looks like one of theirs.
/// So the first to find a composer with nothing running over it has not had the
/// last word — but only on that, for a question and a menu are told by their
/// words, and a conversation can hold those as well.
fn read_as_any(rows: &[&str], tail: &str) -> Option<ScreenState> {
    let mut rest = None;
    // Claude Code's prompt was once the one Antigravity CLI has, whose lists
    // only its own reader knows.
    for provider in [
        CliProvider::Gemini,
        CliProvider::Claude,
        CliProvider::Codex,
        CliProvider::OpenCode,
        CliProvider::Grok,
    ] {
        match read_as(provider, rows) {
            Some(state) if state.at_rest() => {
                rest = rest
                    .filter(|rest| *rest == ScreenState::Stopped)
                    .or(Some(state));
            }
            Some(state) if rest.is_none() || state == ScreenState::Working => return Some(state),
            _ => {}
        }
    }
    rest.map(|rest| {
        if is_agent_working(tail) {
            ScreenState::Working
        } else {
            rest
        }
    })
}

/// Folds one screen into the tracker of a session whose hooks say nothing.
pub(crate) fn observe_screen(
    tracker: &mut ActivityTracker,
    agent: &str,
    screen: ScreenState,
) -> Option<ActivityNotice> {
    // A command of the person's own may be no agent at all. It is not called
    // idle before it has once looked like one.
    let may_be_no_agent = cli_provider_for_agent(agent).is_none() && tracker.settled.is_none();
    if may_be_no_agent && screen == ScreenState::Unknown {
        return None;
    }
    // Who stops a turn knows that it is over.
    let news = |notice: &ActivityNotice| {
        screen != ScreenState::Stopped || *notice != ActivityNotice::Finished
    };
    observe_agent_activity(tracker, screen.activity()?).filter(news)
}

/// `None` when the screen is not laid out the way this CLI lays it out.
fn read_as(provider: CliProvider, rows: &[&str]) -> Option<ScreenState> {
    let state = match provider {
        CliProvider::Claude => read_claude(rows),
        CliProvider::Codex => read_codex(rows),
        CliProvider::Gemini => read_antigravity(rows),
        CliProvider::OpenCode => read_opencode(rows),
        CliProvider::Grok => read_grok(rows),
    }?;
    Some(
        if state == ScreenState::Ready && called_off(provider, rows) {
            ScreenState::Stopped
        } else {
            state
        },
    )
}

/// Whether the last thing over the composer is what the CLI leaves there when
/// the person stops its turn (change 440):
///
/// ```text
/// ∷ Interrupted · What should Claude do instead?          and, under a tool,
///   ⎿  Interrupted · What should Claude do instead?
/// ■ Conversation interrupted - use /feedback if something went wrong
///      Build · Gemini 4 Neon · 8.9s · 206.3 tok/s · interrupted
///    Turn cancelled by user in 13s.
/// ```
///
/// A turn stopped before the model has said anything leaves none: Claude Code
/// puts the prompt back into the composer.
fn called_off(provider: CliProvider, rows: &[&str]) -> bool {
    let starts = |mark: &'static str| move |row: &&str| row.trim_start().starts_with(mark);
    match provider {
        CliProvider::Claude | CliProvider::Gemini => {
            let Some((top, _)) = framed_composer(rows, &['❯', '>', '!', '#']) else {
                return false;
            };
            let mut last = last_rows(&rows[..top]).iter().rev();
            // Whatever hangs under the notice is indented.
            last.find(|row| says_interrupted(row) || at_edge(row))
                .is_some_and(|row| says_interrupted(row))
        }
        CliProvider::Codex => {
            let rows = codex_conversation(rows);
            framed_composer(&rows, &['›', '!']).is_some_and(|(top, _)| {
                last_paragraph(&rows[..top]).starts_with("■ Conversation interrupted")
            })
        }
        CliProvider::OpenCode => {
            let edge = rows.iter().rposition(starts("╹▀▀▀")).unwrap_or(0);
            // A wide pane has a column of its own to the right of all this.
            let left = |row: &&&str| row.find(|c: char| c != ' ').is_some_and(|at| at < 12);
            let mut above = rows[..edge].iter().rev().filter(left);
            let last = above.find(|row| !row.trim_start().starts_with('┃'));
            last.is_some_and(|row| offers(&[row], "interrupted"))
        }
        CliProvider::Grok => {
            let top = rows.iter().rposition(starts("╭─")).unwrap_or(0);
            let last = rows[..top].iter().rev().find(|row| !row.is_empty());
            last.is_some_and(|row| starts("Turn cancelled by user")(row))
        }
    }
}

/// `  ⎿  Interrupted · What should Claude do in…`
fn says_interrupted(row: &str) -> bool {
    let notice = row.trim_start().strip_prefix(['⎿', '∷']);
    let rest = notice.and_then(|notice| notice.trim_start().strip_prefix("Interrupted"));
    rest.is_some_and(|rest| {
        [" ·", " by user", "…"]
            .iter()
            .any(|next| rest.starts_with(next))
    })
}

// ── the parts a screen is made of ───────────────────────────────────────────

/// Whether a row is drawn from the pane's left edge. What the CLIs hang under
/// such a row — a tip, a task list, the rest of a long line — is indented.
fn at_edge(row: &str) -> bool {
    !row.is_empty() && !row.starts_with([' ', '\t', '\u{a0}'])
}

/// A rule that frames a composer. Antigravity CLI writes its context meter into
/// one: `────── ctx 14% ──`.
fn frames(row: &str) -> bool {
    row.starts_with("───") || row.starts_with("━━━")
}

/// `7s`, `1m 2s`: how long something has been running.
fn is_time(text: &str) -> bool {
    text.ends_with('s')
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || " hms".contains(c))
}

pub(crate) fn is_braille(character: char) -> bool {
    ('\u{2800}'..='\u{28FF}').contains(&character)
}

/// Whether a row is a rule of the pane's own: one that frames a composer, or
/// the one Claude Code draws over a panel.
fn is_rule(row: &str) -> bool {
    frames(row) || row.starts_with("▔▔▔")
}

/// Where the composer's two rules are. Between them stand the prompt, at the
/// edge, and the rest of a longer draft, indented. Claude Code scrolls the
/// prompt out of a draft that is longer still, and says so in the rule above:
/// `─── ↑ 3 more ──`.
fn framed_composer(rows: &[&str], prompts: &[char]) -> Option<(usize, usize)> {
    (0..rows.len()).rev().find_map(|top| {
        let first = rows.get(top + 1)?;
        let scrolled = rows[top].contains('↑') && !at_edge(first);
        if !frames(rows[top]) || !(first.starts_with(prompts) || scrolled) {
            return None;
        }
        let bottom = (top + 2..rows.len()).find(|&row| at_edge(rows[row]))?;
        frames(rows[bottom]).then_some((top, bottom))
    })
}

/// The last rows that hold anything, lowercased.
fn last_words(rows: &[&str]) -> String {
    let mut last: Vec<&str> = rows
        .iter()
        .rev()
        .filter(|row| !row.trim().is_empty())
        .take(ACTIVITY_STATUS_TAIL_LINES)
        .copied()
        .collect();
    last.reverse();
    last.join("\n").to_ascii_lowercase()
}

/// The hints of a row, `·` between them. A notice can stand at the right of the
/// same row, a gap away.
fn hints(row: &str) -> impl Iterator<Item = &str> {
    row.split('·')
        .flat_map(|part| part.split("  "))
        .map(str::trim)
}

/// Whether a row of hints offers exactly this one.
fn offers(rows: &[&str], hint: &str) -> bool {
    rows.iter().any(|row| hints(row).any(|part| part == hint))
}

/// The rows up to the first blank one, as the one line they were before a narrow
/// pane folded it.
fn unfolded(rows: &[&str]) -> String {
    let rows = rows.iter().take_while(|row| !row.is_empty());
    rows.map(|row| row.trim()).collect::<Vec<_>>().join(" ")
}

/// The last rows with no blank one between them.
fn last_rows<'a, 'b>(rows: &'a [&'b str]) -> &'a [&'b str] {
    let filled = |row: &&str| !row.is_empty();
    let end = rows.iter().rposition(filled).map_or(0, |last| last + 1);
    let gap = rows[..end].iter().rposition(|row| row.is_empty());
    &rows[gap.map_or(0, |gap| gap + 1)..end]
}

/// Those as the one line they were.
pub(crate) fn last_paragraph(rows: &[&str]) -> String {
    unfolded(last_rows(rows))
}

/// Question wording the older markers do not cover. Matched against the rows
/// that stand where a composer would, so a conversation that quotes one of
/// these is not a question.
const QUESTION_WORDS: [&str; 10] = [
    // Claude Code: permissions, a plan, its question tool.
    "do you want to ",
    "would you like to proceed",
    "tab to amend",
    "type something",
    "submit answers",
    // Claude Code and Codex.
    "trust this folder?",
    "enter to submit",
    // Codex: two of its first screens.
    "sign in with chatgpt",
    "trust all and continue",
    // Codex and Grok Build.
    "yes, proceed",
];

fn asks(words: &str) -> bool {
    is_agent_input_prompt(words) || QUESTION_WORDS.iter().any(|phrase| words.contains(phrase))
}

// ── one reader per CLI ──────────────────────────────────────────────────────

/// Claude Code animates one of these at the head of its turn row, unless it is
/// set to reduce motion: see `claude_turn`.
const CLAUDE_SPINNER: [char; 7] = ['·', '✢', '✳', '✶', '✻', '✽', '*'];

const CLAUDE_PROMPTS: [char; 4] = ['❯', '>', '!', '#'];

fn read_claude(rows: &[&str]) -> Option<ScreenState> {
    let composer = framed_composer(rows, &CLAUDE_PROMPTS);
    let above = composer.map_or(rows, |(top, _)| &rows[..top]);
    if says_over_claude(above, &["Waiting for your answer"]) {
        return Some(ScreenState::Asking);
    }
    let Some((top, bottom)) = composer else {
        // The transcript, a question or a menu has taken its place. The
        // transcript quotes whatever was said, questions included.
        let words = last_words(rows);
        let transcript = words
            .lines()
            .find(|row| hints(row).any(|hint| hint.starts_with("showing detailed")));
        return match transcript {
            Some(row) if offers(&[row], "dialog waiting") => Some(ScreenState::Asking),
            Some(row) if offers(&[row], "working") => Some(ScreenState::Working),
            Some(_) => Some(ScreenState::Hidden),
            // One of the background sessions, before it has drawn itself.
            None if words.contains("ctrl+z to detach") => Some(ScreenState::Hidden),
            None if says_over_claude(above, &SCROLLED_BACK) => Some(ScreenState::Hidden),
            None => claude_panel(rows),
        };
    };
    if holds_question(above) {
        return Some(ScreenState::Asking);
    }
    if let Some(turn) = claude_turn(above) {
        return Some(turn);
    }
    // The hint is up only while nothing is typed, and a narrow pane cuts it:
    // `⏵⏵ bypass permissions on · esc to inter…`.
    let below = &rows[bottom + 1..];
    let interrupts = |hint: &str| {
        let hint = hint.trim_end_matches('…');
        hint.starts_with("esc") && "esc to interrupt".starts_with(hint)
    };
    if below.iter().any(|row| hints(row).any(interrupts)) {
        return Some(ScreenState::Working);
    }
    if let Some(state) = claude_agents(below).or_else(|| claude_sessions(above, below)) {
        return Some(state);
    }
    // With nothing running it is `⏸ manual mode on · ? for …`.
    let cut = |row: &&str| {
        let rest = hints(row).any(|hint| hint.starts_with('?'));
        row.contains(['⏸', '⏵']) && row.ends_with('…') && !rest
    };
    let unhinted = holds_draft(rows[top + 1]) || below.iter().any(cut);
    // What `?` shows takes the place of all that stands under the composer:
    // `/ for commands    shift+tab to cycle modes`.
    let shortcuts = below
        .iter()
        .any(|row| row.trim_start().starts_with("/ for "));
    let covered = shortcuts
        || unhinted && covers_claude_turn(above)
        || out_of_view(above, unhinted)
        || hides_claude_agents(above, below);
    Some(if covered {
        ScreenState::Hidden
    } else {
        ScreenState::Ready
    })
}

/// What Claude Code says over a conversation that is scrolled back, and with it
/// whatever stood at its end. The words lie over the last row, which goes on at
/// either side of them, and name the way down:
///
/// ```text
///   of t Jump to bottom · fn+↓ to scroll nough
///   long Jump to bottom ↓ few
///   1 new message · fn+↓ to scroll
///   Waiting for your answer · fn+↓ to scroll
/// ```
const SCROLLED_BACK: [&str; 2] = ["Jump to bottom", "new message"];

fn says_over_claude(above: &[&str], notices: &[&str]) -> bool {
    let way_down = |rest: &str| {
        ["↓", "to scroll", "(click)"]
            .iter()
            .any(|way| rest.contains(way))
    };
    above.iter().rev().take(3).any(|row| {
        notices.iter().any(|notice| {
            row.split_once(notice)
                .is_some_and(|(_, rest)| way_down(rest))
        })
    })
}

/// Whether a question waits until the person is done typing. Claude Code never
/// takes the composer from under a draft. A permission and its question tool
/// stand over it without a cursor, and of the rest, a plan or something it
/// suggests, there is only a notice. A narrow pane cuts the first of these, and
/// folds the other:
///
/// ```text
///   Send or clear your message to answer · ctrl+s to stash
/// Claude has a question for you. It shows once you send or clear what you're typing.
/// ```
///
/// An answer can quote either, but not at the head of a row.
fn holds_question(above: &[&str]) -> bool {
    let told = "Send or clear your";
    let mut rows = last_rows(above).iter();
    let said = last_paragraph(above);
    rows.any(|row| row.trim_start().starts_with(told))
        || said.contains(&format!("is waiting. {told}"))
        || said.starts_with("Claude has a ")
            && said.contains("once you send or clear what you're typing")
}

/// Whether what Claude Code asks takes an answer only once the draft in its
/// composer is sent or cleared: until then every key goes into the draft. The
/// commands a `/` offers cover the words that say so, but a session that waits
/// has a composer on screen for no other reason.
pub(crate) fn draft_holds_question(screen: &str, waiting: bool) -> bool {
    let rows: Vec<&str> = screen.lines().map(str::trim_end).collect();
    framed_composer(&rows, &['❯']).is_some_and(|(top, _)| {
        let above = &rows[..top];
        waiting && holds_draft(rows[top + 1])
            || holds_question(above)
            || says_over_claude(above, &["Waiting for your answer"])
    })
}

/// Whether something is typed behind the mark at the head of a composer.
fn holds_draft(row: &str) -> bool {
    row.chars()
        .skip(1)
        .any(|character| !character.is_whitespace())
}

/// What stands where the composer was: a question, or a menu the person opened.
/// Either is a panel under a rule, and the end of the conversation stays in view
/// over a short one. Its last row names the key that leaves it, and the keys
/// tell the two apart, for `/rewind` lists what the person wrote, and `/btw`
/// answers in prose:
///
/// ```text
/// tab to amend · esc to cancel                           a permission
/// enter to confirm · esc to reject                       a server named in the folder
/// ↑/↓ to navigate · enter to continue · esc to cancel    /rewind
/// enter to confirm · esc to go back                      its second page
/// c to copy · f to fork · esc to close                   /btw
/// ```
///
/// On the main screen, where Claude Code draws when it is kept off the alternate
/// one, `/btw` has no rule. What a first run asks, the colours and the login, has
/// neither rule nor such a key.
///
/// A narrow pane folds the keys, and a short one cuts them off what the person
/// opened, `/config`. That has a rule of its own, `▔▔▔`. Its question tool shares
/// its keys with `/theme`, whose choices have no numbers.
fn claude_panel(rows: &[&str]) -> Option<ScreenState> {
    let edge = rows.iter().rposition(|row| is_rule(row));
    let (above, panel) = edge.map_or((rows, rows), |edge| (&rows[..edge], &rows[edge + 1..]));
    let own_menu = edge.is_some_and(|edge| rows[edge].starts_with('▔'));
    let words = last_words(panel);
    // The keys can be folded, and once began with a capital: `Esc to cancel`.
    let folded = last_paragraph(panel);
    let rows = panel.iter().copied().chain([folded.as_str()]);
    let rows: Vec<String> = rows.map(str::to_lowercase).collect();
    let panel: Vec<&str> = rows.iter().map(String::as_str).collect();
    let any = |keys: &[&str]| keys.iter().any(|key| offers(&panel, key));
    let closes = panel.iter().any(|row| leaves(row));
    let first_run = any(&["enter to continue"]) || words.contains("select login method");
    if edge.is_none() && first_run && !closes {
        return Some(ScreenState::Asking);
    }
    if !closes && !own_menu {
        return None;
    }
    let opened = any(&[
        "esc to close",
        "esc to go back",
        "enter to continue",
        "enter to use",
    ]);
    let numbered = panel.iter().any(|row| {
        let choice = row.trim_start().strip_prefix('❯');
        choice.is_some_and(|choice| is_numbered_choice(choice.trim_start()))
    });
    let chooses = !own_menu && numbered && any(&["enter to select", "space to toggle"]);
    let asked = chooses || any(&["enter to confirm", "esc to reject all"]) || asks(&words);
    Some(if closes && asked && !opened {
        ScreenState::Asking
    } else {
        claude_turn(above).unwrap_or(ScreenState::Hidden)
    })
}

/// Whether a row names the key that closes what is on screen. The one that stops
/// a turn closes nothing.
fn leaves(row: &str) -> bool {
    hints(row).any(|key| key.starts_with("esc to ") && !key.starts_with("esc to interrupt"))
}

/// Whether the turn row, had there been one, would be out of view. A draft takes
/// the hint under the composer away, so then nothing tells.
///
/// The conversation can be scrolled back. The commands a `/` offers, and the
/// files an `@` does, are drawn over the turn row, straight on the composer. A
/// notice may stand there as well, alone at the right of the pane:
/// `auto-compact next`.
fn covers_claude_turn(above: &[&str]) -> bool {
    let indent = |row: &str| row.chars().take_while(|c| c.is_whitespace()).count();
    let mut on_composer = above.iter().rev().take_while(|row| !row.is_empty());
    says_over_claude(above, &SCROLLED_BACK)
        || on_composer
            .find(|row| indent(row) <= 4)
            .is_some_and(|row| !at_edge(row) && !row.trim_start().starts_with('⎿'))
}

/// Whether a draft or a menu has pushed all there was over the composer out of a
/// short pane, the turn row with it. On the main screen a menu opened during a
/// turn is drawn there, and takes the hint under the composer away.
fn out_of_view(above: &[&str], unhinted: bool) -> bool {
    let in_view = above.iter().any(|row| at_edge(row) && !is_rule(row));
    !in_view && (unhinted || leaves(&last_paragraph(above).to_lowercase()))
}

/// Whether work was left behind, and what stands under the composer now took the
/// place of the list that would tell whether it still runs: the hint of shell
/// mode, or on the main screen the commands and files to pick from. The list
/// hangs under the row with the permission mode, `⏸ manual mode on`. The turn
/// that left the work ends in this, for good:
///
/// ```text
/// ✻ Waiting for 1 background agent to finish
/// ```
fn hides_claude_agents(above: &[&str], below: &[&str]) -> bool {
    let turn = above
        .iter()
        .rev()
        .find(|row| row.starts_with(CLAUDE_SPINNER));
    let left_work = turn.is_some_and(|row| row.contains(" Waiting for "));
    let mode = |hint: &str| hint.starts_with(['⏸', '⏵']) || hint == "? for shortcuts";
    left_work && !below.iter().any(|row| hints(row).any(mode))
}

/// The turn row, which stands above the composer for as long as a turn runs:
/// `✻ Honking… (9s · ↓ 499 tokens)`. A finished turn leaves one without the
/// ellipsis, `✻ Brewed for 59s · done 0:00`, and so does one that lost its line
/// to the model, but it goes on: `✻ Connection dropped (ECONNRESET) · retrying in
/// 5s · attempt 4/10`. A command of the person's own has none. It counts its time
/// under what it prints, which can end in a time of its own, `✓ built (3s)`:
///
/// ```text
/// ! cargo test                 ! cargo test
///   ⎿  Running… (2s)             ⎿  Compiling one
///                                   … +2 lines (8s)
/// ```
///
/// For who asked for less motion the turn row starts with a dot that stands still,
/// `● Honking… (9s · ↓ 499 tokens)`. So can an answer, which seldom ends in an
/// ellipsis.
///
/// On the main screen a menu opened during a turn stands between that row and
/// the composer, under a rule of its own.
fn claude_turn(above: &[&str]) -> Option<ScreenState> {
    let at = above
        .iter()
        .rposition(|row| at_edge(row) && !is_rule(row))?;
    let row = above[at];
    let under = &above[at + 1..];
    if under.iter().any(|row| says_interrupted(row)) {
        return None;
    }
    let counts = |row: &&str| {
        let row = row.trim_start().trim_start_matches('⎿').trim_start();
        let timed = row.strip_suffix(')').and_then(|row| row.rsplit_once('('));
        timed.is_some_and(|(what, time)| {
            let own = what.starts_with('…') || matches!(what.trim_end(), "" | "Running…");
            own && is_time(time)
        })
    };
    if row.starts_with('!') && under.iter().any(counts) {
        return Some(ScreenState::Working);
    }
    let retries = || unfolded(&above[at..]).contains("· retrying in ");
    let still = row.starts_with('●') && (row.ends_with('…') || row.contains("… ("));
    let moving = row.starts_with(CLAUDE_SPINNER) && (row.contains('…') || retries());
    if !still && !moving {
        return None;
    }
    // The answer is out, and a Stop hook can still send the turn back to work.
    Some(if row.contains("running Stop hooks") {
        ScreenState::Hidden
    } else {
        ScreenState::Working
    })
}

/// What the list of agents under the composer adds. They keep working after the
/// turn that started them:
///
/// ```text
///   ⏺ main
///   ◯ general-purpose  Run the tests          33s · ↓ 30.1k tokens
///   ◯ review  ▰▰▰▰▰▱▱▱▱▱  1/2 · 40s · ↓ 28.6k tokens
/// ```
///
/// One that no longer works says so before the time, `stopped · 33s`, and so
/// does one with only a shell left, `waiting on 1 shell · …`, which may be a
/// server. A workflow stays for a while once its bar is full. The filled circle
/// is the conversation on screen: with another than `main` there, what the
/// session itself does is out of sight.
fn claude_agents(below: &[&str]) -> Option<ScreenState> {
    let mut away = false;
    for row in below {
        let row = row.trim_start_matches(['❯', ' ', '\u{a0}']);
        let Some(agent) = row.strip_prefix('◯') else {
            continue;
        };
        let figures = agent.rsplit("  ").next().unwrap_or(agent);
        let time = figures.split(" · ").next().unwrap_or(figures).trim();
        // A narrow pane leaves one blank before the time.
        let time = time.rsplit(' ').next().unwrap_or(time);
        let timed =
            time.starts_with(|c: char| c.is_ascii_digit()) && time.ends_with(['s', 'm', 'h']);
        if agent.contains('▱') || timed {
            return Some(ScreenState::Working);
        }
        away |= agent.trim() == "main";
    }
    away.then_some(ScreenState::Hidden)
}

/// What the list of background sessions says, which the left arrow opens in an
/// empty composer. The conversation that was on screen is one of them from then
/// on, and works on out of sight. A composer for a new one stands under the list:
///
/// ```text
///            1 awaiting input · 1 working
///   Your session moved to the background · enter to open · esc to return
///   Working
/// ❯ ✽ fix the login  Reading the form                      12s
/// ────────────────────────────────────────────────────────────
/// ❯ describe a task for a new session
/// ────────────────────────────────────────────────────────────
///   enter to open · space to reply · ctrl+x to remove · ? for shortcuts
/// ```
///
/// Which of them was this one, nothing tells, so only with none at work is it
/// known not to be.
fn claude_sessions(above: &[&str], below: &[&str]) -> Option<ScreenState> {
    if !lists_claude_sessions(below) {
        return None;
    }
    let numbered = |part: &str| {
        let number = part.split_once(' ').map(|(number, _)| number);
        number.is_some_and(|number| number.parse::<u32>().is_ok())
    };
    let counts = above
        .iter()
        .map(|row| row.trim())
        .find(|row| row.split(" · ").all(numbered));
    Some(match counts {
        Some(counts) if !counts.contains(" working") => ScreenState::Ready,
        _ => ScreenState::Hidden,
    })
}

/// Whether the keys under a composer are those of that list. The help it has
/// takes their place: `ctrl+r to rename    ctrl+s to switch views`.
fn lists_claude_sessions(below: &[&str]) -> bool {
    let keys = ["open", "return", "create", "collapse", "expand"];
    let of_list = |hint: &str| {
        let enter = hint.strip_prefix("enter to ");
        enter.is_some_and(|what| keys.contains(&what)) || hint == "ctrl+s to switch views"
    };
    below.iter().any(|row| hints(row).any(of_list))
}

/// Whether what is typed would start a session of its own, and not go to the one
/// that was on screen.
pub(crate) fn starts_another_session(screen: &str) -> bool {
    let rows: Vec<&str> = screen.lines().map(str::trim_end).collect();
    framed_composer(&rows, &['❯'])
        .is_some_and(|(_, bottom)| lists_claude_sessions(&rows[bottom + 1..]))
}

fn read_antigravity(rows: &[&str]) -> Option<ScreenState> {
    let composer = framed_composer(rows, &['>', '!']);
    let below = composer.map_or(rows, |(_, bottom)| &rows[bottom + 1..]);
    let words = last_words(below);
    let listed = words.contains("↑/↓ navigate");
    // `⚑ 1 needs you` counts the agents behind the one on screen as well. The
    // other two are keys only a question and a permission offer.
    let asked = words.contains("⚑") && words.contains("needs you")
        || listed && (words.contains("esc skip") || words.contains("tab amend") || asks(&words));
    if asked {
        return Some(ScreenState::Asking);
    }
    if listed {
        return Some(ScreenState::Hidden);
    }
    let (top, bottom) = composer?;
    let below = &rows[bottom + 1..];
    // The key hint says `esc to cancel` only while nothing is typed, and gives
    // way to this once a message is queued behind the turn.
    let hinted = below.iter().any(|row| {
        let hint = row.trim_start().to_ascii_lowercase();
        hint.starts_with("esc to cancel") || hint.starts_with("press up to edit queued messages")
    });
    // The turn row: `⣷ Working... 1s`, or a line of what it is thinking.
    let running = rows[..top]
        .iter()
        .rev()
        .find(|row| at_edge(row) && !row.starts_with(['▸', '⚠']))
        .is_some_and(|row| row.starts_with(is_braille));
    // Subagents (`/teamwork`, `/boost`, `invoke_subagent`) and swarms (`/swarm`)
    // keep running in the active-items tray and footer below the composer after
    // the parent pauses on `? for shortcuts` (change 472).
    let agents = antigravity_active_agents(below);
    Some(if hinted || running || agents {
        ScreenState::Working
    } else {
        ScreenState::Ready
    })
}

/// Whether Antigravity CLI's area under the composer shows running subagents or
/// an active swarm:
///
/// ```text
///   ● Agent(teamwork_orchestrator: Orchestrator) · Gemini Hydrogen  Waiting for subagents · 12m
///   ● Swarm(parser rewrite)  @worker: running tests · 4 posts  alt+b board
///   ? for shortcuts        auto · Gemini Neon · xhigh · 3 subagents · /agents
/// ```
///
/// Finished tray rows (`Done`, `Killed`, `Error:`, `· worked `, `✓ done`,
/// `dismiss`) and background shell tasks (`task(s) · /tasks`) do not count.
fn antigravity_active_agents(below: &[&str]) -> bool {
    below.iter().any(|row| {
        let trimmed = row.trim_start_matches(['❯', '▸', '▾', ' ', '\u{a0}']);
        antigravity_agent_row_running(trimmed)
            || antigravity_swarm_row_running(trimmed)
            || antigravity_footer_has_subagents(trimmed)
    })
}

fn antigravity_agent_row_running(row: &str) -> bool {
    let Some(rest) = row.strip_prefix("● Agent(") else {
        return false;
    };
    if rest.contains(" · worked ") {
        return false;
    }
    let Some((_, tail)) = rest.split_once(')') else {
        // Narrow pane truncated before `)`: still an active tray item.
        return true;
    };
    let status = tail
        .split_once("  ")
        .map_or(tail, |(_, after)| after)
        .trim_start()
        .split("  ")
        .next()
        .unwrap_or("")
        .split(" · ")
        .next()
        .unwrap_or("")
        .trim();
    !matches!(status, "Done" | "Killed") && !status.starts_with("Error:")
}

fn antigravity_swarm_row_running(row: &str) -> bool {
    let Some(rest) = row
        .strip_prefix("● Swarm(")
        .or_else(|| row.strip_prefix("● Swarm "))
    else {
        return false;
    };
    let lower = rest.to_ascii_lowercase();
    if lower.contains("✓ done") || lower.ends_with(" dismiss") {
        return false;
    }
    if let Some((_, tail)) = rest.split_once(')') {
        let status = tail.trim_start().split("  ").next().unwrap_or("").trim();
        if status.eq_ignore_ascii_case("done") {
            return false;
        }
    }
    true
}

fn antigravity_footer_has_subagents(row: &str) -> bool {
    if !row.contains("/agents") {
        return false;
    }
    row.split(" · ").any(|segment| {
        let mut parts = segment.split_whitespace().rev();
        let Some(unit) = parts.next() else {
            return false;
        };
        if !matches!(unit, "subagent" | "subagents") {
            return false;
        }
        parts
            .next()
            .and_then(|count| count.parse::<u32>().ok())
            .is_some_and(|count| count > 0)
    })
}

fn read_codex(rows: &[&str]) -> Option<ScreenState> {
    let rows = codex_conversation(rows);
    let (top, below) = if let Some((top, bottom)) = framed_composer(&rows, &['›', '!']) {
        (top, bottom + 1)
    } else {
        // A narrow pane folds the keys and leaves out the blank row over them,
        // so this can be the whole list. Of the last key it can leave the name,
        // or nothing but the `·` before it.
        let keys = last_paragraph(&rows);
        let closes = ["esc close", "esc back", "esc"];
        let closes = keys.ends_with('·') || closes.iter().any(|key| offers(&[&keys], key));
        // The composer's mark also points at a choice in a list, and at a
        // message already sent. Releases before 0.180 drew the composer
        // without its rules.
        let marked = rows
            .iter()
            .rposition(|row| row.trim_start().starts_with('›'));
        let Some(marked) = marked else {
            return closes.then_some(ScreenState::Hidden);
        };
        let text = rows[marked].trim_start().trim_start_matches('›');
        let numbered = is_numbered_choice(text.trim_start());
        if !at_edge(rows[marked]) || numbered {
            // The last answer stays in view over a list, and can offer more in
            // the words of a question. So the choices tell, `1. Yes, proceed`,
            // and the keys under them. Only what it asks before it starts, the
            // folder or a newer model, can be left by quitting. The choices of
            // `/resume` have no numbers, and are what the person once wrote.
            let before_start = offers(&[&keys], "⌃c quit");
            let gap = rows[..marked].iter().rposition(|row| row.is_empty());
            let list = &rows[gap.map_or(0, |gap| gap + 1)..];
            let under = last_paragraph(&rows[marked + 1..]);
            let asked = if numbered {
                asks(&keys.to_ascii_lowercase()) || asks(&last_words(list))
            } else {
                asks(&under.to_ascii_lowercase())
            };
            return Some(if before_start || asked {
                ScreenState::Asking
            } else {
                ScreenState::Hidden
            });
        }
        // A panel of the person's own that offers nothing to choose, `/status`.
        if closes {
            return Some(ScreenState::Hidden);
        }
        if rows[marked + 1..].iter().any(|row| at_edge(row)) {
            return None;
        }
        (marked, marked + 1)
    };
    // The run state its status line can end in.
    let working = codex_works(&rows, top) || offers(&rows[below..], "Working");
    Some(if working {
        ScreenState::Working
    } else {
        ScreenState::Ready
    })
}

/// Whether a Codex turn runs, going by its row: `• Working (7s • esc to
/// interrupt) · …`. The heading is whatever the model is at, the key is the
/// person's to choose, the bullet goes with the animations, and a narrow pane
/// cuts the end off, so the time is what tells.
///
/// Between that row and the composer, at `top`, can stand the messages that
/// wait for the turn, under headings of their own, and a list to pick a command
/// or a file from.
fn codex_works(rows: &[&str], top: usize) -> bool {
    let above = &rows[..top];
    let mut end = top;
    while let Some(at) = above[..end].iter().rposition(|row| at_edge(row)) {
        let row = above[at];
        let holds = |mark: &str| {
            let mut under = above[at + 1..end].iter();
            under.any(|row| row.trim_start().starts_with(mark))
        };
        if !row.starts_with(['›', '↑', '↓']) && !holds("↳") {
            let timed = row.split('(').skip(1).any(|rest| {
                let time = rest.split(" • ").next().unwrap_or(rest);
                time.len() < rest.len() && is_time(time)
            });
            // Cut before the time, the row runs up to the pane's edge. An
            // answer can end in the same mark anywhere.
            let cut = row.starts_with(['•', '◦']) && row.ends_with('…') && {
                let widths = rows.iter().map(|row| terminal_display_columns(row));
                terminal_display_columns(row) + 1 >= widths.max().unwrap_or(0)
            };
            // An answer can quote such a row. It has the turn's length under it.
            return (timed || cut) && !holds("Worked for ");
        }
        end = at;
    }
    false
}

/// Codex can draw its list of sessions to the left of the conversation, with a
/// `│` between the two on every row.
fn codex_conversation<'a>(rows: &[&'a str]) -> Vec<&'a str> {
    let mut last = rows.iter().rev().filter(|row| !row.is_empty()).take(6);
    if !last.all(|row| row.contains('│')) {
        return rows.to_vec();
    }
    rows.iter()
        .map(|row| {
            row.split_once('│')
                .map_or(*row, |(_, right)| right.strip_prefix(' ').unwrap_or(right))
        })
        .collect()
}

fn read_opencode(rows: &[&str]) -> Option<ScreenState> {
    // The bottom edge of the box the composer is drawn in.
    let edge = rows
        .iter()
        .rposition(|row| row.trim_start().starts_with("╹▀▀▀"));
    let below = edge.map_or(rows, |edge| &rows[edge + 1..]);
    // `⬝⬝⬝■■■ esc interrupt`, or `[⋯]` for who wants nothing to move. A narrow
    // pane draws over the words: `⬝⬝⬝■■■shift+tab agents`.
    let words = last_words(below);
    let hinted = words.contains("esc interrupt") || words.contains("again to interrupt");
    let bar = |row: &&str| row.trim_start().starts_with(['■', '⬝']) || row.contains("[⋯]");
    if edge.is_some() && (hinted || below.iter().any(bar)) {
        return Some(ScreenState::Working);
    }
    // `┃  △ Permission required`, which can have a long change under it, and the
    // question tool's `enter submit   esc dismiss`, each of which a narrow pane
    // folds on its own.
    let permission = below
        .iter()
        .any(|row| row.trim_start().starts_with('┃') && row.contains('△'));
    if permission || words.contains("esc") && words.contains("dismiss") {
        return Some(ScreenState::Asking);
    }
    edge.map(|_| ScreenState::Ready)
}

fn read_grok(rows: &[&str]) -> Option<ScreenState> {
    // The bottom edge of the composer's frame. A question replaces it.
    let edge = rows
        .iter()
        .rposition(|row| row.trim_start().starts_with("╰─"));
    let below = edge.map_or(rows, |edge| &rows[edge + 1..]);
    // `┃  3 (●) Yes, proceed`. The turn's own hints stay up around it.
    let choices = below
        .iter()
        .any(|row| row.trim_start().starts_with('┃') && row.contains(['○', '●']));
    if choices || asks(&last_words(below)) {
        return Some(ScreenState::Asking);
    }
    let edge = edge?;
    // `⠸ Waiting for response… 0.4s   0.4s [stop]`, and `⠹ Starting session…`
    // before the first turn has a hint of its own.
    let running = rows[..edge]
        .iter()
        .rev()
        .filter(|row| !row.is_empty())
        .take(ACTIVITY_STATUS_TAIL_LINES)
        .any(|row| {
            row.ends_with("[stop]") || row.trim_start().starts_with(is_braille) && row.contains('…')
        });
    let hinted = last_words(below).contains("ctrl+c:cancel");
    Some(if running || hinted {
        ScreenState::Working
    } else {
        ScreenState::Ready
    })
}

/// What is left when no composer was found: the hints alone. Working wins, for
/// an agent can print a numbered list in the middle of a turn.
fn read_wording(provider: Option<CliProvider>, tail: &str) -> ScreenState {
    let words = tail.to_ascii_lowercase();
    let starts = |hint: &str| words.lines().any(|row| row.starts_with(hint));
    let antigravity = provider == Some(CliProvider::Gemini);
    if is_agent_working(tail) || antigravity && starts("esc to cancel") {
        ScreenState::Working
    } else if asks(&words) {
        ScreenState::Asking
    } else if antigravity && starts("? for shortcuts") {
        ScreenState::Ready
    } else if ["esc to ", "esc close", "esc back", "esc exit"]
        .iter()
        .any(|key| words.contains(key))
    {
        // A menu that names the key that closes it.
        ScreenState::Hidden
    } else {
        ScreenState::Unknown
    }
}
