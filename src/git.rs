use crate::*;

pub(crate) mod comments;
pub(crate) use comments::*;
pub(crate) mod ports;
pub(crate) use ports::*;
pub(crate) mod pr_feedback;
pub(crate) use pr_feedback::*;
pub(crate) mod setup;
pub(crate) use setup::*;

/// A `git` aimed at the repository the caller names, and at no other.
///
/// `run_command_with_output_limit` drops `INHERITED_REPOSITORY_POINTERS` for
/// every child, so production git is covered by going through `src/exec.rs` at
/// all. This exists for the commands that do not: a `Command` handed straight
/// to `.status()` or `.output()`, which is how the tests build theirs. Both
/// read the same constant, so there is one list and not two. The four further
/// variables are change 058's: they name an index, an object store, a prefix,
/// and a common directory, and each one alone redirects a git that is otherwise
/// pointed at the right tree.
///
/// `no_git_command_in_the_crate_can_inherit_the_session_repository` fails on a
/// raw git `Command` built anywhere under `src/` but here.
///
/// `GIT_OPTIONAL_LOCKS=0` keeps `git status` a read (change 435). It otherwise
/// saves what it learnt about the files into the index, behind the same
/// `index.lock` a commit needs: Operon asks for it over and over beside an
/// agent's own git, and one stopped just after it made the lock leaves it
/// there. A command that writes still takes the locks it needs, and so does
/// `git diff`, for a moment at its end, when only a file's time has changed:
/// the setting that stops that also lists such files as changed.
pub(crate) fn git_command(path: &Path) -> Command {
    let mut command = on_command_path(Command::new("git"));
    forget_inherited_repository(&mut command)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .current_dir(path);
    command
}

/// Given to a git that ends by starting `git maintenance run --auto`, which
/// packs the refs — one lock file each — before it returns and so inside this
/// command's deadline (change 435). A deadline that lands there leaves locks
/// even when git is asked to end, and reports a commit or a merge that is
/// already made as a failure. The agents' and the person's own git still do it.
const WITHOUT_AUTO_MAINTENANCE: [&str; 2] = ["-c", "maintenance.auto=false"];

/// Strips every variable that would point a git — this one, or one a child
/// process spawns — at the session's repository instead of the one it was
/// given. One list: `git_command` and anything that runs a git-spawning script
/// against a fixture share it, so a variable added here reaches both.
pub(crate) fn forget_inherited_repository(command: &mut Command) -> &mut Command {
    for pointer in INHERITED_REPOSITORY_POINTERS {
        command.env_remove(pointer);
    }
    command
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_PREFIX")
        .env_remove("GIT_COMMON_DIR")
}

pub(crate) fn git_output_allowing_limited(
    path: &Path,
    arguments: &[&str],
    allowed_codes: &[i32],
    max_bytes: usize,
) -> Result<(String, bool)> {
    if max_bytes == 0 {
        return Ok((String::new(), true));
    }
    let mut command = git_command(path);
    command.args(arguments);
    let limited = run_command_with_output_limit(
        &mut command,
        Duration::from_secs(20),
        max_bytes,
        COMMAND_ERROR_MAX_BYTES,
    )?;
    let accepted = limited.output.status.success()
        || limited
            .output
            .status
            .code()
            .is_some_and(|code| allowed_codes.contains(&code));
    if accepted || limited.stdout_truncated {
        Ok((
            String::from_utf8_lossy(&limited.output.stdout).to_string(),
            limited.stdout_truncated,
        ))
    } else {
        Err(anyhow!(
            String::from_utf8_lossy(&limited.output.stderr).to_string()
        ))
    }
}

/// What `git status` says about the working tree at `path`.
pub(crate) fn read_git_changes(path: &Path) -> UiResult<GitChangesSnapshot> {
    let porcelain = git_output(
        path,
        &[
            "status",
            "--porcelain=v1",
            "--branch",
            "-z",
            "--untracked-files=all",
        ],
    )
    .map_err(|error| error.to_string())?;
    let mut short_lines = Vec::new();
    let mut entries = porcelain.split('\0');
    let mut file_parts = String::new();
    while let Some(entry) = entries.next() {
        if entry.is_empty() {
            continue;
        }
        if entry.starts_with("## ") {
            short_lines.push(entry.to_owned());
            continue;
        }
        if entry.len() >= 4
            && (entry.as_bytes()[0] == b'R'
                || entry.as_bytes()[0] == b'C'
                || entry.as_bytes()[1] == b'R'
                || entry.as_bytes()[1] == b'C')
        {
            if let Some(old_path) = entries.next() {
                short_lines.push(format!("{} {old_path} -> {}", &entry[..2], &entry[3..]));
                file_parts.push_str(entry);
                file_parts.push('\0');
                file_parts.push_str(old_path);
                file_parts.push('\0');
                continue;
            }
        }
        short_lines.push(entry.to_owned());
        file_parts.push_str(entry);
        file_parts.push('\0');
    }
    Ok(GitChangesSnapshot {
        status: short_lines.join("\n"),
        files: parse_porcelain_changed_files(&file_parts),
    })
}

/// The mark a file tree puts beside each changed path of `snapshot`.
pub(crate) fn git_status_badges_of(snapshot: &GitChangesSnapshot) -> HashMap<String, String> {
    snapshot
        .files
        .iter()
        .map(|file| (file.path.clone(), file.status.clone()))
        .collect()
}

pub(crate) fn parse_porcelain_changed_files(output: &str) -> Vec<ChangedFile> {
    let entries = output.split('\0').collect::<Vec<_>>();
    let mut files = Vec::new();
    let mut index = 0;
    while index < entries.len() {
        let entry = entries[index];
        if entry.len() < 4 {
            index += 1;
            continue;
        }
        let status = &entry[..2];
        let path = &entry[3..];
        files.push(ChangedFile {
            status: status.trim().to_owned(),
            path: path.to_owned(),
        });
        if status.contains('R') || status.contains('C') {
            index += 1;
        }
        index += 1;
    }
    files
}

/// Split a unified diff into one entry per file, classifying and numbering
/// every line on the way past.
///
/// This is deliberately tolerant. The text it is handed is whatever `git diff`
/// wrote, plus the `--no-index` diffs this app synthesises for untracked files,
/// plus the truncation notice appended when the capture budget runs out — and a
/// review screen that renders nothing because one header was in a shape the
/// parser did not expect is worse than one that renders the odd line as a note.
/// Anything unrecognised therefore lands in `DiffLineKind::Note` and is still
/// shown; nothing is ever dropped.
pub(crate) fn parse_unified_diff(diff: &str) -> Vec<DiffFile> {
    /// The header lines that carry no content of their own. Each one either
    /// starts a file, names it, or describes a change git chose not to show,
    /// and all of them are consumed into `DiffFile` rather than drawn.
    fn header_prefix(line: &str) -> bool {
        [
            "index ",
            "old mode ",
            "new mode ",
            "new file mode ",
            "deleted file mode ",
            "similarity index ",
            "dissimilarity index ",
            "copy from ",
            "copy to ",
        ]
        .iter()
        .any(|prefix| line.starts_with(prefix))
    }

    let mut files: Vec<DiffFile> = Vec::new();
    let mut old_number = 0usize;
    let mut new_number = 0usize;
    // Line numbers only mean something inside a hunk. Before the first `@@` of
    // a file, git is describing the file rather than quoting it.
    let mut in_hunk = false;

    // A diff that opens with a hunk — a fragment pasted in, or a `git diff`
    // whose header this app trimmed — still has to render, so the first line
    // that needs a file gets an unnamed one.
    fn current(files: &mut Vec<DiffFile>) -> &mut DiffFile {
        if files.is_empty() {
            files.push(DiffFile {
                path: String::new(),
                renamed_from: None,
                change: DiffFileChange::Modified,
                lines: Vec::new(),
                added: 0,
                removed: 0,
                widest: 0,
                note: None,
            });
        }
        files.last_mut().expect("just pushed when empty")
    }

    for line in diff.split('\n') {
        // A carriage return is part of the file's bytes rather than of the
        // diff, and egui would draw it as a missing glyph at the end of every
        // row of a CRLF file. The terminal pane strips it for the same reason.
        let line = line.strip_suffix('\r').unwrap_or(line);

        if let Some(paths) = line.strip_prefix("diff --git ") {
            let (old, new) = split_diff_git_paths(paths);
            files.push(DiffFile {
                path: new.clone().unwrap_or_default(),
                renamed_from: None,
                change: DiffFileChange::Modified,
                lines: Vec::new(),
                added: 0,
                removed: 0,
                widest: 0,
                note: None,
            });
            // Keep the old path only until `---`/`+++` confirm it; a rename is
            // recognised from `rename from`, not from the two differing here.
            if let (Some(old), true) = (old, new.is_none()) {
                files.last_mut().expect("just pushed").path = old;
            }
            in_hunk = false;
            continue;
        }
        if let Some(rest) = line.strip_prefix("rename from ") {
            let file = current(&mut files);
            file.renamed_from = Some(rest.to_owned());
            file.change = DiffFileChange::Renamed;
            continue;
        }
        if let Some(rest) = line.strip_prefix("rename to ") {
            let file = current(&mut files);
            file.path = rest.to_owned();
            file.change = DiffFileChange::Renamed;
            continue;
        }
        if line.starts_with("new file mode ") {
            current(&mut files).change = DiffFileChange::Added;
            continue;
        }
        if line.starts_with("deleted file mode ") {
            current(&mut files).change = DiffFileChange::Removed;
            continue;
        }
        if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            current(&mut files).note =
                Some(tr("バイナリファイルのため差分は表示できません。").into());
            continue;
        }
        if header_prefix(line) {
            continue;
        }
        // `---` and `+++` have to be tested before `-` and `+`, or the two
        // lines that name the file would be counted as a removal and an
        // addition of it.
        if let Some(rest) = line.strip_prefix("--- ") {
            if let Some(path) = strip_diff_path_prefix(rest) {
                let file = current(&mut files);
                if file.path.is_empty() {
                    file.path = path;
                }
            } else if rest == "/dev/null" && !files.is_empty() {
                let file = current(&mut files);
                if file.change == DiffFileChange::Modified {
                    file.change = DiffFileChange::Added;
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("+++ ") {
            if let Some(path) = strip_diff_path_prefix(rest) {
                current(&mut files).path = path;
            } else if rest == "/dev/null" {
                let file = current(&mut files);
                if file.change == DiffFileChange::Modified {
                    file.change = DiffFileChange::Removed;
                }
            }
            continue;
        }
        if line.starts_with("@@") {
            if let Some((old_start, new_start)) = parse_hunk_header(line) {
                old_number = old_start;
                new_number = new_start;
                in_hunk = true;
            } else {
                // A combined diff from a merge conflict (`@@@`) numbers three
                // sides at once. Rather than mis-number it, stop numbering and
                // show the hunk as written.
                in_hunk = false;
            }
            current(&mut files).lines.push(DiffLine {
                kind: DiffLineKind::Hunk,
                old_number: None,
                new_number: None,
                text: line.to_owned(),
                highlights: Vec::new(),
            });
            continue;
        }
        if !in_hunk {
            // Text between files that git did not label: the truncation notice
            // this app appends, or a blank line separating two `--no-index`
            // diffs. A blank one carries nothing and would otherwise open an
            // unnamed file at the end of the list.
            if line.trim().is_empty() {
                continue;
            }
            current(&mut files).lines.push(DiffLine {
                kind: DiffLineKind::Note,
                old_number: None,
                new_number: None,
                text: line.to_owned(),
                highlights: Vec::new(),
            });
            continue;
        }
        let (kind, text) = match line.as_bytes().first() {
            Some(b'+') => (DiffLineKind::Added, &line[1..]),
            Some(b'-') => (DiffLineKind::Removed, &line[1..]),
            Some(b' ') => (DiffLineKind::Context, &line[1..]),
            // `\ No newline at end of file`.
            Some(b'\\') => (DiffLineKind::Note, line),
            // The last line of a diff that ends in a newline splits into an
            // empty trailing piece, and git also writes a bare empty line for
            // an empty context line.
            _ => (DiffLineKind::Context, line),
        };
        let file = current(&mut files);
        let (old, new) = match kind {
            DiffLineKind::Added => {
                file.added += 1;
                let at = new_number;
                new_number += 1;
                (None, Some(at))
            }
            DiffLineKind::Removed => {
                file.removed += 1;
                let at = old_number;
                old_number += 1;
                (Some(at), None)
            }
            DiffLineKind::Context => {
                let (old, new) = (old_number, new_number);
                old_number += 1;
                new_number += 1;
                (Some(old), Some(new))
            }
            DiffLineKind::Hunk | DiffLineKind::Note => (None, None),
        };
        file.lines.push(DiffLine {
            kind,
            old_number: old,
            new_number: new,
            text: text.to_owned(),

            highlights: Vec::new(),
        });
    }

    // A diff whose last line ends in `\n` splits into a trailing empty piece,
    // which the loop above turned into an empty context line at the end of the
    // final file. It is not in the file, so it is not shown.
    if let Some(file) = files.last_mut() {
        if file
            .lines
            .last()
            .is_some_and(|line| line.kind == DiffLineKind::Context && line.text.is_empty())
        {
            file.lines.pop();
        }
    }
    files.retain(|file| !file.lines.is_empty() || file.note.is_some() || !file.path.is_empty());
    for file in &mut files {
        mark_rewritten_words(&mut file.lines);
        file.widest = file
            .lines
            .iter()
            .map(|line| line.text.chars().count())
            .max()
            .unwrap_or(0);
    }
    files
}

/// How many tokens on one side of a pair still earn a full comparison.
///
/// The comparison below is quadratic in tokens. It runs once per parse rather
/// than once per frame, but a minified bundle is one line of a hundred thousand
/// tokens and squaring that is not a cost anyone agreed to pay. Past this
/// ceiling the pair keeps the prefix and suffix it can find in linear time and
/// marks everything between them as one span — still the truth, just a blunter
/// one, on a line nobody was going to read word by word anyway.
pub(crate) const DIFF_WORD_TOKEN_LIMIT: usize = 128;

/// How much of each side has to survive unmarked for the marks to be drawn.
///
/// Below this the two lines are not one line rewritten, they are two different
/// lines that happen to be adjacent, and banding three quarters of both rows
/// says nothing the wash did not already say. Dropping the marks there is what
/// makes the cheap positional pairing safe: a mispaired line has almost nothing
/// in common with its partner, so the failure mode is a mark that is missing,
/// never one that points at the wrong words.
const DIFF_WORD_MIN_COMMON: f32 = 0.25;

/// Mark the words that moved, for each line of this file that is one half of a
/// rewrite.
///
/// A replacement block is a run of removed lines immediately followed by a run
/// of added lines, which is the shape git writes when an edit lands in place.
/// The two runs are paired by position — the first removed line against the
/// first added one — and the surplus of the longer run is left alone, because
/// a line with no counterpart was inserted or deleted rather than rewritten.
/// Reusable scratch buffers for `mark_rewritten_words` so word-level diffing
/// across thousands of rewritten lines performs zero per-line DP allocations.
#[derive(Default)]
struct LcsScratch {
    old_tokens: WordSpans,
    new_tokens: WordSpans,
    table: Vec<u8>,
    pairs: Vec<(usize, usize)>,
}

fn mark_rewritten_words(lines: &mut [DiffLine]) {
    let mut scratch = LcsScratch::default();
    let mut at = 0;
    while at < lines.len() {
        if lines[at].kind != DiffLineKind::Removed {
            at += 1;
            continue;
        }
        let removed_start = at;
        while at < lines.len() && lines[at].kind == DiffLineKind::Removed {
            at += 1;
        }
        let added_start = at;
        while at < lines.len() && lines[at].kind == DiffLineKind::Added {
            at += 1;
        }
        let removed = removed_start..added_start;
        let added = added_start..at;
        for offset in 0..removed.len().min(added.len()) {
            let (before, after) = lines.split_at_mut(added_start);
            let old = &mut before[removed_start + offset];
            let new = &mut after[offset];
            if let Some((old_spans, new_spans)) = changed_spans(&old.text, &new.text, &mut scratch)
            {
                old.highlights = old_spans;
                new.highlights = new_spans;
            }
        }
    }
}

/// Byte ranges into one line, in order and never overlapping — the same shape
/// `DiffLine::highlights` holds.
type WordSpans = Vec<std::ops::Range<usize>>;

/// The spans that differ between two versions of one line, or `None` where the
/// two have too little in common to be called the same line.
#[inline]
fn ascii_same_token_run(a: u8, b: u8) -> bool {
    ((a.is_ascii_alphanumeric() || a == b'_') && (b.is_ascii_alphanumeric() || b == b'_'))
        || (a.is_ascii_whitespace() && b.is_ascii_whitespace())
}

fn changed_spans(old: &str, new: &str, scratch: &mut LcsScratch) -> Option<(WordSpans, WordSpans)> {
    if old == new || old.is_empty() || new.is_empty() {
        return None;
    }
    let (old_slice, new_slice, base_offset) = if old.is_ascii() && new.is_ascii() {
        let ob = old.as_bytes();
        let nb = new.as_bytes();
        let min_len = ob.len().min(nb.len());
        let mut prefix_bytes = 0usize;
        while prefix_bytes < min_len && ob[prefix_bytes] == nb[prefix_bytes] {
            prefix_bytes += 1;
        }
        // Back up to an exact shared token boundary so tokenization of the
        // trimmed middle produces identical token boundaries to full-line scan.
        while prefix_bytes > 0 {
            let prev = ob[prefix_bytes - 1];
            let splits_old =
                prefix_bytes < ob.len() && ascii_same_token_run(prev, ob[prefix_bytes]);
            let splits_new =
                prefix_bytes < nb.len() && ascii_same_token_run(prev, nb[prefix_bytes]);
            if splits_old || splits_new {
                prefix_bytes -= 1;
            } else {
                break;
            }
        }
        let max_suffix = (ob.len() - prefix_bytes).min(nb.len() - prefix_bytes);
        let mut suffix_bytes = 0usize;
        while suffix_bytes < max_suffix
            && ob[ob.len() - 1 - suffix_bytes] == nb[nb.len() - 1 - suffix_bytes]
        {
            suffix_bytes += 1;
        }
        while suffix_bytes > 0 {
            let oa = ob.len() - suffix_bytes;
            let na = nb.len() - suffix_bytes;
            let next = ob[oa];
            let splits_old = oa > prefix_bytes && ascii_same_token_run(ob[oa - 1], next);
            let splits_new = na > prefix_bytes && ascii_same_token_run(nb[na - 1], next);
            if splits_old || splits_new {
                suffix_bytes -= 1;
            } else {
                break;
            }
        }
        (
            &old[prefix_bytes..ob.len() - suffix_bytes],
            &new[prefix_bytes..nb.len() - suffix_bytes],
            prefix_bytes,
        )
    } else {
        (old, new, 0)
    };

    word_tokens_into(old_slice, &mut scratch.old_tokens);
    word_tokens_into(new_slice, &mut scratch.new_tokens);
    let old_tokens = &scratch.old_tokens;
    let new_tokens = &scratch.new_tokens;
    fn token<'a>(text: &'a str, range: &std::ops::Range<usize>) -> &'a str {
        &text[range.clone()]
    }

    // Trim what the two share at each end first. It is linear, it is what
    // makes the common case — one identifier changed in the middle of a long
    // line — cost almost nothing, and it is the whole answer past the ceiling.
    let mut prefix = 0;
    while prefix < old_tokens.len()
        && prefix < new_tokens.len()
        && token(old_slice, &old_tokens[prefix]) == token(new_slice, &new_tokens[prefix])
    {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < old_tokens.len() - prefix
        && suffix < new_tokens.len() - prefix
        && token(old_slice, &old_tokens[old_tokens.len() - 1 - suffix])
            == token(new_slice, &new_tokens[new_tokens.len() - 1 - suffix])
    {
        suffix += 1;
    }
    let old_middle = prefix..old_tokens.len() - suffix;
    let new_middle = prefix..new_tokens.len() - suffix;

    let mut old_spans = Vec::new();
    let mut new_spans = Vec::new();
    if old_middle.len() > DIFF_WORD_TOKEN_LIMIT
        || new_middle.len() > DIFF_WORD_TOKEN_LIMIT
        || (old_middle.len() <= 1 && new_middle.len() <= 1)
    {
        for range in &old_tokens[old_middle] {
            push_merged_token(
                &mut old_spans,
                (range.start + base_offset)..(range.end + base_offset),
            );
        }
        for range in &new_tokens[new_middle] {
            push_merged_token(
                &mut new_spans,
                (range.start + base_offset)..(range.end + base_offset),
            );
        }
    } else if !old_middle.is_empty() && !new_middle.is_empty() {
        let mut old_buf = [""; DIFF_WORD_TOKEN_LIMIT];
        let mut new_buf = [""; DIFF_WORD_TOKEN_LIMIT];
        for (dst, range) in old_buf.iter_mut().zip(&old_tokens[old_middle.clone()]) {
            *dst = token(old_slice, range);
        }
        for (dst, range) in new_buf.iter_mut().zip(&new_tokens[new_middle.clone()]) {
            *dst = token(new_slice, range);
        }
        let old_words = &old_buf[..old_middle.len()];
        let new_words = &new_buf[..new_middle.len()];
        longest_common_subsequence_into(
            old_words,
            new_words,
            &mut scratch.table,
            &mut scratch.pairs,
        );
        let (mut old_at, mut new_at) = (0, 0);
        for (old_index, new_index) in scratch
            .pairs
            .iter()
            .copied()
            .chain([(old_words.len(), new_words.len())])
        {
            for range in &old_tokens[old_middle.start + old_at..old_middle.start + old_index] {
                push_merged_token(
                    &mut old_spans,
                    (range.start + base_offset)..(range.end + base_offset),
                );
            }
            for range in &new_tokens[new_middle.start + new_at..new_middle.start + new_index] {
                push_merged_token(
                    &mut new_spans,
                    (range.start + base_offset)..(range.end + base_offset),
                );
            }
            old_at = old_index + 1;
            new_at = new_index + 1;
        }
    } else {
        for range in &old_tokens[old_middle] {
            push_merged_token(
                &mut old_spans,
                (range.start + base_offset)..(range.end + base_offset),
            );
        }
        for range in &new_tokens[new_middle] {
            push_merged_token(
                &mut new_spans,
                (range.start + base_offset)..(range.end + base_offset),
            );
        }
    }

    if old_spans.is_empty() && new_spans.is_empty() {
        return None;
    }
    let marked = |text: &str, spans: &[std::ops::Range<usize>]| {
        spans.iter().map(|span| span.len()).sum::<usize>() as f32 / text.len().max(1) as f32
    };
    if marked(old, &old_spans) > 1.0 - DIFF_WORD_MIN_COMMON
        || marked(new, &new_spans) > 1.0 - DIFF_WORD_MIN_COMMON
    {
        return None;
    }
    Some((old_spans, new_spans))
}

/// Split a line into the units a mark is allowed to fall on: a run of word
/// characters, a run of whitespace, one character of a script written without
/// spaces, or one character of anything else.
///
/// Marking single letters instead would turn a rename into a scatter of
/// one-letter bands, which is harder to read than no marks at all. The
/// exception is the scripts that do not delimit their words: this app's own
/// interface is Japanese, and `セッションを復元しました。` is one run of
/// alphanumeric characters, so a rule that only knew about runs would make a
/// whole Japanese sentence one token and then mark all of it or none of it.
/// There the character is the unit, which is also how a reader of those
/// scripts sees the change; adjacent marked characters merge back into one
/// band afterwards.
fn word_tokens_into(text: &str, tokens: &mut WordSpans) {
    tokens.clear();
    if text.is_ascii() {
        let bytes = text.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            let b = bytes[i];
            let start = i;
            if b.is_ascii_alphanumeric() || b == b'_' {
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
            } else if b.is_ascii_whitespace() {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
            } else {
                i += 1;
            }
            tokens.push(start..i);
        }
        return;
    }
    #[derive(PartialEq, Eq, Clone, Copy)]
    enum Class {
        Word,
        Space,
        /// One character wide: a script with no space between its words, or
        /// punctuation, both of which are their own unit.
        Single,
    }
    let class = |ch: char| {
        if writes_without_spaces(ch) {
            Class::Single
        } else if ch.is_alphanumeric() || ch == '_' {
            Class::Word
        } else if ch.is_whitespace() {
            Class::Space
        } else {
            Class::Single
        }
    };
    let mut characters = text.char_indices().peekable();
    while let Some((start, first)) = characters.next() {
        let mut end = start + first.len_utf8();
        let first_class = class(first);
        if first_class != Class::Single {
            while let Some(&(next_start, next)) = characters.peek() {
                if class(next) != first_class {
                    break;
                }
                end = next_start + next.len_utf8();
                characters.next();
            }
        }
        tokens.push(start..end);
    }
}

/// Whether this character belongs to a script that puts no space between its
/// words. Named by block rather than by a general Unicode property because
/// this is the exact question — "would a run of these be a whole sentence" —
/// and no single property answers it.
fn writes_without_spaces(ch: char) -> bool {
    matches!(
        ch as u32,
        // Hiragana and katakana, including the prolonged sound mark.
        0x3040..=0x30FF
        // CJK ideographs: extension A, the unified block, compatibility.
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        // Halfwidth katakana.
        | 0xFF66..=0xFF9F
        // Hangul syllables.
        | 0xAC00..=0xD7AF
    )
}

/// Fold a token span into `spans` so touching tokens are drawn as one band
/// rather than as several.
fn push_merged_token(spans: &mut WordSpans, token: std::ops::Range<usize>) {
    match spans.last_mut() {
        Some(last) if last.end == token.start => last.end = token.end,
        _ => spans.push(token),
    }
}

/// The indices of a longest common subsequence of two token lists.
///
/// Bounded by `DIFF_WORD_TOKEN_LIMIT` (128 <= u8::MAX) at the only call site,
/// so each DP entry fits in 1 byte (16 KiB worst-case, resident in L1 cache),
/// and the caller's scratch buffers are reused across every changed line pair.
fn longest_common_subsequence_into(
    left: &[&str],
    right: &[&str],
    table: &mut Vec<u8>,
    pairs: &mut Vec<(usize, usize)>,
) {
    use std::hash::{Hash, Hasher};

    pairs.clear();
    let (rows, columns) = (left.len(), right.len());
    if rows == 0 || columns == 0 {
        return;
    }
    let mut left_hashes = [0u64; DIFF_WORD_TOKEN_LIMIT];
    let mut right_hashes = [0u64; DIFF_WORD_TOKEN_LIMIT];
    for (dst, token) in left_hashes[..rows].iter_mut().zip(left) {
        let mut h = FastHasher::new();
        token.hash(&mut h);
        *dst = h.finish();
    }
    for (dst, token) in right_hashes[..columns].iter_mut().zip(right) {
        let mut h = FastHasher::new();
        token.hash(&mut h);
        *dst = h.finish();
    }

    let stride = columns + 1;
    let needed = (rows + 1) * stride;
    table.clear();
    table.resize(needed, 0);
    for row in (0..rows).rev() {
        let l_hash = left_hashes[row];
        let l_tok = left[row];
        let row_base = row * stride;
        let next_base = row_base + stride;
        for column in (0..columns).rev() {
            let at = row_base + column;
            table[at] = if l_hash == right_hashes[column] && l_tok == right[column] {
                table[next_base + column + 1] + 1
            } else {
                table[at + 1].max(table[next_base + column])
            };
        }
    }
    let (mut row, mut column) = (0, 0);
    while row < rows && column < columns {
        let at = row * stride + column;
        if left_hashes[row] == right_hashes[column] && left[row] == right[column] {
            pairs.push((row, column));
            row += 1;
            column += 1;
        } else if table[at + stride] >= table[at + 1] {
            row += 1;
        } else {
            column += 1;
        }
    }
}

/// The two paths on a `diff --git a/old b/new` line.
///
/// git separates them with a space and does not escape one inside a path, so a
/// file with a space in its name is genuinely ambiguous here. The `a/` and `b/`
/// prefixes are what disambiguate it: the split is taken at the space that has
/// ` b/` after it, and where no such split exists the line is left unnamed for
/// `+++` to fill in.
pub(crate) fn split_diff_git_paths(paths: &str) -> (Option<String>, Option<String>) {
    let mut search = 0;
    while let Some(offset) = paths[search..].find(" b/") {
        let at = search + offset;
        let (old, new) = (&paths[..at], &paths[at + 1..]);
        if let (Some(old), Some(new)) = (
            strip_diff_path_prefix(old.trim_matches('"')),
            strip_diff_path_prefix(new.trim_matches('"')),
        ) {
            return (Some(old), Some(new));
        }
        search = at + 1;
    }
    (None, None)
}

/// A path as it appears in a diff header, with the `a/` or `b/` git puts in
/// front of it taken off. `/dev/null` is not a path and returns `None`, which
/// is how a file that the change creates or deletes is recognised.
pub(crate) fn strip_diff_path_prefix(path: &str) -> Option<String> {
    // `--- a/x.rs\t2026-01-01` — `--no-index` against a file outside the
    // repository writes a timestamp after the path, separated by a tab.
    let path = path.split('\t').next().unwrap_or(path);
    let path = path.trim_matches('"');
    if path == "/dev/null" {
        return None;
    }
    path.strip_prefix("a/")
        .or_else(|| path.strip_prefix("b/"))
        .map(str::to_owned)
        // A `--no-index` diff of a path this app passed in whole has no
        // prefix to strip, and the path is still the path.
        .or_else(|| (!path.is_empty()).then(|| path.to_owned()))
}

/// The first line number on each side of an `@@ -a,b +c,d @@` header. A hunk
/// that covers one line writes `-a` with no count, which is why the comma is
/// optional here.
pub(crate) fn parse_hunk_header(line: &str) -> Option<(usize, usize)> {
    let body = line.strip_prefix("@@ ")?;
    let ranges = body.split(" @@").next()?;
    let (old, new) = ranges.split_once(' ')?;
    let start = |range: &str, sign: char| -> Option<usize> {
        range
            .strip_prefix(sign)?
            .split(',')
            .next()?
            .parse::<usize>()
            .ok()
    };
    Some((start(old, '-')?, start(new, '+')?))
}

/// The lines added and removed across a whole diff, for the summary above it.
pub(crate) fn diff_totals(files: &[DiffFile]) -> (usize, usize) {
    files.iter().fold((0, 0), |(added, removed), file| {
        (added + file.added, removed + file.removed)
    })
}

pub(crate) fn git_has_head(path: &Path) -> bool {
    git_output(path, &["rev-parse", "--verify", "HEAD"]).is_ok()
}

pub(crate) fn git_untracked_files(path: &Path) -> Result<Vec<String>> {
    let output = git_output(
        path,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    Ok(parse_porcelain_changed_files(&output)
        .into_iter()
        .filter(|file| file.status == "??")
        .map(|file| file.path)
        .collect())
}

pub(crate) fn git_working_tree_diff(path: &Path, file: Option<&str>) -> Result<String> {
    let mut arguments = vec!["diff", "--no-ext-diff", "--unified=3"];
    if git_has_head(path) {
        arguments.push("HEAD");
    } else {
        arguments.push("--cached");
    }
    if let Some(file) = file {
        arguments.extend(["--", file]);
    }
    let (tracked, mut truncated) =
        git_output_allowing_limited(path, &arguments, &[], GIT_DIFF_MAX_BYTES)?;
    let mut result = String::new();
    truncated |= append_diff_section(&mut result, &tracked, GIT_DIFF_MAX_BYTES);
    let untracked = if let Some(file) = file {
        git_untracked_files(path)?
            .into_iter()
            .filter(|candidate| candidate == file)
            .collect::<Vec<_>>()
    } else {
        git_untracked_files(path)?
    };
    for untracked_file in untracked {
        if truncated {
            break;
        }
        let remaining = GIT_DIFF_MAX_BYTES.saturating_sub(result.len());
        let (diff, output_truncated) = synthesize_untracked_diff(path, &untracked_file, remaining);
        truncated = output_truncated || append_diff_section(&mut result, &diff, GIT_DIFF_MAX_BYTES);
    }
    if truncated {
        result.push_str(&tf!(
            "\n\n… 差分を {p0} KiB で切り詰めました",
            p0 = GIT_DIFF_MAX_BYTES / 1024
        ));
    }
    Ok(result)
}

fn synthesize_untracked_diff(root: &Path, rel: &str, max_bytes: usize) -> (String, bool) {
    if max_bytes == 0 {
        return (String::new(), true);
    }
    let full = root.join(rel);
    let Ok(meta) = fs::symlink_metadata(&full) else {
        return (String::new(), false);
    };
    if !meta.file_type().is_file() {
        return (String::new(), false);
    }
    let read_cap = max_bytes.min(GIT_DIFF_MAX_BYTES);
    let Ok(file) = fs::File::open(&full) else {
        return (String::new(), false);
    };
    let mut bytes = Vec::new();
    if file
        .take(read_cap as u64 + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return (String::new(), false);
    }
    let mut truncated = bytes.len() > read_cap;
    if truncated {
        bytes.truncate(read_cap);
    }
    let header = format!("diff --git a/{rel} b/{rel}\nnew file mode 100644\n");
    if bytes.contains(&0) {
        let bin = format!("{header}Binary files /dev/null and b/{rel} differ\n");
        return (bin, false);
    }
    if bytes.is_empty() {
        return (header, false);
    }
    let text = String::from_utf8_lossy(&bytes);
    let has_trailing_nl = text.ends_with('\n');
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::with_capacity(header.len() + text.len() + lines.len() + 64);
    out.push_str(&header);
    out.push_str(&format!(
        "--- /dev/null\n+++ b/{rel}\n@@ -0,0 +1,{} @@\n",
        lines.len()
    ));
    for line in lines {
        if out.len() + line.len() + 2 > max_bytes {
            truncated = true;
            break;
        }
        out.push('+');
        out.push_str(line);
        out.push('\n');
    }
    if !truncated && !has_trailing_nl {
        out.push_str("\\ No newline at end of file\n");
    }
    (out, truncated)
}

pub(crate) fn append_diff_section(result: &mut String, section: &str, max_bytes: usize) -> bool {
    if section.trim().is_empty() {
        return false;
    }
    if !result.is_empty() {
        if result.len() >= max_bytes {
            return true;
        }
        result.push('\n');
    }
    let remaining = max_bytes.saturating_sub(result.len());
    if section.len() <= remaining {
        result.push_str(section);
        return false;
    }
    let mut end = remaining.min(section.len());
    while !section.is_char_boundary(end) {
        end -= 1;
    }
    result.push_str(&section[..end]);
    true
}
pub(crate) fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_owned()
    } else {
        format!("{}…", text.chars().take(max_chars).collect::<String>())
    }
}
/// Turn a path the UI holds relative to a project into an absolute one, having
/// established that it is still inside that project.
///
/// Both halves matter. The relative path comes from a scan of the project, but
/// it reaches this function by way of a `PathBuf` that lived in the UI across
/// an arbitrary number of frames, and the symlink it points through may have
/// been repointed since. Canonicalising both sides and comparing is what makes
/// "inside the project" a fact rather than an assumption — and every read and
/// every write goes through here so that there is exactly one copy of it.
pub(crate) fn resolve_project_file(root: &Path, relative: &Path) -> Result<PathBuf> {
    let root = root
        .canonicalize()
        .with_context(|| tf!("プロジェクトルート {p0} の解決", p0 = root.display()))?;
    let path = root
        .join(relative)
        .canonicalize()
        .with_context(|| tf!("ファイル {p0} の解決", p0 = relative.display()))?;
    if !path.starts_with(&root) {
        return Err(anyhow!(tf!("ファイルが選択中のプロジェクトの外にあります")));
    }
    Ok(path)
}

/// Read a file for the editor or rich viewer, dispatching on extension +
/// 8 KiB magic-byte sniffing and bounding all allocations.
pub(crate) fn read_file_for_editing(root: &Path, relative: &Path) -> Result<FileOpenOutcome> {
    read_file_for_editing_with_limits(
        root,
        relative,
        VIEWER_FILE_MAX_BYTES,
        BINARY_INSPECT_MAX_BYTES,
    )
}

#[allow(dead_code)]
pub(crate) fn read_file_for_editing_with_limits(
    root: &Path,
    relative: &Path,
    viewer_max_bytes: usize,
    binary_max_bytes: usize,
) -> Result<FileOpenOutcome> {
    let path = resolve_project_file(root, relative)?;
    let metadata = fs::metadata(&path)?;
    let stamp = FileStamp::from_metadata(&metadata);

    let mut header = [0u8; 8192];
    let header_len = {
        let mut f = fs::File::open(&path)?;
        let mut filled = 0usize;
        while filled < header.len() {
            let n = f.read(&mut header[filled..])?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        filled
    };
    let head = &header[..header_len];
    let magic = detect_magic_kind(head);
    let kind = classify_rich_file(relative, head);

    let too_large = |size: u64, max_bytes: usize| {
        FileOpenOutcome::Unopenable(tf!(
            "{p0} MiB のファイルです。表示できるのは {p1} MiB までです。右上の「既定のアプリで開く」から開けます。",
            p0 = size.div_ceil(1024 * 1024),
            p1 = (max_bytes / (1024 * 1024)).max(1)
        ))
    };

    if kind == RichFileKind::Image || (is_image(relative) && magic == FileMagicKind::BinaryNul) {
        if metadata.len() > EDITOR_IMAGE_MAX_BYTES as u64 {
            return Ok(FileOpenOutcome::Unopenable(tf!(
                "{p0} MiB の画像ファイルです。プレビューできるのは {p1} MiB までです。",
                p0 = metadata.len() / (1024 * 1024),
                p1 = EDITOR_IMAGE_MAX_BYTES / (1024 * 1024)
            )));
        }
        let mut bytes = Vec::new();
        fs::File::open(&path)?
            .take(EDITOR_IMAGE_MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > EDITOR_IMAGE_MAX_BYTES {
            return Ok(FileOpenOutcome::Unopenable(tf!(
                "{p0} MiB の画像ファイルです。プレビューできるのは {p1} MiB までです。",
                p0 = bytes.len() / (1024 * 1024),
                p1 = EDITOR_IMAGE_MAX_BYTES / (1024 * 1024)
            )));
        }
        return match decode_image_bounded(&bytes) {
            Ok(img) => Ok(FileOpenOutcome::Image {
                bytes,
                width: img.width(),
                height: img.height(),
            }),
            Err(_) => Ok(FileOpenOutcome::Unopenable(
                tr("画像ファイルをデコードできませんでした。").into(),
            )),
        };
    }

    match kind {
        RichFileKind::Pdf => {
            return Ok(FileOpenOutcome::Pdf(Arc::new(
                crate::viewer::open_pdf_document(&path, stamp),
            )));
        }
        RichFileKind::Video => {
            return Ok(FileOpenOutcome::Media(Arc::new(
                crate::viewer::open_media_document(&path, stamp, crate::viewer::MediaKind::Video),
            )));
        }
        RichFileKind::Audio => {
            return Ok(FileOpenOutcome::Media(Arc::new(
                crate::viewer::open_media_document(&path, stamp, crate::viewer::MediaKind::Audio),
            )));
        }
        RichFileKind::Archive => {
            return Ok(FileOpenOutcome::Archive(Arc::new(
                crate::viewer::inspect_archive(&path, stamp),
            )));
        }
        RichFileKind::Binary => {
            if metadata.len() > binary_max_bytes as u64 {
                return Ok(too_large(metadata.len(), binary_max_bytes));
            }
            return Ok(FileOpenOutcome::BinaryHex(Arc::new(
                crate::viewer::PagedHexSource::open(&path, stamp, magic)?,
            )));
        }
        RichFileKind::Image => unreachable!("handled above"),
        RichFileKind::Markdown
        | RichFileKind::Html
        | RichFileKind::Svg
        | RichFileKind::Json
        | RichFileKind::Yaml
        | RichFileKind::Toml
        | RichFileKind::Xml
        | RichFileKind::Csv
        | RichFileKind::Tsv
        | RichFileKind::Diff
        | RichFileKind::CodeOrText => {}
    }

    if metadata.len() > viewer_max_bytes as u64 {
        if metadata.len() <= binary_max_bytes as u64 {
            return Ok(FileOpenOutcome::BinaryHex(Arc::new(
                crate::viewer::PagedHexSource::open(&path, stamp, magic)?,
            )));
        }
        return Ok(too_large(metadata.len(), binary_max_bytes));
    }

    let format_cap = match kind {
        RichFileKind::Markdown => MARKDOWN_PREVIEW_MAX_BYTES,
        RichFileKind::Html | RichFileKind::Svg => IN_MEMORY_VIEWER_MAX_BYTES,
        RichFileKind::Json | RichFileKind::Yaml | RichFileKind::Toml | RichFileKind::Xml => {
            STRUCTURED_MAX_BYTES
        }
        RichFileKind::Diff => DIFF_DOC_MAX_BYTES,
        RichFileKind::Csv | RichFileKind::Tsv => CSV_PREVIEW_MAX_BYTES,
        RichFileKind::CodeOrText => IN_MEMORY_VIEWER_MAX_BYTES,
        _ => IN_MEMORY_VIEWER_MAX_BYTES,
    };
    let in_memory_cap = format_cap.min(viewer_max_bytes);

    if metadata.len() > in_memory_cap as u64 {
        return Ok(FileOpenOutcome::PagedText(Arc::new(
            crate::viewer::PagedTextSource::open(&path, stamp)?,
        )));
    }

    // Bounded read to guard against concurrent growth between `metadata()` and `read_to_end()`.
    let mut bytes = Vec::new();
    fs::File::open(&path)?
        .take(in_memory_cap as u64 + 1)
        .read_to_end(&mut bytes)?;

    if bytes.len() > in_memory_cap {
        let actual_len = fs::metadata(&path)
            .map(|m| m.len())
            .unwrap_or(bytes.len() as u64);
        if actual_len > viewer_max_bytes as u64 {
            if actual_len <= binary_max_bytes as u64 {
                return Ok(FileOpenOutcome::BinaryHex(Arc::new(
                    crate::viewer::PagedHexSource::open(&path, stamp, magic)?,
                )));
            }
            return Ok(too_large(actual_len, binary_max_bytes));
        }
        return Ok(FileOpenOutcome::PagedText(Arc::new(
            crate::viewer::PagedTextSource::open(&path, stamp)?,
        )));
    }

    if bytes.contains(&0) {
        if bytes.len() <= binary_max_bytes {
            return Ok(FileOpenOutcome::BinaryHex(Arc::new(
                crate::viewer::PagedHexSource::open(&path, stamp, magic)?,
            )));
        }
        return Ok(too_large(bytes.len() as u64, binary_max_bytes));
    }

    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => {
            return Ok(FileOpenOutcome::PagedText(Arc::new(
                crate::viewer::PagedTextSource::open(&path, stamp)?,
            )));
        }
    };

    match kind {
        RichFileKind::Svg => {
            let parsed = Arc::new(crate::viewer::parse_svg(&text));
            Ok(FileOpenOutcome::Svg {
                source: text,
                parsed,
                stamp,
            })
        }
        RichFileKind::Html => Ok(FileOpenOutcome::Html {
            source: text,
            path,
            stamp,
        }),
        RichFileKind::Json => {
            let lower = relative
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            let fmt = if matches!(lower.as_str(), "jsonl" | "ndjson") {
                crate::viewer::StructuredFormat::Jsonl
            } else {
                crate::viewer::StructuredFormat::Json
            };
            let parsed = Arc::new(crate::viewer::parse_structured(fmt, &text));
            Ok(FileOpenOutcome::Structured {
                text,
                parsed,
                stamp,
            })
        }
        RichFileKind::Yaml => {
            let parsed = Arc::new(crate::viewer::parse_structured(
                crate::viewer::StructuredFormat::Yaml,
                &text,
            ));
            Ok(FileOpenOutcome::Structured {
                text,
                parsed,
                stamp,
            })
        }
        RichFileKind::Toml => {
            let parsed = Arc::new(crate::viewer::parse_structured(
                crate::viewer::StructuredFormat::Toml,
                &text,
            ));
            Ok(FileOpenOutcome::Structured {
                text,
                parsed,
                stamp,
            })
        }
        RichFileKind::Xml => {
            let parsed = Arc::new(crate::viewer::parse_structured(
                crate::viewer::StructuredFormat::Xml,
                &text,
            ));
            Ok(FileOpenOutcome::Structured {
                text,
                parsed,
                stamp,
            })
        }
        RichFileKind::Csv => {
            let table = Arc::new(crate::viewer::parse_tabular(&text, ','));
            Ok(FileOpenOutcome::Tabular { text, table, stamp })
        }
        RichFileKind::Tsv => {
            let table = Arc::new(crate::viewer::parse_tabular(&text, '\t'));
            Ok(FileOpenOutcome::Tabular { text, table, stamp })
        }
        RichFileKind::Diff => {
            let files = Arc::new(crate::viewer::parse_standalone_diff(&text));
            Ok(FileOpenOutcome::DiffDoc { text, files, stamp })
        }
        RichFileKind::Markdown | RichFileKind::CodeOrText => Ok(FileOpenOutcome::Text(text)),
        _ => Ok(FileOpenOutcome::Text(text)),
    }
}

/// Read a file the editor already has open, and say nothing where it still
/// holds what the editor read.
pub(crate) fn read_file_for_editing_if_changed(
    root: &Path,
    relative: &Path,
    known: &str,
) -> Result<Option<FileOpenOutcome>> {
    read_file_for_editing_if_changed_with_stamp(root, relative, known, None)
}

#[allow(dead_code)]
pub(crate) fn read_file_for_editing_if_changed_with_stamp(
    root: &Path,
    relative: &Path,
    known: &str,
    known_stamp: Option<FileStamp>,
) -> Result<Option<FileOpenOutcome>> {
    if let Some(expected_stamp) = known_stamp {
        let path = resolve_project_file(root, relative)?;
        let current_stamp = FileStamp::from_metadata(&fs::metadata(&path)?);
        if current_stamp == expected_stamp {
            return Ok(None);
        }
    }
    let outcome = read_file_for_editing(root, relative)?;
    // A file that became binary or oversized while it was open *is* a change,
    // and reaches the caller as one: it has something to say that the buffer on
    // screen does not.
    if outcome.raw_text() == Some(known) {
        return Ok(None);
    }
    Ok(Some(outcome))
}

/// Write the editor's buffer back, refusing where the file no longer holds what
/// the editor last read.
///
/// This app exists to run agents against the working tree a person is looking
/// at, so a file changing underneath an open editor is the normal case here,
/// not the exceptional one. A save that overwrote the newer bytes would delete
/// an agent's work silently, which is the one failure this pane must not have;
/// the person is told instead, and can reload and re-apply.
///
/// The write is atomic for the same reason the store's is: a crash between
/// truncating a source file and filling it back in loses the file, and the file
/// is somebody's work.
pub(crate) fn save_project_file(
    root: &Path,
    relative: &Path,
    expected: &str,
    contents: &str,
) -> Result<()> {
    let path = resolve_project_file(root, relative)?;
    let current =
        fs::read(&path).with_context(|| tf!("{p0} の読み込み", p0 = relative.display()))?;
    if current.as_slice() != expected.as_bytes() {
        return Err(anyhow!(tf!("このファイルは開いたあとに変更されています。上書きすると、その変更が失われます。読み直してください。")));
    }
    let mode = fs::metadata(&path)
        .ok()
        .map(|metadata| metadata.permissions());
    write_project_file_atomically(&path, contents.as_bytes(), mode)?;
    Ok(())
}

/// The store's atomic write, with the original file's permissions carried onto
/// the replacement.
///
/// Kept separate from `write_file_atomically` on purpose: that one writes this
/// app's own store, where a fresh file with default permissions is exactly
/// right, and it is covered by the durability tests as it stands. A project
/// file is somebody else's — a hook, a shell script — and arriving back on disk
/// without its executable bit would be a silent breakage. The permissions go on
/// the temporary file before the rename, so the file at `path` is never
/// momentarily the wrong mode.
pub(crate) fn write_project_file_atomically(
    path: &Path,
    contents: &[u8],
    permissions: Option<fs::Permissions>,
) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!(tf!("保存先の親フォルダがありません")))?;
    let temporary = parent.join(format!(
        ".{}.tmp-{}",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("file"),
        Uuid::new_v4()
    ));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(contents)?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        // A directory sync that fails leaves the rename committed but not
        // durable, which for a file the person can simply save again is worth
        // no notice of its own.
        let _ = fs::File::open(parent).and_then(|directory| directory.sync_all());
        Ok::<(), std::io::Error>(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(Into::into)
}

pub(crate) fn git_branch(path: &Path) -> Result<String> {
    if let Some(branch) = read_git_branch_direct(path) {
        return Ok(branch);
    }
    git_output(path, &["rev-parse", "--abbrev-ref", "HEAD"]).map(|branch| branch.trim().to_owned())
}

fn read_git_branch_direct(path: &Path) -> Option<String> {
    let dot_git = path.join(".git");
    let head_path = if dot_git.is_dir() {
        dot_git.join("HEAD")
    } else if dot_git.is_file() {
        let ptr = fs::read_to_string(&dot_git).ok()?;
        let gitdir = ptr.trim().strip_prefix("gitdir:")?.trim();
        let dir = Path::new(gitdir);
        let resolved = if dir.is_absolute() {
            dir.to_path_buf()
        } else {
            path.join(dir)
        };
        resolved.join("HEAD")
    } else {
        return None;
    };
    let head = fs::read_to_string(head_path).ok()?;
    let trimmed = head.trim();
    if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
        if !branch.is_empty() {
            return Some(branch.to_owned());
        }
    } else if trimmed.len() == 40 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(String::from("HEAD"));
    }
    None
}
pub(crate) fn is_valid_branch_name(branch: &str) -> bool {
    if branch.is_empty() || branch.starts_with('-') {
        return false;
    }
    // A question about a string, not a repository, so it is asked from a
    // directory that is never one.
    let mut command = git_command(Path::new("/"));
    command.args(["check-ref-format", "--branch", branch]);
    run_command_with_timeout(&mut command, Duration::from_secs(5))
        .is_ok_and(|output| output.status.success())
}
pub(crate) fn has_git_metadata(path: &Path) -> bool {
    path.join(".git").exists()
}
pub(crate) fn scan_git_repositories(workspace: &Path, max_depth: usize) -> (Vec<PathBuf>, bool) {
    scan_git_repositories_with_limit(workspace, max_depth, FILE_SCAN_VISIT_LIMIT)
}

pub(crate) fn scan_git_repositories_with_limit(
    workspace: &Path,
    max_depth: usize,
    visit_limit: usize,
) -> (Vec<PathBuf>, bool) {
    fn scan(
        current: &Path,
        depth: usize,
        max_depth: usize,
        visit_limit: usize,
        repositories: &mut Vec<PathBuf>,
        visited: &mut usize,
        truncated: &mut bool,
    ) {
        if *visited >= visit_limit {
            *truncated = true;
            return;
        }
        if has_git_metadata(current) {
            repositories.push(current.to_path_buf());
            return;
        }
        if depth >= max_depth {
            return;
        }
        let Ok(entries) = fs::read_dir(current) else {
            return;
        };
        for entry in entries.flatten() {
            if *visited >= visit_limit {
                *truncated = true;
                break;
            }
            *visited += 1;
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let path = entry.path();
            if !file_type.is_dir() {
                continue;
            }
            let name = entry.file_name();
            if matches!(
                name.to_str(),
                Some(".git" | "node_modules" | "target" | ".next")
            ) {
                continue;
            }
            scan(
                &path,
                depth + 1,
                max_depth,
                visit_limit,
                repositories,
                visited,
                truncated,
            );
        }
    }
    let mut repositories = Vec::new();
    let mut visited = 0;
    let mut truncated = false;
    scan(
        workspace,
        0,
        max_depth,
        visit_limit,
        &mut repositories,
        &mut visited,
        &mut truncated,
    );
    repositories.sort();
    (repositories, truncated)
}

pub(crate) fn worktree_destination(project: &Path, branch: &str) -> PathBuf {
    let project_name = project
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("project");
    let safe_branch = branch
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '-'
            }
        })
        .collect::<String>();
    project
        .parent()
        .unwrap_or(project)
        .join(format!("{project_name}-worktrees"))
        .join(safe_branch)
}
pub(crate) fn list_worktrees(project: &Path) -> Result<Vec<Worktree>> {
    let output = git_output(project, &["worktree", "list", "--porcelain"])?;
    let main = project
        .canonicalize()
        .unwrap_or_else(|_| project.to_path_buf());
    let mut worktrees = Vec::new();
    for section in output.split("\n\n") {
        let mut path = None;
        let mut branch = None;
        for line in section.lines() {
            if let Some(value) = line.strip_prefix("worktree ") {
                path = Some(PathBuf::from(value));
            }
            if let Some(value) = line.strip_prefix("branch refs/heads/") {
                branch = Some(value.to_owned());
            }
        }
        if let Some(path) = path {
            let normalized = path.canonicalize().unwrap_or(path);
            worktrees.push(Worktree {
                is_main: normalized == main,
                path: normalized,
                branch,
            });
        }
    }
    Ok(worktrees)
}
/// Where a new worktree's branch starts. `qualified` is what git is given, so a
/// tag sharing the short name cannot win the lookup; `display` is what the
/// person is told they branched from.
pub(crate) struct WorktreeBase {
    pub(crate) qualified: String,
    pub(crate) display: String,
}

/// A worktree that now exists, described by the three things the person needs
/// told: where it is, what the branch ended up being called, and what it
/// started from.
#[derive(Debug)]
pub(crate) struct CreatedWorktree {
    pub(crate) destination: PathBuf,
    pub(crate) branch: String,
    pub(crate) base: String,
}

/// The project's mainline, or nothing. Ordered: what the remote says its own
/// default is, then the two names a remote uses when it has not said, then the
/// two a repository with no remote uses. Nothing is invented past those five —
/// a repository with none of them has no mainline, and branching from whatever
/// happens to be checked out is the defect this exists to replace.
pub(crate) fn detect_worktree_base(project: &Path) -> Option<WorktreeBase> {
    const FALLBACKS: [&str; 4] = [
        "refs/remotes/origin/main",
        "refs/remotes/origin/master",
        "refs/heads/main",
        "refs/heads/master",
    ];
    let symbolic = command_output_in_dir(
        "git",
        ["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"],
        project,
    )
    .ok()
    .map(|target| target.trim().to_owned())
    .filter(|target| !target.is_empty());
    symbolic
        .into_iter()
        .chain(FALLBACKS.iter().map(|candidate| (*candidate).to_owned()))
        .find(|candidate| git_ref_resolves(project, candidate))
        .map(|qualified| WorktreeBase {
            display: worktree_base_display(&qualified),
            qualified,
        })
}

/// Whether a fully qualified ref names a commit in this repository. The
/// `^{commit}` suffix is what makes it an answer about history rather than
/// about a name: a symref left dangling by a renamed default branch parses and
/// resolves to nothing.
fn git_ref_resolves(project: &Path, reference: &str) -> bool {
    let target = format!("{reference}^{{commit}}");
    command_output_in_dir(
        "git",
        ["rev-parse", "--verify", "--quiet", target.as_str()],
        project,
    )
    .is_ok_and(|output| !output.trim().is_empty())
}

fn worktree_base_display(reference: &str) -> String {
    reference
        .strip_prefix("refs/remotes/")
        .or_else(|| reference.strip_prefix("refs/heads/"))
        .unwrap_or(reference)
        .to_owned()
}

/// The name for one attempt. The first is what was asked for; the rest are
/// numbered from two, because a person counting their attempts at a task calls
/// the second one two.
pub(crate) fn worktree_name_candidate(name: &str, attempt: usize) -> String {
    if attempt == 0 {
        name.to_owned()
    } else {
        format!("{name}-{}", attempt + 1)
    }
}

/// Whether a name is free: no branch holds it, no directory sits at its
/// destination, and no registered worktree already claims that path. Three
/// positive checks rather than "the add failed", so that a real refusal from
/// git is reported to the person instead of being retried under another name.
pub(crate) fn is_worktree_name_available(project: &Path, branch: &str, destination: &Path) -> bool {
    if destination.exists() {
        return false;
    }
    if git_ref_resolves(project, &format!("refs/heads/{branch}")) {
        return false;
    }
    !list_worktrees(project).is_ok_and(|worktrees| {
        worktrees
            .iter()
            .any(|worktree| worktree.path == *destination)
    })
}

/// Record where the branch came from, and make its first push work.
///
/// `branch.<name>.base` is the durable answer to "what should this be compared
/// with", written where the next reader of the branch looks: git's own config,
/// not this application's store. `push.autoSetupRemote` is what makes the
/// `--no-track` on the add a safety rather than a chore — without tracking, a
/// first `git push` otherwise needs `--set-upstream`; with tracking, it would
/// aim at the mainline. Neither is worth failing a worktree that already
/// exists, so nothing is returned: a caller cannot mistake this for the result
/// of the creation.
pub(crate) fn configure_created_worktree(project: &Path, branch: &str, base: &str) {
    let key = format!("branch.{branch}.base");
    let _ = git_output(
        project,
        &["config", "--local", "--replace-all", key.as_str(), base],
    );
    let already_set = git_output(project, &["config", "--get", "push.autoSetupRemote"])
        .is_ok_and(|value| !value.trim().is_empty());
    if !already_set {
        let _ = git_output(
            project,
            &["config", "--local", "push.autoSetupRemote", "true"],
        );
    }
}

/// Create a worktree for `name`, starting from the project's mainline.
///
/// The name is a request, not a promise: when it is taken the next number is
/// used, which is what turns "run this task again" into a second worktree
/// beside the first instead of a refusal.
pub(crate) fn create_worktree_from_mainline(
    project: &Path,
    name: &str,
) -> std::result::Result<CreatedWorktree, String> {
    if !is_safe_ref_name(name) || !is_valid_branch_name(name) {
        return Err(tr("有効な Git ブランチ名ではありません。").into());
    }
    let Some(base) = detect_worktree_base(project) else {
        return Err(tr(
            "プロジェクトのメインラインブランチを検出できませんでした。origin/HEAD、origin/main、origin/master、main、master のいずれかが必要です。",
        )
        .into());
    };
    let mut last_candidate = name.to_owned();
    for attempt in 0..WORKTREE_NAME_MAX_ATTEMPTS {
        let branch = worktree_name_candidate(name, attempt);
        let destination = worktree_destination(project, &branch);
        last_candidate = branch.clone();
        if !is_worktree_name_available(project, &branch, &destination) {
            continue;
        }
        let mut command = git_command(project);
        command
            .args(["-C"])
            .arg(project)
            .args(["worktree", "add", "--no-track", "-b", &branch])
            .arg(&destination)
            .arg(&base.qualified);
        let output = run_command_with_timeout(&mut command, Duration::from_secs(30))
            .map_err(|error| tf!("Git を実行できませんでした: {error}", error = error))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        }
        configure_created_worktree(project, &branch, &base.qualified);
        return Ok(CreatedWorktree {
            destination,
            branch,
            base: base.display,
        });
    }
    Err(tf!(
        "空いている worktree 名が見つかりませんでした（最後に試した名前: {p0}）。",
        p0 = last_candidate
    ))
}

pub(crate) fn is_allowed_session_path(project: &Path, candidate: &Path) -> bool {
    let normalize = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let normalized_project = normalize(project);
    let normalized_candidate = normalize(candidate);
    if normalized_candidate == normalized_project {
        return true;
    }
    // Never prefix-match under the home folder (used by 「未分類」 and pathless
    // projects): unrelated repositories live inside `$HOME`.
    if home_directory().is_some_and(|home| normalize(&home) == normalized_project) {
        return false;
    }
    if normalized_candidate.starts_with(&normalized_project) {
        return true;
    }
    list_worktrees(&normalized_project).is_ok_and(|worktrees| {
        worktrees.into_iter().any(|worktree| {
            let wt_path = normalize(&worktree.path);
            normalized_candidate == wt_path || normalized_candidate.starts_with(&wt_path)
        })
    })
}

/// The registered folder a session's working directory belongs to, or `None`
/// when no project owns it (change 330). A session moved to another project
/// keeps running where it started, so its own project is asked first and then
/// every other. Each folder is compared before any `git worktree list` runs,
/// so a session at a project's root never costs a child process per project.
/// A `root_only` folder — the 「未分類」 project's home folder — owns only
/// itself: the home folder may be a repository, and its worktrees and
/// subdirectories are not a project's. Non-root-only projects also own their
/// linked worktrees and subdirectories beneath either, with the longest prefix
/// winning ties so nested repositories and worktrees resolve accurately.
pub(crate) fn session_path_owner<'a>(
    roots: &'a [(PathBuf, bool)],
    candidate: &Path,
) -> Option<&'a Path> {
    let normalize = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let candidate = normalize(candidate);
    let normalized_roots: Vec<PathBuf> = roots.iter().map(|(root, _)| normalize(root)).collect();
    // Pass 1: exact root match across all projects (including root_only).
    if let Some((root, _)) = roots
        .iter()
        .zip(&normalized_roots)
        .find(|(_, normalized)| **normalized == candidate)
        .map(|(entry, _)| entry)
    {
        return Some(root.as_path());
    }
    let home = home_directory().map(|home| normalize(&home));
    // Pass 2: exact linked worktree match across non-root_only projects,
    // caching worktree paths for the subdirectory prefix pass below.
    let mut worktrees_by_root: Vec<(usize, Vec<PathBuf>)> = Vec::new();
    for (index, ((_, root_only), normalized_root)) in
        roots.iter().zip(&normalized_roots).enumerate()
    {
        if *root_only {
            continue;
        }
        let worktrees: Vec<PathBuf> = list_worktrees(normalized_root)
            .map(|items| items.into_iter().map(|wt| normalize(&wt.path)).collect())
            .unwrap_or_default();
        if worktrees.contains(&candidate) {
            return Some(roots[index].0.as_path());
        }
        worktrees_by_root.push((index, worktrees));
    }
    // Pass 3: longest subdirectory prefix under any non-root_only root or its
    // linked worktrees (never under `$HOME`).
    let mut best: Option<(usize, usize)> = None;
    for (index, worktrees) in worktrees_by_root {
        let root_path = &normalized_roots[index];
        for dir in std::iter::once(root_path).chain(worktrees.iter()) {
            if home.as_deref() == Some(dir.as_path()) {
                continue;
            }
            if candidate.starts_with(dir) {
                let depth = dir.components().count();
                if best.is_none_or(|(best_depth, _)| depth > best_depth) {
                    best = Some((depth, index));
                }
            }
        }
    }
    best.map(|(_, index)| roots[index].0.as_path())
}

/// Returns true when `branch` is empty, `"HEAD"`, `"main"`, `"master"`, or the
/// repository's own detected mainline branch (e.g. `origin/HEAD` pointing to `develop`).
pub(crate) fn is_mainline_branch(project: &Path, branch: &str) -> bool {
    let trimmed = branch.trim();
    if trimmed.is_empty() || matches!(trimmed, "HEAD" | "main" | "master") {
        return true;
    }
    if let Some(base) = detect_worktree_base(project) {
        let base_name = base
            .display
            .strip_prefix("origin/")
            .unwrap_or(&base.display);
        if trimmed == base_name || trimmed == base.display {
            return true;
        }
    }
    false
}

/// Formats a git branch name for a session tab. When `shorten` is true, strips
/// at most one leading conventional prefix (`feature/`, `fix/`, `worktree-`, etc.)
/// as long as the remainder is non-empty.
pub(crate) fn format_branch_tab_name(branch: &str, shorten: bool) -> String {
    let trimmed = branch.trim();
    if !shorten {
        return trimmed.to_owned();
    }
    const PREFIXES: &[&str] = &[
        "feature/",
        "feat/",
        "bugfix/",
        "hotfix/",
        "fix/",
        "chore/",
        "refactor/",
        "docs/",
        "test/",
        "ci/",
        "build/",
        "perf/",
        "release/",
        "worktree-",
    ];
    for prefix in PREFIXES {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            let rest = rest.trim();
            if !rest.is_empty() {
                return rest.to_owned();
            }
        }
    }
    trimmed.to_owned()
}

/// Minimal quote-aware POSIX shell tokenizer (single quotes, double quotes,
/// backslash escapes) for inspecting command lines in hook payloads.
pub(crate) fn shell_split_tokens(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' => {
                in_token = true;
                for inner in chars.by_ref() {
                    if inner == '\'' {
                        break;
                    }
                    current.push(inner);
                }
            }
            '"' => {
                in_token = true;
                while let Some(inner) = chars.next() {
                    if inner == '"' {
                        break;
                    }
                    if inner == '\\' {
                        if let Some(escaped) = chars.next() {
                            current.push(escaped);
                        }
                    } else {
                        current.push(inner);
                    }
                }
            }
            '\\' => {
                in_token = true;
                if let Some(escaped) = chars.next() {
                    current.push(escaped);
                }
            }
            c if c.is_whitespace() => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            ';' | '|' | '&' => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
                tokens.push(ch.to_string());
            }
            c => {
                in_token = true;
                current.push(c);
            }
        }
    }
    if in_token {
        tokens.push(current);
    }
    tokens
}

/// Extracts the destination directory from a `git worktree add ... <path>` command,
/// honoring `-C <dir>`, `-b`/`-B`, and common flags. Resolves relative paths
/// against the `-C` dir (or `base_cwd`).
pub(crate) fn extract_git_worktree_add_path(command: &str, base_cwd: &Path) -> Option<PathBuf> {
    let tokens = shell_split_tokens(command);
    let mut idx = 0;
    while idx < tokens.len() {
        let cmd_name = tokens[idx].rsplit('/').next().unwrap_or(&tokens[idx]);
        if cmd_name != "git" {
            idx += 1;
            continue;
        }
        let mut cursor = idx + 1;
        let mut git_base = base_cwd.to_path_buf();
        while cursor < tokens.len() {
            let tok = tokens[cursor].as_str();
            if tok == ";" || tok == "|" || tok == "&" {
                break;
            }
            if tok == "-C" {
                if let Some(dir) = tokens.get(cursor + 1) {
                    let dir_path = Path::new(dir);
                    git_base = if dir_path.is_absolute() {
                        dir_path.to_path_buf()
                    } else {
                        git_base.join(dir_path)
                    };
                    cursor += 2;
                    continue;
                }
                break;
            }
            if let Some(dir) = tok.strip_prefix("-C") {
                if !dir.is_empty() {
                    let dir_path = Path::new(dir);
                    git_base = if dir_path.is_absolute() {
                        dir_path.to_path_buf()
                    } else {
                        git_base.join(dir_path)
                    };
                    cursor += 1;
                    continue;
                }
            }
            if tok == "-c" || tok == "--git-dir" || tok == "--work-tree" || tok == "--exec-path" {
                cursor += 2;
                continue;
            }
            if tok.starts_with('-') {
                cursor += 1;
                continue;
            }
            break;
        }
        if tokens.get(cursor).map(String::as_str) == Some("worktree")
            && tokens.get(cursor + 1).map(String::as_str) == Some("add")
        {
            let mut arg_idx = cursor + 2;
            while arg_idx < tokens.len() {
                let tok = tokens[arg_idx].as_str();
                if tok == ";" || tok == "|" || tok == "&" {
                    break;
                }
                if tok == "--" {
                    arg_idx += 1;
                    if let Some(path_tok) = tokens.get(arg_idx) {
                        let p = Path::new(path_tok);
                        return Some(if p.is_absolute() {
                            p.to_path_buf()
                        } else {
                            git_base.join(p)
                        });
                    }
                    break;
                }
                if matches!(tok, "-b" | "-B" | "--reason") {
                    arg_idx += 2;
                    continue;
                }
                if tok.starts_with('-') {
                    arg_idx += 1;
                    continue;
                }
                let p = Path::new(tok);
                return Some(if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    git_base.join(p)
                });
            }
        }
        idx += 1;
    }
    None
}

/// Runs `git rev-parse --show-toplevel` for `path` without inheriting any
/// parent repository environment.
pub(crate) fn resolve_git_toplevel(path: &Path) -> Option<PathBuf> {
    let output = git_output(path, &["rev-parse", "--show-toplevel"]).ok()?;
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    let resolved = PathBuf::from(trimmed);
    Some(resolved.canonicalize().unwrap_or(resolved))
}

/// Hints extracted from a hook or statusLine event to trigger workspace path
/// and tab-name synchronization without blocking the UI thread.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HookWorkspaceHint {
    pub(crate) explicit_path: Option<PathBuf>,
    pub(crate) explicit_branch: Option<String>,
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) command: Option<String>,
    pub(crate) mentions_worktree: bool,
}

fn is_shell_tool_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "bash" | "shell" | "run_command" | "execute_command" | "exec_command" | "terminal"
    )
}

fn extract_tool_command(payload: &serde_json::Value) -> Option<String> {
    let input = payload
        .get("tool_input")
        .or_else(|| payload.get("input"))
        .or_else(|| payload.get("toolCall").and_then(|c| c.get("args")));
    let input = input?;
    ["command", "CommandLine", "cmd", "script"]
        .into_iter()
        .find_map(|key| input.get(key).and_then(serde_json::Value::as_str))
        .map(str::to_owned)
}

/// Extracts workspace/worktree clues from an incoming hook or statusLine event.
pub(crate) fn extract_hook_workspace_hint(event: &HookEvent) -> Option<HookWorkspaceHint> {
    let payload = &event.payload;
    let envelope_cwd = event
        .cwd
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    if event.event == STATUSLINE_EVENT {
        let wt_obj = payload.get("worktree");
        let wt_path = wt_obj
            .and_then(|w| w.get("path"))
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let wt_branch = wt_obj
            .and_then(|w| w.get("branch"))
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let current_dir = payload
            .get("workspace")
            .and_then(|ws| ws.get("current_dir"))
            .and_then(serde_json::Value::as_str)
            .or_else(|| payload.get("cwd").and_then(serde_json::Value::as_str))
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let git_wt_name = payload
            .get("workspace")
            .and_then(|ws| ws.get("git_worktree"))
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        if wt_path.is_some()
            || wt_branch.is_some()
            || current_dir.is_some()
            || git_wt_name.is_some()
        {
            return Some(HookWorkspaceHint {
                explicit_path: wt_path.or(current_dir),
                explicit_branch: wt_branch,
                cwd: envelope_cwd,
                command: git_wt_name,
                mentions_worktree: wt_obj.is_some()
                    || payload
                        .get("workspace")
                        .and_then(|ws| ws.get("git_worktree"))
                        .is_some(),
            });
        }
        return None;
    }
    if event.event == "CwdChanged" {
        let new_cwd = payload
            .get("new_cwd")
            .or_else(|| payload.get("cwd"))
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or(envelope_cwd.clone());
        return Some(HookWorkspaceHint {
            explicit_path: new_cwd,
            cwd: envelope_cwd,
            ..HookWorkspaceHint::default()
        });
    }
    if matches!(event.event.as_str(), "PostToolUse" | "PostToolUseFailure") {
        let tool = payload_string(payload, &["tool_name", "name"]).or_else(|| {
            payload
                .get("toolCall")
                .and_then(|call| payload_string(call, &["name", "toolName", "tool_name"]))
        });
        let is_enter_worktree = tool
            .as_deref()
            .is_some_and(|name| name.eq_ignore_ascii_case("enterworktree"));
        let is_shell = tool.as_deref().is_some_and(is_shell_tool_name);
        if is_enter_worktree {
            return Some(HookWorkspaceHint {
                cwd: envelope_cwd,
                mentions_worktree: true,
                ..HookWorkspaceHint::default()
            });
        }
        if is_shell {
            let command = extract_tool_command(payload);
            let cmd_lower = command
                .as_deref()
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            let mentions_worktree = cmd_lower.contains("worktree") || cmd_lower.contains("wt.new");
            let mentions_git_or_cd = mentions_worktree
                || cmd_lower.contains("git ")
                || cmd_lower.contains("cd ")
                || cmd_lower.starts_with("cd");
            if mentions_git_or_cd {
                let explicit_path = command.as_deref().and_then(|cmd| {
                    let base = envelope_cwd.as_deref().unwrap_or_else(|| Path::new("."));
                    extract_git_worktree_add_path(cmd, base)
                });
                return Some(HookWorkspaceHint {
                    explicit_path,
                    cwd: envelope_cwd,
                    command,
                    mentions_worktree,
                    explicit_branch: None,
                });
            }
        }
        if envelope_cwd.is_some() {
            return Some(HookWorkspaceHint {
                cwd: envelope_cwd,
                ..HookWorkspaceHint::default()
            });
        }
        return None;
    }
    if event.event == "Stop" && envelope_cwd.is_some() {
        return Some(HookWorkspaceHint {
            cwd: envelope_cwd,
            ..HookWorkspaceHint::default()
        });
    }
    None
}

/// Only sessions that still carry an automatic/default name (or were previously
/// auto-named from a branch/worktree) are eligible for automatic tab renaming.
/// Manual renames clear `auto_named` and are strictly preserved.
pub(crate) fn session_eligible_for_auto_rename(session: &Session) -> bool {
    session.auto_named
        || session_name_number(&session.name).is_some()
        || is_mechanism_session_name(&session.name)
}

/// Where this branch stands against the branch it pushes to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct UpstreamState {
    /// The checked-out branch, `None` when it could not be read.
    pub(crate) branch: Option<String>,
    /// `None` when the branch has never been pushed.
    pub(crate) upstream: Option<String>,
    pub(crate) ahead: usize,
    pub(crate) behind: usize,
}

/// Read the upstream and the two counts.
///
/// `--left-right --count` prints the two sides of a symmetric difference on one
/// line, left first: what the upstream has and this branch does not, then what
/// this branch has and the upstream does not. Left is behind and right is
/// ahead, and reading those the wrong way round would turn "you are behind,
/// pull first" into a push over somebody else's work.
pub(crate) fn git_upstream_state(path: &Path) -> Result<UpstreamState> {
    let branch = git_branch(path).ok().filter(|branch| !branch.is_empty());
    let unpushed = UpstreamState {
        branch: branch.clone(),
        ..UpstreamState::default()
    };
    let Ok(upstream) = command_output_in_dir(
        "git",
        [
            "rev-parse",
            "--abbrev-ref",
            "--symbolic-full-name",
            "@{upstream}",
        ],
        path,
    ) else {
        return Ok(unpushed);
    };
    let upstream = upstream.trim().to_owned();
    if upstream.is_empty() || upstream.starts_with('-') {
        return Ok(unpushed);
    }
    let range = format!("{upstream}...HEAD");
    let counts = command_output_in_dir(
        "git",
        [
            "rev-list",
            "--left-right",
            "--count",
            "--end-of-options",
            range.as_str(),
        ],
        path,
    )?;
    let mut parts = counts.split_whitespace();
    let behind = parts
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let ahead = parts
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    Ok(UpstreamState {
        branch,
        upstream: Some(upstream),
        ahead,
        behind,
    })
}

/// The files whose staged content is neither `HEAD` nor the working tree.
///
/// That is what `git add -p` leaves behind: part of a file's changes in the
/// index and part not. It is a selection this application cannot express — it
/// stages whole files — so it is a selection this application must not silently
/// throw away. A file appearing in both the staged and the unstaged diff is
/// exactly that state, and Operon's own staging never produces it, which is
/// what makes this usable as a refusal rather than "is anything staged", a
/// check that would refuse forever after one failed commit.
pub(crate) fn partially_staged_files(path: &Path) -> Result<Vec<String>> {
    let names = |arguments: &[&str]| -> Result<Vec<String>> {
        let mut command = git_command(path);
        command.args(["-C"]).arg(path).args(arguments);
        let output = run_command_with_timeout(&mut command, Duration::from_secs(30))?;
        if !output.status.success() {
            return Err(anyhow!(String::from_utf8_lossy(&output.stderr)
                .trim()
                .to_owned()));
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::to_owned)
            .filter(|line| !line.is_empty())
            .collect())
    };
    if !git_has_head(path) {
        return Ok(Vec::new());
    }
    let staged = names(&["diff", "--cached", "--name-only"])?;
    let unstaged = names(&["diff", "--name-only"])?;
    Ok(staged
        .into_iter()
        .filter(|file| unstaged.contains(file))
        .collect())
}

/// Make the index hold exactly these files and nothing else.
///
/// The reset comes first because a file staged by hand, and then unticked here,
/// would otherwise ride along in a change whose own list said it would not. It
/// is index-only: `git reset` without `--hard` never touches a working tree
/// file, which is worth saying because this is the line in this module that
/// looks most dangerous and is not.
///
/// It refuses outright on a hunk selection made outside this application. That
/// selection lives only in the index — the tree is never written to the object
/// store — so overwriting it destroys work with nothing to recover it from,
/// which is worse than not staging at all.
pub(crate) fn git_stage_exactly(path: &Path, files: &[String]) -> Result<()> {
    let partial = partially_staged_files(path)?;
    if !partial.is_empty() {
        return Err(anyhow!(tf!(
            "{files} は一部の変更だけがステージされています。Operon はファイル単位でしかステージできないため、その選択を上書きしてしまいます。ターミナルでコミットするか、`git reset` してからやり直してください。",
            files = partial.join(tr("、"))
        )));
    }
    if git_has_head(path) {
        let mut reset = git_command(path);
        reset
            .args(["-C"])
            .arg(path)
            .args(["reset", "--quiet", "--", "."]);
        // The status was dropped here, so a reset that never ran looked exactly
        // like one that did — and the `add` below would then succeed and carry
        // a hand-staged, unticked file into the commit. That is the one thing
        // the reset above exists to prevent.
        let output = run_command_with_timeout(&mut reset, Duration::from_secs(30))?;
        if !output.status.success() {
            return Err(anyhow!(String::from_utf8_lossy(&output.stderr)
                .trim()
                .to_owned()));
        }
    }
    if files.is_empty() {
        return Ok(());
    }
    let mut add = git_command(path);
    add.args(["-C"]).arg(path).args(["add", "--"]).args(files);
    let output = run_command_with_timeout(&mut add, Duration::from_secs(30))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(anyhow!(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()))
    }
}

/// Stage `files` for commit while preserving any partial-file hunk selections
/// recorded in `hunk_staged` via Operon's diff hunk staging UI.
pub(crate) fn git_stage_for_commit(
    path: &Path,
    files: &[String],
    hunk_staged: &HashSet<String>,
) -> Result<()> {
    if hunk_staged.is_empty() {
        return git_stage_exactly(path, files);
    }
    let partial = partially_staged_files(path)?;
    let external_partial: Vec<String> = partial
        .iter()
        .filter(|file| !hunk_staged.contains(*file))
        .cloned()
        .collect();
    if !external_partial.is_empty() {
        return Err(anyhow!(tf!(
            "{files} は一部の変更だけがステージされています。Operon はファイル単位でしかステージできないため、その選択を上書きしてしまいます。ターミナルでコミットするか、`git reset` してからやり直してください。",
            files = external_partial.join(tr("、"))
        )));
    }
    let staged_now: HashSet<String> = {
        let mut command = git_command(path);
        command
            .args(["-C"])
            .arg(path)
            .args(["diff", "--cached", "--name-only"]);
        let output = run_command_with_timeout(&mut command, Duration::from_secs(30))?;
        if output.status.success() {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::to_owned)
                .filter(|line| !line.is_empty())
                .collect()
        } else {
            HashSet::new()
        }
    };
    let preserve: HashSet<&str> = files
        .iter()
        .map(String::as_str)
        .filter(|file| hunk_staged.contains(*file) && staged_now.contains(*file))
        .collect();
    if git_has_head(path) {
        if preserve.is_empty() {
            let mut reset = git_command(path);
            reset
                .args(["-C"])
                .arg(path)
                .args(["reset", "--quiet", "--", "."]);
            let output = run_command_with_timeout(&mut reset, Duration::from_secs(30))?;
            if !output.status.success() {
                return Err(anyhow!(String::from_utf8_lossy(&output.stderr)
                    .trim()
                    .to_owned()));
            }
        } else {
            let to_reset: Vec<&String> = staged_now
                .iter()
                .filter(|file| !preserve.contains(file.as_str()))
                .collect();
            if !to_reset.is_empty() {
                let mut reset = git_command(path);
                reset
                    .args(["-C"])
                    .arg(path)
                    .args(["reset", "--quiet", "--"])
                    .args(&to_reset);
                let output = run_command_with_timeout(&mut reset, Duration::from_secs(30))?;
                if !output.status.success() {
                    return Err(anyhow!(String::from_utf8_lossy(&output.stderr)
                        .trim()
                        .to_owned()));
                }
            }
        }
    }
    let whole_files: Vec<&String> = files
        .iter()
        .filter(|file| !preserve.contains(file.as_str()))
        .collect();
    if whole_files.is_empty() {
        return Ok(());
    }
    let mut add = git_command(path);
    add.args(["-C"])
        .arg(path)
        .args(["add", "--"])
        .args(whole_files);
    let output = run_command_with_timeout(&mut add, Duration::from_secs(30))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(anyhow!(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()))
    }
}

/// Record the staged change with this message.
///
/// The message travels as one argument in a vector, never through a shell, so a
/// message holding a quote, a newline, or a command substitution is a message.
pub(crate) fn git_record_staged(path: &Path, message: &str) -> Result<String> {
    let mut command = git_command(path);
    command
        .args(["-C"])
        .arg(path)
        .args(WITHOUT_AUTO_MAINTENANCE)
        .args(["commit", "-m", message]);
    let output = run_command_with_timeout(&mut command, Duration::from_secs(60))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(anyhow!(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()))
    }
}

/// Push, and never rewrite anything.
///
/// There is no force here in any spelling, and `no_source_file_can_force_a_push`
/// in `src/tests.rs` is what keeps it that way. This is the one action in
/// Operon that can destroy work belonging to somebody who is not at this
/// keyboard.
pub(crate) fn git_push(path: &Path, state: &UpstreamState, branch: &str) -> Result<String> {
    if state.behind > 0 {
        return Err(anyhow!(tr(
            "リモートが進んでいます。先に pull してください。"
        )));
    }
    if state.upstream.is_none() && !is_safe_ref_name(branch) {
        return Err(anyhow!(tr("有効な Git ブランチ名ではありません。")));
    }
    let mut command = git_command(path);
    command.args(["-C"]).arg(path).arg("push");
    if state.upstream.is_none() {
        let refspec = format!("refs/heads/{branch}");
        command.args(["--set-upstream", "--", "origin", &refspec]);
    }
    let output = run_command_with_timeout(&mut command, Duration::from_secs(120))?;
    if output.status.success() {
        // git says everything useful about a push on stderr.
        Ok(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    } else {
        Err(anyhow!(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()))
    }
}

/// The staged change, as the two things a message is written from: which files,
/// and what happened inside them.
pub(crate) fn git_staged_summary(path: &Path) -> Result<(String, String)> {
    let (files, _) = git_output_allowing_limited(
        path,
        &["diff", "--cached", "--name-status"],
        &[],
        COMMIT_PROMPT_FILES_MAX_BYTES,
    )?;
    let (patch, truncated) = git_output_allowing_limited(
        path,
        &["diff", "--cached", "--no-ext-diff", "--unified=3"],
        &[],
        COMMIT_PROMPT_PATCH_MAX_BYTES,
    )?;
    // A patch cut off mid-hunk reads as a change that ends there, which is
    // worse than no patch at all: the model would describe half the work, and
    // describe it confidently.
    let patch = if truncated {
        String::from(
            "(diff omitted — too large to read; infer the change from the staged file list above)",
        )
    } else {
        patch
    };
    Ok((files, patch))
}

/// The prompt a message is drafted from.
///
/// The rules in it are what stop a model wrapping the one line that was wanted
/// in a paragraph of preamble, and they were arrived at by use rather than by
/// reasoning. The text is English because
/// it addresses a model and not a person: `tr` is for what people read.
pub(crate) fn commit_message_prompt(branch: &str, files: &str, patch: &str) -> String {
    format!(
        "You are generating a single git commit message.
Return only the commit message text. Do not include a preamble, quotes, or code fences.

Rules:
- First line: imperative mood, <= 72 chars, no trailing period.
- Optional body: blank line, then short wrapped prose explaining WHY.
- Capture the primary user-visible or developer-visible change.
- Use only the staged changes below as context.
- Do not include trailers such as Co-authored-by.

Branch: {branch}

Staged files:
{files}

Staged patch:
```diff
{patch}
```
"
    )
}

/// Strip what a model wraps a message in when it did not quite obey.
///
/// A fenced block, a fenced block with a language on it, the whole thing inside
/// double quotes, and leading blank lines: each has been seen from at least one
/// of the three CLIs. Stripping them is cheaper and more reliable than a
/// sterner prompt.
pub(crate) fn clean_generated_commit_message(raw: &str) -> String {
    let mut text = raw.trim().to_owned();
    if text.starts_with("```") {
        let after_fence = text.find('\n').map_or(text.len(), |at| at + 1);
        text = text[after_fence..].to_owned();
        if let Some(at) = text.rfind("```") {
            text.truncate(at);
        }
        text = text.trim().to_owned();
    }
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        text = text[1..text.len() - 1].trim().to_owned();
    }
    text
}

/// Strip ANSI escape codes so errors and outputs are clean for model prompts.
pub(crate) fn strip_ansi_codes(input: &str) -> String {
    if !input.as_bytes().contains(&0x1b) {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(&next) = chars.peek() {
                    chars.next();
                    if ('@'..='~').contains(&next) || next == 'm' {
                        break;
                    }
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Summarize git commit failure (e.g. hook or linter failure) into a human-readable title.
pub(crate) fn summarize_commit_failure(raw: &str) -> String {
    let clean = strip_ansi_codes(raw);
    let lines: Vec<&str> = clean
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return tr("コミットフック（pre-commit）の検証に失敗しました").into();
    }
    for line in &lines {
        let lower = line.to_lowercase();
        if lower.contains("clippy") {
            return tr("Cargo clippy でエラーが発生しました").into();
        }
        if lower.contains("cargo test")
            || lower.contains("test failed")
            || lower.contains("failed test")
        {
            return tr("テストを実行できませんでした").into();
        }
        if lower.contains("pre-commit") || lower.contains("hook") {
            return tr("コミットフック（pre-commit）の検証に失敗しました").into();
        }
        if lower.contains("format") || lower.contains("cargo fmt") {
            return tr("コードフォーマットの検証に失敗しました").into();
        }
    }
    lines[0].to_string()
}

/// Build a structured recovery prompt when git commit fails.
pub(crate) fn build_fix_commit_failure_prompt(
    branch: &str,
    files: &[String],
    commit_message: &str,
    error: &str,
) -> String {
    let files_list = if files.is_empty() {
        "- (No files explicitly staged; check git status)".to_string()
    } else {
        files
            .iter()
            .map(|f| format!("- {f}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let clean_error = strip_ansi_codes(error);
    let bounded_error = if clean_error.len() > 8000 {
        let head = &clean_error[..3000];
        let tail = &clean_error[clean_error.len() - 4000..];
        format!("{head}\n\n[...truncated...]\n\n{tail}")
    } else {
        clean_error
    };

    format!(
        "Fix the git commit failure below so the commit checks pass and the staged changes are ready to commit.

- Branch: {branch}
- Intended commit message: \"{commit_message}\"
- Staged files:
{files_list}

Failure output:
```
{bounded_error}
```

Completion criteria:
- Fix the underlying cause rather than bypassing checks.
- Re-run the failing check to verify it passes and leave the working tree ready to commit."
    )
}

/// Generate a prompt for automated AI evaluation of the diff.
///
/// States the goal, defect criteria, and actual time budget without forcing a
/// multi-section boilerplate scaffold when the diff is clean (change 345).
pub(crate) fn ai_diff_review_prompt(branch: &str, patch: &str) -> String {
    format!(
        "Review this working-tree diff on branch `{branch}` for real defects before commit.

Goal: surface concrete correctness bugs, regressions, security or error-handling flaws, and missing test coverage — anchor each finding at `file:line` with input/state -> wrong outcome.
Time budget: {AI_REVIEW_TIMEOUT_SECONDS}s — prioritize the highest-severity risks first and answer concisely.
Skip clean areas and preamble; if there are no material issues, say so in one line.

Branch: {branch}

Diff patch:
```diff
{patch}
```
"
    )
}

/// Strip any redundant markdown wrapping or code fences around an AI review if present.
pub(crate) fn clean_generated_ai_review(raw: &str) -> String {
    let mut text = raw.trim().to_owned();
    if text.starts_with("```") {
        let after_fence = text.find('\n').map_or(text.len(), |at| at + 1);
        text = text[after_fence..].to_owned();
        if let Some(at) = text.rfind("```") {
            text.truncate(at);
        }
        text = text.trim().to_owned();
    }
    text
}

pub(crate) fn list_pull_requests(project: &Path) -> Result<Vec<PullRequest>> {
    let output = command_output_in_dir(
        "gh",
        [
            "pr",
            "list",
            "--state",
            "open",
            "--limit",
            "30",
            "--json",
            "number,title,headRefName,isDraft,url,reviewDecision,statusCheckRollup",
        ],
        project,
    )?;
    serde_json::from_str(&output).context(tr("GitHub CLI の PR データの解析"))
}

/// How many of a PR's checks did not pass.
pub(crate) fn failed_checks(checks: &[PrCheck]) -> usize {
    checks
        .iter()
        .filter(|check| {
            matches!(
                check.conclusion.as_deref(),
                Some("FAILURE" | "CANCELLED" | "TIMED_OUT" | "ACTION_REQUIRED")
            )
        })
        .count()
}

pub(crate) fn summarize_checks(checks: &[PrCheck]) -> String {
    if checks.is_empty() {
        return tr("なし").into();
    }
    let failed = failed_checks(checks);
    let pending = checks
        .iter()
        .filter(|check| {
            check
                .status
                .as_deref()
                .is_some_and(|status| status != "COMPLETED")
        })
        .count();
    if failed > 0 {
        tf!("{failed} 件が失敗", failed = failed)
    } else if pending > 0 {
        tf!("{pending} 件が実行中", pending = pending)
    } else {
        tf!("{p0} 件すべて成功", p0 = checks.len())
    }
}

/// GitHub reports its review state as an API constant. Show what it means
/// instead of the constant: this line is read at a glance, not parsed.
pub(crate) fn review_decision_label(decision: Option<&str>) -> &str {
    match decision {
        Some("APPROVED") => tr("承認済み"),
        Some("CHANGES_REQUESTED") => tr("変更を要求"),
        Some("REVIEW_REQUIRED") => tr("必要"),
        // `gh` writes an empty string for a pull request that asks for none.
        None | Some("") => tr("なし"),
        Some(other) => other,
    }
}

/// A branch the land may name to git. git's own `check-ref-format --branch`
/// decides, as it does for a new worktree's branch: the hand-written subset
/// before change 209 let through `a~1`, `a@{1}` and control characters, which
/// the land would read as revisions. `@` passes git's check and means HEAD.
pub(crate) fn is_safe_ref_name(name: &str) -> bool {
    name != "@" && !name.starts_with('-') && is_valid_branch_name(name)
}

/// A whole object id, as a checkpoint records one. An empty or shortened one
/// would reach git as something other than the checkpoint (change 209).
pub(crate) fn is_commit_id(sha: &str) -> bool {
    matches!(sha.len(), 40 | 64) && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Land a worktree branch back into the mainline branch.
///
/// Merges `branch` into mainline using `--no-ff`.
/// Rejects if worktree has uncommitted changes, if main checkout is dirty or not on mainline,
/// or if there are 0 commits ahead. On conflict, aborts merge and returns error.
/// Optionally removes worktree and deletes merged branch with `git branch -d`.
pub(crate) fn git_land_worktree(
    project: &Path,
    worktree: &Path,
    branch: &str,
    auto_cleanup: bool,
) -> Result<LandResult> {
    if !is_safe_ref_name(branch) {
        anyhow::bail!(tf!(
            "無効または危険なブランチ名が指定されました: {branch}",
            branch = branch
        ));
    }

    let wt_status = git_output(worktree, &["status", "--porcelain"])?;
    if !wt_status.trim().is_empty() {
        anyhow::bail!(tr("worktree に未コミットの変更があるためマージできません。すべての変更をコミットまたは退避してください。"));
    }

    let base = detect_worktree_base(project).ok_or_else(|| {
        anyhow!(tr(
            "プロジェクトのメインラインブランチを検出できませんでした。"
        ))
    })?;
    let local_mainline = base
        .display
        .strip_prefix("origin/")
        .unwrap_or(&base.display);
    let mainline = local_mainline;

    if branch == mainline {
        anyhow::bail!(tf!(
            "マージ元とマージ先が同じブランチです（{mainline}）。",
            mainline = mainline
        ));
    }

    let current_branch_raw = git_output(project, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let current_branch = current_branch_raw.trim();
    if current_branch != mainline {
        anyhow::bail!(tf!(
            "メインの worktree が {mainline} ではなく {current} にあります。メインの worktree で {mainline} をチェックアウトしてからマージしてください。",
            mainline = mainline,
            current = current_branch
        ));
    }

    // Ahead of the dirty check, because a merge whose resolution equals `HEAD`
    // leaves the status clean and only `MERGE_HEAD` says a person is in the
    // middle of it. Running our merge into theirs would fail, and undoing ours
    // would undo theirs.
    if merge_head_exists(project)? {
        anyhow::bail!(tr("メインの worktree で別のマージが進行中のため取り込めません。そのマージを完了するか中止してから、もう一度お試しください。"));
    }

    let proj_status = git_output(project, &["status", "--porcelain"])?;
    if !proj_status.trim().is_empty() {
        anyhow::bail!(tr("メインの worktree に未コミットの変更があるためマージできません。メインの worktree をクリーンにしてください。"));
    }

    let range = format!("{mainline}..{branch}");
    let count_str = git_output(project, &["rev-list", "--count", &range, "--"])?;
    let commits_merged: usize = count_str.trim().parse().unwrap_or(0);
    if commits_merged == 0 {
        anyhow::bail!(tf!(
            "マージするコミットがありません（{branch} は {mainline} より進んでいません）。",
            branch = branch,
            mainline = mainline
        ));
    }

    let before = git_output(project, &["rev-parse", "HEAD"])?
        .trim()
        .to_owned();
    let mut merge_cmd = git_command(project);
    merge_cmd
        .args(WITHOUT_AUTO_MAINTENANCE)
        .args(["merge", "--no-ff", "--no-edit", "--", branch]);
    // A timeout or a spawn error is a failed merge too: either can leave
    // `MERGE_HEAD` behind, so it takes the same undo as a non-zero exit.
    let failure = match run_command_with_timeout(&mut merge_cmd, Duration::from_secs(60)) {
        Ok(output) if output.status.success() => None,
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            Some(if stderr.is_empty() {
                String::from_utf8_lossy(&output.stdout).trim().to_owned()
            } else {
                stderr
            })
        }
        Err(error) => Some(error.to_string()),
    };
    if let Some(reason) = failure {
        anyhow::bail!(undo_failed_landing(project, mainline, &before, &reason));
    }

    let mut cleaned_up_worktree = false;
    let mut deleted_branch = false;
    if auto_cleanup {
        let mut rm_cmd = git_command(project);
        rm_cmd.args(["worktree", "remove", "--"]).arg(worktree);
        if let Ok(rm_out) = run_command_with_timeout(&mut rm_cmd, Duration::from_secs(30)) {
            if rm_out.status.success() {
                cleaned_up_worktree = true;
                let mut br_cmd = git_command(project);
                br_cmd.args(["branch", "-d", "--", branch]);
                if let Ok(br_out) = run_command_with_timeout(&mut br_cmd, Duration::from_secs(30)) {
                    deleted_branch = br_out.status.success();
                }
            }
        }
    }

    Ok(LandResult {
        mainline_branch: mainline.to_owned(),
        worktree_branch: branch.to_owned(),
        commits_merged,
        cleaned_up_worktree,
        deleted_branch,
    })
}

/// Whether the checkout at `path` is in the middle of a merge.
fn merge_head_exists(path: &Path) -> Result<bool> {
    // `--verify -q` exits 1 with no output when the ref is absent.
    let (output, _) = git_output_allowing_limited(
        path,
        &["rev-parse", "-q", "--verify", "MERGE_HEAD"],
        &[1],
        4096,
    )?;
    Ok(!output.trim().is_empty())
}

/// How many conflicting paths a landing notice names before it counts the rest.
const LANDING_CONFLICTS_SHOWN: usize = 10;

/// Put the main checkout back after a landing's merge stopped, and return the
/// sentence that says what happened — claiming only what was verified.
///
/// `merge --abort` runs only when `MERGE_HEAD` is present. `git_land_worktree`
/// refuses a merge already in progress, so any `MERGE_HEAD` here is this
/// landing's; the condition is defence in depth, not something a test can see.
/// Whether or not an abort ran, the checkout counts as unchanged only when
/// `HEAD` is the commit recorded before the merge, `MERGE_HEAD` is gone, and the
/// status is clean — which it was on entry, because `git_land_worktree` refuses
/// a dirty checkout. A merge killed after it began writing the tree but before
/// it wrote `MERGE_HEAD` leaves the first two true and only the third false.
fn undo_failed_landing(project: &Path, mainline: &str, before: &str, reason: &str) -> String {
    // An unreadable probe is treated as "started": an abort with nothing to
    // abort fails harmlessly, and the verification below still decides.
    let started = merge_head_exists(project).unwrap_or(true);
    let mut conflicts = Vec::new();
    let mut abort_failure = None;
    if started {
        if let Ok((output, _)) = git_output_allowing_limited(
            project,
            &["diff", "--name-only", "--diff-filter=U", "-z"],
            &[],
            64 * 1024,
        ) {
            conflicts = output
                .split('\0')
                .filter(|path| !path.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>();
        }
        let mut abort = git_command(project);
        abort.args(["merge", "--abort"]);
        match run_command_with_timeout(&mut abort, Duration::from_secs(30)) {
            Ok(output) if output.status.success() => {}
            Ok(output) => {
                abort_failure = Some(String::from_utf8_lossy(&output.stderr).trim().to_owned());
            }
            Err(error) => abort_failure = Some(error.to_string()),
        }
    }

    let head_unchanged =
        git_output(project, &["rev-parse", "HEAD"]).is_ok_and(|head| head.trim() == before);
    let merge_gone = merge_head_exists(project).is_ok_and(|exists| !exists);
    // A stale `index.lock` makes `status` fail, and that is not clean either.
    let tree_clean = git_output(project, &["status", "--porcelain"])
        .is_ok_and(|status| status.trim().is_empty());
    if !(head_unchanged && merge_gone && tree_clean) {
        return tf!(
            "マージを取り消せませんでした。メインの worktree にマージ途中の状態が残っています: {err}",
            err = abort_failure
                .filter(|text| !text.is_empty())
                .unwrap_or_else(|| reason.to_owned())
        );
    }
    if !started {
        return tf!(
            "マージを開始できませんでした。{mainline} は変更されていません: {err}",
            mainline = mainline,
            err = reason
        );
    }
    if conflicts.is_empty() {
        return tf!(
            "マージを完了できなかったため取り込みを取り消し、{mainline} を元の状態に戻しました: {err}",
            mainline = mainline,
            err = reason
        );
    }
    let mut files = conflicts
        .iter()
        .take(LANDING_CONFLICTS_SHOWN)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("、");
    if conflicts.len() > LANDING_CONFLICTS_SHOWN {
        files.push(' ');
        files.push_str(&tf!(
            "ほか {p0} 件",
            p0 = conflicts.len() - LANDING_CONFLICTS_SHOWN
        ));
    }
    tf!(
        "競合が発生したため取り込みを取り消し、{mainline} を元の状態に戻しました。競合したファイル: {files}",
        mainline = mainline,
        files = files
    )
}

/// Create a GitHub pull request using gh CLI.
pub(crate) fn git_create_pull_request(
    path: &Path,
    title: &str,
    body: &str,
    draft: bool,
) -> Result<String> {
    let mut args = vec!["pr", "create", "--title", title, "--body", body];
    if draft {
        args.push("--draft");
    }
    let mut cmd = Command::new("gh");
    forget_inherited_repository(&mut cmd);
    cmd.current_dir(path).args(&args);
    let output =
        run_command_with_timeout(&mut cmd, Duration::from_secs(60)).map_err(|e| anyhow!("{e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        anyhow::bail!("{err}");
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Create a snapshot checkpoint of the worktree state at the current turn.
/// Uses an isolated temporary index file to capture all working tree edits
/// without modifying the user's active .git/index staging area.
///
/// The number is taken from the refs themselves: nothing in memory survives a
/// relaunch, and a reused number would move an earlier rollback point.
pub(crate) fn git_create_checkpoint(
    worktree: &Path,
    session_id: Uuid,
    summary: &str,
) -> Result<Checkpoint> {
    let safe_summary: String = summary
        .chars()
        .filter(|c| !c.is_control() || *c == ' ')
        .take(200)
        .collect();

    let temp_dir = std::env::temp_dir().join(format!("operon_checkpoint_{}", Uuid::new_v4()));
    create_private_directory(&temp_dir)?;
    let temp_index_path = temp_dir.join("index");

    struct TempIndexGuard<'a>(&'a Path);
    impl<'a> Drop for TempIndexGuard<'a> {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.0);
        }
    }
    let _guard = TempIndexGuard(&temp_dir);

    let mut add_cmd = git_command(worktree);
    add_cmd.env("GIT_INDEX_FILE", &temp_index_path);
    add_cmd.args(["add", "-A", "--", "."]);
    let add_out = run_command_with_timeout(&mut add_cmd, Duration::from_secs(30))
        .map_err(|e| anyhow!("{e}"))?;
    if !add_out.status.success() {
        let err = String::from_utf8_lossy(&add_out.stderr).trim().to_owned();
        anyhow::bail!("{err}");
    }

    let mut write_cmd = git_command(worktree);
    write_cmd.env("GIT_INDEX_FILE", &temp_index_path);
    write_cmd.args(["write-tree"]);
    let write_out = run_command_with_timeout(&mut write_cmd, Duration::from_secs(30))
        .map_err(|e| anyhow!("{e}"))?;
    if !write_out.status.success() {
        let err = String::from_utf8_lossy(&write_out.stderr).trim().to_owned();
        anyhow::bail!("{err}");
    }
    let tree_sha = String::from_utf8_lossy(&write_out.stdout).trim().to_owned();

    let prefix = format!("{CHECKPOINTS_REF_PREFIX}{session_id}/");
    let mut attempts = 0;
    let (commit_sha, turn_index) = loop {
        let turn_index = git_output(
            worktree,
            &["for-each-ref", "--format=%(refname)", "--", &prefix],
        )?
        .lines()
        .filter_map(|name| name.strip_prefix(&prefix)?.parse::<usize>().ok())
        .max()
        .unwrap_or(0)
            + 1;
        let commit_msg = if safe_summary.is_empty() {
            format!("Checkpoint turn {turn_index}")
        } else {
            format!("Checkpoint turn {turn_index}: {safe_summary}")
        };
        let mut commit_cmd = git_command(worktree);
        commit_cmd.args(["commit-tree", &tree_sha, "-p", "HEAD", "-m", &commit_msg]);
        let commit_out = run_command_with_timeout(&mut commit_cmd, Duration::from_secs(30))
            .map_err(|e| anyhow!("{e}"))?;
        if !commit_out.status.success() {
            let err = String::from_utf8_lossy(&commit_out.stderr)
                .trim()
                .to_owned();
            anyhow::bail!("{err}");
        }
        let commit_sha = String::from_utf8_lossy(&commit_out.stdout)
            .trim()
            .to_owned();

        // The empty old value means "only if this ref does not exist yet", so
        // a capture running beside this one cannot be overwritten.
        let ref_name = format!("{prefix}{turn_index}");
        let mut ref_cmd = git_command(worktree);
        ref_cmd.args(["update-ref", "--", &ref_name, &commit_sha, ""]);
        let ref_out = run_command_with_timeout(&mut ref_cmd, Duration::from_secs(30))
            .map_err(|e| anyhow!("{e}"))?;
        if ref_out.status.success() {
            break (commit_sha, turn_index);
        }
        attempts += 1;
        if attempts >= 8 {
            let err = String::from_utf8_lossy(&ref_out.stderr).trim().to_owned();
            anyhow::bail!("{err}");
        }
    };

    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    Ok(Checkpoint {
        commit: commit_sha,
        turn_index,
        timestamp,
        summary: safe_summary,
    })
}

/// List all checkpoints recorded for a session.
pub(crate) fn git_list_checkpoints(worktree: &Path, session_id: Uuid) -> Result<Vec<Checkpoint>> {
    let prefix = format!("{CHECKPOINTS_REF_PREFIX}{session_id}/");
    let output = git_output(
        worktree,
        &[
            "for-each-ref",
            "--format=%(objectname) %(refname) %(contents:subject)",
            "--",
            &prefix,
        ],
    )?;
    let mut checkpoints = Vec::new();
    for line in output.lines() {
        let parts: Vec<&str> = line.splitn(3, ' ').collect();
        if parts.len() >= 2 {
            let commit = parts[0].to_owned();
            let refname = parts[1];
            let summary = parts.get(2).copied().unwrap_or("").to_owned();
            let turn_index = refname
                .strip_prefix(&prefix)
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            checkpoints.push(Checkpoint {
                commit,
                turn_index,
                timestamp: 0,
                summary,
            });
        }
    }
    checkpoints.sort_by_key(|c| c.turn_index);
    Ok(checkpoints)
}

/// Restore files in the worktree to match the state at a checkpoint.
pub(crate) fn git_restore_checkpoint(worktree: &Path, commit_sha: &str) -> Result<()> {
    if !is_commit_id(commit_sha) {
        anyhow::bail!(tr("無効なコミット SHA です"));
    }
    let mut cmd = git_command(worktree);
    cmd.args(["checkout", commit_sha, "--", "."]);
    let output =
        run_command_with_timeout(&mut cmd, Duration::from_secs(30)).map_err(|e| anyhow!("{e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        anyhow::bail!("{err}");
    }
    Ok(())
}

/// Diff changes between a checkpoint and the current working tree.
/// Output is bounded to 1 MB to prevent memory exhaustion.
pub(crate) fn git_diff_checkpoint(worktree: &Path, commit_sha: &str) -> Result<String> {
    if !is_commit_id(commit_sha) {
        anyhow::bail!(tr("無効なコミット SHA です"));
    }
    let (diff_text, truncated) =
        git_output_allowing_limited(worktree, &["diff", commit_sha, "--"], &[0, 1], 1024 * 1024)?;
    if truncated {
        Ok(format!(
            "{diff_text}\n\n{}",
            tr("[差分が 1 MB を超えたため切り詰められました]")
        ))
    } else {
        Ok(diff_text)
    }
}

/// Query open GitHub issues for a repository using gh CLI.
pub(crate) fn list_github_issues(path: &Path) -> Result<Vec<GitHubIssue>> {
    let mut cmd = Command::new("gh");
    forget_inherited_repository(&mut cmd);
    cmd.current_dir(path).args([
        "issue",
        "list",
        "--state",
        "open",
        "--limit",
        "30",
        "--json",
        "number,title,body,labels",
    ]);
    let output =
        run_command_with_timeout(&mut cmd, Duration::from_secs(30)).map_err(|e| anyhow!("{e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        anyhow::bail!("{err}");
    }
    let json_text = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(&json_text).map_err(|e| anyhow!("{e}"))
}

/// Return built-in and project-specific prompt templates.
pub(crate) fn list_prompt_templates(project_path: Option<&Path>) -> Vec<PromptTemplate> {
    let mut templates = vec![
        PromptTemplate {
            id: "review-diff".into(),
            title: tr("この差分をレビューして").into(),
            content: tr("これまでの変更差分（diff）を確認し、バグや品質上の問題がないかコードレビューしてください。").into(),
            is_custom: false,
        },
        PromptTemplate {
            id: "fix-ci".into(),
            title: tr("CI エラーを解決して").into(),
            content: tr("失敗している CI チェックやテストのエラーログを調査し、根本原因を特定して修正してください。").into(),
            is_custom: false,
        },
        PromptTemplate {
            id: "resolve-conflicts".into(),
            title: tr("マージコンフリクトを解消して").into(),
            content: tr("メインラインブランチとの競合（コンフリクト）を特定し、意図を壊さないよう安全に解決してください。").into(),
            is_custom: false,
        },
        PromptTemplate {
            id: "write-tests".into(),
            title: tr("テストを追加して").into(),
            content: tr("最近追加・変更された機能の境界条件や異常系をカバーする単体テストを作成してください。").into(),
            is_custom: false,
        },
        PromptTemplate {
            id: "design-interview".into(),
            title: tr("設計を先に詰める").into(),
            content: tr("コードを書く前に、曖昧な仕様・設計上の判断・境界条件を 1〜2 問ずつ質問して合意してください。すべて揃ったら短い設計メモにまとめてから実装に進んでください。").into(),
            is_custom: false,
        },
        PromptTemplate {
            id: "root-cause-debug".into(),
            title: tr("原因から追跡する").into(),
            content: tr("推測でパッチを当てず、再現手順・仮説・ログやテストの証拠を順に確認して根本原因を特定してください。原因を裏づけてから最小限の修正と回帰テストを加えてください。").into(),
            is_custom: false,
        },
        PromptTemplate {
            id: "minimal-change".into(),
            title: tr("最小限の変更で実装する").into(),
            content: tr("前提や仮定を最初に明示し、依頼の範囲外のリファクタリングや過剰な抽象化は避けてください。検証可能な最小限の差分に留め、テストで動作を確認してください。").into(),
            is_custom: false,
        },
        PromptTemplate {
            id: "independent-verify".into(),
            title: tr("独立した視点で検証する").into(),
            content: tr("実装した本人とは別の視点で差分を確認し、要件の漏れ・回帰リスク・不要な変更・足りない境界テストを指摘してください。根拠となるファイルと行番号を添えて報告してください。").into(),
            is_custom: false,
        },
        PromptTemplate {
            id: "capture-learnings".into(),
            title: tr("学びをルール案にまとめる").into(),
            content: tr("この作業で分かった注意点・判断基準・繰り返し使える手順を整理し、AGENTS.md や .operon/prompts/ に加える変更案（diff）を提案してください。承認を得るまでファイルは書き換えないでください。").into(),
            is_custom: false,
        },
    ];

    if let Some(project) = project_path {
        let custom_dir = project.join(PROMPT_TEMPLATES_RELATIVE_DIR);
        if let Ok(entries) = std::fs::read_dir(&custom_dir) {
            const MAX_PROMPT_TEMPLATE_BYTES: u64 = 64 * 1024;
            let mut custom = Vec::new();
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|ext| ext == "md") {
                    let Some(file_name) = path.file_name() else {
                        continue;
                    };
                    let rel = Path::new(PROMPT_TEMPLATES_RELATIVE_DIR).join(file_name);
                    let Ok(resolved) = resolve_project_file(project, &rel) else {
                        continue;
                    };
                    let mut opts = std::fs::OpenOptions::new();
                    opts.read(true);
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::OpenOptionsExt;
                        opts.custom_flags(libc::O_NONBLOCK);
                    }
                    let Ok(file) = opts.open(&resolved) else {
                        continue;
                    };
                    if !file.metadata().is_ok_and(|m| m.is_file()) {
                        continue;
                    }
                    let mut content = String::new();
                    if file
                        .take(MAX_PROMPT_TEMPLATE_BYTES)
                        .read_to_string(&mut content)
                        .is_ok()
                    {
                        let file_stem = path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("custom");
                        custom.push((
                            file_stem.to_owned(),
                            PromptTemplate {
                                id: format!("custom-{file_stem}"),
                                title: file_stem.replace('-', " "),
                                content: content.trim().to_owned(),
                                is_custom: true,
                            },
                        ));
                    }
                }
            }
            custom.sort_by(|(a, _), (b, _)| a.cmp(b));
            templates.extend(custom.into_iter().map(|(_, template)| template));
        }
    }

    templates
}

/// Reconstruct a standalone unified diff patch for a single hunk at `hunk_line_index`.
pub(crate) fn extract_single_hunk_patch(file: &DiffFile, hunk_line_index: usize) -> Option<String> {
    if file.path.is_empty() {
        return None;
    }
    let hunk_header = file.lines.get(hunk_line_index)?;
    if hunk_header.kind != DiffLineKind::Hunk {
        return None;
    }
    let old_path = file.renamed_from.as_deref().unwrap_or(&file.path);
    let new_path = &file.path;
    let mut patch = String::new();
    match file.change {
        DiffFileChange::Added => {
            patch.push_str("--- /dev/null\n");
            patch.push_str(&format!("+++ b/{new_path}\n"));
        }
        DiffFileChange::Removed => {
            patch.push_str(&format!("--- a/{old_path}\n"));
            patch.push_str("+++ /dev/null\n");
        }
        DiffFileChange::Modified | DiffFileChange::Renamed => {
            patch.push_str(&format!("--- a/{new_path}\n"));
            patch.push_str(&format!("+++ b/{new_path}\n"));
        }
    }
    patch.push_str(&hunk_header.text);
    patch.push('\n');
    for line in &file.lines[hunk_line_index + 1..] {
        match line.kind {
            DiffLineKind::Hunk => break,
            DiffLineKind::Added => {
                patch.push('+');
                patch.push_str(&line.text);
                patch.push('\n');
            }
            DiffLineKind::Removed => {
                patch.push('-');
                patch.push_str(&line.text);
                patch.push('\n');
            }
            DiffLineKind::Context => {
                patch.push(' ');
                patch.push_str(&line.text);
                patch.push('\n');
            }
            DiffLineKind::Note => {
                if line.text.starts_with('\\') {
                    patch.push_str(&line.text);
                    patch.push('\n');
                }
            }
        }
    }
    Some(patch)
}

fn apply_git_hunk_patch(worktree: &Path, patch: &str, extra_args: &[&str]) -> Result<()> {
    let patch_path = std::env::temp_dir().join(format!("hunk-apply-{}.patch", Uuid::new_v4()));
    {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&patch_path)?;
        file.write_all(patch.as_bytes())?;
    }
    let mut cmd = git_command(worktree);
    cmd.args(["apply", "--unidiff-zero", "--whitespace=nowarn"]);
    cmd.args(extra_args);
    cmd.arg(&patch_path);
    let output_res = run_command_with_timeout(&mut cmd, Duration::from_secs(20));
    let _ = fs::remove_file(&patch_path);
    let output = output_res?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        anyhow::bail!("{err}");
    }
    Ok(())
}

/// Stage a single hunk into the git index (`git apply --cached --unidiff-zero`).
pub(crate) fn git_stage_hunk(
    worktree: &Path,
    file: &DiffFile,
    hunk_line_index: usize,
) -> Result<()> {
    let patch = extract_single_hunk_patch(file, hunk_line_index)
        .ok_or_else(|| anyhow!(tr("対象ハンクが見つかりません")))?;
    if apply_git_hunk_patch(worktree, &patch, &["--cached"]).is_ok() {
        return Ok(());
    }
    if apply_git_hunk_patch(worktree, &patch, &["--cached", "--reverse", "--check"]).is_ok() {
        return Ok(());
    }
    if file.change == DiffFileChange::Added {
        let existing_patch =
            patch.replacen("--- /dev/null\n", &format!("--- a/{}\n", file.path), 1);
        if apply_git_hunk_patch(worktree, &existing_patch, &["--cached"]).is_ok() {
            return Ok(());
        }
        if apply_git_hunk_patch(
            worktree,
            &existing_patch,
            &["--cached", "--reverse", "--check"],
        )
        .is_ok()
        {
            return Ok(());
        }
    }
    apply_git_hunk_patch(worktree, &patch, &["--cached"])
}

/// Discard a single hunk from the working tree (`git apply --reverse --unidiff-zero`).
pub(crate) fn git_discard_hunk(
    worktree: &Path,
    file: &DiffFile,
    hunk_line_index: usize,
) -> Result<()> {
    let patch = extract_single_hunk_patch(file, hunk_line_index)
        .ok_or_else(|| anyhow!(tr("対象ハンクが見つかりません")))?;
    if apply_git_hunk_patch(worktree, &patch, &["--reverse", "--index"]).is_ok() {
        return Ok(());
    }
    if apply_git_hunk_patch(worktree, &patch, &["--reverse"]).is_ok() {
        return Ok(());
    }
    apply_git_hunk_patch(worktree, &patch, &["--reverse", "--cached"])
}

/// One line of a file as `git blame` attributes it (change 307).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BlameLine {
    pub(crate) commit: String,
    pub(crate) short: String,
    pub(crate) author: String,
    /// Author time, seconds since the epoch.
    pub(crate) time: i64,
    /// The author's wall clock at that time, `YYYY-MM-DD HH:MM`.
    pub(crate) date: String,
    pub(crate) summary: String,
    pub(crate) text: String,
    /// Not committed yet: git reports these against the all-zero commit.
    pub(crate) uncommitted: bool,
    /// The first line of a run of lines from one commit. Only that line shows
    /// the gutter text, as an IDE's annotate does, so a run reads as one block.
    pub(crate) starts_run: bool,
}

/// What reading a file's blame came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BlameOutcome {
    /// The lines, shared with the frame that draws them, and the widest one's
    /// length in characters — measured here so the view does not walk every
    /// line on every frame.
    Lines {
        lines: Arc<Vec<BlameLine>>,
        widest: usize,
    },
    /// The repository has never committed this path.
    Untracked,
    /// The output passed `GIT_BLAME_MAX_BYTES`.
    TooLarge,
}

/// One commit in a file's history, as the revision picker lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileRevision {
    pub(crate) commit: String,
    pub(crate) short: String,
    pub(crate) author: String,
    /// The author's wall clock, `YYYY-MM-DD HH:MM`, as git formats it.
    pub(crate) date: String,
    pub(crate) summary: String,
}

/// What a file's diff compares (change 307).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) enum DiffBase {
    /// The last commit against the working copy: the diff the editor has
    /// always shown, and the only one hunk actions and notes apply to.
    #[default]
    Head,
    /// A past revision against the working copy.
    Revision(String),
    /// What one commit changed: its first parent against it.
    Commit(String),
}

impl DiffBase {
    pub(crate) fn is_head(&self) -> bool {
        matches!(self, DiffBase::Head)
    }
}

/// The seven-character form git shows for a commit.
pub(crate) fn short_commit(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

/// Parse `git blame --porcelain`. Each line opens with `<sha> <orig> <final>
/// [<count>]`; the commit's metadata follows only the first time that commit
/// appears, so it is remembered and carried to the commit's later lines. The
/// line itself is the one starting with a tab.
pub(crate) fn parse_blame_porcelain(output: &str) -> Vec<BlameLine> {
    #[derive(Default, Clone)]
    struct Meta {
        author: String,
        time: i64,
        offset_minutes: i64,
        summary: String,
    }
    let mut metas: HashMap<String, Meta> = HashMap::new();
    let mut lines: Vec<BlameLine> = Vec::new();
    let mut current: Option<String> = None;
    for raw in output.lines() {
        if let Some(text) = raw.strip_prefix('\t') {
            let Some(commit) = current.take() else {
                continue;
            };
            let meta = metas.get(&commit).cloned().unwrap_or_default();
            let starts_run = lines.last().is_none_or(|last| last.commit != commit);
            lines.push(BlameLine {
                short: short_commit(&commit).to_string(),
                uncommitted: commit.bytes().all(|byte| byte == b'0'),
                commit,
                author: meta.author,
                time: meta.time,
                date: civil_date_time(meta.time, meta.offset_minutes),
                summary: meta.summary,
                text: text.to_string(),
                starts_run,
            });
            continue;
        }
        let mut words = raw.split(' ');
        let first = words.next().unwrap_or_default();
        if current.is_none() && is_commit_id(first) && words.next().is_some() {
            metas.entry(first.to_string()).or_default();
            current = Some(first.to_string());
            continue;
        }
        let Some(commit) = current.as_ref() else {
            continue;
        };
        let (key, value) = raw.split_once(' ').unwrap_or((raw, ""));
        let meta = metas.entry(commit.clone()).or_default();
        match key {
            "author" => meta.author = value.to_string(),
            "author-time" => meta.time = value.parse().unwrap_or(0),
            "author-tz" => meta.offset_minutes = parse_utc_offset(value),
            "summary" => meta.summary = value.to_string(),
            _ => {}
        }
    }
    lines
}

/// `+0900` / `-0530` as minutes east of UTC; anything else is UTC.
fn parse_utc_offset(value: &str) -> i64 {
    let (sign, digits) = match value.split_at_checked(1) {
        Some(("+", digits)) => (1, digits),
        Some(("-", digits)) => (-1, digits),
        _ => return 0,
    };
    if digits.len() != 4 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return 0;
    }
    let hours: i64 = digits[..2].parse().unwrap_or(0);
    let minutes: i64 = digits[2..].parse().unwrap_or(0);
    sign * (hours * 60 + minutes)
}

/// `YYYY-MM-DD HH:MM` for a moment at a fixed offset. The crate has no date
/// library (a dependency is a paused surface) and blame hands over the
/// author's offset, so the civil date is computed here: Howard Hinnant's
/// days-to-civil, exact for the proleptic Gregorian calendar.
pub(crate) fn civil_date_time(epoch: i64, offset_minutes: i64) -> String {
    let local = epoch + offset_minutes * 60;
    let days = local.div_euclid(86_400);
    let seconds = local.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        seconds / 3_600,
        seconds % 3_600 / 60
    )
}

/// Parse `git log --format=%H%x1f%h%x1f%an%x1f%ad%x1f%s`, keeping at most
/// `FILE_HISTORY_MAX_ENTRIES`. A line without five fields — the cut-off last
/// line of a truncated read among them — is dropped.
pub(crate) fn parse_file_log(output: &str) -> Vec<FileRevision> {
    output
        .lines()
        .filter_map(|line| {
            // Five fields at most: a subject is the rest of the line, unit
            // separators and all.
            let mut fields = line.splitn(5, '\u{1f}');
            let commit = fields.next()?;
            let short = fields.next()?;
            let author = fields.next()?;
            let date = fields.next()?;
            let summary = fields.next()?;
            is_commit_id(commit).then(|| FileRevision {
                commit: commit.to_string(),
                short: short.to_string(),
                author: author.to_string(),
                date: date.to_string(),
                summary: summary.to_string(),
            })
        })
        .take(FILE_HISTORY_MAX_ENTRIES)
        .collect()
}

/// The git arguments of a comparison against a revision. HEAD ↔ local is not
/// built here: it is `git_working_tree_diff`, which also covers untracked
/// files. A revision must be a full commit id, so nothing a person or a parser
/// handed over can reach git as an option.
pub(crate) fn revision_diff_arguments(base: &DiffBase, file: &str) -> Result<Vec<String>> {
    let (mut arguments, commit): (Vec<&str>, &str) = match base {
        DiffBase::Head => anyhow::bail!("HEAD is the working-tree diff"),
        DiffBase::Revision(commit) => (vec!["diff", "--no-ext-diff", "--unified=3"], commit),
        DiffBase::Commit(commit) => (
            vec![
                "show",
                "--no-ext-diff",
                "--unified=3",
                "--format=",
                "--diff-merges=first-parent",
            ],
            commit,
        ),
    };
    if !is_commit_id(commit) {
        anyhow::bail!(tr("無効なコミット SHA です"));
    }
    arguments.extend([commit, "--", file]);
    Ok(arguments.into_iter().map(str::to_string).collect())
}

/// The diff of one file against a revision, with today's truncation notice.
pub(crate) fn git_revision_diff(path: &Path, file: &str, base: &DiffBase) -> Result<String> {
    let arguments = revision_diff_arguments(base, file)?;
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let (mut diff, truncated) =
        git_output_allowing_limited(path, &arguments, &[], GIT_DIFF_MAX_BYTES)?;
    if truncated {
        diff.push_str(&tf!(
            "\n\n… 差分を {p0} KiB で切り詰めました",
            p0 = GIT_DIFF_MAX_BYTES / 1024
        ));
    }
    Ok(diff)
}

/// What a pull request from the branch checked out in `path` would carry: its
/// commits since it left the mainline. Uncommitted work is not in it.
pub(crate) fn git_branch_diff(path: &Path) -> Result<String> {
    let Some(base) = detect_worktree_base(path) else {
        anyhow::bail!(tr(
            "プロジェクトのメインラインブランチを検出できませんでした。"
        ));
    };
    let range = format!("{}...HEAD", base.qualified);
    let arguments = ["diff", "--no-ext-diff", "--unified=3", &range, "--"];
    let (mut diff, truncated) =
        git_output_allowing_limited(path, &arguments, &[], GIT_DIFF_MAX_BYTES)?;
    if truncated {
        diff.push_str(&tf!(
            "\n\n… 差分を {p0} KiB で切り詰めました",
            p0 = GIT_DIFF_MAX_BYTES / 1024
        ));
    }
    Ok(diff)
}

/// The commits that touched a file, newest first, following renames.
pub(crate) fn git_file_history(path: &Path, file: &str) -> Result<Vec<FileRevision>> {
    let count = FILE_HISTORY_MAX_ENTRIES.to_string();
    let (output, _truncated) = git_output_allowing_limited(
        path,
        &[
            "log",
            "--follow",
            "--date=format:%Y-%m-%d %H:%M",
            "--format=%H%x1f%h%x1f%an%x1f%ad%x1f%s",
            "-n",
            &count,
            "--",
            file,
        ],
        &[],
        GIT_FILE_HISTORY_MAX_BYTES,
    )?;
    Ok(parse_file_log(&output))
}

/// Blame the working copy of a file.
pub(crate) fn git_blame(path: &Path, file: &str) -> Result<BlameOutcome> {
    git_blame_limited(path, file, GIT_BLAME_MAX_BYTES)
}

pub(crate) fn git_blame_limited(path: &Path, file: &str, max_bytes: usize) -> Result<BlameOutcome> {
    match git_output_allowing_limited(path, &["blame", "--porcelain", "--", file], &[], max_bytes) {
        Ok((_, true)) => Ok(BlameOutcome::TooLarge),
        Ok((output, false)) => {
            let lines = parse_blame_porcelain(&output);
            let widest = lines
                .iter()
                .map(|line| line.text.chars().count())
                .max()
                .unwrap_or(0);
            Ok(BlameOutcome::Lines {
                lines: Arc::new(lines),
                widest,
            })
        }
        // git's own words, kept as emitted: a path HEAD does not have, or a
        // repository with no commit at all.
        Err(error)
            if error.to_string().contains("no such path")
                || error.to_string().contains("no such ref") =>
        {
            Ok(BlameOutcome::Untracked)
        }
        Err(error) => Err(error),
    }
}
