use crate::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Project {
    pub(crate) id: Uuid,
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    pub(crate) added_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Session {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) name: String,
    pub(crate) goal: String,
    pub(crate) agent: String,
    pub(crate) tmux_name: String,
    pub(crate) created_at: u64,
    /// When this terminal's agent process was last started, which is not when
    /// the record was created: a queued session waits for its dependencies and
    /// a failed one is retried later. Recovering the conversation a CLI created
    /// for this terminal needs the launch, not the record. `None` on records
    /// written before this was kept.
    #[serde(default)]
    pub(crate) launched_at: Option<u64>,
    pub(crate) status: SessionStatus,
    #[serde(default)]
    pub(crate) worktree_path: Option<PathBuf>,
    #[serde(default)]
    pub(crate) branch: Option<String>,
    #[serde(default)]
    pub(crate) agent_command: String,
    /// The provider-owned conversation created for this managed terminal.
    ///
    /// This is intentionally separate from Operon's record UUID: the CLI
    /// owns the conversation and its resume contract. Once captured, later
    /// launches reopen the destination's restored native conversation.
    #[serde(default)]
    pub(crate) native_session_id: Option<String>,
    #[serde(default)]
    pub(crate) native_session_path: Option<PathBuf>,
    /// Working directory where the provider created or tracks
    /// `native_session_id`, kept separate from `worktree_path` so switching
    /// worktrees during a run does not break transcript lookup or resume.
    #[serde(default)]
    pub(crate) native_session_cwd: Option<PathBuf>,
    /// How this terminal came to exist, when it did not start as a plain
    /// launch. `None` on records written before this was kept, and on ordinary
    /// launches, where there is nothing extra to say.
    #[serde(default)]
    pub(crate) origin: Option<SessionOrigin>,
    #[serde(default)]
    pub(crate) depends_on: Vec<Uuid>,
    /// Whether `name` was automatically assigned from a git branch or worktree.
    /// Cleared when the user manually renames the session, so manual tab names
    /// are never overwritten by subsequent branch/worktree switches.
    #[serde(default)]
    pub(crate) auto_named: bool,
}

/// What the agent inside a managed terminal is doing right now.
///
/// A pane stays alive for the whole conversation, so pane death only reports
/// that the CLI quit. Finishing a turn is instead visible on screen: every
/// supported CLI prints an interrupt hint while a turn runs and drops it once
/// the turn is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentActivity {
    Working,
    AwaitingInput,
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActivityNotice {
    Finished,
    NeedsInput,
}

/// How a managed terminal came to exist, when it was not a plain launch.
///
/// The list shows what a conversation is about, not how it was created, so this
/// is not drawn on its own. It is the fallback title for a session whose
/// conversation has no request to quote, and it stays on the record either way:
/// it is persisted history, and dropping the field would rewrite the user's own
/// data.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) enum SessionOrigin {
    /// Every recorded turn of another CLI's conversation was copied in.
    Restored { from: CliProvider },
    /// The provider's own conversation was reopened with its native resume ID.
    Resumed { from: CliProvider },
    /// A tmux session Operon did not launch, adopted after a restart.
    Adopted,
    /// A terminal opened without an agent.
    PlainTerminal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TmuxState {
    Alive,
    Dead,
    Gone,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TmuxObservation {
    pub(crate) state: TmuxState,
    pub(crate) exit_status: Option<i32>,
}

/// A managed terminal's activity as it has settled after debouncing, plus the
/// observation currently being confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Worktree {
    pub(crate) path: PathBuf,
    pub(crate) branch: Option<String>,
    pub(crate) is_main: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OrphanedTmuxSession {
    pub(crate) name: String,
    pub(crate) created_at: u64,
    pub(crate) cwd: PathBuf,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PullRequest {
    pub(crate) number: u64,
    pub(crate) title: String,
    #[serde(rename = "headRefName")]
    pub(crate) head_ref_name: String,
    #[serde(rename = "isDraft")]
    pub(crate) is_draft: bool,
    pub(crate) url: String,
    #[serde(rename = "reviewDecision")]
    pub(crate) review_decision: Option<String>,
    #[serde(rename = "statusCheckRollup", default)]
    pub(crate) checks: Vec<PrCheck>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PrCheck {
    #[serde(default)]
    pub(crate) conclusion: Option<String>,
    #[serde(default)]
    pub(crate) status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChangedFile {
    pub(crate) status: String,
    pub(crate) path: String,
}

#[derive(Debug, Clone)]
pub(crate) struct GitChangesSnapshot {
    pub(crate) status: String,
    pub(crate) files: Vec<ChangedFile>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FileScanSnapshot {
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) truncated: bool,
    pub(crate) unreadable_directories: usize,
}

/// A node of the project tree. The scan behind it returns file paths only, so
/// the directories here are the ones those paths imply: a directory this app
/// cannot see inside, or one holding nothing but ignored files, has no node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileTreeNode {
    /// The last component, which is what the row shows.
    pub(crate) name: String,
    /// The whole path, relative to the project root. This is what a document,
    /// a git status, and a diff are all keyed by.
    pub(crate) path: PathBuf,
    /// Empty for a file. A directory always has at least one child, or the
    /// scan would not have implied it.
    pub(crate) children: Vec<FileTreeNode>,
    /// Precomputed content hash of `(name, path, children)` computed bottom-up
    /// in `build_file_tree`, so `file_tree_fingerprint` runs in O(top-level roots).
    pub(crate) subtree_hash: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) enum SessionStatus {
    Starting,
    Active,
    Queued,
    Exited,
    Failed,
    Cancelled,
    /// The terminal is gone and this app never saw how it ended.
    ///
    /// Managed panes are launched with `remain-on-exit on`, so an agent that
    /// finishes on its own leaves a dead pane carrying its exit status behind
    /// it — that is what `Exited` and `Failed` are read from. A session can
    /// therefore only vanish outright when something outside this app removed
    /// it: the machine restarted, the tmux server was killed, the user ran
    /// `tmux kill-session` by hand. None of those is the agent failing, and
    /// none of them is the agent succeeding either.
    Lost,
    Unknown,
}

/// How a file changed, and why it is being shown that way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiffFileChange {
    Added,
    Removed,
    Renamed,
    Modified,
}

/// What one tmux observation is allowed to say about a session's state.
///
/// Only an exit status the app actually read is grounds for a verdict: `0` is
/// `Exited` and anything else is `Failed`. A pane that is dead without a status,
/// or a session that is not there at all, ends as `Lost` — the run is over and
/// the outcome was never observed. Calling either of those a failure puts a red
/// mark on work that most likely finished, which is what happens to every
/// session on the list after a reboot takes the tmux server with it.
pub(crate) fn session_status_after_observation(
    current: &SessionStatus,
    observation: TmuxObservation,
) -> Option<SessionStatus> {
    if !matches!(
        current,
        SessionStatus::Starting | SessionStatus::Active | SessionStatus::Unknown
    ) {
        return None;
    }
    match (observation.state, observation.exit_status) {
        (TmuxState::Alive, _) => {
            (*current != SessionStatus::Active).then_some(SessionStatus::Active)
        }
        (TmuxState::Dead, Some(0)) => Some(SessionStatus::Exited),
        (TmuxState::Dead, Some(_)) => Some(SessionStatus::Failed),
        (TmuxState::Dead, None) | (TmuxState::Gone, _) => Some(SessionStatus::Lost),
        (TmuxState::Unknown, _) => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RetryTmuxAction {
    Ready,
    RemoveDead,
    RefuseAlive,
    RefuseUnknown,
}

/// A keystroke or committed text fragment destined for the active tmux pane.
/// Keeping text distinct from named keys is important: tmux's literal mode
/// preserves Japanese/IME text and punctuation, while named keys preserve TUI
/// controls such as arrows, Tab, and Ctrl+C.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TerminalInput {
    Text(String),
    Key(String),
    /// Text handed over as one paste — bracketed when the pane's program
    /// asked for bracketed paste — the way a terminal hands over files
    /// dropped on it, so an agent CLI can attach an image by its path.
    Paste(String),
    /// Raw bytes, for escape sequences no key name spells — a mouse wheel
    /// report in the encoding the CLI asked for (change 355).
    Bytes(Vec<u8>),
}

/// The cursor tmux reports, in its own grid coordinates.
///
/// `y` counts rows from the top of the pane's screen — rows of the pane, not of
/// the capture: scrollback sits above it and is why the two disagree. Keeping
/// the pane's row height with the position means the pane can find the caret's
/// row inside a capture of any length (change 155).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TerminalCursor {
    pub(crate) x: u16,
    pub(crate) y: u16,
    pub(crate) pane_rows: u16,
    pub(crate) mouse: TerminalMouse,
}

/// What the program in the pane asked of the mouse, as tmux reports it.
///
/// A full-screen CLI on the alternate screen keeps its history itself; tmux
/// has none to show, so the pane's own scroll area has nothing to scroll. The
/// wheel belongs to the CLI then, as it does in any native terminal (change
/// 355).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TerminalMouse {
    /// `#{alternate_on}`: the pane is on the alternate screen.
    pub(crate) alternate: bool,
    /// `#{mouse_any_flag}`: the program turned on mouse reporting.
    pub(crate) tracking: bool,
    /// `#{mouse_sgr_flag}`: reports go in the SGR (1006) encoding.
    pub(crate) sgr: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TerminalCapture {
    pub(crate) output: String,
    pub(crate) cursor: Option<TerminalCursor>,
}

/// How a file changed, and why it is being shown that way.
/// What one tmux observation is allowed to say about a session's state.
///
/// Only an exit status the app actually read is grounds for a verdict: `0` is
/// `Exited` and anything else is `Failed`. A pane that is dead without a status,
/// or a session that is not there at all, ends as `Lost` — the run is over and
/// the outcome was never observed. Calling either of those a failure puts a red
/// mark on work that most likely finished, which is what happens to every
/// session on the list after a reboot takes the tmux server with it.
/// Metadata stamp used by file watchers to skip re-reading unchanged large/binary files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FileStamp {
    pub(crate) len: u64,
    pub(crate) modified_nanos: u128,
}

impl FileStamp {
    #[allow(dead_code)]
    pub(crate) fn from_metadata(meta: &fs::Metadata) -> Self {
        let modified_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        Self {
            len: meta.len(),
            modified_nanos,
        }
    }
}

/// Pre-decoded RGBA pixel buffer produced on a background thread.
#[derive(Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct ImagePixels {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
}

impl std::fmt::Debug for ImagePixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImagePixels")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("bytes", &self.rgba.len())
            .finish()
    }
}

/// What the editor read when it opened a file.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum FileOpenOutcome {
    Text(String),
    Image {
        bytes: Vec<u8>,
        width: u32,
        height: u32,
    },
    /// Large UTF-8 text file backed by `FileExt::read_at` streaming chunks.
    PagedText(Arc<crate::viewer::PagedTextSource>),
    /// Binary or oversized file backed by `FileExt::read_at` 16-byte hex pages.
    BinaryHex(Arc<crate::viewer::PagedHexSource>),
    /// Parsed SVG vector document with its source text.
    Svg {
        source: String,
        parsed: Arc<crate::viewer::SvgDocument>,
        stamp: FileStamp,
    },
    /// Local HTML document opened for WebKit preview and source viewing.
    Html {
        source: String,
        path: PathBuf,
        stamp: FileStamp,
    },
    /// Structured config/data (JSON/JSONL/YAML/TOML/XML) with parsed tree.
    Structured {
        text: String,
        parsed: Arc<crate::viewer::StructuredDocument>,
        stamp: FileStamp,
    },
    /// Delimited table (CSV/TSV) with parsed rows up to cap.
    Tabular {
        text: String,
        table: Arc<crate::viewer::TabularDocument>,
        stamp: FileStamp,
    },
    /// Standalone `.diff`/`.patch` file parsed into `DiffFile` sections.
    DiffDoc {
        text: String,
        files: Arc<Vec<DiffFile>>,
        stamp: FileStamp,
    },
    /// PDF document inspected via CoreGraphics/PDFKit.
    Pdf(Arc<crate::viewer::PdfDocumentState>),
    /// Audio/Video media document inspected via AVFoundation.
    Media(Arc<crate::viewer::MediaDocumentState>),
    /// Archive (ZIP/TAR/GZ) inspected safely with entry tree.
    Archive(Arc<crate::viewer::ArchiveDocumentState>),
    /// The file is there and this pane cannot edit it — it is binary, or past
    /// `EDITOR_FILE_MAX_BYTES`. The reason is shown in place of the content.
    Unopenable(String),
}

#[allow(dead_code)]
impl FileOpenOutcome {
    pub(crate) fn raw_text(&self) -> Option<&str> {
        match self {
            Self::Text(text)
            | Self::Svg { source: text, .. }
            | Self::Html { source: text, .. }
            | Self::Structured { text, .. }
            | Self::Tabular { text, .. }
            | Self::DiffDoc { text, .. } => Some(text.as_str()),
            Self::Image { .. }
            | Self::PagedText(_)
            | Self::BinaryHex(_)
            | Self::Pdf(_)
            | Self::Media(_)
            | Self::Archive(_)
            | Self::Unopenable(_) => None,
        }
    }

    pub(crate) fn stamp(&self) -> Option<FileStamp> {
        match self {
            Self::PagedText(src) => Some(src.stamp),
            Self::BinaryHex(src) => Some(src.stamp),
            Self::Svg { stamp, .. }
            | Self::Html { stamp, .. }
            | Self::Structured { stamp, .. }
            | Self::Tabular { stamp, .. }
            | Self::DiffDoc { stamp, .. } => Some(*stamp),
            Self::Pdf(pdf) => Some(pdf.stamp),
            Self::Media(media) => Some(media.stamp),
            Self::Archive(archive) => Some(archive.stamp),
            Self::Text(_) | Self::Image { .. } | Self::Unopenable(_) => None,
        }
    }
}

/// A file open in the editor.
///
/// `disk` is the whole point of this struct. Agents in this app write to the
/// same working tree a person is reading, so "what I loaded" and "what is there
/// now" are routinely different, and a save that did not check would delete an
/// agent's work without saying so. It is also what the unsaved-changes mark and
/// the editor's own diff are computed from.
/// The ways the editor shows the file it has open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditorView {
    Edit,
    /// Markdown, rendered. The reason this app has an editor at all is that
    /// agents write Markdown — plans, notes, reviews — and reading it as
    /// source is reading it in the wrong format.
    Preview,
    /// Side-by-side source editing + live preview (Markdown, HTML, SVG, Structured).
    #[allow(dead_code)]
    Split,
    /// This file's diff against the last commit, which is the question
    /// "what did the agent just do to this file" asked one file at a time.
    Diff,
    /// Each line beside the commit that last changed it (change 307).
    Annotate,
}

impl EditorView {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Edit => tr("編集"),
            Self::Preview => tr("プレビュー"),
            Self::Split => tr("分割"),
            Self::Diff => tr("差分"),
            Self::Annotate => tr("注釈"),
        }
    }
    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::Edit => ICON_EDIT,
            Self::Preview => ICON_PREVIEW,
            Self::Split => ICON_SPLIT,
            Self::Diff => ICON_DIFF,
            Self::Annotate => ICON_ANNOTATE,
        }
    }
}

/// What one line of a unified diff is, decided once while the diff is parsed so
/// that the drawing code never looks at a leading character again. Reviewing an
/// agent's work is the reason this app exists, and a diff drawn as one block of
/// uncoloured monospace is a diff nobody reads.
/// One line of a hunk, already split from its marker and numbered against both
/// sides of the change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiffLine {
    pub(crate) kind: DiffLineKind,
    /// Where the line sits in the file before and after the change. A line
    /// exists on only one side of an addition or a removal, so the gutter
    /// leaves the other number blank rather than guessing at one.
    pub(crate) old_number: Option<usize>,
    pub(crate) new_number: Option<usize>,
    /// The line without its `+`, `-`, or leading space. A hunk header and a
    /// note keep their text as git wrote it.
    pub(crate) text: String,
    /// Byte ranges into `text` that differ from the line this one replaced.
    ///
    /// Empty for every line that is not half of a rewrite: a context line, a
    /// hunk header, a note, and an addition or removal with no counterpart all
    /// carry none. Filled while the diff is parsed, never while it is drawn —
    /// the pane lays out its visible rows every frame and the diff behind them
    /// does not change between two of them.
    pub(crate) highlights: Vec<std::ops::Range<usize>>,
}

/// One file's worth of a unified diff. `git diff` writes every file into one
/// stream; splitting it back apart is what lets the review screen show a list
/// of files with a count beside each one instead of a wall of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiffFile {
    /// What to call this file: the path it has after the change, or the one it
    /// had where the change deletes it.
    pub(crate) path: String,
    /// The name it had, where the change renames it.
    pub(crate) renamed_from: Option<String>,
    pub(crate) change: DiffFileChange,
    pub(crate) lines: Vec<DiffLine>,
    pub(crate) added: usize,
    pub(crate) removed: usize,
    /// The longest line in characters, which is how far the review pane has to
    /// let a person scroll sideways. Measured while parsing: doing it while
    /// drawing would mean walking every line of a 180 KiB diff on every frame.
    pub(crate) widest: usize,
    /// Set where git described the change instead of showing it — a binary
    /// file, or a mode change with no content behind it.
    pub(crate) note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiffLineKind {
    /// An `@@ -a,b +c,d @@` line. Its text keeps the section name git puts
    /// after the second `@@`, which is usually the enclosing function.
    Hunk,
    Added,
    Removed,
    Context,
    /// `\ No newline at end of file`, and anything else git writes that is
    /// about the diff rather than in it.
    Note,
}

/// One line of a hunk, already split from its marker and numbered against both
/// sides of the change.
/// One file's worth of a unified diff. `git diff` writes every file into one
/// stream; splitting it back apart is what lets the review screen show a list
/// of files with a count beside each one instead of a wall of text.
pub(crate) fn dependencies_finished(sessions: &[Session], dependencies: &[Uuid]) -> bool {
    !dependencies.is_empty()
        && dependencies.iter().all(|dependency| {
            sessions
                .iter()
                .find(|session| session.id == *dependency)
                .is_some_and(|session| session.status == SessionStatus::Exited)
        })
}

pub(crate) fn ready_queued_session_ids(sessions: &[Session]) -> Vec<Uuid> {
    sessions
        .iter()
        .filter(|session| {
            session.status == SessionStatus::Queued
                && dependencies_finished(sessions, &session.depends_on)
        })
        .map(|session| session.id)
        .collect()
}

/// Why a queued session will never start.
#[derive(Debug, Clone, Copy)]
pub(crate) enum BlockingDependency<'a> {
    /// A prerequisite that ended in a state it cannot leave.
    Ended(&'a Session),
    /// A prerequisite whose session record is gone, so its outcome is
    /// unknowable rather than merely bad.
    Missing,
}

/// The first prerequisite that will not finish, if there is one. Which
/// dependency states count as "will not finish" is judged here and nowhere
/// else; `blocking_dependency_label` is this with a name attached.
///
/// The predicate is separate from the label because the session list counts
/// blocked sessions on every frame to fill in a filter chip, and a count that
/// cloned a name to find out it was non-empty would be allocating in the draw
/// path — see the draw-path/Rust invariant tests in `src/tests.rs`.
pub(crate) fn blocking_dependency<'a>(
    sessions: &'a [Session],
    session: &Session,
) -> Option<BlockingDependency<'a>> {
    session.depends_on.iter().find_map(|dependency| {
        match sessions
            .iter()
            .find(|candidate| candidate.id == *dependency)
        {
            Some(candidate)
                if matches!(
                    candidate.status,
                    SessionStatus::Failed | SessionStatus::Cancelled | SessionStatus::Lost
                ) =>
            {
                Some(BlockingDependency::Ended(candidate))
            }
            None => Some(BlockingDependency::Missing),
            _ => None,
        }
    })
}

pub(crate) fn blocking_dependency_label(sessions: &[Session], session: &Session) -> Option<String> {
    blocking_dependency(sessions, session).map(|blocking| match blocking {
        BlockingDependency::Ended(candidate) => candidate.name.clone(),
        BlockingDependency::Missing => tr("セッション記録がありません").to_owned(),
    })
}

pub(crate) fn queued_dependency_count(sessions: &[Session], dependency: Uuid) -> usize {
    sessions
        .iter()
        .filter(|session| {
            session.status == SessionStatus::Queued && session.depends_on.contains(&dependency)
        })
        .count()
}

pub(crate) fn worktree_has_reserved_session(sessions: &[Session], path: &Path) -> bool {
    sessions.iter().any(|session| {
        session_reserves_its_directory(&session.status)
            && session.worktree_path.as_deref() == Some(path)
    })
}

/// The states in which a session may still write the directory it runs in.
fn session_reserves_its_directory(status: &SessionStatus) -> bool {
    matches!(
        status,
        SessionStatus::Starting
            | SessionStatus::Active
            | SessionStatus::Queued
            | SessionStatus::Unknown
    )
}

/// Whether a session stands in the way of landing `worktree` into its project.
///
/// The merge reads the worktree's branch and writes the project checkout, so a
/// session holding either counts: one in the worktree, or one of the project
/// with no worktree of its own, which runs in the project checkout.
pub(crate) fn landing_blocked_by_session(
    sessions: &[Session],
    project_id: Uuid,
    worktree: &Path,
) -> bool {
    worktree_has_reserved_session(sessions, worktree)
        || sessions.iter().any(|session| {
            session_reserves_its_directory(&session.status)
                && session.project_id == project_id
                && session.worktree_path.is_none()
        })
}

impl FileTreeNode {
    pub(crate) fn is_directory(&self) -> bool {
        !self.children.is_empty()
    }
}

/// A managed terminal's activity as it has settled after debouncing, plus the
/// observation currently being confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ActivityTracker {
    pub(crate) settled: Option<AgentActivity>,
    pub(crate) candidate: Option<(AgentActivity, u8)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LandResult {
    pub(crate) mainline_branch: String,
    pub(crate) worktree_branch: String,
    pub(crate) commits_merged: usize,
    pub(crate) cleaned_up_worktree: bool,
    pub(crate) deleted_branch: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Checkpoint {
    pub(crate) commit: String,
    pub(crate) turn_index: usize,
    pub(crate) timestamp: u64,
    pub(crate) summary: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExternalEditor {
    VsCode,
    Cursor,
    Zed,
    Finder,
}

impl ExternalEditor {
    /// In the order the menus offer them.
    pub(crate) const ALL: [Self; 4] = [Self::VsCode, Self::Cursor, Self::Zed, Self::Finder];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::VsCode => "VS Code",
            Self::Cursor => "Cursor",
            Self::Zed => "Zed",
            Self::Finder => "Finder",
        }
    }

    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::VsCode => "code",
            Self::Cursor => "cursor",
            Self::Zed => "zed",
            Self::Finder => "open",
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub(crate) struct GitHubIssue {
    pub(crate) number: u64,
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) body: String,
    #[serde(default)]
    pub(crate) labels: Vec<GitHubIssueLabel>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub(crate) struct GitHubIssueLabel {
    pub(crate) name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PromptTemplate {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) content: String,
    pub(crate) is_custom: bool,
}

/// How a file's diff is laid out (change 307). Kept in the store so the
/// choice outlives a relaunch, as an IDE's does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DiffLayout {
    /// The older text on the left, the newer on the right, row-aligned.
    #[default]
    SideBySide,
    /// One interleaved column, removals above the additions that replace them.
    Unified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SearchEngineMode {
    #[default]
    Keyword,
    EmbeddedGemma2,
}

/// Where EmbeddingGemma 2 stands on this Mac (change 157). Held by the app and
/// written only by background results; not persisted — readiness is read off
/// the model file and its sidecar at launch.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) enum ModelState {
    #[default]
    Missing,
    Downloading,
    Ready {
        device: Device,
    },
    Failed(String),
}
