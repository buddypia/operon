use crate::remote::agent_view::redact_remote_secrets;
use crate::*;

#[cfg(test)]
pub(crate) fn import_full_cli_history(
    project: &Project,
    source: &CliSession,
    target: &str,
    archive_root: &Path,
    import_id: Uuid,
) -> UiResult<ImportedNativeSession> {
    import_full_cli_history_with_note(
        project,
        source,
        target,
        "",
        &HandoffLaunchSettings::default(),
        archive_root,
        import_id,
    )
}

/// Sweep, reuse lookup, and the rewrite of a reused archive run one at a time,
/// so a sweep cannot delete an archive between a handoff choosing it and the
/// handoff marking it used (change 180). The guarded value is `()`: a panic
/// while it was held leaves nothing half-written behind the lock, so a poisoned
/// lock is taken as it stands.
static HANDOFF_ARCHIVES: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock_handoff_archives() -> std::sync::MutexGuard<'static, ()> {
    HANDOFF_ARCHIVES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) fn import_full_cli_history_with_note(
    project: &Project,
    source: &CliSession,
    target: &str,
    note: &str,
    launch: &HandoffLaunchSettings,
    archive_root: &Path,
    import_id: Uuid,
) -> UiResult<ImportedNativeSession> {
    let destination = full_history_restore_destination(target)?;
    // Built before anything is copied: a refused option costs no archive.
    let destination_command = build_agent_launch_command(
        destination.agent(),
        "",
        launch.model.trim(),
        "",
        launch.effort.trim(),
        &[],
        "",
    )?;
    let source_transcript = full_history_restore_transcript(source)?;
    let _archives = lock_handoff_archives();
    let now = now();
    sweep_expired_handoff_archives_locked(archive_root, now);
    // Taken before the copy. A turn appended while the copy runs leaves this
    // fingerprint behind the source, so the next handoff snapshots again
    // rather than reusing a copy that may hold less than the source does.
    let fingerprint = match source.provider {
        CliProvider::OpenCode => {
            read_opencode_session_stamp_in(&source_transcript, &source.native_id).map(
                |(updated_secs, message_bytes)| TranscriptFingerprint {
                    bytes: message_bytes,
                    modified_ns: updated_secs,
                },
            )
        }
        _ => transcript_fingerprint(&source_transcript),
    };
    let reused = fingerprint
        .and_then(|fingerprint| {
            reusable_handoff_archive(archive_root, source, &source_transcript, fingerprint, now)
        })
        .and_then(|archive| {
            // A manifest whose snapshot is gone or holds nothing to carry is not
            // an archive worth failing a handoff over: take a fresh one.
            read_transcript_conversation(&archive.snapshot, source.provider)
                .ok()
                .filter(|(turns, _)| !turns.is_empty())
                .map(|conversation| (archive, conversation))
        });
    let (archive_path, note, created_at, reused_bundle_created_at, (turns, classification)) =
        match reused {
            Some((archive, conversation)) => {
                let note = if note.trim().is_empty() {
                    archive.note
                } else {
                    note.to_owned()
                };
                (
                    archive.snapshot,
                    note,
                    archive.created_at,
                    Some(archive.created_at),
                    conversation,
                )
            }
            None if source.provider == CliProvider::OpenCode => {
                let conversation =
                    read_opencode_conversation_in(&source_transcript, &source.native_id)?;
                if conversation.0.is_empty() {
                    return Err(tr("選択した元履歴には、復元できる記録がありません。").into());
                }
                let archive_path =
                    materialize_opencode_transcript(&conversation.0, archive_root, import_id)
                        .map_err(|error| format!("{error:#}"))?;
                (archive_path, note.to_owned(), now, None, conversation)
            }
            None => {
                let archive_path =
                    snapshot_native_transcript(&source_transcript, archive_root, import_id)
                        .map_err(|error| format!("{error:#}"))?;
                let conversation = read_transcript_conversation(&archive_path, source.provider)?;
                (archive_path, note.to_owned(), now, None, conversation)
            }
        };
    if turns.is_empty() {
        return Err(tr("選択した元履歴には、復元できる記録がありません。").into());
    }
    let archive_directory = archive_path.parent().ok_or_else(|| {
        tr("共有セッションのスナップショットに親フォルダがありません。").to_owned()
    })?;
    let (handoff_bundle, included_turns) =
        build_compact_handoff_bundle(source, destination, &turns, &archive_path, &note);
    let bundle_path = archive_directory.join(HANDOFF_BUNDLE_FILE_NAME);
    write_file_atomically(&bundle_path, handoff_bundle.as_bytes())
        .map_err(|error| error.to_string())?
        .accept_best_effort_dir_sync();
    let manifest = serde_json::json!({
        "schema_version": HANDOFF_MANIFEST_SCHEMA_VERSION,
        "source_provider": source.provider.label(),
        "source_session_id": source.native_id,
        "source_path": source_transcript,
        "source_fingerprint": fingerprint.map(|fingerprint| serde_json::json!({
            "bytes": fingerprint.bytes,
            "modified_ns": fingerprint.modified_ns,
        })),
        "project": project.path,
        "created_at": created_at,
        "last_used_at": now,
        "destination_provider": destination.label(),
        "restore": HANDOFF_ARCHIVE_RESTORE_KIND,
        "handoff_bundle_path": bundle_path,
        "note": note,
        "included_turns": included_turns,
        "classification": {
            "records": classification.records,
            "restored": classification.restored,
            "operational": classification.operational,
            "unclassified": classification.unclassified,
            "empty": classification.empty,
            "reasoning_fragments": classification.reasoning_fragments,
            "unclassified_kinds": classification
                .unclassified_kinds
                .iter()
                .map(|kind| serde_json::json!({
                    "kind": kind.name,
                    "count": kind.met(),
                    "carried": kind.carried,
                    "dropped": kind.dropped,
                }))
                .collect::<Vec<_>>(),
        },
    });
    let manifest_path = archive_directory.join(HANDOFF_MANIFEST_FILE_NAME);
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?;
    write_file_atomically(&manifest_path, &manifest_bytes)
        .map_err(|error| error.to_string())?
        .accept_best_effort_dir_sync();

    let (agent_command, native_session_id) =
        command_with_managed_native_session_id(destination.agent(), destination_command, import_id);
    Ok(ImportedNativeSession {
        managed_session_id: import_id,
        provider: destination,
        native_session_id,
        native_session_path: bundle_path,
        archive_path,
        handoff_bundle,
        imported_records: included_turns,
        classification,
        agent_command,
        reused_bundle_created_at,
    })
}

/// What a source transcript looked like when it was snapshotted. Every CLI
/// here appends to its transcript, so a conversation that moved on changes
/// both its length and its modification time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TranscriptFingerprint {
    pub(crate) bytes: u64,
    pub(crate) modified_ns: u64,
}

pub(crate) fn transcript_fingerprint(path: &Path) -> Option<TranscriptFingerprint> {
    let metadata = fs::metadata(path).ok()?;
    let modified = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(TranscriptFingerprint {
        bytes: metadata.len(),
        modified_ns: u64::try_from(modified.as_nanos()).ok()?,
    })
}

/// An earlier handoff's archive that the same, unchanged conversation can be
/// handed off from again.
struct ReusableHandoffArchive {
    snapshot: PathBuf,
    note: String,
    created_at: u64,
}

/// The archive directories one pass may look at: UUID-named entries directly
/// under the root that are directories themselves. A symlink is not one, so
/// nothing a link points at is ever read as an archive or deleted as one.
fn handoff_archive_directories(archive_root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(archive_root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .take(HANDOFF_ARCHIVE_SCAN_MAX_ENTRIES)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| Uuid::parse_str(name).is_ok())
        })
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

/// A manifest larger than `HANDOFF_MANIFEST_MAX_BYTES`, or one that does not
/// parse, is no manifest: its archive is neither reused nor deleted.
fn read_handoff_manifest(directory: &Path) -> Option<serde_json::Value> {
    let file = fs::File::open(directory.join(HANDOFF_MANIFEST_FILE_NAME)).ok()?;
    let mut bytes = Vec::new();
    file.take(HANDOFF_MANIFEST_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > HANDOFF_MANIFEST_MAX_BYTES {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

/// When a handoff last used this archive. A version-5 manifest has no
/// `last_used_at`, so its creation stands in.
fn handoff_archive_last_used(manifest: &serde_json::Value) -> Option<u64> {
    manifest["last_used_at"]
        .as_u64()
        .or_else(|| manifest["created_at"].as_u64())
}

fn handoff_archive_expired(manifest: &serde_json::Value, now: u64) -> bool {
    handoff_archive_last_used(manifest)
        .is_some_and(|used| used.saturating_add(HANDOFF_ARCHIVE_TTL_SECONDS) <= now)
}

fn reusable_handoff_archive(
    archive_root: &Path,
    source: &CliSession,
    transcript: &Path,
    fingerprint: TranscriptFingerprint,
    now: u64,
) -> Option<ReusableHandoffArchive> {
    let transcript = transcript.to_str()?;
    handoff_archive_directories(archive_root)
        .into_iter()
        .filter_map(|directory| {
            let manifest = read_handoff_manifest(&directory)?;
            let recorded = &manifest["source_fingerprint"];
            let matches = manifest["schema_version"]
                .as_u64()
                .is_some_and(|version| version >= HANDOFF_MANIFEST_SCHEMA_VERSION)
                && manifest["restore"] == HANDOFF_ARCHIVE_RESTORE_KIND
                && manifest["source_provider"] == source.provider.label()
                && manifest["source_session_id"] == source.native_id.as_str()
                && manifest["source_path"] == transcript
                && recorded["bytes"].as_u64() == Some(fingerprint.bytes)
                && recorded["modified_ns"].as_u64() == Some(fingerprint.modified_ns)
                && !handoff_archive_expired(&manifest, now);
            if !matches {
                return None;
            }
            let snapshot = directory.join(SHARED_SESSION_SNAPSHOT_FILE_NAME);
            if !fs::symlink_metadata(&snapshot).is_ok_and(|metadata| metadata.is_file()) {
                return None;
            }
            Some((
                handoff_archive_last_used(&manifest).unwrap_or_default(),
                ReusableHandoffArchive {
                    snapshot,
                    note: manifest["note"].as_str().unwrap_or_default().to_owned(),
                    created_at: manifest["created_at"].as_u64().unwrap_or(now),
                },
            ))
        })
        .max_by_key(|(last_used, _)| *last_used)
        .map(|(_, archive)| archive)
}

/// Deletes every handoff archive a handoff has not used for
/// `HANDOFF_ARCHIVE_TTL_SECONDS`, and nothing else: an archive the earlier
/// full-history restore wrote names another restore kind, and may be the only
/// copy of a conversation its source CLI has since cleaned up. Returns how many
/// were removed. One that cannot be removed now is left for the next sweep;
/// expiry never fails the handoff it runs inside.
pub(crate) fn sweep_expired_handoff_archives(archive_root: &Path, now: u64) -> usize {
    let _archives = lock_handoff_archives();
    sweep_expired_handoff_archives_locked(archive_root, now)
}

fn sweep_expired_handoff_archives_locked(archive_root: &Path, now: u64) -> usize {
    handoff_archive_directories(archive_root)
        .into_iter()
        .filter(|directory| {
            read_handoff_manifest(directory).is_some_and(|manifest| {
                manifest["restore"] == HANDOFF_ARCHIVE_RESTORE_KIND
                    && handoff_archive_expired(&manifest, now)
            })
        })
        .filter(|directory| fs::remove_dir_all(directory).is_ok())
        .count()
}

pub(crate) fn compact_handoff_turn_text(role: &str, text: &str) -> Option<String> {
    let base = if role == "user" {
        original_task_from_session_goal(text)
    } else {
        text.trim().to_owned()
    };
    let chunks = handoff_blocks(&base)
        .into_iter()
        .filter(|(kind, chunk)| *kind == HandoffBlock::Said && !chunk.trim_start().is_empty())
        .map(|(_, chunk)| chunk)
        .collect::<Vec<_>>();
    let joined = chunks.join("\n\n");
    nonempty_transcript_text(&joined)
        .map(|cleaned| shorten_for_handoff(cleaned.trim(), HANDOFF_BUNDLE_TURN_MAX_CHARS))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HandoffBlock {
    Said,
    ToolCall,
    ToolResult,
    Reasoning,
}

const TOOL_CALL_LABEL_PREFIX: &str = "[Tool call:";
const TOOL_RESULT_LABEL: &str = "[Tool result]";

/// A turn's text as the readers in this file wrote it: blocks joined by a
/// blank line, each tool or reasoning block opening with its label. A chunk
/// with no label continues the block before it when that is a tool or
/// reasoning block — the output's own blank lines — and is said text
/// otherwise. Judging each chunk alone carried everything after a tool
/// result's first blank line as the assistant's words (change 193).
fn handoff_blocks(text: &str) -> Vec<(HandoffBlock, String)> {
    let mut blocks: Vec<(HandoffBlock, String)> = Vec::new();
    for chunk in text.split("\n\n") {
        let trimmed = chunk.trim_start();
        let opens = if trimmed.starts_with(TOOL_CALL_LABEL_PREFIX) {
            Some(HandoffBlock::ToolCall)
        } else if trimmed.starts_with(TOOL_RESULT_LABEL) {
            Some(HandoffBlock::ToolResult)
        } else if trimmed.starts_with(RESTORED_REASONING_LABEL) {
            Some(HandoffBlock::Reasoning)
        } else {
            None
        };
        match (opens, blocks.last_mut()) {
            (Some(kind), _) => blocks.push((kind, chunk.to_owned())),
            (None, Some((kind, block))) if *kind != HandoffBlock::Said => {
                block.push_str("\n\n");
                block.push_str(chunk);
            }
            (None, _) => blocks.push((HandoffBlock::Said, chunk.to_owned())),
        }
    }
    blocks
}

/// The last `HANDOFF_TOOL_RESULTS_MAX` non-empty tool results across the
/// turns, oldest first, each shortened. Read from the end, so a long
/// conversation is split into blocks only as far back as the results go.
fn handoff_tool_results(turns: &[(&'static str, String)]) -> Vec<String> {
    let mut results = Vec::new();
    'turns: for (_, text) in turns.iter().rev() {
        for (kind, block) in handoff_blocks(text).into_iter().rev() {
            if kind != HandoffBlock::ToolResult {
                continue;
            }
            let body = block.trim_start();
            let body = body.strip_prefix(TOOL_RESULT_LABEL).unwrap_or(body).trim();
            if body.is_empty() {
                continue;
            }
            results.push(shorten_tool_result(body));
            if results.len() == HANDOFF_TOOL_RESULTS_MAX {
                break 'turns;
            }
        }
    }
    results.reverse();
    results
}

/// `text` within `HANDOFF_TOOL_RESULT_MAX_CHARS`, by rule rather than by a
/// cut from the end, which is where a test run or a build says how it went.
/// Repeated lines collapse into one with a count; then the first and last
/// lines are kept with the latest lines between them that carry a signal
/// word, every gap counted. Signal lines give way earliest first, then the
/// head lines last first, and only a tail still past the limit is cut from
/// its end with `HANDOFF_SHORTENED_MARKER`.
pub(crate) fn shorten_tool_result(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= HANDOFF_TOOL_RESULT_MAX_CHARS {
        return text.to_owned();
    }
    let mut lines: Vec<(&str, usize)> = Vec::new();
    for line in text.lines().map(str::trim_end) {
        match lines.last_mut() {
            Some((last, times)) if *last == line => *times += 1,
            _ => lines.push((line, 1)),
        }
    }
    let collapsed = render_tool_result_lines(&lines, 0..lines.len(), false);
    if collapsed.chars().count() <= HANDOFF_TOOL_RESULT_MAX_CHARS {
        return collapsed;
    }
    let count = lines.len();
    let head = HANDOFF_TOOL_RESULT_HEAD_LINES.min(count);
    let tail_start = count
        .saturating_sub(HANDOFF_TOOL_RESULT_TAIL_LINES)
        .max(head);
    let mut signals = (head..tail_start)
        .rev()
        .filter(|&at| {
            let lower = lines[at].0.to_lowercase();
            HANDOFF_TOOL_RESULT_SIGNAL_WORDS
                .iter()
                .any(|word| lower.contains(word))
        })
        .take(HANDOFF_TOOL_RESULT_SIGNAL_LINES)
        .collect::<Vec<_>>();
    signals.reverse();
    let attempts = (0..=signals.len())
        .map(|skip| (head, skip))
        .chain((0..head).rev().map(|kept_head| (kept_head, signals.len())));
    let mut candidate = String::new();
    for (kept_head, skip) in attempts {
        let kept = (0..kept_head)
            .chain(signals[skip..].iter().copied())
            .chain(tail_start..count);
        candidate = render_tool_result_lines(&lines, kept, true);
        if candidate.chars().count() <= HANDOFF_TOOL_RESULT_MAX_CHARS {
            return candidate;
        }
    }
    // The marker and the line break before it count toward the limit too.
    let room = HANDOFF_TOOL_RESULT_MAX_CHARS - HANDOFF_SHORTENED_MARKER.chars().count() - 1;
    shorten_for_handoff(&candidate, room)
}

/// The `kept` lines, in order, each with its repeat count, and one omission
/// note for every gap counting the original lines it stands for.
fn render_tool_result_lines(
    lines: &[(&str, usize)],
    kept: impl Iterator<Item = usize>,
    cut_long_lines: bool,
) -> String {
    let mut out = Vec::new();
    let mut next = 0;
    let omitted = |range: std::ops::Range<usize>| -> usize {
        lines[range].iter().map(|(_, times)| times).sum()
    };
    for at in kept {
        if at > next {
            out.push(tool_result_omitted_note(omitted(next..at)));
        }
        let (line, times) = lines[at];
        let mut shown = match line.char_indices().nth(HANDOFF_TOOL_RESULT_LINE_MAX_CHARS) {
            Some((end, _)) if cut_long_lines => {
                format!("{} {HANDOFF_TOOL_RESULT_LINE_SHORTENED}", &line[..end])
            }
            _ => line.to_owned(),
        };
        if times > 1 {
            shown = format!("{shown} {}", tool_result_repeat_note(times));
        }
        out.push(shown);
        next = at + 1;
    }
    if next < lines.len() {
        out.push(tool_result_omitted_note(omitted(next..lines.len())));
    }
    out.join("\n")
}

/// The line standing in for `lines` lines a shortened tool result left out.
pub(crate) fn tool_result_omitted_note(lines: usize) -> String {
    format!("[{lines} lines omitted by Operon; the full output is in the transcript snapshot]")
}

/// What follows a line that a tool result printed `times` times in a row.
pub(crate) fn tool_result_repeat_note(times: usize) -> String {
    format!("[repeated {times} times]")
}

/// `text` cut to `max_chars`, saying the cut is Operon's and where the rest is.
/// A bare `…` reads to the session receiving the bundle as the source's own
/// words stopping mid-thought (change 185).
fn shorten_for_handoff(text: &str, max_chars: usize) -> String {
    // A text an earlier handoff shortened is cut from its body, so the new cut
    // cannot land inside the old marker and leave a fragment of it behind.
    let (body, shortened) = match text.strip_suffix(HANDOFF_SHORTENED_MARKER) {
        Some(body) => (body.trim_end(), true),
        None => (text, false),
    };
    if !shortened && body.chars().count() <= max_chars {
        return text.to_owned();
    }
    let end = body
        .char_indices()
        .nth(max_chars)
        .map_or(body.len(), |(at, _)| at);
    let kept = &body[..cut_outside_marker(body, end)];
    format!("{}\n{HANDOFF_SHORTENED_MARKER}", kept.trim_end())
}

/// `text` within `max_bytes`, marker included, cut on a char boundary. Empty
/// when not even the marker fits.
fn shorten_to_bytes(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let Some(room) = max_bytes.checked_sub(HANDOFF_SHORTENED_MARKER.len() + 1) else {
        return String::new();
    };
    let body = text
        .strip_suffix(HANDOFF_SHORTENED_MARKER)
        .map_or(text, str::trim_end);
    let mut end = room.min(body.len());
    while end > 0 && !body.is_char_boundary(end) {
        end -= 1;
    }
    let kept = &body[..cut_outside_marker(body, end)];
    format!("{}\n{HANDOFF_SHORTENED_MARKER}", kept.trim_end())
}

/// `end`, or the start of a `HANDOFF_SHORTENED_MARKER` that a cut at `end`
/// would split. A marker with text after it — an earlier handoff pasted or
/// quoted into a turn — is otherwise cut through, and its first bytes read as
/// the source's words (change 187). `end` is a char boundary; so is the
/// result, since the marker is ASCII.
fn cut_outside_marker(text: &str, end: usize) -> usize {
    let mut from = end.saturating_sub(HANDOFF_SHORTENED_MARKER.len() - 1);
    while !text.is_char_boundary(from) {
        from -= 1;
    }
    match text[from..].find(HANDOFF_SHORTENED_MARKER) {
        Some(at) if from + at < end => from + at,
        _ => end,
    }
}

pub(crate) fn build_compact_handoff_bundle(
    source: &CliSession,
    destination: CliProvider,
    turns: &[(&'static str, String)],
    archive_path: &Path,
    note: &str,
) -> (String, usize) {
    // The bundle is read by another vendor's CLI, so what looks like a secret
    // is masked before anything is chosen or cut: masking after a cut could
    // miss a token the cut split, and could push the bundle past its budget.
    let redacted = turns
        .iter()
        .map(|(role, text)| (*role, redact_remote_secrets(text)))
        .collect::<Vec<_>>();
    let turns = redacted.as_slice();
    let note = redact_remote_secrets(note);
    let mut filtered_turns = turns
        .iter()
        .filter_map(|(role, text)| {
            compact_handoff_turn_text(role, text).map(|clean| (*role, clean))
        })
        .collect::<Vec<_>>();
    if filtered_turns.is_empty() {
        if let Some((role, text)) = turns.last() {
            filtered_turns.push((
                *role,
                shorten_for_handoff(text.trim(), HANDOFF_BUNDLE_TURN_MAX_CHARS),
            ));
        }
    }
    let task_raw = filtered_turns
        .iter()
        .find(|(role, _)| *role == "user")
        .map(|(_, text)| text.as_str())
        .or(source.title.as_deref())
        .or(source.last_user_message.as_deref())
        .or_else(|| turns.first().map(|(_, text)| text.as_str()))
        .unwrap_or("Continue the previous CLI session.");
    let task = shorten_for_handoff(
        redact_remote_secrets(&original_task_from_session_goal(task_raw)).trim(),
        HANDOFF_BUNDLE_TURN_MAX_CHARS,
    );
    let task = if task.is_empty() {
        "Continue the previous CLI session.".to_owned()
    } else {
        task
    };
    let total_turns = turns.len().max(1);
    let tail_start = filtered_turns
        .len()
        .saturating_sub(HANDOFF_BUNDLE_MAX_TURNS);
    let tail = &filtered_turns[tail_start..];
    let trimmed_note = shorten_for_handoff(note.trim(), HANDOFF_BUNDLE_TURN_MAX_CHARS);
    let tool_results = handoff_tool_results(turns);

    let render =
        |task: &str, slice: &[(&'static str, String)], tools: &[String], note: &str| -> String {
            let mut bundle = format!(
                "Continue this coding task in a new CLI session.\n\n\
             Task to continue:\n\
             {task}\n\n\
             Latest terminal context from the source session:\n\
             - Source CLI: {source_label} (`{source_id}`)\n\
             - Destination CLI: {dest_label}\n\
             - Full transcript snapshot: `{archive}`\n\n\
             Recent conversation excerpt ({included} of {total_turns} turns):",
                source_label = source.provider.label(),
                source_id = source.native_id,
                dest_label = destination.label(),
                archive = archive_path.display(),
                included = slice.len(),
            );
            for (role, text) in slice {
                let heading = if *role == "user" { "User" } else { "Assistant" };
                bundle.push_str(&format!("\n### {heading}\n{text}\n"));
            }
            if !tools.is_empty() {
                bundle.push_str(&format!("\n{HANDOFF_TOOL_RESULTS_HEADING}\n"));
                for result in tools {
                    bundle.push_str(&format!("### Tool result\n{result}\n"));
                }
            }
            if !note.is_empty() {
                bundle.push_str(&format!("\nHandoff instructions from the user:\n{note}\n"));
            }
            bundle
        };

    // The person's instructions come last in the bundle, so it is never cut
    // from its end: what gives way first is the older excerpt, then the tool
    // results oldest first (change 193), then the last turn, the task, and the
    // instructions only when they alone are past the budget (change 185).
    for start in 0..tail.len() {
        let slice = &tail[start..];
        let candidate = render(&task, slice, &tool_results, &trimmed_note);
        if candidate.len() <= HANDOFF_BUNDLE_MAX_BYTES {
            return (candidate, slice.len());
        }
    }
    let last = &tail[tail.len().saturating_sub(1)..];
    for from in 0..tool_results.len() {
        let candidate = render(&task, last, &tool_results[from + 1..], &trimmed_note);
        if candidate.len() <= HANDOFF_BUNDLE_MAX_BYTES {
            return (candidate, last.len());
        }
    }
    if let Some((role, text)) = tail.last() {
        let room = HANDOFF_BUNDLE_MAX_BYTES
            .saturating_sub(render(&task, &[(role, String::new())], &[], &trimmed_note).len());
        let shortened = shorten_to_bytes(text, room);
        if !shortened.is_empty() {
            return (render(&task, &[(role, shortened)], &[], &trimmed_note), 1);
        }
    }
    let bare = render(&task, &[], &[], &trimmed_note);
    if bare.len() <= HANDOFF_BUNDLE_MAX_BYTES {
        return (bare, 0);
    }
    let room = HANDOFF_BUNDLE_MAX_BYTES.saturating_sub(render("", &[], &[], &trimmed_note).len());
    let shortened_task = shorten_to_bytes(&task, room);
    if !shortened_task.is_empty() {
        return (render(&shortened_task, &[], &[], &trimmed_note), 0);
    }
    let room = HANDOFF_BUNDLE_MAX_BYTES.saturating_sub(render("", &[], &[], "").len());
    (
        render("", &[], &[], &shorten_to_bytes(&trimmed_note, room)),
        0,
    )
}

/// Only providers that support a compact handoff bundle are offered.
pub(crate) fn full_history_restore_destination(target: &str) -> UiResult<CliProvider> {
    match target {
        "codex" => Ok(CliProvider::Codex),
        "claude" => Ok(CliProvider::Claude),
        "gemini" => Ok(CliProvider::Gemini),
        "opencode" => Ok(CliProvider::OpenCode),
        "grok" => Ok(CliProvider::Grok),
        _ => Err(tr("対応していない会話全履歴の復元先です。").into()),
    }
}

/// Every supported CLI already stores its conversations locally, so a handoff
/// reads those files instead of replaying the conversation through a model.
/// Codex and Claude keep one JSONL per conversation and the discovered session
/// already points at it; Antigravity's `history.jsonl` is only a global index
/// of submitted turns, so its per-conversation transcript has to be resolved.
/// OpenCode keeps its conversations in SQLite (`opencode.db`), while Grok
/// Build stores assistant replies remotely rather than locally.
/// Whether `provider` can be the source of a local zero-cost handoff.
pub(crate) fn can_handoff_from_provider(provider: CliProvider) -> bool {
    matches!(
        provider,
        CliProvider::Claude | CliProvider::Codex | CliProvider::Gemini | CliProvider::OpenCode
    )
}
pub(crate) fn full_history_restore_transcript(source: &CliSession) -> UiResult<PathBuf> {
    let transcript = match source.provider {
        CliProvider::Claude | CliProvider::Codex => source.path.clone(),
        CliProvider::OpenCode => {
            let database = if source.path.is_file() {
                source.path.clone()
            } else if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
                opencode_database_path(&home)
            } else {
                source.path.clone()
            };
            if !is_safe_cli_session_id(&source.native_id)
                || !opencode_session_exists_in(&database, &source.native_id)
            {
                return Err(tf!(
                    "{p0} には、会話 {native_id}（{p2}）の読み取り可能な履歴がありません。",
                    native_id = source.native_id,
                    p0 = source.provider.label(),
                    p2 = database.display()
                ));
            }
            return Ok(database);
        }
        CliProvider::Grok => {
            return Err(tr(
                "Grok Build は会話の応答をローカルの履歴ファイルに保存しないため、ナレッジ収集・他 CLI への引き継ぎには対応していません。",
            )
            .into());
        }
        // Discovery already points at the transcript when Antigravity has
        // written one. A session resolved right after launch cannot, so fall
        // back to the conversation's known location in the store.
        CliProvider::Gemini if is_antigravity_conversation_transcript(&source.path) => {
            source.path.clone()
        }
        CliProvider::Gemini => antigravity_conversation_transcript_path(&source.native_id)?,
    };
    if !transcript.is_file() {
        return Err(tf!(
            "{p0} には、会話 {native_id}（{p2}）の読み取り可能な履歴がありません。",
            native_id = source.native_id,
            p0 = source.provider.label(),
            p2 = transcript.display()
        ));
    }
    Ok(transcript)
}

pub(crate) fn is_antigravity_conversation_transcript(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name == ANTIGRAVITY_TRANSCRIPT_FILE_NAME)
}

/// Name the request a handoff is carrying over. A discovered Claude or Codex
/// session already knows it, because their per-conversation JSONL is what the
/// scan reads. Antigravity's does not: its `history.jsonl` is a global index
/// that only names a conversation from its second turn on, and a managed `agy`
/// terminal launched without a goal has no stored message either. Both cases
/// leave the source without a message, so read the last request back from the
/// same transcript the handoff itself reads.
pub(crate) fn restore_source_last_user_message(
    source: &CliSession,
    transcript: &Path,
) -> Option<String> {
    source
        .last_user_message
        .as_deref()
        .and_then(nonempty_transcript_text)
        .or_else(|| match source.provider {
            CliProvider::OpenCode => {
                read_opencode_last_user_message_in(transcript, &source.native_id)
            }
            _ => transcript_last_user_message(transcript, source.provider),
        })
}

/// The last thing the person said in a conversation, read from its provider's
/// own transcript. Bounded by the same per-file budgets as every other
/// transcript read, so an oversized log cannot turn a handoff into an unbounded
/// scan.
pub(crate) fn transcript_last_user_message(
    transcript: &Path,
    provider: CliProvider,
) -> Option<String> {
    let file = fs::File::open(transcript).ok()?;
    let mut reader = BufReader::new(file.take(TRANSCRIPT_FILE_MAX_BYTES));
    let mut line = String::new();
    let mut last = None;
    for _ in 0..TRANSCRIPT_FILE_LINE_LIMIT {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if let Some((role, text)) =
            transcript_conversation_turn(line.trim_end_matches(['\n', '\r']), provider)
        {
            if role == "user" {
                last = Some(text);
            }
        }
    }
    last
}

/// What a restore did with every record in the source transcript.
///
/// Every record is counted into exactly one of the four record buckets, so the
/// arithmetic itself says whether anything went missing —
/// `restore_counts_every_source_record_into_exactly_one_class` asserts it. The
/// two fragment counters sit beside that identity rather than inside it: one
/// record can carry several reasoning or unclassified blocks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RestoreClassification {
    /// Every record read from the source.
    pub(crate) records: usize,
    /// Records that produced a turn for the destination.
    pub(crate) restored: usize,
    /// Records `TRANSCRIPT_VOCABULARY` declares are not conversation.
    pub(crate) operational: usize,
    /// Records whose kind has no row in `TRANSCRIPT_VOCABULARY`.
    pub(crate) unclassified: usize,
    /// Records that are conversation but held nothing readable.
    pub(crate) empty: usize,
    /// Reasoning fragments carried across as attributed text.
    pub(crate) reasoning_fragments: usize,
    /// Fragments of any layer whose kind has no row in the vocabulary, counted
    /// per `provider/kind` so the report can name what to classify next.
    pub(crate) unclassified_kinds: Vec<UnclassifiedKind>,
    /// Kinds met while reading the record currently in hand, whose arm the
    /// record's own outcome decides. Emptied into `unclassified_kinds` by
    /// `settle_deferred_kinds` the moment that outcome exists, so it is empty
    /// between records and a reader never sees it hold anything.
    deferred_kinds: Vec<String>,
}

/// What became of a fragment whose kind has no row in `TRANSCRIPT_VOCABULARY`.
///
/// The distinction is the whole of change 061. Meeting an unknown kind and
/// *carrying it anyway* is the promise the transcript invariant tests in `src/tests.rs` makes;
/// meeting one and having nothing readable to carry is a record that did not
/// cross. Reporting both as the first is how 2385 records in one Codex thread
/// were dropped under a sentence saying they had been handed over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnclassifiedOutcome {
    /// It crossed, under a label naming its kind.
    Carried,
    /// It held nothing readable, so nothing crossed.
    Dropped,
}

/// One kind the vocabulary has never met, and what happened to the fragments
/// that carried it. A kind can appear on both arms — a CLI is free to write the
/// same record type with and without text — so both counts are kept per kind
/// rather than one count and a verdict.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct UnclassifiedKind {
    /// `provider/kind`, which is the name to add to `TRANSCRIPT_VOCABULARY`.
    pub(crate) name: String,
    /// Fragments of this kind that crossed, labelled.
    pub(crate) carried: usize,
    /// Fragments of this kind that held nothing readable.
    pub(crate) dropped: usize,
}

impl UnclassifiedKind {
    /// Every fragment of this kind, whichever arm it took.
    pub(crate) fn met(&self) -> usize {
        self.carried + self.dropped
    }
}

impl RestoreClassification {
    fn count_unclassified_kind(
        &mut self,
        provider: CliProvider,
        kind: &str,
        outcome: UnclassifiedOutcome,
    ) {
        self.count_named_kind(format!("{}/{}", provider.agent(), kind), outcome);
    }

    fn count_named_kind(&mut self, name: String, outcome: UnclassifiedOutcome) {
        let index = self
            .unclassified_kinds
            .iter()
            .position(|seen| seen.name == name);
        let index = match index {
            Some(index) => index,
            None => {
                self.unclassified_kinds.push(UnclassifiedKind {
                    name,
                    ..UnclassifiedKind::default()
                });
                self.unclassified_kinds.len() - 1
            }
        };
        let entry = &mut self.unclassified_kinds[index];
        match outcome {
            UnclassifiedOutcome::Carried => entry.carried += 1,
            UnclassifiedOutcome::Dropped => entry.dropped += 1,
        }
    }

    /// Note a kind whose arm this reader cannot yet decide, because what decides
    /// it is the outcome of the record it sits on.
    ///
    /// Two kinds are like this, and they are the two that sit outside
    /// `unclassified_record`: an unknown `is…` flag and an unknown role. Neither
    /// stops the record — that is why they used to be counted `Carried` on the
    /// spot — but neither makes it cross either. The record can still turn out
    /// to hold nothing readable and return `Empty` a few lines later, and then
    /// the notice has told a person that this kind's content reached the
    /// destination when no content did.
    ///
    /// Counting before the branch that decides is the defect this whole change
    /// is about; `unclassified_record`'s doc comment states the rule. These two
    /// sites cannot apply it in place, because the thing that decides is not
    /// theirs to ask. So they defer, and `settle_deferred_kinds` counts them
    /// against what actually happened.
    fn defer_unclassified_kind(&mut self, provider: CliProvider, kind: &str) {
        self.deferred_kinds
            .push(format!("{}/{}", provider.agent(), kind));
    }

    /// Count everything deferred while reading one record, against that
    /// record's outcome. `Turn` is the only outcome that crossed.
    ///
    /// Called from `transcript_value_record`, which is the single funnel all
    /// three providers' readers return through — so a site that defers cannot
    /// forget to settle, and a reader added later inherits the behaviour
    /// without knowing this exists.
    fn settle_deferred_kinds(&mut self, outcome: &RecordOutcome) {
        if self.deferred_kinds.is_empty() {
            return;
        }
        let arm = match outcome {
            RecordOutcome::Turn(..) => UnclassifiedOutcome::Carried,
            RecordOutcome::Operational | RecordOutcome::Empty | RecordOutcome::Unclassified => {
                UnclassifiedOutcome::Dropped
            }
        };
        for name in std::mem::take(&mut self.deferred_kinds) {
            self.count_named_kind(name, arm);
        }
    }

    /// Whether the source held a kind this build has never been taught. The one
    /// signal that says `TRANSCRIPT_VOCABULARY` has fallen behind a CLI release.
    pub(crate) fn has_unclassified(&self) -> bool {
        !self.unclassified_kinds.is_empty()
    }

    /// The unknown kinds on one arm, rendered `name (count)` for the notice.
    /// Empty when no kind took that arm, which is how the notice knows not to
    /// print the sentence about it.
    fn unclassified_named(&self, outcome: UnclassifiedOutcome) -> String {
        self.unclassified_kinds
            .iter()
            .filter_map(|kind| {
                let count = match outcome {
                    UnclassifiedOutcome::Carried => kind.carried,
                    UnclassifiedOutcome::Dropped => kind.dropped,
                };
                (count > 0).then(|| format!("{} ({count})", kind.name))
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

/// What the restore carried and what it left, for the notice.
///
/// The point is the arithmetic, not the reassurance: a person who restores a
/// long conversation and is told only "471 turns" has no way to know whether
/// that was all of it. Naming the excluded records alongside the carried ones is
/// what makes an unexpected number visible as unexpected.
///
/// So the first sentence prints all four record buckets and not the three that
/// flatter: `records == restored + operational + unclassified + empty` is the
/// identity `restore_counts_every_source_record_into_exactly_one_class` asserts
/// on the struct, and printing only part of it left a person doing subtraction
/// that did not come out.
///
/// And an unknown kind gets a sentence per arm rather than one for both. A kind
/// that crossed labelled and a kind that held nothing to cross are different
/// news — one is "teach the table", the other is "this did not arrive" — and
/// saying the first of both is how a dropped record reads as a delivered one.
pub(crate) fn restore_classification_notice(classification: &RestoreClassification) -> String {
    if classification.records == 0 {
        return String::new();
    }
    let mut notice = tf!(
        "（元の記録 {records} 件から会話 {restored} 件・思考 {reasoning} 件を取り、運用レコード {operational} 件・未分類 {unclassified} 件・本文なし {empty} 件は除外）",
        records = classification.records,
        restored = classification.restored,
        reasoning = classification.reasoning_fragments,
        operational = classification.operational,
        unclassified = classification.unclassified,
        empty = classification.empty
    );
    let carried = classification.unclassified_named(UnclassifiedOutcome::Carried);
    if !carried.is_empty() {
        // The claim is delivery and nothing more. An earlier cut of this
        // sentence promised the `[Unclassified: …]` heading by name, and two of
        // the four sites that record `Carried` do not attach one: an unknown
        // `is…` flag does not stop the record it sits on, and an unknown role
        // renders as an ordinary assistant turn. Both cross under their own
        // label, so a person sent looking for the heading to check the claim
        // would find nothing — the same defect as the sentence this change
        // exists to correct, on the two sites that sit outside
        // `unclassified_record`. Guarded by
        // `the_notice_promises_no_marker_the_restored_text_does_not_carry`.
        notice.push_str(&tf!(
            "Operon が分類を知らない記録がありました。内容は復元先へ渡しています: {kinds}。",
            kinds = carried
        ));
    }
    let dropped = classification.unclassified_named(UnclassifiedOutcome::Dropped);
    if !dropped.is_empty() {
        notice.push_str(&tf!(
            "次の記録は分類できず、読み取れる本文もなかったため、復元先へ渡していません: {kinds}。",
            kinds = dropped
        ));
    }
    if classification.has_unclassified() {
        notice.push_str(tr(
            "src/transcript.rs の TRANSCRIPT_VOCABULARY に分類を追加してください。",
        ));
    }
    notice
}

/// Read every conversation turn from a snapshotted transcript, and account for
/// everything that was not one.
///
/// This materializes the conversation, so it fails closed rather than silently
/// dropping turns once a transcript exceeds the shared per-file budgets: a
/// partial history must never be presented as a complete restore. The returned
/// `RestoreClassification` is the other half of that promise — under the budget
/// the read is complete, and the summary says what the completeness consists
/// of, so "restored 471 turns" can no longer hide "and lost 694 records".
pub(crate) fn read_transcript_conversation(
    transcript: &Path,
    provider: CliProvider,
) -> UiResult<(Vec<(&'static str, String)>, RestoreClassification)> {
    let file = fs::File::open(transcript).map_err(|error| {
        tf!(
            "履歴 {p0} を開けません: {error}",
            error = error,
            p0 = transcript.display()
        )
    })?;
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    let mut turns = Vec::new();
    let mut summary = RestoreClassification::default();
    let mut retained_bytes = 0_u64;
    for _ in 0..TRANSCRIPT_FILE_LINE_LIMIT {
        line.clear();
        let read = reader.read_line(&mut line).map_err(|error| {
            tf!(
                "履歴 {p0} を読み取れません: {error}",
                error = error,
                p0 = transcript.display()
            )
        })?;
        if read == 0 {
            return Ok((turns, summary));
        }
        let raw = line.trim_end_matches(['\n', '\r']);
        // A blank line is not a record. Counting it would make the arithmetic
        // report a loss that never happened.
        if raw.trim().is_empty() {
            continue;
        }
        summary.records += 1;
        match transcript_record(raw, provider, &mut summary) {
            RecordOutcome::Turn(role, text) => {
                summary.restored += 1;
                retained_bytes = retained_bytes.saturating_add(text.len() as u64);
                if retained_bytes > TRANSCRIPT_FILE_MAX_BYTES {
                    return Err(tf!(
                        "この会話は {p0} MiB を超えるターンを含むため、Operon は一度に復元できません。",
                        p0 = TRANSCRIPT_FILE_MAX_BYTES / (1024 * 1024)
                    ));
                }
                turns.push((role, text));
            }
            RecordOutcome::Operational => summary.operational += 1,
            RecordOutcome::Empty => summary.empty += 1,
            RecordOutcome::Unclassified => summary.unclassified += 1,
        }
    }
    Err(tf!("この会話は {TRANSCRIPT_FILE_LINE_LIMIT} 件を超える記録を含むため、Operon は一度に復元できません。", TRANSCRIPT_FILE_LINE_LIMIT = TRANSCRIPT_FILE_LINE_LIMIT))
}

/// One request of a conversation, and the last thing the agent said to it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SpokenTurn {
    pub(crate) prompt: String,
    pub(crate) reply: Option<String>,
}

/// The newest turns of a transcript, read on from where the last read ended:
/// a transcript only grows, and one of a long session is hundreds of MB.
#[derive(Debug, Clone, Default)]
pub(crate) struct SpokenTranscript {
    path: PathBuf,
    read_to: u64,
    pub(crate) turns: Vec<SpokenTurn>,
}

impl SpokenTranscript {
    /// Reads what `path` has gained, or all of it when it is another file than
    /// the last one or no longer has a line end where that read stopped.
    pub(crate) fn read_on(mut self, path: &Path, provider: CliProvider) -> std::io::Result<Self> {
        let mut reader = BufReader::new(fs::File::open(path)?);
        let goes_on = self.path == path && self.read_to > 0 && {
            let mut end = [0];
            reader.seek(SeekFrom::Start(self.read_to - 1))?;
            reader.read_exact(&mut end).is_ok() && end == *b"\n"
        };
        if !goes_on {
            reader.seek(SeekFrom::Start(0))?;
            self = Self {
                path: path.to_owned(),
                ..Self::default()
            };
        }
        let mut line = Vec::new();
        loop {
            line.clear();
            let read = reader.read_until(b'\n', &mut line)?;
            let record = serde_json::from_slice::<serde_json::Value>(&line);
            // The last line may still be being written.
            if read == 0 || (record.is_err() && !line.ends_with(b"\n")) {
                return Ok(self);
            }
            self.read_to += read as u64;
            if let Some((role, text)) = record.ok().and_then(|it| transcript_speech(it, provider)) {
                self.add(role, &text);
            }
        }
    }

    fn add(&mut self, role: &str, text: &str) {
        let kept = |text: &str| -> String { text.trim().chars().take(PROMPT_TURN_CHARS).collect() };
        if role == "user" {
            let prompt = kept(&original_task_from_session_goal(text));
            if !prompt.is_empty() {
                if self.turns.len() >= PROMPT_TURNS_KEPT {
                    self.turns.remove(0);
                }
                self.turns.push(SpokenTurn {
                    prompt,
                    reply: None,
                });
            }
        } else if let Some(turn) = self.turns.last_mut() {
            turn.reply = Some(kept(text));
        }
    }
}

/// How a text block starts that a CLI wrote into the person's message: the note
/// of an interruption, a command run with `!`, and what Codex puts before the
/// first request and around an image. A restore carries these across.
const NOT_SAID_BY_THE_PERSON: [&str; 7] = [
    "[Request interrupted by user",
    "<bash-input>",
    "<bash-stdout>",
    "<bash-stderr>",
    "# AGENTS.md instructions",
    "<image name=",
    "</image>",
];

/// What the person or the agent said in one record: no tool call, no result of
/// one, no reasoning, and no summary the CLI wrote in the person's place. Those
/// are conversation to a restore, so `TRANSCRIPT_VOCABULARY` does not tell them
/// apart, and Claude Code records a tool's result as the person's.
fn transcript_speech(
    mut value: serde_json::Value,
    provider: CliProvider,
) -> Option<(&'static str, String)> {
    let is = |value: &serde_json::Value, field: &str, wanted: &[&str]| {
        let found = value.get(field).and_then(serde_json::Value::as_str);
        found.is_some_and(|found| wanted.contains(&found))
    };
    let was_said = |text: &str| {
        let text = text.trim_start();
        !NOT_SAID_BY_THE_PERSON
            .iter()
            .any(|start| text.starts_with(start))
            && !(provider == CliProvider::Codex && is_codex_session_setup_message(text))
    };
    let content = match provider {
        CliProvider::Claude => {
            if !is(&value, "type", &["user", "assistant"])
                || value.get("isCompactSummary") == Some(&serde_json::Value::Bool(true))
            {
                return None;
            }
            value.pointer_mut("/message/content")?
        }
        CliProvider::Codex => {
            let payload = value.get("payload")?;
            if !is(&value, "type", &["response_item"])
                || !is(payload, "type", &["message"])
                || !is(payload, "role", &["user", "assistant"])
            {
                return None;
            }
            value.pointer_mut("/payload/content")?
        }
        CliProvider::Gemini => {
            if !is(&value, "type", &["USER_INPUT", "PLANNER_RESPONSE"]) {
                return None;
            }
            let record = value.as_object_mut()?;
            record.remove("thinking");
            record.remove("tool_calls");
            record.get_mut("content")?
        }
        CliProvider::OpenCode | CliProvider::Grok => return None,
    };
    match content {
        serde_json::Value::Array(blocks) => blocks.retain(|block| {
            is(block, "type", &["text", "input_text", "output_text"])
                && block["text"].as_str().is_some_and(was_said)
        }),
        content => {
            content.as_str().filter(|text| was_said(text))?;
        }
    }
    transcript_value_turn(&value, provider)
}

/// Returns `(modified, len)` for an existing regular transcript file, or `None`
/// if it cannot be stat'd or is not a file.
pub(crate) fn prompt_transcript_file_stamp(
    path: &Path,
) -> Option<(Option<SystemTime>, Option<u64>)> {
    let meta = fs::metadata(path).ok()?;
    meta.is_file()
        .then(|| (meta.modified().ok(), Some(meta.len())))
}

/// The turns alone. Every caller in the app reads the accounting alongside
/// them — a restore that does not know what it left behind is the defect this
/// module was rewritten to remove — so this exists for the tests that are only
/// about content.
#[cfg(test)]
pub(crate) fn read_transcript_conversation_turns(
    transcript: &Path,
    provider: CliProvider,
) -> UiResult<Vec<(&'static str, String)>> {
    read_transcript_conversation(transcript, provider).map(|(turns, _)| turns)
}

#[cfg(test)]
pub(crate) use legacy_store_synthesis::*;
#[cfg(test)]
mod legacy_store_synthesis {
    use super::*;

    /// Render the restored conversation as one readable document. Antigravity has
    /// to receive the history as conversation text, so the rendering has to stay
    /// unambiguous about who said what.
    pub(crate) fn render_restored_conversation(
        turns: &[(&'static str, String)],
        provider: CliProvider,
    ) -> String {
        let mut document = tf!(
            "# 復元された会話全履歴（{p0} / {p1} 件のターン）\n",
            p0 = provider.label(),
            p1 = turns.len()
        );
        for (index, (role, text)) in turns.iter().enumerate() {
            let speaker = if *role == "user" {
                tr("ユーザー")
            } else {
                tr("アシスタント")
            };
            document.push_str(&tf!(
                "\n## ターン {p0} — {speaker}\n\n{text}\n",
                p0 = index + 1,
                speaker = speaker,
                text = text
            ));
        }
        document
    }

    /// Antigravity records a step's origin here: a real user message and a model
    /// response are distinguished by this field, not by the step type alone.
    pub(crate) const ANTIGRAVITY_STEP_SOURCE_MODEL: u64 = 2;
    pub(crate) const ANTIGRAVITY_STEP_SOURCE_USER: u64 = 4;
    pub(crate) const ANTIGRAVITY_STEP_TYPE_USER_INPUT: u64 = 14;
    pub(crate) const ANTIGRAVITY_STEP_TYPE_PLANNER_RESPONSE: u64 = 15;
    pub(crate) const ANTIGRAVITY_STEP_STATUS_DONE: u64 = 3;
    /// `trajectory_type` 4 / `source` 17 is what the CLI writes for a conversation
    /// started from a terminal, which is exactly what a restored conversation is.
    pub(crate) const ANTIGRAVITY_TRAJECTORY_TYPE_CLI: u64 = 4;
    pub(crate) const ANTIGRAVITY_TRAJECTORY_SOURCE_CLI: u64 = 17;
    /// The `user_version` agy 1.4.0 stamps on a trajectory file it opens, and the
    /// header of every file it writes alongside WAL journaling.
    pub(crate) const ANTIGRAVITY_TRAJECTORY_SCHEMA_VERSION: i64 = 1;

    /// Antigravity's own table definitions, reproduced verbatim so a restored
    /// conversation is indistinguishable from one the CLI created itself. Tables
    /// the CLI recreates on demand are still declared: an unexpected missing table
    /// would otherwise surface as a query error inside the destination CLI.
    pub(crate) const ANTIGRAVITY_TRAJECTORY_SCHEMA: &str = "\
CREATE TABLE `trajectory_meta` (`trajectory_id` text,`cascade_id` text,`trajectory_type` integer,`source` integer,PRIMARY KEY (`trajectory_id`));
CREATE TABLE `steps` (`idx` integer,`step_type` integer NOT NULL DEFAULT 0,`status` integer NOT NULL DEFAULT 0,`has_subtrajectory` numeric NOT NULL DEFAULT false,`metadata` blob,`error_details` blob,`permissions` blob,`task_details` blob,`render_info` blob,`step_payload` blob,`step_format` integer NOT NULL DEFAULT 0,PRIMARY KEY (`idx`));
CREATE INDEX `idx_steps_status` ON `steps`(`status`);
CREATE INDEX `idx_steps_step_type` ON `steps`(`step_type`);
CREATE TABLE `gen_metadata` (`idx` integer,`data` blob,`size` integer NOT NULL DEFAULT 0,PRIMARY KEY (`idx`));
CREATE TABLE `executor_metadata` (`idx` integer,`data` blob,PRIMARY KEY (`idx`));
CREATE TABLE `parent_references` (`idx` integer,`data` blob,PRIMARY KEY (`idx`));
CREATE TABLE `trajectory_metadata_blob` (`id` text DEFAULT \"main\",`data` blob,PRIMARY KEY (`id`));
CREATE TABLE `battle_mode_infos` (`idx` integer,`data` blob,PRIMARY KEY (`idx`));
";

    pub(crate) fn proto_push_varint(value: u64, out: &mut Vec<u8>) {
        let mut value = value;
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                out.push(byte);
                return;
            }
            out.push(byte | 0x80);
        }
    }

    pub(crate) fn proto_push_varint_field(field: u32, value: u64, out: &mut Vec<u8>) {
        proto_push_varint(u64::from(field) << 3, out);
        proto_push_varint(value, out);
    }

    pub(crate) fn proto_push_bytes_field(field: u32, value: &[u8], out: &mut Vec<u8>) {
        proto_push_varint((u64::from(field) << 3) | 2, out);
        proto_push_varint(value.len() as u64, out);
        out.extend_from_slice(value);
    }

    /// Antigravity timestamps are seconds plus nanoseconds; a restored step has no
    /// sub-second precision to preserve, so only the seconds field is written.
    pub(crate) fn proto_timestamp(seconds: u64) -> Vec<u8> {
        let mut out = Vec::new();
        proto_push_varint_field(1, seconds, &mut out);
        out
    }

    /// The step metadata Antigravity reads back when it reopens a conversation:
    /// when the step happened, where it came from, and which trajectory position it
    /// occupies. Field numbers come from the steps the CLI writes itself.
    pub(crate) fn antigravity_step_metadata(
        created_at: u64,
        source: u64,
        trajectory_id: &str,
        conversation_id: &str,
        index: usize,
    ) -> Vec<u8> {
        let mut step_id = Vec::new();
        proto_push_bytes_field(1, trajectory_id.as_bytes(), &mut step_id);
        // Protobuf omits a zero-valued scalar, and so does Antigravity's own
        // first step. Writing it explicitly would still decode, but keeping the
        // encoding identical avoids a needless difference from real steps.
        if index > 0 {
            proto_push_varint_field(2, index as u64, &mut step_id);
        }
        proto_push_bytes_field(4, conversation_id.as_bytes(), &mut step_id);

        let mut status_entry = Vec::new();
        proto_push_varint_field(1, ANTIGRAVITY_STEP_STATUS_DONE, &mut status_entry);
        proto_push_bytes_field(2, &proto_timestamp(created_at), &mut status_entry);
        let mut status_history = Vec::new();
        proto_push_bytes_field(1, &status_entry, &mut status_history);

        let mut metadata = Vec::new();
        proto_push_bytes_field(1, &proto_timestamp(created_at), &mut metadata);
        proto_push_varint_field(3, source, &mut metadata);
        if source == ANTIGRAVITY_STEP_SOURCE_MODEL {
            proto_push_bytes_field(8, &proto_timestamp(created_at), &mut metadata);
        }
        proto_push_bytes_field(20, &step_id, &mut metadata);
        proto_push_bytes_field(26, &status_history, &mut metadata);
        proto_push_bytes_field(32, &proto_timestamp(created_at), &mut metadata);
        metadata
    }

    /// Encode one restored turn as the step payload Antigravity stores. A user turn
    /// carries its text twice (plain and structured) exactly as the CLI writes it,
    /// because the terminal renders one copy and the model context reads the other.
    pub(crate) fn antigravity_step_payload(
        role: &str,
        text: &str,
        metadata: &[u8],
        index: usize,
    ) -> (u64, Vec<u8>) {
        let mut payload = Vec::new();
        if role == "user" {
            let mut inner = Vec::new();
            proto_push_bytes_field(2, text.as_bytes(), &mut inner);
            let mut structured = Vec::new();
            proto_push_bytes_field(1, text.as_bytes(), &mut structured);
            proto_push_bytes_field(3, &structured, &mut inner);
            proto_push_bytes_field(4, b"", &mut inner);
            proto_push_varint_field(1, ANTIGRAVITY_STEP_TYPE_USER_INPUT, &mut payload);
            proto_push_varint_field(4, ANTIGRAVITY_STEP_STATUS_DONE, &mut payload);
            proto_push_bytes_field(5, metadata, &mut payload);
            proto_push_bytes_field(19, &inner, &mut payload);
            return (ANTIGRAVITY_STEP_TYPE_USER_INPUT, payload);
        }
        let mut inner = Vec::new();
        proto_push_bytes_field(1, text.as_bytes(), &mut inner);
        // Antigravity labels each response with a per-response identifier. It is
        // opaque, so derive a stable one from the step position rather than
        // inventing an identity that looks like it came from the provider.
        proto_push_bytes_field(6, format!("operon-restored-{index}").as_bytes(), &mut inner);
        proto_push_bytes_field(8, text.as_bytes(), &mut inner);
        proto_push_varint_field(12, 2, &mut inner);
        proto_push_varint_field(1, ANTIGRAVITY_STEP_TYPE_PLANNER_RESPONSE, &mut payload);
        proto_push_varint_field(4, ANTIGRAVITY_STEP_STATUS_DONE, &mut payload);
        proto_push_bytes_field(5, metadata, &mut payload);
        proto_push_bytes_field(20, &inner, &mut payload);
        (ANTIGRAVITY_STEP_TYPE_PLANNER_RESPONSE, payload)
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    pub(crate) enum ProtoValue<'a> {
        Varint(u64),
        Bytes(&'a [u8]),
        Fixed64,
        Fixed32,
    }

    /// Decode a protobuf message far enough to read a restored step back. This
    /// exists for verification: a step Operon cannot decode from the persisted
    /// bytes is a step the destination CLI may not be able to decode either.
    pub(crate) fn proto_fields(mut bytes: &[u8]) -> Option<Vec<(u32, ProtoValue<'_>)>> {
        let mut fields = Vec::new();
        while !bytes.is_empty() {
            let (key, rest) = proto_read_varint(bytes)?;
            let field = u32::try_from(key >> 3).ok()?;
            if field == 0 {
                return None;
            }
            bytes = match key & 7 {
                0 => {
                    let (value, rest) = proto_read_varint(rest)?;
                    fields.push((field, ProtoValue::Varint(value)));
                    rest
                }
                1 => {
                    fields.push((field, ProtoValue::Fixed64));
                    rest.get(8..)?
                }
                2 => {
                    let (length, rest) = proto_read_varint(rest)?;
                    let length = usize::try_from(length).ok()?;
                    fields.push((field, ProtoValue::Bytes(rest.get(..length)?)));
                    rest.get(length..)?
                }
                5 => {
                    fields.push((field, ProtoValue::Fixed32));
                    rest.get(4..)?
                }
                _ => return None,
            };
        }
        Some(fields)
    }

    pub(crate) fn proto_read_varint(bytes: &[u8]) -> Option<(u64, &[u8])> {
        let mut value = 0_u64;
        for (index, byte) in bytes.iter().take(10).enumerate() {
            value |= u64::from(byte & 0x7f).checked_shl(7 * index as u32)?;
            if byte & 0x80 == 0 {
                return Some((value, &bytes[index + 1..]));
            }
        }
        None
    }

    pub(crate) fn proto_varint_value(fields: &[(u32, ProtoValue<'_>)], field: u32) -> Option<u64> {
        fields.iter().rev().find_map(|(number, value)| match value {
            ProtoValue::Varint(value) if *number == field => Some(*value),
            _ => None,
        })
    }

    pub(crate) fn proto_bytes_value<'a>(
        fields: &[(u32, ProtoValue<'a>)],
        field: u32,
    ) -> Option<&'a [u8]> {
        fields.iter().rev().find_map(|(number, value)| match value {
            ProtoValue::Bytes(value) if *number == field => Some(*value),
            _ => None,
        })
    }

    /// Read one restored turn back out of a persisted step payload.
    pub(crate) fn antigravity_step_turn(payload: &[u8]) -> Option<(&'static str, String)> {
        let fields = proto_fields(payload)?;
        let (role, message_field, text_field) = match proto_varint_value(&fields, 1)? {
            ANTIGRAVITY_STEP_TYPE_USER_INPUT => ("user", 19, 2),
            ANTIGRAVITY_STEP_TYPE_PLANNER_RESPONSE => ("assistant", 20, 1),
            _ => return None,
        };
        let message = proto_fields(proto_bytes_value(&fields, message_field)?)?;
        let text = proto_bytes_value(&message, text_field)?;
        Some((role, String::from_utf8(text.to_vec()).ok()?))
    }

    /// Write the restored conversation into Antigravity's own conversation store.
    /// The file is built under a temporary name and renamed into place, so `agy`
    /// never observes a half-written conversation at a resumable path.
    pub(crate) fn write_antigravity_conversation(
        path: &Path,
        conversation_id: &str,
        turns: &[(&'static str, String)],
        created_at: u64,
    ) -> UiResult<()> {
        let directory = path
            .parent()
            .ok_or_else(|| tr("Antigravity の会話ストアに親フォルダがありません。").to_owned())?;
        fs::create_dir_all(directory).map_err(|error| {
            tf!(
                "Antigravity の会話ストア {p0} を作成できません: {error}",
                error = error,
                p0 = directory.display()
            )
        })?;
        if path.exists() {
            return Err(tf!(
                "Antigravity には既に {p0} に会話があります。",
                p0 = path.display()
            ));
        }
        let temporary = directory.join(format!(".{conversation_id}.db.tmp-{}", Uuid::new_v4()));
        let result = build_antigravity_conversation(&temporary, conversation_id, turns, created_at)
            .and_then(|()| {
                let file = fs::File::open(&temporary).map_err(|error| {
                    tf!(
                        "復元した会話 {p0} を開き直せません: {error}",
                        error = error,
                        p0 = temporary.display()
                    )
                })?;
                file.sync_all().map_err(|error| {
                    tf!(
                        "復元した会話 {p0} を書き出せません: {error}",
                        error = error,
                        p0 = temporary.display()
                    )
                })?;
                fs::rename(&temporary, path).map_err(|error| {
                    tf!(
                        "復元した会話 {p0} を確定できません: {error}",
                        error = error,
                        p0 = path.display()
                    )
                })?;
                fs::File::open(directory)
                    .and_then(|directory| directory.sync_all())
                    .map_err(|error| {
                        tf!(
                            "Antigravity の会話ストア {p0} を書き出せません: {error}",
                            error = error,
                            p0 = directory.display()
                        )
                    })
            });
        if result.is_err() {
            for file in sqlite_file_and_sidecars(&temporary) {
                let _ = fs::remove_file(file);
            }
        }
        result
    }

    /// A trajectory file is in WAL mode, so `-wal` and `-shm` sit beside it while
    /// it is open and after a read-only reader such as the verification below;
    /// whatever drops the conversation drops those with it.
    pub(crate) fn sqlite_file_and_sidecars(path: &Path) -> [PathBuf; 3] {
        let beside = |suffix: &str| {
            let mut name = path.as_os_str().to_owned();
            name.push(suffix);
            PathBuf::from(name)
        };
        [path.to_path_buf(), beside("-wal"), beside("-shm")]
    }

    pub(crate) fn build_antigravity_conversation(
        path: &Path,
        conversation_id: &str,
        turns: &[(&'static str, String)],
        created_at: u64,
    ) -> UiResult<()> {
        let mut connection = rusqlite::Connection::open(path).map_err(|error| {
            tf!(
                "復元した会話 {p0} を作成できません: {error}",
                error = error,
                p0 = path.display()
            )
        })?;
        let trajectory_id = Uuid::new_v4().to_string();
        let transaction = (|| -> rusqlite::Result<String> {
            // agy stamps `user_version` on every file it opens. A new conversation
            // already has readers by then (Gemini.app's hub opens each one as it
            // appears), and with a rollback journal that write waits on them, so
            // agy reported the conversation missing (change 172). Arriving stamped
            // and in WAL, where readers never block a writer, it needs no wait.
            connection.pragma_update(
                None,
                "user_version",
                ANTIGRAVITY_TRAJECTORY_SCHEMA_VERSION,
            )?;
            let journal = connection
                .query_row("PRAGMA journal_mode=WAL", [], |row| row.get::<_, String>(0))?;
            connection.execute_batch(ANTIGRAVITY_TRAJECTORY_SCHEMA)?;
            let transaction = connection.transaction()?;
            transaction.execute(
            "INSERT INTO trajectory_meta (trajectory_id, cascade_id, trajectory_type, source) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![
                trajectory_id,
                conversation_id,
                ANTIGRAVITY_TRAJECTORY_TYPE_CLI as i64,
                ANTIGRAVITY_TRAJECTORY_SOURCE_CLI as i64
            ],
        )?;
            let mut trajectory_blob = Vec::new();
            proto_push_bytes_field(2, &proto_timestamp(created_at), &mut trajectory_blob);
            proto_push_bytes_field(3, trajectory_id.as_bytes(), &mut trajectory_blob);
            proto_push_bytes_field(6, conversation_id.as_bytes(), &mut trajectory_blob);
            proto_push_bytes_field(18, b"default-cli-project", &mut trajectory_blob);
            transaction.execute(
                "INSERT INTO trajectory_metadata_blob (id, data) VALUES ('main', ?1)",
                rusqlite::params![trajectory_blob],
            )?;
            for (index, (role, text)) in turns.iter().enumerate() {
                let source = if *role == "user" {
                    ANTIGRAVITY_STEP_SOURCE_USER
                } else {
                    ANTIGRAVITY_STEP_SOURCE_MODEL
                };
                // Keep the recorded order monotonic without pretending to know how
                // long each original turn took, and without dating any step in the
                // future: the conversation ends when it was restored.
                let step_time = created_at.saturating_sub((turns.len() - 1 - index) as u64);
                let metadata = antigravity_step_metadata(
                    step_time,
                    source,
                    &trajectory_id,
                    conversation_id,
                    index,
                );
                let (step_type, payload) = antigravity_step_payload(role, text, &metadata, index);
                transaction.execute(
                "INSERT INTO steps (idx, step_type, status, has_subtrajectory, metadata, step_payload, step_format) VALUES (?1, ?2, ?3, 0, ?4, ?5, 0)",
                rusqlite::params![
                    index as i64,
                    step_type as i64,
                    ANTIGRAVITY_STEP_STATUS_DONE as i64,
                    metadata,
                    payload
                ],
            )?;
            }
            transaction.commit()?;
            Ok(journal)
        })();
        let closed = connection.close();
        let journal = transaction.map_err(|error| {
            tf!(
                "復元した会話 {p0} を書き込めません: {error}",
                error = error,
                p0 = path.display()
            )
        })?;
        closed.map_err(|(_, error)| {
            tf!(
                "復元した会話 {p0} を閉じられません: {error}",
                error = error,
                p0 = path.display()
            )
        })?;
        // SQLite answers a journal mode it cannot enter with the one it kept, not
        // with an error, and a file left in that mode brings the symptom back.
        if !journal.eq_ignore_ascii_case("wal") {
            return Err(tf!(
            "復元した会話 {p0} を Antigravity と同じ WAL 形式にできません（{journal} のままです）。",
            journal = journal,
            p0 = path.display()
        ));
        }
        Ok(())
    }

    /// Read the committed conversation back the way Antigravity will. A restore is
    /// only complete when the destination CLI's own file holds every source turn in
    /// order, so anything less fails the restore instead of exposing a resume ID.
    pub(crate) fn verify_antigravity_conversation(
        path: &Path,
        turns: &[(&'static str, String)],
    ) -> UiResult<()> {
        let connection =
            rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(|error| {
                    tf!(
                        "復元した会話 {p0} を開き直せません: {error}",
                        error = error,
                        p0 = path.display()
                    )
                })?;
        let mut statement = connection
            .prepare("SELECT idx, step_payload FROM steps ORDER BY idx")
            .map_err(|error| tf!("復元した会話を読み取れません: {error}", error = error))?;
        let mut rows = statement
            .query([])
            .map_err(|error| tf!("復元した会話を読み取れません: {error}", error = error))?;
        let mut restored = 0_usize;
        while let Some(row) = rows
            .next()
            .map_err(|error| tf!("復元した会話を読み取れません: {error}", error = error))?
        {
            let index: i64 = row
                .get(0)
                .map_err(|error| tf!("復元した会話を読み取れません: {error}", error = error))?;
            let payload: Vec<u8> = row
                .get(1)
                .map_err(|error| tf!("復元した会話を読み取れません: {error}", error = error))?;
            let Some(expected) = turns.get(restored) else {
                return Err(tr(
                    "復元した Antigravity の会話が、元よりも多くのターンを含んでいます。",
                )
                .into());
            };
            if index != restored as i64 {
                return Err(tf!(
                    "復元した Antigravity の会話が、ステップ {index} で順序どおりではありません。",
                    index = index
                ));
            }
            let Some((role, text)) = antigravity_step_turn(&payload) else {
                return Err(tf!(
                    "Antigravity のステップ {index} を、書き込み後に読み戻せませんでした。",
                    index = index
                ));
            };
            if role != expected.0 || text != expected.1 {
                return Err(tf!(
                    "復元した Antigravity の会話は、ステップ {index} の内容が元と異なります。",
                    index = index
                ));
            }
            restored += 1;
        }
        if restored != turns.len() {
            return Err(tf!(
                "Antigravity の会話に、{p0} 件中 {restored} 件のターンを復元しました。",
                p0 = turns.len(),
                restored = restored
            ));
        }
        Ok(())
    }

    /// Antigravity lists a conversation in its own resume picker from this index,
    /// and Operon discovers Antigravity sessions the same way. Append one entry
    /// so the restored conversation is reachable from both, not just from the
    /// resume command Operon stored.
    pub(crate) fn append_antigravity_history_entry(
        path: &Path,
        project: &Path,
        conversation_id: &str,
        turns: &[(&'static str, String)],
        created_at: u64,
    ) -> UiResult<()> {
        let display = turns
            .iter()
            .find(|(role, _)| *role == "user")
            .map(|(_, text)| text.as_str())
            .unwrap_or(tr("復元された会話"));
        let mut line = serde_json::to_vec(&serde_json::json!({
            "display": truncate_chars(display.trim(), ANTIGRAVITY_HISTORY_TITLE_MAX_CHARS),
            "timestamp": created_at.saturating_mul(1_000),
            "workspace": project,
            "conversationId": conversation_id,
        }))
        .map_err(|error| {
            tf!(
                "Antigravity の履歴エントリをエンコードできませんでした: {error}",
                error = error
            )
        })?;
        line.push(b'\n');
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                tf!(
                    "Antigravity の履歴フォルダ {p0} を作成できません: {error}",
                    error = error,
                    p0 = parent.display()
                )
            })?;
        }
        // `agy` owns this file and appends to it from its own processes. A single
        // short append is the only safe way to add an entry from outside.
        let mut file = OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .map_err(|error| {
                tf!(
                    "Antigravity の履歴インデックス {p0} を開けません: {error}",
                    error = error,
                    p0 = path.display()
                )
            })?;
        file.write_all(&line).map_err(|error| {
            tf!(
                "{p0} に復元した会話を記録できませんでした: {error}",
                error = error,
                p0 = path.display()
            )
        })?;
        file.sync_all().map_err(|error| {
            tf!(
                "Antigravity の履歴インデックス {p0} を書き出せません: {error}",
                error = error,
                p0 = path.display()
            )
        })
    }
}

pub(crate) fn antigravity_store_directory() -> UiResult<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| {
        tr("ホームフォルダを取得できないため、Antigravity の会話ストアを特定できません。")
            .to_owned()
    })?;
    Ok(home.join(".gemini").join("antigravity-cli"))
}

pub(crate) fn antigravity_history_index_path() -> UiResult<PathBuf> {
    Ok(antigravity_store_directory()?.join("history.jsonl"))
}

/// `agy` writes a plain JSONL transcript of every conversation next to its
/// working files. That transcript, not the conversation store, is what a
/// restore reads: it is a documented text format and needs no protobuf decoding
/// of another product's private schema.
pub(crate) fn antigravity_conversation_transcript_path(conversation_id: &str) -> UiResult<PathBuf> {
    if !is_safe_cli_session_id(conversation_id) {
        return Err(tr("Antigravity が安全でない会話 ID を返しました。").into());
    }
    Ok(antigravity_conversation_transcript_in(
        &antigravity_store_directory()?,
        conversation_id,
    ))
}

pub(crate) fn antigravity_conversation_transcript_in(
    store: &Path,
    conversation_id: &str,
) -> PathBuf {
    store
        .join("brain")
        .join(conversation_id)
        .join(".system_generated")
        .join("logs")
        .join(ANTIGRAVITY_TRANSCRIPT_FILE_NAME)
}

#[cfg(test)]
pub(crate) use legacy_claude_codex_synthesis::*;
#[cfg(test)]
mod legacy_claude_codex_synthesis {
    use super::*;

    pub(crate) fn antigravity_conversation_path(conversation_id: &str) -> UiResult<PathBuf> {
        if !is_safe_cli_session_id(conversation_id) {
            return Err(tr("Antigravity が安全でない会話 ID を返しました。").into());
        }
        Ok(antigravity_store_directory()?
            .join("conversations")
            .join(format!("{conversation_id}.db")))
    }

    /// Write the restored turns as the conversation file Claude Code owns. It is
    /// built under a temporary name and renamed into place, so `claude --resume`
    /// never sees a half-written conversation at a resumable path, and an existing
    /// conversation is never overwritten.
    pub(crate) fn write_claude_conversation(
        path: &Path,
        session_id: &str,
        workspace: &Path,
        turns: &[(&'static str, String)],
        created_at: u64,
    ) -> UiResult<()> {
        let directory = path
            .parent()
            .ok_or_else(|| tr("Claude Code の会話ストアに親フォルダがありません。").to_owned())?;
        fs::create_dir_all(directory).map_err(|error| {
            tf!(
                "Claude Code の会話ストア {p0} を作成できません: {error}",
                error = error,
                p0 = directory.display()
            )
        })?;
        if path.exists() {
            return Err(tf!(
                "Claude Code には既に {p0} に会話があります。",
                p0 = path.display()
            ));
        }
        let records = build_claude_conversation(session_id, workspace, turns, created_at)?;
        write_file_atomically(path, &records)
            .map(|_| ())
            .map_err(|error| {
                tf!(
                    "復元した会話 {p0} を確定できません: {error}",
                    error = error,
                    p0 = path.display()
                )
            })
    }

    /// One JSONL record per turn, in the shape Claude Code writes and reads back: a
    /// `parentUuid` chain through the conversation, the conversation's own ID, and
    /// the working directory it belongs to. Nothing Claude Code did not observe is
    /// invented — no model name, token usage, or request ID is attached to a turn
    /// another CLI produced.
    pub(crate) fn build_claude_conversation(
        session_id: &str,
        workspace: &Path,
        turns: &[(&'static str, String)],
        created_at: u64,
    ) -> UiResult<Vec<u8>> {
        let mut records = Vec::new();
        let mut parent: Option<String> = None;
        for (index, (role, text)) in turns.iter().enumerate() {
            let uuid = Uuid::new_v4().to_string();
            let message = if *role == "user" {
                serde_json::json!({ "role": "user", "content": text })
            } else {
                serde_json::json!({
                    "role": "assistant",
                    "content": [{ "type": "text", "text": text }],
                })
            };
            // Keep the recorded order monotonic without pretending to know how long
            // each original turn took, and without dating any record in the future:
            // the conversation ends when it was restored.
            let recorded_at = created_at.saturating_sub((turns.len() - 1 - index) as u64);
            serde_json::to_writer(
                &mut records,
                &serde_json::json!({
                    "parentUuid": parent,
                    "isSidechain": false,
                    "type": role,
                    "message": message,
                    "uuid": uuid,
                    "timestamp": utc_timestamp_millis(recorded_at),
                    "userType": "external",
                    "cwd": workspace,
                    "sessionId": session_id,
                }),
            )
            .map_err(|error| {
                tf!(
                    "復元した Claude Code の会話をエンコードできませんでした: {error}",
                    error = error
                )
            })?;
            records.push(b'\n');
            parent = Some(uuid);
        }
        Ok(records)
    }

    /// Read the committed conversation back the way Claude Code will: one JSON
    /// record per line, chained by `parentUuid`, every record belonging to this
    /// conversation. The stored text is compared as written rather than through the
    /// source-side reader, so a turn that happens to quote another CLI's plumbing
    /// tags is still restored verbatim instead of failing the restore.
    pub(crate) fn verify_claude_conversation(
        path: &Path,
        session_id: &str,
        turns: &[(&'static str, String)],
    ) -> UiResult<()> {
        let file = fs::File::open(path).map_err(|error| {
            tf!(
                "復元した会話 {p0} を開き直せません: {error}",
                error = error,
                p0 = path.display()
            )
        })?;
        let mut restored = 0_usize;
        let mut parent: Option<String> = None;
        for line in BufReader::new(file).lines() {
            let line = line.map_err(|error| {
                tf!(
                    "復元した会話 {p0} を読み取れません: {error}",
                    error = error,
                    p0 = path.display()
                )
            })?;
            if line.trim().is_empty() {
                continue;
            }
            let record = serde_json::from_str::<serde_json::Value>(&line).map_err(|error| {
                tf!(
                    "Claude Code のレコード {restored} を読み戻せませんでした: {error}",
                    error = error,
                    restored = restored
                )
            })?;
            let Some(expected) = turns.get(restored) else {
                return Err(tr(
                    "復元した Claude Code の会話が、元よりも多くのターンを含んでいます。",
                )
                .into());
            };
            let field = |name: &str| {
                record
                    .get(name)
                    .and_then(|value| value.as_str())
                    .map(str::to_owned)
            };
            if field("sessionId").as_deref() != Some(session_id) {
                return Err(tf!(
                    "Claude Code のレコード {restored} が、別の会話に書き込まれました。",
                    restored = restored
                ));
            }
            if field("parentUuid") != parent {
                return Err(tf!(
                "復元した Claude Code の会話が、レコード {restored} で順序どおりではありません。",
                restored = restored
            ));
            }
            let role = field("type");
            let text = record
                .get("message")
                .and_then(|message| message.get("content"))
                .and_then(transcript_message_content_text);
            if role.as_deref() != Some(expected.0) || text.as_deref() != Some(expected.1.as_str()) {
                return Err(tf!(
                    "復元した Claude Code の会話は、レコード {restored} の内容が元と異なります。",
                    restored = restored
                ));
            }
            parent = field("uuid");
            if parent.is_none() {
                return Err(tf!(
                    "Claude Code のレコード {restored} が、連鎖元の識別子なしで書き込まれました。",
                    restored = restored
                ));
            }
            restored += 1;
        }
        if restored != turns.len() {
            return Err(tf!(
                "Claude Code の会話に、{p0} 件中 {restored} 件のターンを復元しました。",
                p0 = turns.len(),
                restored = restored
            ));
        }
        Ok(())
    }

    /// `thread/start` returns the eventual transcript path before Codex has
    /// necessarily flushed its JSONL file. History injection itself is accepted by
    /// the app server in that interval, so wait only after injection before
    /// treating the path as resumable.
    pub(crate) fn wait_for_codex_session_file(path: &Path) -> UiResult<PathBuf> {
        for delay_ms in NATIVE_RESOLUTION_DELAYS_MS {
            if delay_ms > 0 {
                thread::sleep(Duration::from_millis(delay_ms));
            }
            if path.is_file() {
                return Ok(path.to_path_buf());
            }
        }
        Err(
            tr("Codex app-server が、履歴復元後に永続セッションファイルを書き出しませんでした。")
                .into(),
        )
    }

    /// Read back one item Operon injected, exactly as it was written by
    /// `codex_import_item`.
    ///
    /// Deliberately not the source reader: this is Operon's own record coming back
    /// out of Codex, so what it must prove is that the bytes survived unchanged —
    /// not what a Codex conversation item means. Running the source reader over it
    /// would let a change in how sources are interpreted quietly redefine what
    /// "verified" means.
    fn codex_persisted_import_item(value: &serde_json::Value) -> Option<(&'static str, String)> {
        let payload = value.get("payload")?;
        let role = match payload.get("role")?.as_str()? {
            "user" => "user",
            "assistant" => "assistant",
            _ => return None,
        };
        let text = payload.pointer("/content/0/text")?.as_str()?;
        Some((role, text.to_owned()))
    }

    /// `thread/inject_items` acknowledging a request is not sufficient evidence
    /// that its contents survived to Codex's durable JSONL. Codex preserves the
    /// caller-supplied `operon-import-N` IDs, so compare every projected turn with
    /// the persisted destination before offering its resume ID.
    pub(crate) fn verify_codex_imported_transcript(
        destination: &Path,
        turns: &[(&'static str, String)],
    ) -> UiResult<()> {
        let destination_file = fs::File::open(destination).map_err(|error| {
            tf!(
                "Codex の復元先履歴 {p0} を開けません: {error}",
                error = error,
                p0 = destination.display()
            )
        })?;
        let mut actual = HashMap::<usize, (String, String)>::new();
        for line in BufReader::new(destination_file).lines() {
            let line = line.map_err(|error| {
                tf!(
                    "Codex の復元先履歴 {p0} を読み取れません: {error}",
                    error = error,
                    p0 = destination.display()
                )
            })?;
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            let Some(index) = value
                .pointer("/payload/id")
                .and_then(|id| id.as_str())
                .and_then(|id| id.strip_prefix("operon-import-"))
                .and_then(|index| index.parse::<usize>().ok())
            else {
                continue;
            };
            let Some((role, text)) = codex_persisted_import_item(&value) else {
                return Err(tf!(
                    "Codex が、取り込みターン operon-import-{index} を不正な形式で保存しました。",
                    index = index
                ));
            };
            if actual.insert(index, (role.to_owned(), text)).is_some() {
                return Err(tf!(
                    "Codex が、取り込みターン operon-import-{index} を重複して保存しました。",
                    index = index
                ));
            }
        }

        for (imported_index, (expected_role, expected_text)) in turns.iter().enumerate() {
            let Some((actual_role, actual_text)) = actual.remove(&imported_index) else {
                return Err(tf!(
                    "Codex が取り込みターン operon-import-{imported_index} を保存しませんでした。",
                    imported_index = imported_index
                ));
            };
            if &actual_role != expected_role || &actual_text != expected_text {
                return Err(tf!("Codex が、取り込みターン operon-import-{imported_index} に異なる内容を保存しました。", imported_index = imported_index));
            }
        }
        if !actual.is_empty() {
            return Err(tf!(
                "Codex が、想定外の取り込みターンを {p0} 件保存しました。",
                p0 = actual.len()
            ));
        }
        Ok(())
    }

    /// `thread/inject_items` restores the thread's model-visible history only.
    /// Codex's own terminal replays a resumed conversation from the rollout's
    /// `event_msg` records, so a thread that holds nothing else reopens looking
    /// empty even though the model can see every restored turn. Append the matching
    /// replay records so `codex resume` shows the conversation it restored.
    ///
    /// This runs only after the app server has exited, which makes Operon the
    /// single writer of a rollout file no CLI has opened yet. The rewrite is atomic
    /// so a failure can never leave Codex with a half-written record.
    ///
    /// The appended records continue the file's numbering from its highest
    /// ordinal, through `codex_rollout_metadata`. A rollout Codex numbered and
    /// Operon did not is a thread Codex refuses to resume at all, and a turn record
    /// with no ordinal is one Codex cannot project: `rollout_ordinal` is `NOT NULL`
    /// in both `thread_turns` and `thread_items`. So a file that numbers nothing
    /// has the appended records numbered from zero.
    pub(crate) fn add_codex_replayable_history(
        rollout: &Path,
        turns: &[(&'static str, String)],
    ) -> UiResult<usize> {
        let existing = fs::File::open(rollout).map_err(|error| {
            tf!(
                "Codex の復元先履歴 {p0} を開けません: {error}",
                error = error,
                p0 = rollout.display()
            )
        })?;
        let complete = match existing.metadata() {
            Ok(metadata) if metadata.len() == 0 => false,
            Ok(_) => codex_rollout_ends_with_newline(rollout)?,
            Err(error) => {
                return Err(tf!(
                    "Codex の復元先履歴 {p0} を読み取れません: {error}",
                    error = error,
                    p0 = rollout.display()
                ))
            }
        };
        if !complete {
            return Err(tr(
                "Codex の復元先履歴が不完全なレコードで終わっているため、追記を中止します。",
            )
            .into());
        }
        let (mut next_ordinal, session_id) = codex_rollout_metadata(rollout)?;
        let parent = rollout
            .parent()
            .ok_or_else(|| tr("Codex の復元先履歴に親フォルダがありません。").to_owned())?;
        let temporary = parent.join(format!(".operon-rollout.tmp-{}", Uuid::new_v4()));
        let written = (|| -> UiResult<usize> {
            let mut writer = BufWriter::new(
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&temporary)
                    .map_err(|error| format!("creating {}: {error}", temporary.display()))?,
            );
            let mut reader = BufReader::new(existing);
            std::io::copy(&mut reader, &mut writer)
                .map_err(|error| format!("copying {}: {error}", rollout.display()))?;
            let base_sec = now();
            let mut records = 0;
            for (turn_index, (role, text)) in turns.iter().enumerate() {
                let turn_sec = base_sec.saturating_add(turn_index as u64);
                let events =
                    codex_replay_turn_events(&session_id, role, text, &mut next_ordinal, turn_sec)
                        .map_err(|error| {
                            tf!(
                                "Codex の再生レコードをエンコードできませんでした: {error}",
                                error = error
                            )
                        })?;
                for event in events {
                    writer
                        .write_all(event.as_bytes())
                        .and_then(|_| writer.write_all(b"\n"))
                        .map_err(|error| format!("writing {}: {error}", temporary.display()))?;
                }
                records += 1;
            }
            let file = writer
                .into_inner()
                .map_err(|error| format!("flushing {}: {error}", temporary.display()))?;
            file.sync_all()
                .map_err(|error| format!("synchronizing {}: {error}", temporary.display()))?;
            drop(file);
            fs::rename(&temporary, rollout)
                .map_err(|error| format!("committing {}: {error}", rollout.display()))?;
            let _ = fs::File::open(parent).and_then(|directory| directory.sync_all());
            Ok(records)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        written
    }

    pub(crate) fn codex_rollout_metadata(rollout: &Path) -> UiResult<(Option<u64>, String)> {
        let file = fs::File::open(rollout).map_err(|error| {
            tf!(
                "Codex の復元先履歴 {p0} を開けません: {error}",
                error = error,
                p0 = rollout.display()
            )
        })?;
        let mut next_ordinal: Option<u64> = None;
        let mut session_id: Option<String> = None;
        for line in BufReader::new(file).lines() {
            let line = line.map_err(|error| {
                tf!(
                    "Codex の復元先履歴 {p0} を読み取れません: {error}",
                    error = error,
                    p0 = rollout.display()
                )
            })?;
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) {
                if let Some(ord) = value.get("ordinal").and_then(|v| v.as_u64()) {
                    next_ordinal = Some(
                        next_ordinal
                            .map_or(ord.saturating_add(1), |cur| cur.max(ord.saturating_add(1))),
                    );
                } else if next_ordinal.is_none()
                    && value.get("history_mode").and_then(|v| v.as_str()) == Some("paginated")
                {
                    next_ordinal = Some(0);
                }
                if session_id.is_none()
                    && value.get("type").and_then(|v| v.as_str()) == Some("session_meta")
                {
                    if let Some(payload) = value.get("payload") {
                        if let Some(id) = payload
                            .get("session_id")
                            .or_else(|| payload.get("id"))
                            .and_then(|v| v.as_str())
                        {
                            session_id = Some(id.to_owned());
                        }
                    }
                }
            }
        }
        // In Codex CLI v0.154.0+, the SQLite projection engine requires `rollout_ordinal`
        // (declared NOT NULL on thread_turns and thread_items). If no ordinals were present
        // in the existing file, initialize next_ordinal to Some(0) so all appended turns
        // are indexed and rendered by `codex resume`.
        let next_ordinal = Some(next_ordinal.unwrap_or(0));
        let session_id = session_id
            .or_else(|| {
                rollout
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .and_then(crate::cli::codex_session_id)
            })
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        Ok((next_ordinal, session_id))
    }

    pub(crate) fn codex_rollout_ends_with_newline(rollout: &Path) -> UiResult<bool> {
        let mut file = fs::File::open(rollout).map_err(|error| {
            tf!(
                "Codex の復元先履歴 {p0} を開けません: {error}",
                error = error,
                p0 = rollout.display()
            )
        })?;
        file.seek(SeekFrom::End(-1)).map_err(|error| {
            tf!(
                "Codex の復元先履歴 {p0} の末尾を読み取れません: {error}",
                error = error,
                p0 = rollout.display()
            )
        })?;
        let mut last = [0_u8; 1];
        file.read_exact(&mut last).map_err(|error| {
            tf!(
                "Codex の復元先履歴 {p0} の末尾を読み取れません: {error}",
                error = error,
                p0 = rollout.display()
            )
        })?;
        Ok(last[0] == b'\n')
    }

    pub(crate) fn codex_replay_turn_events(
        session_id: &str,
        role: &str,
        text: &str,
        next_ordinal: &mut Option<u64>,
        now_sec: u64,
    ) -> Result<Vec<String>> {
        let now_ms = now_sec.saturating_mul(1000);
        let iso_ts = utc_timestamp_millis(now_sec);
        let turn_id = Uuid::new_v4().to_string();

        let make_event =
            |payload: serde_json::Value, next_ordinal: &mut Option<u64>| -> Result<String> {
                let mut event = serde_json::json!({
                    "timestamp": iso_ts,
                    "type": "event_msg",
                    "payload": payload,
                });
                if let Some(ordinal) = next_ordinal.as_mut() {
                    event
                        .as_object_mut()
                        .expect("event_msg is a JSON object")
                        .insert("ordinal".to_owned(), serde_json::json!(*ordinal));
                    *ordinal = ordinal.saturating_add(1);
                }
                Ok(serde_json::to_string(&event)?)
            };

        let mut events = Vec::with_capacity(3);

        events.push(make_event(
            serde_json::json!({
                "type": "task_started",
                "turn_id": turn_id,
                "started_at": now_sec,
                "model_context_window": 258400,
                "collaboration_mode_kind": "default",
            }),
            next_ordinal,
        )?);

        let item = if role == "user" {
            serde_json::json!({
                "type": "UserMessage",
                "id": Uuid::new_v4().to_string(),
                "content": [{
                    "type": "text",
                    "text": text,
                }],
                "text_elements": [],
            })
        } else {
            serde_json::json!({
                "type": "AgentMessage",
                "id": format!("msg_{}", Uuid::new_v4().simple()),
                "content": [{
                    "type": "Text",
                    "text": text,
                }],
                "phase": "final_answer",
            })
        };

        events.push(make_event(
            serde_json::json!({
                "type": "item_completed",
                "thread_id": session_id,
                "turn_id": turn_id,
                "item": item,
                "started_at_ms": now_ms,
                "completed_at_ms": now_ms,
            }),
            next_ordinal,
        )?);

        let last_agent_message = if role == "assistant" { text } else { "" };
        events.push(make_event(
            serde_json::json!({
                "type": "task_complete",
                "turn_id": turn_id,
                "last_agent_message": last_agent_message,
                "started_at": now_sec,
                "completed_at": now_sec,
                "duration_ms": 100,
                "time_to_first_token_ms": 50,
            }),
            next_ordinal,
        )?);

        Ok(events)
    }

    #[cfg(test)]
    pub(crate) fn codex_replay_event(
        role: &str,
        text: &str,
        ordinal: Option<u64>,
    ) -> Result<String> {
        let mut ord = ordinal;
        let events = codex_replay_turn_events("test-thread", role, text, &mut ord, now())?;
        Ok(events.into_iter().nth(1).unwrap_or_default())
    }

    /// A restore is only complete when the destination can replay it. Compare the
    /// replay records Codex now holds against the source turns before the resume ID
    /// is offered to the user.
    pub(crate) fn verify_codex_replayable_history(
        rollout: &Path,
        expected: &[(&'static str, String)],
    ) -> UiResult<()> {
        let rollout_file = fs::File::open(rollout).map_err(|error| {
            tf!(
                "Codex の復元先履歴 {p0} を開けません: {error}",
                error = error,
                p0 = rollout.display()
            )
        })?;
        let mut replayed = Vec::new();
        let mut saw_ordinal = false;
        let mut last_ordinal: Option<u64> = None;
        for line in BufReader::new(rollout_file).lines() {
            let line = line.map_err(|error| {
                tf!(
                    "Codex の復元先履歴 {p0} を読み取れません: {error}",
                    error = error,
                    p0 = rollout.display()
                )
            })?;
            // A line Operon cannot read is a line Codex cannot read either, so it
            // counts as a record with no number rather than being passed over —
            // passed over, a trailing one left the record before it standing as
            // the file's last and a numbered rollout ending in it verified.
            let value = serde_json::from_str::<serde_json::Value>(&line).ok();
            let ord = value
                .as_ref()
                .and_then(|value| value.get("ordinal"))
                .and_then(|value| value.as_u64());
            if ord.is_some() {
                saw_ordinal = true;
            } else if saw_ordinal {
                return Err(tf!(
                    "Codex の復元先履歴 {p0} に、ordinal のないレコードが含まれています。",
                    p0 = rollout.display()
                ));
            }
            if let Some(ord) = ord {
                if let Some(last) = last_ordinal {
                    if ord != last.saturating_add(1) {
                        return Err(tf!(
                        "Codex の復元先履歴 {p0} の ordinal が連続していません（{last} の次が {ord}）。",
                        p0 = rollout.display(),
                        last = last,
                        ord = ord
                    ));
                    }
                }
                last_ordinal = Some(ord);
            }
            let Some(value) = value else {
                continue;
            };
            if value.get("type").and_then(|value| value.as_str()) != Some("event_msg") {
                continue;
            }
            let Some(payload) = value.get("payload") else {
                continue;
            };
            let payload_type = payload.get("type").and_then(|value| value.as_str());
            let turn = match payload_type {
                Some("user_message") => payload
                    .get("message")
                    .and_then(|v| v.as_str())
                    .map(|m| ("user", m.to_owned())),
                Some("agent_message") => payload
                    .get("message")
                    .and_then(|v| v.as_str())
                    .map(|m| ("assistant", m.to_owned())),
                Some("item_completed") => {
                    let item = payload.get("item");
                    let item_type = item.and_then(|i| i.get("type")).and_then(|v| v.as_str());
                    let text = item
                        .and_then(|i| i.get("content"))
                        .and_then(|c| c.as_array())
                        .and_then(|arr| {
                            arr.iter()
                                .find_map(|elem| elem.get("text").and_then(|t| t.as_str()))
                        });
                    match (item_type, text) {
                        (Some("UserMessage"), Some(text)) => Some(("user", text.to_owned())),
                        (Some("AgentMessage"), Some(text)) => Some(("assistant", text.to_owned())),
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(turn) = turn {
                replayed.push(turn);
            }
        }
        if replayed.len() != expected.len() {
            return Err(tf!(
                "Codex が再生できる復元ターンは {p0} 件のみで、期待される {p1} 件と一致しません。",
                p0 = replayed.len(),
                p1 = expected.len()
            ));
        }
        for (index, ((expected_role, expected_text), (role, text))) in
            expected.iter().zip(replayed.iter()).enumerate()
        {
            if expected_role != role || expected_text != text {
                return Err(tf!(
                    "Codex は、復元ターン {p0} を元と異なる形で再生します。",
                    p0 = index + 1
                ));
            }
        }
        Ok(())
    }

    /// Codex timestamps its rollout records in RFC 3339 UTC with milliseconds.
    /// Restored replay records have to use the same shape or Codex cannot read the
    /// record it is being asked to replay.
    pub(crate) fn utc_timestamp_millis(seconds: u64) -> String {
        let days = (seconds / 86_400) as i64;
        let time_of_day = seconds % 86_400;
        let (year, month, day) = civil_date_from_unix_days(days);
        format!(
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z",
            time_of_day / 3_600,
            (time_of_day % 3_600) / 60,
            time_of_day % 60,
        )
    }

    /// Howard Hinnant's `civil_from_days`, which converts a day count since the
    /// Unix epoch into a proleptic Gregorian date without a date dependency.
    pub(crate) fn civil_date_from_unix_days(days: i64) -> (i64, u32, u32) {
        let shifted = days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let year = year_of_era + era * 400;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted_month = (5 * day_of_year + 2) / 153;
        let day = (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u32;
        let month = if shifted_month < 10 {
            shifted_month + 3
        } else {
            shifted_month - 9
        } as u32;
        (year + i64::from(month <= 2), month, day)
    }
}

/// Read an RFC 3339 UTC instant of the shape agent transcripts record
/// (`2026-08-16T14:14:31.408Z`). Anything else, including a local-offset
/// timestamp, is rejected rather than guessed at: a wrong instant here would
/// silently select the wrong conversation.
pub(crate) fn parse_rfc3339_utc_seconds(timestamp: &str) -> Option<u64> {
    let (date, time) = timestamp.split_once('T')?;
    let time = time.strip_suffix('Z')?;
    let time = time.split_once('.').map_or(time, |(seconds, _)| seconds);
    let mut date_parts = date.split('-');
    let year = date_parts.next()?.parse::<i64>().ok()?;
    let month = date_parts.next()?.parse::<u32>().ok()?;
    let day = date_parts.next()?.parse::<u32>().ok()?;
    if date_parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut time_parts = time.split(':');
    let hour = time_parts.next()?.parse::<u64>().ok()?;
    let minute = time_parts.next()?.parse::<u64>().ok()?;
    let second = time_parts.next()?.parse::<u64>().ok()?;
    if time_parts.next().is_some() || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let days = unix_days_from_civil(year, month, day);
    u64::try_from(days.checked_mul(86_400)?).ok()?.checked_add(
        hour.checked_mul(3_600)?
            .checked_add(minute.checked_mul(60)?)?
            .checked_add(second)?,
    )
}

/// Howard Hinnant's `days_from_civil`, the inverse of `civil_date_from_unix_days`.
pub(crate) fn unix_days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year =
        (153 * (i64::from(month) + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// What one transcript record contributed to the restore. Four outcomes, not
/// two: "excluded because the vocabulary says so" and "never seen before" used
/// to be the same `None`, which is how a record type shipped after this code
/// was written disappeared without anybody noticing.
pub(crate) enum RecordOutcome {
    Turn(&'static str, String),
    /// `TRANSCRIPT_VOCABULARY` classifies this kind as not conversation.
    Operational,
    /// Conversation, but it held nothing readable to carry over.
    Empty,
    /// No row in `TRANSCRIPT_VOCABULARY`, and no readable text to carry either.
    Unclassified,
}

/// Read one transcript record. Provider transcripts also contain operational
/// metadata (hooks, snapshots, compaction payloads, etc.); exposing those as
/// chat messages makes the restored conversation unreadable and buries the real
/// one. Which of them is operational is not decided here — it is read from
/// `TRANSCRIPT_VOCABULARY`, so every restore destination shares both the reader
/// and the judgement.
pub(crate) fn transcript_record(
    raw_record: &str,
    provider: CliProvider,
    summary: &mut RestoreClassification,
) -> RecordOutcome {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(raw_record) else {
        // Not JSON, so not a record any reader can account for. Reported rather
        // than skipped: a transcript that grew a second format is exactly the
        // change this accounting exists to surface.
        summary.count_unclassified_kind(provider, "unparsable-line", UnclassifiedOutcome::Dropped);
        return RecordOutcome::Unclassified;
    };
    transcript_value_record(&parsed, provider, summary)
}

pub(crate) fn transcript_value_record(
    value: &serde_json::Value,
    provider: CliProvider,
    summary: &mut RestoreClassification,
) -> RecordOutcome {
    let outcome = match provider {
        CliProvider::Claude => claude_transcript_record(value, summary),
        CliProvider::Codex => codex_transcript_record(value, summary),
        CliProvider::Gemini => antigravity_transcript_record(value, summary),
        CliProvider::OpenCode => opencode_snapshot_transcript_record(value, summary),
        // Grok Build stores assistant replies remotely, so a record here is unexpected.
        CliProvider::Grok => unclassified_record(provider, "unsupported-provider", value, summary),
    };
    // The one place that knows what became of the record, and therefore the
    // only place that can settle a kind whose arm the record's outcome decides.
    // Every reader returns through here.
    summary.settle_deferred_kinds(&outcome);
    outcome
}

/// One record's turn, for the callers that read a transcript for a single
/// answer rather than to restore it.
pub(crate) fn transcript_conversation_turn(
    raw_record: &str,
    provider: CliProvider,
) -> Option<(&'static str, String)> {
    let mut summary = RestoreClassification::default();
    match transcript_record(raw_record, provider, &mut summary) {
        RecordOutcome::Turn(role, text) => Some((role, text)),
        _ => None,
    }
}

/// As `transcript_conversation_turn`, for a record that is already parsed.
pub(crate) fn transcript_value_turn(
    value: &serde_json::Value,
    provider: CliProvider,
) -> Option<(&'static str, String)> {
    let mut summary = RestoreClassification::default();
    match transcript_value_record(value, provider, &mut summary) {
        RecordOutcome::Turn(role, text) => Some((role, text)),
        _ => None,
    }
}

/// Whatever text a record holds, without knowing its shape.
///
/// Used for two things: a record whose kind the vocabulary does not know, and a
/// record the vocabulary calls conversation but which keeps its text somewhere
/// other than a message — Claude Code's `summary` records are the case that
/// forced it. An optional field a reader does not understand is safe to ignore
/// for parsing, but stripping it is how history silently shrinks, so anything
/// readable crosses.
fn record_text(value: &serde_json::Value) -> Option<String> {
    for field in ["message", "content", "text", "summary", "tools", "output"] {
        let Some(found) = value.get(field) else {
            continue;
        };
        let found = if field == "message" {
            match found.get("content") {
                Some(content) => content,
                None => continue,
            }
        } else {
            found
        };
        if let Some(text) = transcript_message_content_text(found) {
            return Some(text);
        }
        if let Some(text) = found.as_str().and_then(nonempty_transcript_text) {
            return Some(text);
        }
    }
    None
}

/// Carry an unclassified fragment across under a label naming its kind.
fn unclassified_turn(provider: CliProvider, kind: &str, text: &str) -> RecordOutcome {
    RecordOutcome::Turn(
        "assistant",
        format!("{}\n{text}", unclassified_label(provider, kind)),
    )
}

/// Account for a record whose kind has no row in the vocabulary, and carry it if
/// there is anything to carry.
///
/// Every reader used to spell this out: count the kind, then ask `record_text`,
/// then take one of two arms. Counting before asking is what let the count and
/// the outcome disagree — the notice said "carried" for records that took the
/// other arm — so the two decisions are made in one place now, and the outcome
/// is what is counted. Six call sites across the three readers had the same
/// shape; a seventh written later gets this one for free.
fn unclassified_record(
    provider: CliProvider,
    kind: &str,
    value: &serde_json::Value,
    summary: &mut RestoreClassification,
) -> RecordOutcome {
    match record_text(value) {
        Some(text) => {
            summary.count_unclassified_kind(provider, kind, UnclassifiedOutcome::Carried);
            unclassified_turn(provider, kind, &text)
        }
        None => {
            summary.count_unclassified_kind(provider, kind, UnclassifiedOutcome::Dropped);
            RecordOutcome::Unclassified
        }
    }
}

/// Every `is…` flag a record sets on itself, checked against the vocabulary.
///
/// The keys are read off the record rather than from a fixed list, so a flag a
/// CLI adds later is reported the first time it is met instead of being
/// invisible until somebody thinks to look for it. An unknown flag never
/// excludes a record: reporting is the point, and guessing that a new flag
/// means "not conversation" would lose turns on the strength of a guess.
fn record_is_excluded_by_flag(
    value: &serde_json::Value,
    provider: CliProvider,
    summary: &mut RestoreClassification,
) -> bool {
    let Some(fields) = value.as_object() else {
        return false;
    };
    let mut excluded = false;
    for (key, set) in fields {
        if set.as_bool() != Some(true) || !key.starts_with("is") {
            continue;
        }
        match transcript_class(provider, TranscriptLayer::Flag, key) {
            Some(TranscriptClass::Operational) => excluded = true,
            Some(_) => {}
            // An unknown flag never excludes, so the record it sits on goes on
            // to be read. Whether it then crosses is not decided here and not
            // decided by the flag: the record can still hold nothing readable.
            // Deferred rather than called carried, which it was until round 2
            // of this change's review found a `message.content` of `[]` under
            // an unknown flag being reported as delivered.
            None => summary.defer_unclassified_kind(provider, key),
        }
    }
    excluded
}

/// Read one record from Antigravity's per-conversation transcript. Its records
/// are typed by origin rather than by role, so a record is keyed `SOURCE/TYPE`
/// and `TRANSCRIPT_VOCABULARY` decides which of those pairs are conversation.
///
/// `MODEL/GENERIC` is one of them. It carries tool results — generated images,
/// fetched pages, written files — and outnumbers the planner's own responses in
/// real conversations, so treating it as trace lost most of the evidence the
/// model had been reasoning about.
fn antigravity_transcript_record(
    value: &serde_json::Value,
    summary: &mut RestoreClassification,
) -> RecordOutcome {
    let provider = CliProvider::Gemini;
    let (Some(source), Some(record_type)) = (
        value.get("source").and_then(|value| value.as_str()),
        value.get("type").and_then(|value| value.as_str()),
    ) else {
        return unclassified_record(provider, "record-without-source-or-type", value, summary);
    };
    let kind = format!("{source}/{record_type}");
    match transcript_class(provider, TranscriptLayer::Record, &kind) {
        Some(TranscriptClass::Operational) => return RecordOutcome::Operational,
        Some(_) => {}
        None => return unclassified_record(provider, &kind, value, summary),
    }

    if source == "USER_EXPLICIT" {
        let request = value
            .get("content")
            .and_then(|value| value.as_str())
            .map(antigravity_user_request_text)
            .and_then(|request| nonempty_transcript_text(&request));
        return match request {
            Some(text) => RecordOutcome::Turn("user", text),
            None => RecordOutcome::Empty,
        };
    }

    let mut chunks = Vec::new();
    if let Some(text) = value.get("content").and_then(|value| value.as_str()) {
        if !text.trim().is_empty() {
            // A tool's output also carries agy's instructions to its own model.
            // Unmarked, the destination reads them as words it said itself.
            if kind == ANTIGRAVITY_TOOL_RESULT_RECORD {
                chunks.push(format!("[Tool result]\n{text}"));
            } else {
                chunks.push(text.to_owned());
            }
        }
    }
    // The model's reasoning rides on the record that produced it rather than in
    // a block of its own. It crosses as attributed text like every other
    // provider's reasoning does.
    if matches!(
        transcript_class(provider, TranscriptLayer::Block, "thinking"),
        Some(TranscriptClass::Reasoning)
    ) {
        if let Some(thinking) = value
            .get("thinking")
            .and_then(|value| value.as_str())
            .and_then(nonempty_transcript_text)
        {
            summary.reasoning_fragments += 1;
            chunks.push(format!("{RESTORED_REASONING_LABEL}\n{thinking}"));
        }
    }
    let no_tool_calls = Vec::new();
    for call in value
        .get("tool_calls")
        .and_then(|calls| calls.as_array())
        .unwrap_or(&no_tool_calls)
    {
        let name = call
            .get("name")
            .and_then(|value| value.as_str())
            .unwrap_or("unnamed tool");
        let arguments = call
            .get("args")
            .map(|value| serde_json::to_string(value).unwrap_or_default())
            .unwrap_or_default();
        chunks.push(format!("[Tool call: {name}]\n{arguments}"));
    }
    match nonempty_transcript_text(&chunks.join("\n\n")) {
        Some(text) => RecordOutcome::Turn("assistant", text),
        None => RecordOutcome::Empty,
    }
}

/// Antigravity wraps the submitted request in `<USER_REQUEST>` and appends its
/// own metadata blocks after it. Only the request itself is part of the
/// conversation; the appended blocks describe the local environment of a
/// session that is not being resumed.
///
/// Which wrapper holds the request is read from `TRANSCRIPT_VOCABULARY` rather
/// than written here, so the tag cannot be renamed in one place and left in the
/// other.
pub(crate) fn antigravity_user_request_text(content: &str) -> String {
    for tag in transcript_wrappers(CliProvider::Gemini, TranscriptClass::Conversation) {
        let open = format!("<{tag}>");
        let Some((_, body)) = content.split_once(&open) else {
            continue;
        };
        // An unterminated wrapper still opened the request: everything after it
        // is the request, because the appended metadata blocks come later.
        return body
            .split_once(&format!("</{tag}>"))
            .map(|(request, _)| request)
            .unwrap_or(body)
            .trim()
            .to_owned();
    }
    content.to_owned()
}

/// One projected turn as the item Codex's app server accepts. The
/// `operon-import-N` id is preserved by Codex, which is what lets the
/// verification pass match a persisted item back to the turn it came from.
#[cfg(test)]
pub(crate) fn codex_import_item(role: &str, text: &str, index: usize) -> serde_json::Value {
    let content_type = if role == "user" {
        "input_text"
    } else {
        "output_text"
    };
    serde_json::json!({
        "type": "message",
        "id": format!("operon-import-{index}"),
        "role": role,
        "content": [{
            "type": content_type,
            "text": text,
        }],
    })
}

/// Read one record from a Claude Code conversation file.
///
/// The record's `type` decides whether it is looked at, the flags it sets on
/// itself decide whether it is excluded, and the blocks inside its message
/// decide what crosses. All three questions are answered by
/// `TRANSCRIPT_VOCABULARY`, which is why a record type Claude Code adds after
/// this build now arrives as a reported unclassified fragment rather than as
/// silence.
fn claude_transcript_record(
    value: &serde_json::Value,
    summary: &mut RestoreClassification,
) -> RecordOutcome {
    let provider = CliProvider::Claude;
    let Some(record_type) = value.get("type").and_then(|value| value.as_str()) else {
        return unclassified_record(provider, "record-without-type", value, summary);
    };
    match transcript_class(provider, TranscriptLayer::Record, record_type) {
        Some(TranscriptClass::Operational) => return RecordOutcome::Operational,
        Some(_) => {}
        None => return unclassified_record(provider, record_type, value, summary),
    }
    let role = match record_type {
        "user" => "user",
        _ => "assistant",
    };
    if record_is_excluded_by_flag(value, provider, summary) {
        return RecordOutcome::Operational;
    }
    // Most conversation records keep their text in `message.content`. A
    // `summary` record does not — it carries the text standing in for the turns
    // a compaction or a resume replaced — so read the record itself rather than
    // calling it empty and losing everything before the compaction.
    let text = match value
        .get("message")
        .and_then(|message| message.get("content"))
    {
        Some(content) => classified_content_text(content, provider, summary),
        None => record_text(value),
    };
    let Some(text) = text else {
        return RecordOutcome::Empty;
    };
    if role == "assistant" {
        return RecordOutcome::Turn(role, text);
    }
    match claude_user_text_without_cli_plumbing(&text) {
        Some(text) => RecordOutcome::Turn(role, text),
        None => RecordOutcome::Empty,
    }
}

/// Claude Code wraps its own terminal plumbing into user messages: the caveat
/// it prepends to locally-run commands, the command's stdout, subagent task
/// notifications, and the expansion of a typed slash command. Restoring those
/// verbatim fills another CLI's conversation with a third CLI's internals, so
/// keep only what the person actually said — including the slash command they
/// typed, rendered the way they typed it.
///
/// Which wrappers are the person's and which are the harness's is read from
/// `TRANSCRIPT_VOCABULARY`. The list used to be written here, which meant a tag
/// could be classified in one place and stripped in the other.
pub(crate) fn claude_user_text_without_cli_plumbing(text: &str) -> Option<String> {
    let provider = CliProvider::Claude;
    let command = tagged_block_text(text, "command-name").map(|name| {
        match tagged_block_text(text, "command-args").filter(|args| !args.is_empty()) {
            Some(arguments) => format!("{name} {arguments}"),
            None => name,
        }
    });
    let mut remainder = text.to_owned();
    // Both classes are removed from the remainder: the person's own wrappers
    // have already been read out into `command`, so leaving them in would
    // restore the typed command twice.
    for tag in transcript_wrappers(provider, TranscriptClass::Operational)
        .chain(transcript_wrappers(provider, TranscriptClass::Conversation))
    {
        remainder = remove_tagged_blocks(&remainder, tag);
    }
    let remainder = remainder.trim();
    let restored = match (command, remainder.is_empty()) {
        (Some(command), true) => command,
        (Some(command), false) => format!("{command}\n{remainder}"),
        (None, _) => remainder.to_owned(),
    };
    nonempty_transcript_text(&restored)
}

/// Read the contents of the first `<tag>…</tag>` block. Both Claude Code and
/// Codex wrap what a person said inside their own tagged blocks, so the same
/// reader recovers it from either.
pub(crate) fn tagged_block_text(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(text[start..end].trim().to_owned())
}

/// Remove every `<tag>…</tag>` block. An unterminated block is removed to the
/// end of the message: a truncated wrapper is still not conversation.
pub(crate) fn remove_tagged_blocks(text: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(&open) {
        out.push_str(&rest[..start]);
        rest = match rest[start..].find(&close) {
            Some(end) => &rest[start + end + close.len()..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

/// Read one record from a Codex rollout.
///
/// Codex nests twice: a record type, then a payload type inside it. Both are
/// classified, so `reasoning` — the most numerous payload in real sessions, by
/// a wide margin over `message` — now crosses as attributed text instead of
/// falling off the end of a match.
fn codex_transcript_record(
    value: &serde_json::Value,
    summary: &mut RestoreClassification,
) -> RecordOutcome {
    let provider = CliProvider::Codex;
    let Some(record_type) = value.get("type").and_then(|value| value.as_str()) else {
        summary.count_unclassified_kind(
            provider,
            "record-without-type",
            UnclassifiedOutcome::Dropped,
        );
        return RecordOutcome::Unclassified;
    };
    match transcript_class(provider, TranscriptLayer::Record, record_type) {
        Some(TranscriptClass::Operational) => return RecordOutcome::Operational,
        Some(_) => {}
        None => return unclassified_record(provider, record_type, value, summary),
    }
    let Some(payload) = value.get("payload") else {
        return RecordOutcome::Empty;
    };
    let Some(payload_type) = payload.get("type").and_then(|value| value.as_str()) else {
        summary.count_unclassified_kind(
            provider,
            "payload-without-type",
            UnclassifiedOutcome::Dropped,
        );
        return RecordOutcome::Unclassified;
    };
    let class = match transcript_class(provider, TranscriptLayer::Payload, payload_type) {
        Some(TranscriptClass::Operational) => return RecordOutcome::Operational,
        Some(class) => class,
        None => return unclassified_record(provider, payload_type, payload, summary),
    };
    if class == TranscriptClass::Reasoning {
        // Codex records reasoning as summary text plus, in stateless mode, an
        // `encrypted_content` blob the vocabulary marks operational: it is
        // sealed under OpenAI's organisation key and decodes nowhere else.
        return match codex_reasoning_text(payload) {
            Some(text) => {
                summary.reasoning_fragments += 1;
                RecordOutcome::Turn("assistant", format!("{RESTORED_REASONING_LABEL}\n{text}"))
            }
            None => RecordOutcome::Empty,
        };
    }
    let rendered = match payload_type {
        "message" => {
            // A conversation has two participants. Codex also addresses the
            // model as `developer` and `system`, which is the harness talking,
            // and the destination loads its own.
            let declared = payload
                .get("role")
                .and_then(|value| value.as_str())
                .unwrap_or("assistant");
            match transcript_class(provider, TranscriptLayer::Role, declared) {
                Some(TranscriptClass::Operational) => return RecordOutcome::Operational,
                Some(_) => {}
                // An unknown role does not stop the message, but it does not
                // deliver it either — `content` may be absent two lines below,
                // and then nothing crossed. Deferred to the record's outcome.
                None => summary.defer_unclassified_kind(provider, declared),
            }
            let role = if declared == "user" {
                "user"
            } else {
                "assistant"
            };
            let Some(content) = payload.get("content") else {
                return RecordOutcome::Empty;
            };
            let Some(text) = classified_content_text(content, provider, summary) else {
                return RecordOutcome::Empty;
            };
            if role == "assistant" {
                Some(("assistant", text))
            } else {
                codex_user_text_without_cli_plumbing(&text).map(|text| ("user", text))
            }
        }
        // Codex uses these records for messages between collaborating agents.
        // They are model-written conversation, not transcript housekeeping,
        // and omitting them makes a restored delegated task lose its context.
        "agent_message" => payload
            .get("content")
            .and_then(|content| classified_content_text(content, provider, summary))
            .map(|text| ("assistant", text)),
        // Tool calls and their outputs are response items in their own right,
        // rather than content blocks inside an assistant message. Preserve the
        // readable text in order so a restored CLI receives the same evidence
        // and decisions as the source conversation.
        "function_call"
        | "custom_tool_call"
        | "web_search_call"
        | "image_generation_call"
        | "tool_search_call" => codex_tool_call_text(payload).map(|text| ("assistant", text)),
        "function_call_output" | "custom_tool_call_output" | "tool_search_output" => {
            codex_tool_output_text(payload).map(|text| ("assistant", text))
        }
        // Classified as conversation but with no renderer of its own yet. It is
        // still carried: the vocabulary said it belongs in the conversation.
        _ => record_text(payload).map(|text| ("assistant", text)),
    };
    match rendered {
        Some((role, text)) => RecordOutcome::Turn(role, text),
        None => RecordOutcome::Empty,
    }
}

/// The readable part of a Codex reasoning item. Its summary is a list of
/// sections, each with its own text; the encrypted blob beside them is not
/// readable anywhere but inside OpenAI.
fn codex_reasoning_text(payload: &serde_json::Value) -> Option<String> {
    let mut chunks = Vec::new();
    for field in ["summary", "content"] {
        let Some(parts) = payload.get(field).and_then(|value| value.as_array()) else {
            continue;
        };
        for part in parts {
            let text = part
                .get("text")
                .and_then(|value| value.as_str())
                .or_else(|| part.as_str());
            if let Some(text) = text.filter(|text| !text.trim().is_empty()) {
                chunks.push(text.to_owned());
            }
        }
    }
    nonempty_transcript_text(&chunks.join("\n\n"))
}

/// Codex does not name every call the same way: `function_call` carries a
/// `name` and `arguments`, while `tool_search_call` carries neither and puts
/// its query in `arguments` alone. The payload type is the fallback name, so a
/// call the vocabulary classifies as conversation always crosses as one rather
/// than disappearing for want of a field.
pub(crate) fn codex_tool_call_text(payload: &serde_json::Value) -> Option<String> {
    let name = payload
        .get("name")
        .and_then(|value| value.as_str())
        .or_else(|| payload.get("type").and_then(|value| value.as_str()))
        .unwrap_or("unnamed tool");
    let input = payload
        .get("arguments")
        .or_else(|| payload.get("input"))
        .map(transcript_json_value_text)
        .unwrap_or_default();
    nonempty_transcript_text(&format!("[Tool call: {name}]\n{input}"))
}

pub(crate) fn codex_tool_output_text(payload: &serde_json::Value) -> Option<String> {
    let output = payload
        .get("output")
        .or_else(|| payload.get("tools"))
        .map(transcript_json_value_text)
        .unwrap_or_default();
    nonempty_transcript_text(&format!("[Tool result]\n{output}"))
}

/// Tool APIs use strings for some inputs and typed content blocks for others.
/// Prefer a readable content rendering, then retain structured values as JSON
/// instead of silently dropping a tool record whose schema has evolved.
pub(crate) fn transcript_json_value_text(value: &serde_json::Value) -> String {
    transcript_message_content_text(value).unwrap_or_else(|| match value {
        serde_json::Value::String(text) => text.to_owned(),
        value => serde_json::to_string(value).unwrap_or_default(),
    })
}

/// Codex sends itself a good deal of its own harness as `user` messages: the
/// session's setup, hook output, interruption notices, and the goal scaffolding
/// it wraps around a standing objective. None of it is what the person said, so
/// keep only the request itself — including the objective inside the goal
/// block, which is the one part of it a person wrote.
pub(crate) fn codex_user_text_without_cli_plumbing(text: &str) -> Option<String> {
    if is_codex_session_setup_message(text) {
        return None;
    }
    if text.trim_start().starts_with(CODEX_GOAL_CONTEXT_MARKER) {
        // The one part of the goal scaffolding a person wrote. Which wrapper
        // holds it is the vocabulary's answer, not a literal repeated here.
        return transcript_wrappers(CliProvider::Codex, TranscriptClass::Conversation)
            .find_map(|tag| tagged_block_text(text, tag))
            .and_then(|objective| nonempty_transcript_text(&objective));
    }
    nonempty_transcript_text(text)
}

/// Codex opens a conversation by sending itself the session's setup as `user`
/// messages, and keeps adding operational ones as it runs. They describe the
/// machine the session ran on and what its own harness did, not anything the
/// person said, so restoring them elsewhere would put another CLI's internals
/// into the conversation.
///
/// The tags come from `TRANSCRIPT_VOCABULARY`, so the set this recognizes and
/// the set the table declares operational cannot drift apart.
pub(crate) fn is_codex_session_setup_message(text: &str) -> bool {
    let text = text.trim_start();
    transcript_wrappers(CliProvider::Codex, TranscriptClass::Operational).any(|tag| {
        // A tag can carry attributes — `hook_prompt` always records a
        // `hook_run_id`. Both forms are matched so the tag name alone cannot
        // swallow a message that merely starts with a longer word.
        text.starts_with(&format!("<{tag}>")) || text.starts_with(&format!("<{tag} "))
    })
}

/// Render one message's content, consulting `TRANSCRIPT_VOCABULARY` for every
/// block inside it.
///
/// The plain renderer beside this one keeps only blocks that carry a `text`
/// field, which is how every `thinking` block Claude Code wrote — about as many
/// as its text blocks — left the conversation without a trace. Here a block's
/// kind decides: conversation crosses as itself, reasoning crosses labelled,
/// operational is dropped by declaration, and a kind nobody has classified
/// crosses under a label naming it.
pub(crate) fn classified_content_text(
    content: &serde_json::Value,
    provider: CliProvider,
    summary: &mut RestoreClassification,
) -> Option<String> {
    let serde_json::Value::Array(parts) = content else {
        // A bare string is the whole message; there are no blocks to classify.
        return transcript_message_content_text(content);
    };
    let mut chunks = Vec::new();
    for part in parts {
        let Some(block_type) = part.get("type").and_then(|value| value.as_str()) else {
            // No discriminator to classify by. Fall back to the plain renderer
            // rather than inventing a kind name for it.
            if let Some(text) = transcript_message_content_text(part) {
                chunks.push(text);
            }
            continue;
        };
        match transcript_class(provider, TranscriptLayer::Block, block_type) {
            Some(TranscriptClass::Operational) => {}
            Some(TranscriptClass::Reasoning) => {
                if let Some(text) = transcript_block_text(part) {
                    summary.reasoning_fragments += 1;
                    chunks.push(format!("{RESTORED_REASONING_LABEL}\n{text}"));
                }
            }
            Some(TranscriptClass::Conversation) => {
                if let Some(text) = transcript_block_text(part) {
                    chunks.push(text);
                }
            }
            None => {
                // Both arms push something, so an unknown block always crosses:
                // with its text when it has one, and otherwise as the bare
                // label, which is still the fact that the block existed. This is
                // the one unclassified site where "nothing readable" does not
                // mean "nothing carried".
                summary.count_unclassified_kind(provider, block_type, UnclassifiedOutcome::Carried);
                let label = unclassified_label(provider, block_type);
                match transcript_block_text(part) {
                    Some(text) => chunks.push(format!("{label}\n{text}")),
                    None => chunks.push(label),
                }
            }
        }
    }
    nonempty_transcript_text(&chunks.join("\n\n"))
}

/// The readable text of one content block, whatever shape it takes.
///
/// A block need not carry a `text` field: `thinking` carries `thinking`,
/// `tool_use` carries a name and an input, and an `image` carries bytes that
/// cannot cross at all. A client that assumed `text` was always there is the
/// documented way this kind of reader breaks, so every known carrier is tried
/// and a block with none still yields the fact that it existed.
fn transcript_block_text(part: &serde_json::Value) -> Option<String> {
    // The type decides first. A `tool_result` also carries a `content` field,
    // so reading fields before types would return the result's text stripped of
    // the `[Tool result]` marker that says what it is.
    match part.get("type").and_then(|value| value.as_str()) {
        Some("tool_use" | "function_call") => {
            let name = part
                .get("name")
                .and_then(|value| value.as_str())
                .unwrap_or("unnamed tool");
            let input = part
                .get("input")
                .or_else(|| part.get("arguments"))
                .map(|value| serde_json::to_string(value).unwrap_or_default())
                .unwrap_or_default();
            return Some(format!("[Tool call: {name}]\n{input}"));
        }
        Some("tool_result" | "function_call_output") => {
            return part
                .get("content")
                .or_else(|| part.get("output"))
                .and_then(transcript_message_content_text)
                .map(|result| format!("[Tool result]\n{result}"));
        }
        _ => {}
    }
    for field in ["text", "thinking", "content", "summary"] {
        let value = part.get(field);
        if let Some(text) = value.and_then(|value| value.as_str()) {
            if !text.trim().is_empty() {
                return Some(text.to_owned());
            }
        }
        if let Some(text) = value.and_then(transcript_message_content_text) {
            return Some(text);
        }
    }
    // An image, a reference, a citation: it cannot cross as itself, so what
    // crosses is that it was there. Losing that is worse than losing the bytes,
    // because the turns around it stop making sense.
    part.get("type")
        .and_then(|value| value.as_str())
        .map(|other| format!("[{other}]"))
}

/// Render text and tool context from one provider message without including
/// unrelated top-level transcript records. Tool calls/results remain visible
/// to the destination model, while ordinary messages stay human-readable.
pub(crate) fn transcript_message_content_text(content: &serde_json::Value) -> Option<String> {
    match content {
        serde_json::Value::String(text) => nonempty_transcript_text(text),
        serde_json::Value::Array(parts) => {
            let mut chunks = Vec::new();
            for part in parts {
                if let Some(text) = part.get("text").and_then(|value| value.as_str()) {
                    if !text.trim().is_empty() {
                        chunks.push(text.to_owned());
                    }
                    continue;
                }
                match part.get("type").and_then(|value| value.as_str()) {
                    Some("tool_use" | "function_call") => {
                        let name = part
                            .get("name")
                            .and_then(|value| value.as_str())
                            .unwrap_or("unnamed tool");
                        let input = part
                            .get("input")
                            .or_else(|| part.get("arguments"))
                            .map(|value| serde_json::to_string(value).unwrap_or_default())
                            .unwrap_or_default();
                        chunks.push(format!("[Tool call: {name}]\n{input}"));
                    }
                    Some("tool_result" | "function_call_output") => {
                        let result = part
                            .get("content")
                            .or_else(|| part.get("output"))
                            .and_then(transcript_message_content_text)
                            .unwrap_or_default();
                        if !result.trim().is_empty() {
                            chunks.push(format!("[Tool result]\n{result}"));
                        }
                    }
                    _ => {}
                }
            }
            nonempty_transcript_text(&chunks.join("\n\n"))
        }
        _ => None,
    }
}

pub(crate) fn nonempty_transcript_text(text: &str) -> Option<String> {
    (!text.trim().is_empty()).then(|| text.to_owned())
}

/// Codex allocates native conversation IDs internally. Its first prompt carries
/// a per-launch opaque tracking token, so concurrent launches cannot be
/// correlated by a duplicate task or an imprecise filesystem timestamp.
pub(crate) fn resolve_codex_session_after_launch(
    project: &Path,
    tracking_token: &str,
) -> UiResult<CliSession> {
    for delay_ms in NATIVE_RESOLUTION_DELAYS_MS {
        if delay_ms > 0 {
            thread::sleep(Duration::from_millis(delay_ms));
        }
        let scan = scan_codex_cli_sessions_for_resolution(project);
        let matches = scan
            .sessions
            .into_iter()
            .filter(|session| {
                matches_native_session_for_launch(session, CliProvider::Codex, tracking_token)
            })
            .collect::<Vec<_>>();
        match unique_native_session_match(matches)? {
            Some(session) => return Ok(session),
            None => thread::sleep(Duration::from_millis(500)),
        }
    }
    Err(tf!(
        "{p0} は約 15 秒以内に対応するローカルセッション記録を書き込みませんでした",
        p0 = CliProvider::Codex.label()
    ))
}

/// Codex writes no transcript at all until its first turn, and only that turn
/// can carry the launch token, so a terminal launched with a blank goal has
/// neither a token nor a file to resolve against. Waiting on one would only
/// report a failure the user cannot act on; the conversation is recovered by
/// its start time when a restore or resume actually needs the ID.
pub(crate) fn codex_launch_can_be_resolved(goal: &str, session_id: Uuid) -> bool {
    goal.contains(&native_tracking_token(session_id))
}

/// Antigravity records the current workspace and provider-owned conversation
/// ID in its local history after the first turn starts. Unlike Codex, it has
/// no caller-supplied new-session ID, so select only one conversation created
/// for this project at or after this managed launch. Ambiguity fails closed.
/// A resolver must fail closed: choosing either candidate would attach a
/// conversation that may belong to another launch.
pub(crate) fn unique_native_session_match(
    matches: Vec<CliSession>,
) -> UiResult<Option<CliSession>> {
    match matches.as_slice() {
        [] => Ok(None),
        [session] => Ok(Some(session.clone())),
        _ => Err(
            tr("この起動トークンを持つ Codex 履歴が複数あります。会話 ID を一意に特定できないため、中止します。")
                .into(),
        ),
    }
}

pub(crate) fn matches_native_session_for_launch(
    session: &CliSession,
    provider: CliProvider,
    tracking_token: &str,
) -> bool {
    session.provider == provider
        && session
            .last_user_message
            .as_ref()
            .is_some_and(|message| message.contains(tracking_token))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OpenCodeReadError {
    TooLarge(String),
    NotFound(String),
    Transient(String),
}

impl OpenCodeReadError {
    fn into_message(self) -> String {
        match self {
            Self::TooLarge(message) | Self::NotFound(message) | Self::Transient(message) => message,
        }
    }
}

fn is_missing_table_error(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(_, Some(msg)) if msg.contains("no such table")
    ) || error.to_string().contains("no such table")
}

fn is_transient_sqlite_error(error: &rusqlite::Error) -> bool {
    match error {
        rusqlite::Error::SqliteFailure(ffi, _) => matches!(
            ffi.code,
            rusqlite::ErrorCode::DatabaseBusy
                | rusqlite::ErrorCode::DatabaseLocked
                | rusqlite::ErrorCode::SystemIoFailure
                | rusqlite::ErrorCode::OperationInterrupted
                | rusqlite::ErrorCode::CannotOpen
        ),
        _ => false,
    }
}

fn classify_opencode_sqlite_error(error: rusqlite::Error) -> OpenCodeReadError {
    let message = error.to_string();
    if is_transient_sqlite_error(&error) {
        OpenCodeReadError::Transient(message)
    } else {
        OpenCodeReadError::NotFound(message)
    }
}

fn opencode_database_missing_message(database: &Path) -> String {
    tf!(
        "OpenCode のデータベース {p0} が見つかりません。",
        p0 = database.display()
    )
}

fn opencode_database_open_error_message(database: &Path, error: &rusqlite::Error) -> String {
    tf!(
        "OpenCode のデータベース {p0} を開けません: {error}",
        error = error,
        p0 = database.display()
    )
}

fn opencode_conversation_missing_message(session_id: &str) -> String {
    tf!(
        "OpenCode のデータベースに会話 {id} が見つかりません。",
        id = session_id
    )
}

fn opencode_record_limit_message() -> String {
    tf!(
        "この会話は {TRANSCRIPT_FILE_LINE_LIMIT} 件を超える記録を含むため、Operon は一度に復元できません。",
        TRANSCRIPT_FILE_LINE_LIMIT = TRANSCRIPT_FILE_LINE_LIMIT
    )
}

fn opencode_bytes_limit_message() -> String {
    tf!(
        "この会話は {p0} MiB を超えるターンを含むため、Operon は一度に復元できません。",
        p0 = TRANSCRIPT_FILE_MAX_BYTES / (1024 * 1024)
    )
}

fn opencode_snapshot_transcript_record(
    value: &serde_json::Value,
    summary: &mut RestoreClassification,
) -> RecordOutcome {
    if value.get("type").and_then(|v| v.as_str()) == Some("opencode_turn") {
        let role = match value.get("role").and_then(|v| v.as_str()) {
            Some("user") => "user",
            Some("assistant") => "assistant",
            _ => return RecordOutcome::Empty,
        };
        return match value
            .get("text")
            .and_then(|v| v.as_str())
            .and_then(nonempty_transcript_text)
        {
            Some(text) => RecordOutcome::Turn(role, text),
            None => RecordOutcome::Empty,
        };
    }
    unclassified_record(
        CliProvider::OpenCode,
        "unsupported-provider",
        value,
        summary,
    )
}

fn materialize_opencode_transcript(
    turns: &[(&'static str, String)],
    archive_root: &Path,
    import_id: Uuid,
) -> Result<PathBuf> {
    let import_directory = archive_root.join(import_id.to_string());
    create_private_directory(archive_root).with_context(|| {
        tf!(
            "共有セッションフォルダ {p0} の作成",
            p0 = archive_root.display()
        )
    })?;
    create_private_directory(&import_directory).with_context(|| {
        tf!(
            "共有セッションフォルダ {p0} の作成",
            p0 = import_directory.display()
        )
    })?;
    let destination = import_directory.join(SHARED_SESSION_SNAPSHOT_FILE_NAME);
    let temporary = import_directory.join(format!(".source.jsonl.tmp-{}", Uuid::new_v4()));
    let write_result = (|| -> Result<()> {
        let mut destination_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(SHARED_SESSION_FILE_MODE)
            .open(&temporary)
            .with_context(|| tf!("履歴スナップショット {p0} の作成", p0 = temporary.display()))?;
        for (role, text) in turns {
            let line = serde_json::json!({
                "type": "opencode_turn",
                "role": role,
                "text": text,
            });
            let encoded = serde_json::to_string(&line)?;
            writeln!(destination_file, "{encoded}")?;
        }
        destination_file
            .sync_all()
            .with_context(|| tf!("履歴スナップショット {p0} の同期", p0 = temporary.display()))?;
        drop(destination_file);
        fs::rename(&temporary, &destination).with_context(|| {
            tf!(
                "履歴スナップショット {p0} の確定",
                p0 = destination.display()
            )
        })?;
        fs::File::open(&import_directory)
            .and_then(|directory| directory.sync_all())
            .with_context(|| {
                tf!(
                    "共有セッションフォルダ {p0} の同期",
                    p0 = import_directory.display()
                )
            })?;
        Ok(())
    })();
    if write_result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    write_result.map(|()| destination)
}

fn open_opencode_readonly_classified(
    database: &Path,
) -> std::result::Result<rusqlite::Connection, OpenCodeReadError> {
    if !database.is_file() {
        return Err(OpenCodeReadError::NotFound(
            opencode_database_missing_message(database),
        ));
    }
    let connection = rusqlite::Connection::open_with_flags(
        database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| {
        let message = opencode_database_open_error_message(database, &error);
        if is_transient_sqlite_error(&error) {
            OpenCodeReadError::Transient(message)
        } else {
            OpenCodeReadError::NotFound(message)
        }
    })?;
    let _ = connection.busy_timeout(Duration::from_millis(500));
    Ok(connection)
}

fn open_opencode_readonly(database: &Path) -> UiResult<rusqlite::Connection> {
    open_opencode_readonly_classified(database).map_err(OpenCodeReadError::into_message)
}

fn opencode_session_exists_with_connection(
    connection: &rusqlite::Connection,
    session_id: &str,
) -> std::result::Result<bool, OpenCodeReadError> {
    for query in [
        "SELECT 1 FROM session_v2 WHERE id = ?1 LIMIT 1",
        "SELECT 1 FROM session WHERE id = ?1 LIMIT 1",
    ] {
        match connection.query_row(query, rusqlite::params![session_id], |_| Ok(())) {
            Ok(()) => return Ok(true),
            Err(rusqlite::Error::QueryReturnedNoRows) => continue,
            Err(error) if is_missing_table_error(&error) => continue,
            Err(error) => return Err(classify_opencode_sqlite_error(error)),
        }
    }
    Ok(false)
}

/// Returns `(updated_secs, message_bytes)` for a single OpenCode session
/// without consulting the shared `opencode.db` filesystem `mtime` or total
/// database file size.
pub(crate) fn read_opencode_session_stamp_in(
    database: &Path,
    session_id: &str,
) -> Option<(u64, u64)> {
    if !is_safe_cli_session_id(session_id) {
        return None;
    }
    let connection = open_opencode_readonly(database).ok()?;
    let mut updated_raw: Option<i64> = None;
    for query in [
        "SELECT time_updated FROM session_v2 WHERE id = ?1 LIMIT 1",
        "SELECT time_updated FROM session WHERE id = ?1 LIMIT 1",
    ] {
        if let Ok(value) = connection.query_row(query, rusqlite::params![session_id], |row| {
            row.get::<_, i64>(0)
        }) {
            updated_raw = Some(value);
            break;
        }
    }
    let updated_secs = normalize_opencode_epoch(updated_raw?);
    if let Ok((sum_bytes, count)) = connection.query_row(
        "SELECT COALESCE(SUM(LENGTH(data)), 0), COUNT(*) FROM session_message WHERE session_id = ?1",
        rusqlite::params![session_id],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
    ) {
        if count > 0 {
            let size = (sum_bytes.max(0) as u64).saturating_add(count.max(0) as u64);
            return Some((updated_secs, size));
        }
    }
    let msg_stats = connection
        .query_row(
            "SELECT COALESCE(SUM(LENGTH(data)), 0), COUNT(*) FROM message WHERE session_id = ?1",
            rusqlite::params![session_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )
        .unwrap_or((0, 0));
    let part_stats = connection
        .query_row(
            "SELECT COALESCE(SUM(LENGTH(data)), 0), COUNT(*) FROM part WHERE session_id = ?1",
            rusqlite::params![session_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )
        .unwrap_or((0, 0));
    let total = (msg_stats.0.max(0) as u64)
        .saturating_add(msg_stats.1.max(0) as u64)
        .saturating_add(part_stats.0.max(0) as u64)
        .saturating_add(part_stats.1.max(0) as u64);
    Some((updated_secs, total))
}

/// Resolves `database` if `session_id` exists inside it, allowing managed or
/// resumed OpenCode sessions without a stored per-session transcript path to
/// locate their SQLite history for zero-cost handoff.
pub(crate) fn opencode_db_path_for_session_in(
    database: &Path,
    session_id: &str,
) -> Option<PathBuf> {
    read_opencode_session_stamp_in(database, session_id).map(|_| database.to_path_buf())
}

/// Resolves the active OpenCode database path (`$OPENCODE_DB` or
/// `~/.local/share/opencode/opencode.db`) when `session_id` exists in it.
pub(crate) fn opencode_db_path_for_session(session_id: &str) -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let database = opencode_database_path(&home);
    opencode_db_path_for_session_in(&database, session_id)
}

pub(crate) type OpenCodeConversation = (Vec<(&'static str, String)>, RestoreClassification);

/// Reads all turns of `session_id` directly from OpenCode's SQLite store,
/// distinguishing oversized conversations (`TooLarge`), missing sessions or
/// databases (`NotFound`), and transient SQLite errors such as `SQLITE_BUSY`
/// or `SQLITE_LOCKED` (`Transient`).
pub(crate) fn read_opencode_conversation_classified_in(
    database: &Path,
    session_id: &str,
) -> std::result::Result<OpenCodeConversation, OpenCodeReadError> {
    if !is_safe_cli_session_id(session_id) {
        return Err(OpenCodeReadError::NotFound(
            tr("OpenCode のセッション ID が不正です。").into(),
        ));
    }
    let connection = open_opencode_readonly_classified(database)?;
    let mut turns = Vec::new();
    let mut summary = RestoreClassification::default();
    let mut retained_bytes = 0_u64;
    let mut saw_v2_rows = false;

    match connection.prepare(
        "SELECT type, data FROM session_message WHERE session_id = ?1 ORDER BY seq ASC, time_created ASC",
    ) {
        Ok(mut stmt) => {
            let rows = stmt
                .query_map(rusqlite::params![session_id], |row| {
                    Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(classify_opencode_sqlite_error)?;
            for row in rows {
                let (msg_type, data_json) = row.map_err(classify_opencode_sqlite_error)?;
                saw_v2_rows = true;
                summary.records += 1;
                if summary.records > TRANSCRIPT_FILE_LINE_LIMIT {
                    return Err(OpenCodeReadError::TooLarge(opencode_record_limit_message()));
                }
                match opencode_message_to_outcome(
                    msg_type.as_deref(),
                    &data_json,
                    &[],
                    &mut summary,
                ) {
                    RecordOutcome::Turn(role, text) => {
                        summary.restored += 1;
                        retained_bytes = retained_bytes.saturating_add(text.len() as u64);
                        if retained_bytes > TRANSCRIPT_FILE_MAX_BYTES {
                            return Err(OpenCodeReadError::TooLarge(opencode_bytes_limit_message()));
                        }
                        turns.push((role, text));
                    }
                    RecordOutcome::Operational => summary.operational += 1,
                    RecordOutcome::Empty => summary.empty += 1,
                    RecordOutcome::Unclassified => summary.unclassified += 1,
                }
            }
        }
        Err(error) if is_missing_table_error(&error) => {}
        Err(error) => return Err(classify_opencode_sqlite_error(error)),
    }

    if !saw_v2_rows {
        let mut batched_parts: Option<HashMap<String, Vec<String>>> = None;
        match connection.prepare(
            "SELECT message_id, data FROM part WHERE session_id = ?1 ORDER BY time_created ASC",
        ) {
            Ok(mut stmt) => {
                let mut grouped: HashMap<String, Vec<String>> = HashMap::new();
                let mapped = stmt
                    .query_map(rusqlite::params![session_id], |part_row| {
                        Ok((part_row.get::<_, String>(0)?, part_row.get::<_, String>(1)?))
                    })
                    .map_err(classify_opencode_sqlite_error)?;
                for part in mapped {
                    let (message_id, data) = part.map_err(classify_opencode_sqlite_error)?;
                    grouped.entry(message_id).or_default().push(data);
                }
                batched_parts = Some(grouped);
            }
            Err(error) if is_missing_table_error(&error) => {}
            Err(_) => {}
        }
        let mut part_stmt = if batched_parts.is_none() {
            match connection
                .prepare("SELECT data FROM part WHERE message_id = ?1 ORDER BY time_created ASC")
            {
                Ok(stmt) => Some(stmt),
                Err(error) if is_missing_table_error(&error) => None,
                Err(error) => return Err(classify_opencode_sqlite_error(error)),
            }
        } else {
            None
        };
        match connection
            .prepare("SELECT id, data FROM message WHERE session_id = ?1 ORDER BY time_created ASC")
        {
            Ok(mut stmt) => {
                let rows = stmt
                    .query_map(rusqlite::params![session_id], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })
                    .map_err(classify_opencode_sqlite_error)?;
                for row in rows {
                    let (msg_id, msg_data) = row.map_err(classify_opencode_sqlite_error)?;
                    summary.records += 1;
                    if summary.records > TRANSCRIPT_FILE_LINE_LIMIT {
                        return Err(OpenCodeReadError::TooLarge(opencode_record_limit_message()));
                    }
                    let part_rows = if let Some(grouped) = batched_parts.as_mut() {
                        grouped.remove(&msg_id).unwrap_or_default()
                    } else {
                        let mut fallback_rows = Vec::new();
                        if let Some(part_stmt) = part_stmt.as_mut() {
                            let mapped = part_stmt
                                .query_map(rusqlite::params![msg_id], |part_row| {
                                    part_row.get::<_, String>(0)
                                })
                                .map_err(classify_opencode_sqlite_error)?;
                            for part in mapped {
                                fallback_rows.push(part.map_err(classify_opencode_sqlite_error)?);
                            }
                        }
                        fallback_rows
                    };
                    match opencode_message_to_outcome(None, &msg_data, &part_rows, &mut summary) {
                        RecordOutcome::Turn(role, text) => {
                            summary.restored += 1;
                            retained_bytes = retained_bytes.saturating_add(text.len() as u64);
                            if retained_bytes > TRANSCRIPT_FILE_MAX_BYTES {
                                return Err(OpenCodeReadError::TooLarge(
                                    opencode_bytes_limit_message(),
                                ));
                            }
                            turns.push((role, text));
                        }
                        RecordOutcome::Operational => summary.operational += 1,
                        RecordOutcome::Empty => summary.empty += 1,
                        RecordOutcome::Unclassified => summary.unclassified += 1,
                    }
                }
            }
            Err(error) if is_missing_table_error(&error) => {}
            Err(error) => return Err(classify_opencode_sqlite_error(error)),
        }
    }

    if summary.records == 0 && !opencode_session_exists_with_connection(&connection, session_id)? {
        return Err(OpenCodeReadError::NotFound(
            opencode_conversation_missing_message(session_id),
        ));
    }

    Ok((turns, summary))
}

/// Reads all turns of `session_id` directly from OpenCode's SQLite store,
/// supporting both `session_v2`/`session_message` and legacy
/// `session`/`message`/`part` schemas.
pub(crate) fn read_opencode_conversation_in(
    database: &Path,
    session_id: &str,
) -> UiResult<(Vec<(&'static str, String)>, RestoreClassification)> {
    read_opencode_conversation_classified_in(database, session_id)
        .map_err(OpenCodeReadError::into_message)
}

pub(crate) fn read_opencode_last_user_message_in(
    database: &Path,
    session_id: &str,
) -> Option<String> {
    if !is_safe_cli_session_id(session_id) {
        return None;
    }
    let connection = open_opencode_readonly(database).ok()?;
    read_opencode_last_user_message_with_connection(&connection, session_id)
}

pub(crate) fn read_opencode_last_user_message_with_connection(
    connection: &rusqlite::Connection,
    session_id: &str,
) -> Option<String> {
    if !is_safe_cli_session_id(session_id) {
        return None;
    }
    if let Ok(mut stmt) = connection.prepare(
        "SELECT type, data FROM session_message WHERE session_id = ?1 ORDER BY seq DESC, time_created DESC LIMIT 64",
    ) {
        if let Ok(rows) = stmt.query_map(rusqlite::params![session_id], |row| {
            Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?))
        }) {
            let mut saw_rows = false;
            for (msg_type, data_json) in rows.flatten() {
                saw_rows = true;
                let mut summary = RestoreClassification::default();
                if let RecordOutcome::Turn("user", text) =
                    opencode_message_to_outcome(msg_type.as_deref(), &data_json, &[], &mut summary)
                {
                    return Some(text);
                }
            }
            if saw_rows {
                return None;
            }
        }
    }
    let mut part_stmt = connection
        .prepare("SELECT data FROM part WHERE message_id = ?1 ORDER BY time_created ASC")
        .ok();
    if let Ok(mut stmt) = connection.prepare(
        "SELECT id, data FROM message WHERE session_id = ?1 ORDER BY time_created DESC LIMIT 64",
    ) {
        if let Ok(rows) = stmt.query_map(rusqlite::params![session_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }) {
            for (msg_id, msg_data) in rows.flatten() {
                let part_rows: Vec<String> = part_stmt
                    .as_mut()
                    .and_then(|stmt| {
                        stmt.query_map(rusqlite::params![msg_id], |part_row| {
                            part_row.get::<_, String>(0)
                        })
                        .ok()
                        .map(|iter| iter.flatten().collect())
                    })
                    .unwrap_or_default();
                let mut summary = RestoreClassification::default();
                if let RecordOutcome::Turn("user", text) =
                    opencode_message_to_outcome(None, &msg_data, &part_rows, &mut summary)
                {
                    return Some(text);
                }
            }
        }
    }
    None
}

fn opencode_message_to_outcome(
    msg_type: Option<&str>,
    data_json: &str,
    part_rows: &[String],
    summary: &mut RestoreClassification,
) -> RecordOutcome {
    let Ok(data) = serde_json::from_str::<serde_json::Value>(data_json) else {
        summary.count_unclassified_kind(
            CliProvider::OpenCode,
            "unparsable-row",
            UnclassifiedOutcome::Dropped,
        );
        return RecordOutcome::Unclassified;
    };
    let declared_role = data
        .get("role")
        .and_then(|v| v.as_str())
        .or_else(|| data.pointer("/info/role").and_then(|v| v.as_str()))
        .or_else(|| data.pointer("/message/role").and_then(|v| v.as_str()))
        .or(msg_type)
        .or_else(|| data.get("type").and_then(|v| v.as_str()));

    let role = match declared_role {
        Some("user") => Some("user"),
        Some("assistant" | "model" | "tool" | "tool_use" | "tool_result" | "reasoning") => {
            Some("assistant")
        }
        Some(
            "system" | "developer" | "step-start" | "step-finish" | "snapshot" | "patch"
            | "compaction" | "session-meta" | "metadata" | "retry",
        ) => {
            return RecordOutcome::Operational;
        }
        Some(other) => {
            let text = extract_opencode_message_text(&data, part_rows, summary);
            return match text {
                Some(text) => {
                    summary.count_unclassified_kind(
                        CliProvider::OpenCode,
                        other,
                        UnclassifiedOutcome::Carried,
                    );
                    unclassified_turn(CliProvider::OpenCode, other, &text)
                }
                None => {
                    summary.count_unclassified_kind(
                        CliProvider::OpenCode,
                        other,
                        UnclassifiedOutcome::Dropped,
                    );
                    RecordOutcome::Unclassified
                }
            };
        }
        None => {
            if data.get("summary").is_some() {
                Some("assistant")
            } else {
                let text = extract_opencode_message_text(&data, part_rows, summary);
                return match text {
                    Some(text) => {
                        summary.count_unclassified_kind(
                            CliProvider::OpenCode,
                            "message-without-role",
                            UnclassifiedOutcome::Carried,
                        );
                        unclassified_turn(CliProvider::OpenCode, "message-without-role", &text)
                    }
                    None => {
                        summary.count_unclassified_kind(
                            CliProvider::OpenCode,
                            "message-without-role",
                            UnclassifiedOutcome::Dropped,
                        );
                        RecordOutcome::Unclassified
                    }
                };
            }
        }
    };

    let Some(role) = role else {
        return RecordOutcome::Empty;
    };
    match extract_opencode_message_text(&data, part_rows, summary) {
        Some(text) => RecordOutcome::Turn(role, text),
        None => RecordOutcome::Empty,
    }
}

fn extract_opencode_message_text(
    data: &serde_json::Value,
    part_rows: &[String],
    summary: &mut RestoreClassification,
) -> Option<String> {
    let mut chunks = Vec::new();
    for raw_part in part_rows {
        let Ok(part) = serde_json::from_str::<serde_json::Value>(raw_part) else {
            continue;
        };
        extract_opencode_part_chunks(&part, summary, &mut chunks);
    }
    if chunks.is_empty() {
        if let Some(parts) = data.get("parts").and_then(|v| v.as_array()) {
            for part in parts {
                extract_opencode_part_chunks(part, summary, &mut chunks);
            }
        }
    }
    if chunks.is_empty() {
        let content = data
            .get("content")
            .or_else(|| data.pointer("/message/content"));
        if let Some(content) = content {
            match content {
                serde_json::Value::String(text) => {
                    if let Some(text) = nonempty_transcript_text(text) {
                        chunks.push(text);
                    }
                }
                serde_json::Value::Array(items) => {
                    for item in items {
                        extract_opencode_part_chunks(item, summary, &mut chunks);
                    }
                }
                _ => {}
            }
        }
    }
    if chunks.is_empty() {
        extract_opencode_part_chunks(data, summary, &mut chunks);
    }
    if chunks.is_empty() {
        if let Some(summary_text) = data.get("summary").and_then(|value| {
            value
                .as_str()
                .or_else(|| value.get("title").and_then(|v| v.as_str()))
        }) {
            if let Some(text) = nonempty_transcript_text(summary_text) {
                chunks.push(text);
            }
        }
    }
    nonempty_transcript_text(&chunks.join("\n\n"))
}

fn extract_opencode_part_chunks(
    part: &serde_json::Value,
    summary: &mut RestoreClassification,
    chunks: &mut Vec<String>,
) {
    match part.get("type").and_then(|v| v.as_str()) {
        Some("text" | "input_text" | "output_text") => {
            if let Some(text) = part
                .get("text")
                .or_else(|| part.get("content"))
                .and_then(|v| v.as_str())
                .and_then(nonempty_transcript_text)
            {
                chunks.push(text);
            }
        }
        Some("reasoning" | "thinking") => {
            if let Some(text) = part
                .get("text")
                .or_else(|| part.get("thinking"))
                .and_then(|v| v.as_str())
                .and_then(nonempty_transcript_text)
            {
                summary.reasoning_fragments += 1;
                chunks.push(format!("{RESTORED_REASONING_LABEL}\n{text}"));
            }
        }
        Some("tool" | "tool-invocation" | "tool_use" | "function_call") => {
            let name = part
                .get("tool")
                .or_else(|| part.get("toolName"))
                .or_else(|| part.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("unnamed tool");
            let input = part
                .pointer("/state/input")
                .or_else(|| part.get("input"))
                .or_else(|| part.get("args"))
                .or_else(|| part.get("arguments"))
                .map(transcript_json_value_text)
                .unwrap_or_default();
            if !input.trim().is_empty() {
                chunks.push(format!("[Tool call: {name}]\n{input}"));
            } else {
                chunks.push(format!("[Tool call: {name}]"));
            }
            let output = part
                .pointer("/state/output")
                .or_else(|| part.get("output"))
                .or_else(|| part.get("result"))
                .map(transcript_json_value_text)
                .unwrap_or_default();
            if !output.trim().is_empty() {
                chunks.push(format!("[Tool result]\n{output}"));
            }
        }
        Some("tool_result" | "tool-result" | "function_call_output") => {
            let output = part
                .get("output")
                .or_else(|| part.get("content"))
                .or_else(|| part.get("result"))
                .map(transcript_json_value_text)
                .unwrap_or_default();
            if !output.trim().is_empty() {
                chunks.push(format!("[Tool result]\n{output}"));
            }
        }
        Some("step-start" | "step-finish" | "snapshot" | "patch" | "compaction" | "retry") => {}
        Some("file" | "image") => {
            let label = part
                .get("filename")
                .or_else(|| part.get("name"))
                .and_then(|v| v.as_str())
                .filter(|name| !name.trim().is_empty())
                .map(|name| format!("[file: {name}]"))
                .unwrap_or_else(|| "[file]".to_owned());
            chunks.push(label);
        }
        _ => {
            if let Some(text) = part
                .get("text")
                .or_else(|| part.get("content"))
                .and_then(|v| v.as_str())
                .and_then(nonempty_transcript_text)
            {
                chunks.push(text);
            }
        }
    }
}
