use crate::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub(crate) enum CliProvider {
    #[default]
    Codex,
    Claude,
    Gemini,
    OpenCode,
    Grok,
}

impl CliProvider {
    pub(crate) fn agent(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Gemini => "gemini",
            Self::OpenCode => "opencode",
            Self::Grok => "grok",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex CLI",
            Self::Claude => "Claude Code",
            Self::Gemini => "Antigravity CLI",
            Self::OpenCode => "OpenCode",
            Self::Grok => "Grok Build",
        }
    }

    pub(crate) fn executable(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Gemini => ANTIGRAVITY_COMMAND,
            Self::OpenCode => "opencode",
            Self::Grok => "grok",
        }
    }

    pub(crate) fn native_resume_command(self, session_id: &str) -> String {
        match self {
            Self::Codex => format!("codex resume {session_id}"),
            Self::Claude => format!("claude --resume {session_id}"),
            Self::Gemini => format!("{ANTIGRAVITY_COMMAND} --conversation {session_id}"),
            Self::OpenCode => format!("opencode --session {session_id}"),
            Self::Grok => format!("grok --resume {session_id}"),
        }
    }
}

/// The full-history restore that is running right now, as a person needs it
/// described while they wait for it.
///
/// This is the one job in the app long enough to be waited on: it reads a whole
/// conversation off disk and rewrites it into the destination CLI's own store,
/// and until that finishes there is no session to show. A line of text at the
/// top of a page is where a *result* goes, so the wait gets the window instead.
#[derive(Debug, Clone)]
pub(crate) struct RestoreProgress {
    pub(crate) import_id: Uuid,
    pub(crate) source: CliProvider,
    /// The conversation being read. Two conversations in one project can open
    /// with the same request, so without the ID a restore of the wrong one is
    /// indistinguishable from a restore that failed to restore.
    pub(crate) source_conversation: String,
    pub(crate) destination: CliProvider,
    pub(crate) last_user_message: String,
    pub(crate) started_at: Instant,
}

#[derive(Debug, Clone)]
pub(crate) struct TranscriptMatch {
    pub(crate) provider: String,
    pub(crate) session_id: String,
    pub(crate) title: Option<String>,
    pub(crate) path: PathBuf,
    pub(crate) snippet: String,
    pub(crate) score: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct CliSession {
    pub(crate) provider: CliProvider,
    /// Stable provider conversation identity. Antigravity resumes with this
    /// provider-owned conversation ID.
    pub(crate) native_id: String,
    /// Current CLI resume argument (the stable ID for Codex/Claude; current
    /// conversation ID for Antigravity).
    pub(crate) id: String,
    pub(crate) title: Option<String>,
    pub(crate) last_user_message: Option<String>,
    pub(crate) branch: Option<String>,
    pub(crate) updated_at: u64,
    pub(crate) path: PathBuf,
    pub(crate) cwd: Option<PathBuf>,
}

/// A cross-CLI handoff bundle prepared from a local source transcript snapshot.
/// The destination CLI launches a fresh native session with `handoff_bundle`.
#[derive(Debug, Clone)]
pub(crate) struct ImportedNativeSession {
    pub(crate) managed_session_id: Uuid,
    pub(crate) provider: CliProvider,
    pub(crate) native_session_id: Option<String>,
    pub(crate) native_session_path: PathBuf,
    pub(crate) archive_path: PathBuf,
    pub(crate) handoff_bundle: String,
    pub(crate) imported_records: usize,
    /// What became of every record in the source, so the handoff can say what
    /// it carried and what it left behind instead of only naming a total.
    pub(crate) classification: RestoreClassification,
    pub(crate) agent_command: String,
    /// When the archive this handoff reused was first written, or `None` when
    /// the handoff took a fresh snapshot (change 180).
    pub(crate) reused_bundle_created_at: Option<u64>,
}

/// A local-only pointer to a native CLI conversation. Operon deliberately
/// stores no transcript copy: each provider remains the authority for its own
/// conversation and a missing source is simply rediscovered on the next scan.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct NativeSessionReference {
    pub(crate) project_id: Uuid,
    pub(crate) provider: CliProvider,
    pub(crate) session_id: String,
    pub(crate) source_path: PathBuf,
    pub(crate) last_seen_at: u64,
}

/// An auditable record that a session was intentionally continued in another
/// provider. New records preserve a full local transcript snapshot and point
/// at a real provider-owned destination resume ID.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct CliHandoff {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) source_provider: CliProvider,
    pub(crate) source_session_id: String,
    pub(crate) source_path: PathBuf,
    pub(crate) target_agent: String,
    pub(crate) note: String,
    pub(crate) created_at: u64,
    #[serde(default)]
    pub(crate) full_history: bool,
    #[serde(default)]
    pub(crate) archive_path: Option<PathBuf>,
    #[serde(default)]
    pub(crate) destination_session_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct CliSessionFileScan {
    pub(crate) session: Option<CliSession>,
    /// When the conversation itself began, from the transcript's own first
    /// timestamped record. Unlike the file's modification time, this does not
    /// move while the conversation is live, so it is the only reliable way to
    /// tell which conversation a managed terminal started.
    pub(crate) started_at: Option<u64>,
    pub(crate) bytes_read: u64,
    pub(crate) lines_read: usize,
    pub(crate) truncated: bool,
    pub(crate) unreadable: bool,
}

#[derive(Default)]
pub(crate) struct AntigravityIndexScan {
    pub(crate) conversations: AntigravityConversations,
    pub(crate) truncated: bool,
    pub(crate) unreadable_entries: usize,
}

/// Conversations of one workspace, keyed by ID, each holding the newest time it
/// was seen at and the title to list it under.
pub(crate) type AntigravityConversations = HashMap<String, (u64, Option<String>)>;

#[derive(Debug, Clone)]
pub(crate) struct TranscriptHit {
    pub(crate) snippet: String,
    pub(crate) title: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct CliSessionScan {
    pub(crate) sessions: Vec<CliSession>,
    pub(crate) truncated: bool,
    pub(crate) unreadable_entries: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct TranscriptSearchSnapshot {
    pub(crate) matches: Vec<TranscriptMatch>,
    pub(crate) truncated: bool,
    pub(crate) unreadable_entries: usize,
    pub(crate) scanned_files: usize,
    pub(crate) scanned_bytes: u64,
    pub(crate) scanned_lines: usize,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct TranscriptSearchLimits {
    pub(crate) visited_entries: usize,
    pub(crate) candidates: usize,
    pub(crate) bytes: u64,
    pub(crate) lines: usize,
}

impl Default for TranscriptSearchLimits {
    fn default() -> Self {
        Self {
            visited_entries: FILE_SCAN_VISIT_LIMIT,
            candidates: TRANSCRIPT_CANDIDATE_LIMIT,
            bytes: TRANSCRIPT_SEARCH_BYTE_LIMIT,
            lines: TRANSCRIPT_SEARCH_LINE_LIMIT,
        }
    }
}

#[derive(Default)]
pub(crate) struct AntigravityLogScan {
    pub(crate) conversation_ids: Vec<String>,
    pub(crate) truncated: bool,
    pub(crate) unreadable_entries: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct TranscriptFileSearch {
    pub(crate) hit: Option<TranscriptHit>,
    pub(crate) title: Option<String>,
    pub(crate) bytes_read: u64,
    pub(crate) lines_read: usize,
    pub(crate) truncated: bool,
    pub(crate) unreadable: bool,
}

pub(crate) fn parse_claude_cli_session_limited(
    path: &Path,
    max_bytes: u64,
    max_lines: usize,
) -> CliSessionFileScan {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(_) => {
            return CliSessionFileScan {
                unreadable: true,
                ..CliSessionFileScan::default()
            };
        }
    };
    let metadata = match file.metadata() {
        Ok(metadata) => metadata,
        Err(_) => {
            return CliSessionFileScan {
                unreadable: true,
                ..CliSessionFileScan::default()
            };
        }
    };
    if metadata.len() > TRANSCRIPT_FILE_MAX_BYTES || metadata.len() > max_bytes {
        return CliSessionFileScan {
            truncated: true,
            ..CliSessionFileScan::default()
        };
    }
    let read_limit = metadata.len();
    let mut reader = BufReader::with_capacity(256 * 1024, file.take(read_limit));
    let mut line_buf = Vec::with_capacity(4096);
    let mut title = None;
    let mut last_user_message = None;
    let mut branch = None;
    let mut cwd = None;
    let mut saw_message = false;
    let mut started_at = None;
    let mut lines_read = 0;
    let mut reached_eof = false;
    let mut unreadable = false;
    while lines_read < max_lines {
        line_buf.clear();
        match reader.read_until(b'\n', &mut line_buf) {
            Ok(0) => {
                reached_eof = true;
                break;
            }
            Ok(_) => {
                if std::str::from_utf8(&line_buf).is_err() {
                    unreadable = true;
                    break;
                }
                lines_read += 1;
            }
            Err(_) => {
                unreadable = true;
                break;
            }
        }
        let Ok(parsed) = parse_claude_session_line(&line_buf) else {
            continue;
        };
        if started_at.is_none() {
            started_at = parsed
                .timestamp
                .as_deref()
                .and_then(parse_rfc3339_utc_seconds);
        }
        if cwd.is_none() {
            cwd = parsed
                .cwd
                .as_deref()
                .filter(|value| !value.is_empty())
                .map(PathBuf::from);
        }
        match parsed.record_type.as_deref() {
            Some("custom-title") => {
                title = parsed.custom_title.or(title);
            }
            Some("ai-title") if title.is_none() => {
                title = parsed.ai_title;
            }
            Some("user") => {
                saw_message = true;
                if let Some(message) = parsed.user_message {
                    last_user_message = Some(message);
                }
                if let Some(value) = parsed.git_branch {
                    branch = Some(value);
                }
            }
            _ => {}
        }
    }
    let bytes_read = read_limit.saturating_sub(reader.get_ref().limit());
    let grew_while_reading = reader
        .get_ref()
        .get_ref()
        .metadata()
        .map(|latest| latest.len() > read_limit)
        .unwrap_or(true);
    CliSessionFileScan {
        session: saw_message.then(|| CliSession {
            provider: CliProvider::Claude,
            native_id: path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("session")
                .to_owned(),
            id: path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("session")
                .to_owned(),
            title,
            last_user_message,
            branch,
            updated_at: metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs())
                .unwrap_or_default(),
            path: path.to_path_buf(),
            cwd,
        }),
        started_at,
        bytes_read,
        lines_read,
        truncated: !reached_eof || grew_while_reading,
        unreadable,
    }
}

#[cfg(test)]
pub(crate) fn scan_gemini_cli_sessions_in(
    history_path: &Path,
    project: &Path,
    limit: usize,
) -> CliSessionScan {
    let allowed_paths = project_and_worktree_paths(project);
    scan_gemini_cli_sessions_in_with_paths(history_path, &allowed_paths, limit)
}

fn scan_gemini_cli_sessions_in_with_paths(
    history_path: &Path,
    allowed_paths: &HashSet<PathBuf>,
    limit: usize,
) -> CliSessionScan {
    let store = history_path.parent().unwrap_or(Path::new("."));
    let index = read_antigravity_history_index(history_path, allowed_paths);
    // `agy` writes a conversation's first turn to the index before the
    // conversation has an ID, so a conversation that never received a second
    // turn is missing from the index entirely. Its process log names it.
    let logs = scan_antigravity_log_conversations(
        &store.join(ANTIGRAVITY_LOG_DIRECTORY_NAME),
        allowed_paths,
    );
    let mut conversations = index.conversations;
    let truncated = index.truncated || logs.truncated;
    let unreadable_entries = index.unreadable_entries + logs.unreadable_entries;
    for conversation_id in logs.conversation_ids {
        if conversations.contains_key(&conversation_id) {
            continue;
        }
        // A conversation the index never named has no time and no title of its
        // own, and without a transcript there is nothing to restore either.
        let transcript = antigravity_conversation_transcript_in(store, &conversation_id);
        let Some(opening) = antigravity_transcript_opening(&transcript) else {
            continue;
        };
        conversations.insert(conversation_id, opening);
    }
    let mut sessions = antigravity_cli_sessions(store, history_path, conversations, limit);
    // The index carries no message text a restore can trust, so read each
    // listed conversation's own last request the way the Claude and Codex scans
    // read theirs. Only the sessions already pointing at a transcript are read;
    // the rest have nothing to restore yet.
    for session in &mut sessions {
        if is_antigravity_conversation_transcript(&session.path) {
            session.last_user_message =
                transcript_last_user_message(&session.path, CliProvider::Gemini);
        }
    }
    CliSessionScan {
        sessions,
        truncated,
        unreadable_entries,
    }
}

pub(crate) fn recent_jsonl_files_from_roots(
    roots: &[(String, PathBuf, usize)],
    cap: usize,
    visit_limit: usize,
) -> RecentJsonlScan {
    let mut newest = BinaryHeap::<Reverse<(SystemTime, String, PathBuf)>>::new();
    let mut directories = roots
        .iter()
        .map(|(provider, directory, max_depth)| {
            (provider.clone(), directory.clone(), 0usize, *max_depth)
        })
        .collect::<VecDeque<_>>();
    let mut visited = 0;
    let mut truncated = false;
    let mut unreadable_entries = 0;
    'scan: while let Some((provider, directory, depth, max_depth)) = directories.pop_front() {
        if visited >= visit_limit {
            truncated = true;
            break;
        }
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                unreadable_entries += 1;
                continue;
            }
        };
        for entry in entries {
            if visited >= visit_limit {
                truncated = true;
                break 'scan;
            }
            visited += 1;
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    unreadable_entries += 1;
                    continue;
                }
            };
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(_) => {
                    unreadable_entries += 1;
                    continue;
                }
            };
            if file_type.is_symlink() {
                continue;
            }
            let path = entry.path();
            if file_type.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension == "jsonl")
            {
                let modified = entry
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .unwrap_or_else(|_| {
                        unreadable_entries += 1;
                        UNIX_EPOCH
                    });
                if cap == 0 {
                    truncated = true;
                    continue;
                }
                newest.push(Reverse((modified, provider.clone(), path)));
                if newest.len() > cap {
                    newest.pop();
                    truncated = true;
                }
            } else if file_type.is_dir() && depth + 1 < max_depth {
                directories.push_back((provider.clone(), path, depth + 1, max_depth));
            }
        }
    }
    let mut files = newest
        .into_iter()
        .map(|Reverse((modified, provider, path))| (modified, provider, path))
        .collect::<Vec<_>>();
    files.sort_by_key(|(modified, _, _)| Reverse(*modified));
    RecentJsonlScan {
        candidates: files
            .into_iter()
            .map(|(_, provider, path)| (provider, path))
            .collect(),
        truncated,
        unreadable_entries,
    }
}

#[cfg(test)]
pub(crate) fn search_transcript_file(path: &Path, words: &[String]) -> Option<String> {
    search_transcript_hit(path, words).map(|hit| hit.snippet)
}

#[derive(Deserialize)]
struct CodexTitleLine<'a> {
    #[serde(borrow, default)]
    id: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    thread_name: Option<Cow<'a, str>>,
}

const WHOLE_FILE_FAST_LIMIT: u64 = 4 * 1024 * 1024;

pub(crate) fn read_codex_session_titles(
    path: &Path,
    max_bytes: u64,
    max_lines: usize,
) -> CodexTitleScan {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return CodexTitleScan::default();
        }
        Err(_) => {
            return CodexTitleScan {
                unreadable: true,
                ..CodexTitleScan::default()
            };
        }
    };
    let metadata = match file.metadata() {
        Ok(metadata) => metadata,
        Err(_) => {
            return CodexTitleScan {
                unreadable: true,
                ..CodexTitleScan::default()
            };
        }
    };
    if metadata.len() > TRANSCRIPT_FILE_MAX_BYTES || metadata.len() > max_bytes {
        return CodexTitleScan {
            truncated: true,
            ..CodexTitleScan::default()
        };
    }
    let read_limit = metadata.len();
    let line_limit = max_lines.min(TRANSCRIPT_FILE_LINE_LIMIT);
    let mut scan = CodexTitleScan::default();
    let mut reached_eof = false;
    let parse_codex_title_line = |line_bytes: &[u8], titles: &mut HashMap<String, String>| {
        let pair = match serde_json::from_slice::<CodexTitleLine<'_>>(line_bytes) {
            Ok(parsed) => match (parsed.id, parsed.thread_name) {
                (Some(id), Some(title)) => Some((id.into_owned(), title.into_owned())),
                _ => None,
            },
            Err(_) => serde_json::from_slice::<serde_json::Value>(line_bytes)
                .ok()
                .and_then(|value| {
                    Some((
                        value.get("id")?.as_str()?.to_owned(),
                        value.get("thread_name")?.as_str()?.to_owned(),
                    ))
                }),
        };
        if let Some((id, title)) = pair {
            titles.insert(id, title);
        }
    };

    if read_limit <= WHOLE_FILE_FAST_LIMIT && (read_limit <= 256 * 1024 || line_limit >= 1_000) {
        let mut buf = Vec::with_capacity(read_limit as usize);
        let mut take = file.take(read_limit);
        if take.read_to_end(&mut buf).is_err() {
            scan.scanned_bytes = read_limit.saturating_sub(take.limit());
            scan.unreadable = true;
            scan.truncated = true;
            return scan;
        }
        scan.scanned_bytes = read_limit.saturating_sub(take.limit());
        let grew_while_reading = take
            .into_inner()
            .metadata()
            .map(|latest| latest.len() > read_limit)
            .unwrap_or(true);
        let all_utf8 = std::str::from_utf8(&buf).is_ok();
        let mut iter = LineSliceIter { rest: &buf };
        while scan.scanned_lines < line_limit {
            let Some(line_bytes) = iter.next() else {
                reached_eof = true;
                break;
            };
            if !all_utf8 && std::str::from_utf8(line_bytes).is_err() {
                scan.unreadable = true;
                break;
            }
            scan.scanned_lines += 1;
            parse_codex_title_line(line_bytes, &mut scan.titles);
        }
        scan.truncated = !reached_eof || grew_while_reading;
        return scan;
    }

    let mut reader = BufReader::with_capacity(256 * 1024, file.take(read_limit));
    let mut line_buf = Vec::with_capacity(1024);
    while scan.scanned_lines < line_limit {
        line_buf.clear();
        match reader.read_until(b'\n', &mut line_buf) {
            Ok(0) => {
                reached_eof = true;
                break;
            }
            Ok(_) => {
                if std::str::from_utf8(&line_buf).is_err() {
                    scan.unreadable = true;
                    break;
                }
                scan.scanned_lines += 1;
            }
            Err(_) => {
                scan.unreadable = true;
                break;
            }
        }
        parse_codex_title_line(&line_buf, &mut scan.titles);
    }
    scan.scanned_bytes = read_limit.saturating_sub(reader.get_ref().limit());
    let grew_while_reading = reader
        .get_ref()
        .get_ref()
        .metadata()
        .map(|latest| latest.len() > read_limit)
        .unwrap_or(true);
    scan.truncated = !reached_eof || grew_while_reading;
    scan
}

pub(crate) fn scan_native_cli_sessions(project: &Path, limit: usize) -> CliSessionScan {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return CliSessionScan::default();
    };
    let codex_dir = home.join(".codex").join("sessions");
    let codex_index = home.join(".codex").join("session_index.jsonl");
    let claude_dir = home
        .join(CLAUDE_STORE_DIRECTORY)
        .join(CLAUDE_PROJECTS_DIRECTORY);
    let gemini_history = home
        .join(".gemini")
        .join("antigravity-cli")
        .join("history.jsonl");
    let opencode_db = opencode_database_path(&home);
    let grok_dir = grok_config_root(&home).join("sessions");
    let allowed_paths = project_and_worktree_paths(project);
    let scans = std::thread::scope(|scope| {
        let h_codex = scope.spawn(|| {
            scan_codex_cli_sessions_in_with_limits_and_paths(
                &codex_dir,
                &codex_index,
                &allowed_paths,
                limit,
                TranscriptSearchLimits::default(),
            )
        });
        let h_claude = scope.spawn(|| {
            scan_claude_cli_sessions_in_with_limits_and_paths(
                &claude_dir,
                &allowed_paths,
                limit,
                TranscriptSearchLimits::default(),
            )
        });
        let h_gemini = scope.spawn(|| {
            scan_gemini_cli_sessions_in_with_paths(&gemini_history, &allowed_paths, limit)
        });
        let h_opencode = scope.spawn(|| {
            scan_opencode_cli_sessions_in_with_paths(&opencode_db, &allowed_paths, limit)
        });
        let h_grok =
            scope.spawn(|| scan_grok_cli_sessions_in_with_paths(&grok_dir, &allowed_paths, limit));
        [
            h_codex.join().unwrap_or_default(),
            h_claude.join().unwrap_or_default(),
            h_gemini.join().unwrap_or_default(),
            h_opencode.join().unwrap_or_default(),
            h_grok.join().unwrap_or_default(),
        ]
    });
    let mut sessions = Vec::new();
    let mut truncated = false;
    let mut unreadable_entries = 0;
    for scan in scans {
        sessions.extend(scan.sessions);
        truncated |= scan.truncated;
        unreadable_entries += scan.unreadable_entries;
    }
    sessions.sort_by_key(|session| Reverse(session.updated_at));
    if sessions.len() > limit {
        truncated = true;
    }
    sessions.truncate(limit);
    CliSessionScan {
        sessions,
        truncated,
        unreadable_entries,
    }
}

/// The root of Claude Code's local store, and the two directories under it that
/// Operon reads. Built here so that renaming one reaches every reader at once.
pub(crate) fn claude_store_root() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(CLAUDE_STORE_DIRECTORY))
}

pub(crate) fn claude_projects_root() -> Option<PathBuf> {
    claude_store_root().map(|root| root.join(CLAUDE_PROJECTS_DIRECTORY))
}

pub(crate) fn claude_session_registry_root() -> Option<PathBuf> {
    claude_store_root().map(|root| root.join(CLAUDE_SESSION_REGISTRY_DIRECTORY))
}

/// Allowance for a terminal adopted by the session poll, which observes a
/// CLI after it has already started (poll interval plus launch latency).
pub(crate) const TERMINAL_ADOPT_POLL_SKEW_SECONDS: u64 = 35;

/// Expands seed directories with canonical spellings and linked git worktrees
/// (never expanding `$HOME` itself, so unrelated repositories under home are
/// never pulled into recovery).
pub(crate) fn expanded_recovery_workspaces(seeds: &[PathBuf]) -> Vec<PathBuf> {
    let home = home_directory().map(|p| p.canonicalize().unwrap_or(p));
    let mut out = Vec::new();
    let mut push_unique = |path: PathBuf| {
        if !path.as_os_str().is_empty() && !out.contains(&path) {
            out.push(path);
        }
    };
    for seed in seeds {
        if seed.as_os_str().is_empty() {
            continue;
        }
        let canonical = seed.canonicalize().ok();
        push_unique(seed.clone());
        if let Some(canon) = canonical.clone() {
            push_unique(canon);
        }
        if home
            .as_deref()
            .is_some_and(|h| canonical.as_deref().unwrap_or(seed.as_path()) == h)
        {
            continue;
        }
        if let Ok(worktrees) = list_worktrees(seed) {
            for wt in worktrees {
                let wt_canon = wt.path.canonicalize().ok();
                push_unique(wt.path);
                if let Some(canon) = wt_canon {
                    push_unique(canon);
                }
            }
        }
    }
    out
}

/// Whether `candidate` matches one of `workspaces` either exactly or as a
/// subdirectory beneath a non-`$HOME` workspace. Record paths are compared as
/// written and never canonicalized.
pub(crate) fn path_matches_recovery_workspaces(candidate: &Path, workspaces: &[PathBuf]) -> bool {
    let home = home_directory().map(|p| p.canonicalize().unwrap_or(p));
    workspaces.iter().any(|workspace| {
        if candidate == workspace {
            return true;
        }
        if home.as_deref() == Some(workspace.as_path()) {
            return false;
        }
        candidate.starts_with(workspace)
    })
}

/// Whether a Claude registry entry's `tmux` field (`"<session>:<window>.<pane>"`)
/// names `tmux_name`.
pub(crate) fn claude_registry_matches_tmux(entry_tmux: &str, tmux_name: &str) -> bool {
    !tmux_name.is_empty()
        && (entry_tmux == tmux_name
            || entry_tmux
                .split_once(':')
                .is_some_and(|(session, _)| session == tmux_name))
}

/// Reads the first non-empty `"cwd"` recorded inside a Claude JSONL transcript.
pub(crate) fn claude_transcript_cwd(path: &Path) -> Option<PathBuf> {
    let file = fs::File::open(path).ok()?;
    let mut reader = BufReader::new(file.take(TRANSCRIPT_FILE_MAX_BYTES));
    let mut line = String::new();
    for _ in 0..TRANSCRIPT_FILE_LINE_LIMIT {
        line.clear();
        if !matches!(reader.read_line(&mut line), Ok(n) if n > 0) {
            break;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if let Some(cwd) = value
            .get("cwd")
            .and_then(|value| value.as_str())
            .filter(|value| !value.is_empty())
        {
            return Some(PathBuf::from(cwd));
        }
    }
    None
}

/// Reads `session_meta.payload.cwd` from a Codex rollout JSONL file.
pub(crate) fn codex_transcript_cwd(path: &Path) -> Option<PathBuf> {
    let file = fs::File::open(path).ok()?;
    let mut reader = BufReader::new(file.take(TRANSCRIPT_FILE_MAX_BYTES));
    let mut line = String::new();
    for _ in 0..128 {
        line.clear();
        if !matches!(reader.read_line(&mut line), Ok(n) if n > 0) {
            break;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if value.get("type").and_then(|v| v.as_str()) == Some("session_meta") {
            if let Some(cwd) = value
                .get("payload")
                .and_then(|payload| payload.get("cwd"))
                .and_then(|v| v.as_str())
                .filter(|v| !v.is_empty())
            {
                return Some(PathBuf::from(cwd));
            }
        }
    }
    None
}

/// Where Claude Code keeps one conversation's transcript. The registry and the
/// project scan both need this path, so they build it the same way: a workspace
/// is identified by `encode_claude_project_path` and nothing else.
pub(crate) fn claude_transcript_path_in(
    projects_root: &Path,
    workspace: &Path,
    native_session_id: &str,
) -> Option<PathBuf> {
    if !is_safe_cli_session_id(native_session_id) {
        return None;
    }
    let path = projects_root
        .join(encode_claude_project_path(workspace))
        .join(format!("{native_session_id}.jsonl"));
    path.is_file().then_some(path)
}

/// Finds a Claude transcript across `workspaces` first, then falls back to a
/// bounded scan of `projects_root` subdirectories so a conversation created
/// before a worktree switch or subdirectory `cd` is still located. Returns
/// `(transcript_path, recorded_cwd)`.
pub(crate) fn claude_transcript_path_in_workspaces(
    projects_root: &Path,
    workspaces: &[PathBuf],
    native_session_id: &str,
) -> Option<(PathBuf, Option<PathBuf>)> {
    if !is_safe_cli_session_id(native_session_id) {
        return None;
    }
    let file_name = format!("{native_session_id}.jsonl");
    let mut seen_dirs = HashSet::new();
    for workspace in workspaces {
        let encoded = encode_claude_project_path(workspace);
        if !seen_dirs.insert(encoded.clone()) {
            continue;
        }
        let candidate = projects_root.join(encoded).join(&file_name);
        if candidate.is_file() {
            let cwd = claude_transcript_cwd(&candidate).or_else(|| Some(workspace.clone()));
            return Some((candidate, cwd));
        }
    }
    let entries = fs::read_dir(projects_root).ok()?;
    for entry in entries.flatten().take(FILE_SCAN_VISIT_LIMIT) {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() || !file_type.is_dir() {
            continue;
        }
        let dir_name = entry.file_name().to_string_lossy().into_owned();
        if seen_dirs.contains(&dir_name) {
            continue;
        }
        let candidate = entry.path().join(&file_name);
        if candidate.is_file() {
            let cwd = claude_transcript_cwd(&candidate);
            return Some((candidate, cwd));
        }
    }
    None
}

pub(crate) fn native_session_path_for_project(
    provider: CliProvider,
    project: &Path,
    native_session_id: &str,
) -> Option<PathBuf> {
    native_session_path_for_workspaces(provider, &[project.to_path_buf()], native_session_id)
}

pub(crate) fn native_session_path_for_workspaces(
    provider: CliProvider,
    workspaces: &[PathBuf],
    native_session_id: &str,
) -> Option<PathBuf> {
    if !is_safe_cli_session_id(native_session_id) {
        return None;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    match provider {
        CliProvider::Claude => claude_transcript_path_in_workspaces(
            &claude_projects_root()?,
            workspaces,
            native_session_id,
        )
        .map(|(path, _)| path),
        CliProvider::Codex => {
            let mut ids = HashSet::new();
            ids.insert(native_session_id);
            codex_rollout_paths_in(&home.join(".codex").join("sessions"), &ids)
                .remove(native_session_id)
        }
        CliProvider::Gemini => {
            crate::history::antigravity_conversation_transcript_path(native_session_id)
                .ok()
                .filter(|path| path.is_file())
        }
        // Neither keeps its conversation in a transcript file: OpenCode stores it
        // in SQLite and Grok Build in its own agent host.
        CliProvider::OpenCode | CliProvider::Grok => None,
    }
}

/// Rollout files for known Codex conversation ids. Each filename ends in its
/// id, so nothing is opened and nothing is guessed. The newest wins.
pub(crate) fn codex_rollout_paths_in(
    sessions_root: &Path,
    ids: &HashSet<&str>,
) -> HashMap<String, PathBuf> {
    let mut found = HashMap::new();
    let recent = recent_jsonl_files_from_roots(
        &[(String::new(), sessions_root.to_path_buf(), 5)],
        usize::MAX,
        FILE_SCAN_VISIT_LIMIT,
    );
    for (_, path) in recent.candidates {
        let id = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .and_then(codex_session_id);
        if let Some(id) = id.filter(|id| ids.contains(id.as_str())) {
            found.entry(id).or_insert(path);
        }
    }
    found
}

/// The readiness of a local transcript for native session resumption.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TranscriptResumeReadiness {
    /// The transcript exists, contains at least one readable record, and ends cleanly.
    Ready(PathBuf),
    /// The transcript ended with an incomplete or truncated trailing line (e.g. from hard SIGKILL),
    /// which was safely trimmed after backing up the file.
    Sanitized { path: PathBuf, removed_bytes: usize },
    /// The transcript file does not exist, is 0 bytes, or contains 0 valid conversation records.
    EmptyOrMissing,
}

/// Inspect an on-disk transcript file to ensure it can be resumed safely by the target agent CLI.
///
/// An abrupt kill (SIGKILL, reboot) can leave the file ending with a truncated JSON line
/// or leave the file completely empty. If an incomplete trailing line is detected following
/// at least one valid record, it is trimmed and backed up so the CLI parser does not crash.
pub(crate) fn check_transcript_resume_readiness(path: &Path) -> TranscriptResumeReadiness {
    const TAIL_PROBE_BYTES: u64 = 64 * 1024;
    let Ok(metadata) = fs::metadata(path) else {
        return TranscriptResumeReadiness::EmptyOrMissing;
    };
    let file_len = metadata.len();
    if !metadata.is_file() || file_len == 0 {
        return TranscriptResumeReadiness::EmptyOrMissing;
    }
    if file_len > TAIL_PROBE_BYTES {
        use std::io::{Seek, SeekFrom};
        if let Ok(mut file) = fs::File::open(path) {
            if file
                .seek(SeekFrom::Start(file_len - TAIL_PROBE_BYTES))
                .is_ok()
            {
                let mut tail = Vec::with_capacity(TAIL_PROBE_BYTES as usize);
                if file.read_to_end(&mut tail).is_ok() {
                    if let Some(nl) = tail.iter().position(|&b| b == b'\n') {
                        let suffix = &tail[nl + 1..];
                        let tail_text = std::str::from_utf8(suffix).ok();
                        if let Some(last_line) =
                            tail_text.and_then(|t| t.lines().rfind(|l| !l.trim().is_empty()))
                        {
                            if serde_json::from_str::<serde::de::IgnoredAny>(last_line).is_ok() {
                                return TranscriptResumeReadiness::Ready(path.to_path_buf());
                            }
                        }
                    }
                }
            }
        }
    }
    let Ok(content) = fs::read(path) else {
        return TranscriptResumeReadiness::EmptyOrMissing;
    };
    if content.is_empty() {
        return TranscriptResumeReadiness::EmptyOrMissing;
    }

    let text = match std::str::from_utf8(&content) {
        Ok(text) => text,
        // Cut inside its last character, as a line of Japanese often is
        // (change 436): a truncated line like any other.
        Err(error) if error.error_len().is_none() => {
            std::str::from_utf8(&content[..error.valid_up_to()]).unwrap_or_default()
        }
        Err(_) => return TranscriptResumeReadiness::EmptyOrMissing,
    };

    let Some(last_line) = text.lines().rfind(|l| !l.trim().is_empty()) else {
        return TranscriptResumeReadiness::EmptyOrMissing;
    };

    if serde_json::from_str::<serde::de::IgnoredAny>(last_line).is_ok() {
        return TranscriptResumeReadiness::Ready(path.to_path_buf());
    }

    // The last non-empty line failed JSON parsing. If there is at least one
    // prior valid record, this is a truncated line caused by sudden termination.
    let last_ptr = last_line.as_ptr() as usize;
    let has_prior_valid_record = text
        .lines()
        .take_while(|line| (line.as_ptr() as usize) < last_ptr)
        .filter(|line| !line.trim().is_empty())
        .any(|line| serde_json::from_str::<serde::de::IgnoredAny>(line).is_ok());

    if has_prior_valid_record {
        if let Some(sanitized_bytes) = sanitize_transcript_tail_if_needed(path, &content, last_line)
        {
            return TranscriptResumeReadiness::Sanitized {
                path: path.to_path_buf(),
                removed_bytes: sanitized_bytes,
            };
        }
    }

    TranscriptResumeReadiness::EmptyOrMissing
}

/// Safely backup the transcript and trim the unparseable trailing line.
fn sanitize_transcript_tail_if_needed(
    path: &Path,
    content: &[u8],
    last_line: &str,
) -> Option<usize> {
    let last_line_bytes = last_line.as_bytes();
    // Find where the last line starts in content
    let trailing_pos = content
        .windows(last_line_bytes.len())
        .rposition(|window| window == last_line_bytes)?;

    let trimmed = &content[..trailing_pos];
    // Create a backup file with .bak suffix before writing
    let backup_path = path.with_extension("jsonl.bak");
    let _ = fs::write(&backup_path, content);

    // Atomically write the trimmed content
    let temp_path = path.with_extension("jsonl.tmp");
    if fs::write(&temp_path, trimmed).is_err() {
        return None;
    }
    if fs::rename(&temp_path, path).is_err() {
        let _ = fs::remove_file(&temp_path);
        return None;
    }

    let removed_bytes = content.len().saturating_sub(trimmed.len());
    Some(removed_bytes)
}

/// Whether OpenCode's local SQLite store is readable on this Mac.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenCodeDbStatus {
    Readable,
    NotFound,
    Unreadable,
}

/// Normalizes OpenCode SQLite timestamps (stored as milliseconds or seconds)
/// into whole UNIX seconds.
pub(crate) fn normalize_opencode_epoch(raw: i64) -> u64 {
    let secs = raw.max(0) as u64;
    if secs > 100_000_000_000 {
        secs / 1_000
    } else {
        secs
    }
}

/// OpenCode's database: `OPENCODE_DB` when set, as OpenCode itself reads it,
/// otherwise its default under the home folder.
pub(crate) fn opencode_database_path(home: &Path) -> PathBuf {
    std::env::var_os("OPENCODE_DB")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(OPENCODE_DB_RELATIVE_PATH))
}

pub(crate) fn detect_opencode_db_status_in(database: &Path) -> OpenCodeDbStatus {
    if !database.exists() {
        return OpenCodeDbStatus::NotFound;
    }
    if !database.is_file() {
        return OpenCodeDbStatus::Unreadable;
    }
    let Ok(connection) = rusqlite::Connection::open_with_flags(
        database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return OpenCodeDbStatus::Unreadable;
    };
    let _ = connection.busy_timeout(Duration::from_millis(50));
    match connection.query_row("SELECT 1 FROM sqlite_master LIMIT 1", [], |_| Ok(())) {
        Ok(()) => OpenCodeDbStatus::Readable,
        Err(_) => OpenCodeDbStatus::Unreadable,
    }
}

pub(crate) fn detect_opencode_db_status() -> OpenCodeDbStatus {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return OpenCodeDbStatus::NotFound;
    };
    detect_opencode_db_status_in(&opencode_database_path(&home))
}

const OPENCODE_DISTINCT_DIRECTORY_LIMIT: i64 = 5_000;

/// Lists recent OpenCode conversations belonging to `project` or its linked
/// worktrees from `database` (checking both `session_v2` and legacy `session`).
///
/// Queries each matching directory with a bounded, parameterized SQL clause
/// (`WHERE directory = ?1 ORDER BY time_updated DESC LIMIT ?2`) and caches
/// `canonicalize()` once per unique directory string so multi-gigabyte
/// cross-project databases never incur an unbounded full-table row sort or
/// per-row `realpath` syscalls.
#[cfg(test)]
pub(crate) fn scan_opencode_cli_sessions_in(
    database: &Path,
    project: &Path,
    limit: usize,
) -> CliSessionScan {
    if limit == 0 || !database.exists() {
        return CliSessionScan::default();
    }
    let allowed_paths = project_and_worktree_paths(project);
    scan_opencode_cli_sessions_in_with_paths(database, &allowed_paths, limit)
}

fn scan_opencode_cli_sessions_in_with_paths(
    database: &Path,
    allowed_paths: &HashSet<PathBuf>,
    limit: usize,
) -> CliSessionScan {
    if limit == 0 || !database.exists() {
        return CliSessionScan::default();
    }
    if !database.is_file() {
        return CliSessionScan {
            unreadable_entries: 1,
            ..CliSessionScan::default()
        };
    }
    let Ok(connection) = rusqlite::Connection::open_with_flags(
        database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return CliSessionScan {
            unreadable_entries: 1,
            ..CliSessionScan::default()
        };
    };
    let _ = connection.busy_timeout(Duration::from_millis(500));
    let mut allowed_canonical = allowed_paths.clone();
    for path in allowed_paths {
        if let Ok(canonical) = path.canonicalize() {
            allowed_canonical.insert(canonical);
        }
    }
    let mut candidate_dirs: Vec<String> = allowed_canonical
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .filter(|dir| !dir.is_empty())
        .collect();
    candidate_dirs.sort();
    candidate_dirs.dedup();
    let queried_exact: HashSet<String> = candidate_dirs.iter().cloned().collect();
    let mut canonical_cache: HashMap<String, Option<PathBuf>> = HashMap::new();
    let fetch_limit =
        i64::try_from(limit.saturating_mul(2).saturating_add(1).max(1)).unwrap_or(i64::MAX);

    let mut seen: HashSet<String> = HashSet::new();
    let mut sessions = Vec::new();
    let mut saw_table = false;
    let mut truncated = false;
    let table_queries = [
        (
            "SELECT DISTINCT directory FROM session_v2 LIMIT ?1",
            "SELECT id, directory, title, time_updated FROM session_v2 WHERE directory = ?1 ORDER BY time_updated DESC LIMIT ?2",
        ),
        (
            "SELECT DISTINCT directory FROM session LIMIT ?1",
            "SELECT id, directory, title, time_updated FROM session WHERE directory = ?1 ORDER BY time_updated DESC LIMIT ?2",
        ),
    ];

    for (distinct_sql, rows_sql) in table_queries {
        let Ok(mut stmt) = connection.prepare(rows_sql) else {
            continue;
        };
        saw_table = true;

        let mut dirs_for_table = candidate_dirs.clone();
        if let Ok(mut distinct_stmt) = connection.prepare(distinct_sql) {
            if let Ok(dir_rows) = distinct_stmt.query_map(
                rusqlite::params![OPENCODE_DISTINCT_DIRECTORY_LIMIT],
                |row| row.get::<_, String>(0),
            ) {
                let mut distinct_count = 0_i64;
                for dir in dir_rows.flatten() {
                    distinct_count += 1;
                    if dir.is_empty() || queried_exact.contains(&dir) {
                        continue;
                    }
                    let canonical = canonical_cache
                        .entry(dir.clone())
                        .or_insert_with(|| Path::new(&dir).canonicalize().ok());
                    if canonical
                        .as_ref()
                        .is_some_and(|path| allowed_canonical.contains(path))
                    {
                        dirs_for_table.push(dir);
                    }
                }
                if distinct_count >= OPENCODE_DISTINCT_DIRECTORY_LIMIT {
                    truncated = true;
                }
            }
        }
        dirs_for_table.sort();
        dirs_for_table.dedup();

        for dir_key in &dirs_for_table {
            let Ok(rows) = stmt.query_map(rusqlite::params![dir_key, fetch_limit], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            }) else {
                continue;
            };
            let mut dir_rows_seen = 0_i64;
            for row in rows.flatten() {
                dir_rows_seen += 1;
                let (id, directory, title, time_updated) = row;
                if !is_safe_cli_session_id(&id) || directory.is_empty() || seen.contains(&id) {
                    continue;
                }
                seen.insert(id.clone());
                sessions.push(CliSession {
                    provider: CliProvider::OpenCode,
                    native_id: id.clone(),
                    id,
                    title: title.filter(|value| !value.trim().is_empty()),
                    last_user_message: None,
                    branch: None,
                    updated_at: normalize_opencode_epoch(time_updated),
                    path: database.to_path_buf(),
                    cwd: Some(PathBuf::from(directory)),
                });
            }
            if dir_rows_seen >= fetch_limit {
                truncated = true;
            }
        }
    }
    if !saw_table {
        return CliSessionScan {
            unreadable_entries: 1,
            ..CliSessionScan::default()
        };
    }
    sessions.sort_by(|left, right| {
        Reverse(left.updated_at)
            .cmp(&Reverse(right.updated_at))
            .then_with(|| left.id.cmp(&right.id))
    });
    if sessions.len() > limit {
        truncated = true;
    }
    sessions.truncate(limit);
    for session in &mut sessions {
        session.last_user_message =
            read_opencode_last_user_message_with_connection(&connection, &session.id);
        session.branch = session.cwd.as_deref().and_then(|cwd| git_branch(cwd).ok());
    }
    CliSessionScan {
        sessions,
        truncated,
        unreadable_entries: 0,
    }
}

fn decode_grok_session_directory_name(name: &str) -> Option<PathBuf> {
    let bytes = name.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = *bytes.get(index + 1)?;
            let low = *bytes.get(index + 2)?;
            let hex = |byte: u8| -> Option<u8> {
                match byte {
                    b'0'..=b'9' => Some(byte - b'0'),
                    b'a'..=b'f' => Some(byte - b'a' + 10),
                    b'A'..=b'F' => Some(byte - b'A' + 10),
                    _ => None,
                }
            };
            decoded.push((hex(high)? << 4) | hex(low)?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    let path = String::from_utf8(decoded).ok()?;
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Lists recent Grok Build session IDs from local `prompt_history.jsonl` files
/// (`grok --resume <id>` works via Grok's agent host, even though assistant
/// replies are stored remotely rather than locally).
#[cfg(test)]
pub(crate) fn scan_grok_cli_sessions_in(
    sessions_root: &Path,
    project: &Path,
    limit: usize,
) -> CliSessionScan {
    if limit == 0 {
        return CliSessionScan::default();
    }
    let allowed_paths = project_and_worktree_paths(project);
    scan_grok_cli_sessions_in_with_paths(sessions_root, &allowed_paths, limit)
}

fn scan_grok_cli_sessions_in_with_paths(
    sessions_root: &Path,
    allowed_paths: &HashSet<PathBuf>,
    limit: usize,
) -> CliSessionScan {
    if limit == 0 {
        return CliSessionScan::default();
    }
    let entries = match fs::read_dir(sessions_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return CliSessionScan::default();
        }
        Err(_) => {
            return CliSessionScan {
                unreadable_entries: 1,
                ..CliSessionScan::default()
            };
        }
    };
    let mut by_id: HashMap<String, CliSession> = HashMap::new();
    let mut truncated = false;
    let mut unreadable_entries = 0;
    for (visited, entry) in entries.enumerate() {
        if visited >= FILE_SCAN_VISIT_LIMIT {
            truncated = true;
            break;
        }
        let Ok(entry) = entry else {
            unreadable_entries += 1;
            continue;
        };
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(ToOwned::to_owned) else {
            continue;
        };
        let Some(dir_path) = decode_grok_session_directory_name(&name) else {
            continue;
        };
        let canonical_dir = dir_path.canonicalize().ok();
        if !allowed_paths.contains(&dir_path)
            && !canonical_dir
                .as_ref()
                .is_some_and(|canonical| allowed_paths.contains(canonical))
        {
            continue;
        }
        let history_path = entry.path().join("prompt_history.jsonl");
        let Ok(file) = fs::File::open(&history_path) else {
            continue;
        };
        let Ok(metadata) = file.metadata() else {
            unreadable_entries += 1;
            continue;
        };
        if metadata.len() > TRANSCRIPT_FILE_MAX_BYTES {
            truncated = true;
            continue;
        }
        let file_mtime = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs())
            .unwrap_or_default();
        let mut reader = BufReader::new(file.take(TRANSCRIPT_FILE_MAX_BYTES));
        let mut line = String::new();
        for line_number in 0..TRANSCRIPT_FILE_LINE_LIMIT {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {}
                Err(_) => {
                    unreadable_entries += 1;
                    break;
                }
            }
            if line_number + 1 == TRANSCRIPT_FILE_LINE_LIMIT {
                truncated = true;
            }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            let Some(session_id) = value.get("session_id").and_then(|v| v.as_str()) else {
                continue;
            };
            if !is_safe_cli_session_id(session_id) {
                continue;
            }
            let updated_at = value
                .get("timestamp")
                .and_then(|v| v.as_str())
                .and_then(parse_rfc3339_utc_seconds)
                .unwrap_or(file_mtime);
            let is_bash = value
                .get("is_bash")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let prompt = value
                .get("prompt")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(ToOwned::to_owned);
            let slot = by_id
                .entry(session_id.to_owned())
                .or_insert_with(|| CliSession {
                    provider: CliProvider::Grok,
                    native_id: session_id.to_owned(),
                    id: session_id.to_owned(),
                    title: None,
                    last_user_message: None,
                    branch: None,
                    updated_at,
                    path: history_path.clone(),
                    cwd: Some(dir_path.clone()),
                });
            if updated_at >= slot.updated_at {
                slot.updated_at = updated_at;
                if let Some(prompt) =
                    prompt.filter(|_| !is_bash || slot.last_user_message.is_none())
                {
                    slot.last_user_message = Some(prompt);
                }
            }
        }
    }
    let mut sessions: Vec<CliSession> = by_id.into_values().collect();
    sessions.sort_by(|left, right| {
        Reverse(left.updated_at)
            .cmp(&Reverse(right.updated_at))
            .then_with(|| left.id.cmp(&right.id))
    });
    if sessions.len() > limit {
        truncated = true;
    }
    sessions.truncate(limit);
    for session in &mut sessions {
        session.branch = session.cwd.as_deref().and_then(|cwd| git_branch(cwd).ok());
    }
    CliSessionScan {
        sessions,
        truncated,
        unreadable_entries,
    }
}

/// Whether OpenCode's database holds this conversation. OpenCode keeps every
/// conversation in one SQLite file rather than a file each, so this is the
/// whole of "is there something to resume". Opened read-only; a database that
/// is missing or cannot be read holds nothing.
pub(crate) fn opencode_session_exists_in(database: &Path, session_id: &str) -> bool {
    if !database.is_file() {
        return false;
    }
    let Ok(connection) = rusqlite::Connection::open_with_flags(
        database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return false;
    };
    // Two generations of the table, either of which may hold it.
    [
        "SELECT 1 FROM session_v2 WHERE id = ?1 LIMIT 1",
        "SELECT 1 FROM session WHERE id = ?1 LIMIT 1",
    ]
    .iter()
    .any(|query| {
        connection
            .query_row(query, rusqlite::params![session_id], |_| Ok(()))
            .is_ok()
    })
}

pub(crate) fn opencode_session_exists(session_id: &str) -> bool {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .is_some_and(|home| opencode_session_exists_in(&opencode_database_path(&home), session_id))
}

/// Reads the working directory OpenCode stored for `session_id` (checking
/// `session_v2` first, then legacy `session`).
pub(crate) fn opencode_session_directory_in(database: &Path, session_id: &str) -> Option<PathBuf> {
    if !database.is_file() {
        return None;
    }
    let connection = rusqlite::Connection::open_with_flags(
        database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let _ = connection.busy_timeout(Duration::from_millis(500));
    for query in [
        "SELECT directory FROM session_v2 WHERE id = ?1 LIMIT 1",
        "SELECT directory FROM session WHERE id = ?1 LIMIT 1",
    ] {
        if let Ok(dir) = connection.query_row(query, rusqlite::params![session_id], |row| {
            row.get::<_, String>(0)
        }) {
            if !dir.is_empty() {
                return Some(PathBuf::from(dir));
            }
        }
    }
    None
}

pub(crate) fn opencode_session_directory(session_id: &str) -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|home| opencode_session_directory_in(&opencode_database_path(&home), session_id))
}

/// Recovers an OpenCode session created in `workspaces` near `launched_at`.
/// Both `session_v2` and legacy `session` tables are read defensively in
/// read-only mode; timestamps stored in milliseconds or seconds are normalized,
/// and ambiguous ties are rejected.
pub(crate) fn recover_managed_opencode_session_in(
    database: &Path,
    workspaces: &[PathBuf],
    launched_at: u64,
    skew_seconds: u64,
) -> UiResult<Option<CliSession>> {
    if !database.is_file() {
        return Ok(None);
    }
    let expanded = expanded_recovery_workspaces(workspaces);
    if expanded.is_empty() {
        return Ok(None);
    }
    let connection = match rusqlite::Connection::open_with_flags(
        database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        Ok(conn) => conn,
        Err(_) => return Ok(None),
    };
    let _ = connection.busy_timeout(Duration::from_millis(500));
    let cutoff = launched_at.saturating_sub(skew_seconds) as i64;
    let mut by_id: HashMap<String, (u64, CliSession)> = HashMap::new();
    for query in [
        "SELECT id, directory, title, time_created, time_updated FROM session_v2 \
         WHERE (CASE WHEN time_updated > 100000000000 THEN time_updated / 1000 ELSE time_updated END) >= ?1",
        "SELECT id, directory, title, time_created, time_updated FROM session \
         WHERE (CASE WHEN time_updated > 100000000000 THEN time_updated / 1000 ELSE time_updated END) >= ?1",
    ] {
        let Ok(mut stmt) = connection.prepare(query) else {
            continue;
        };
        let Ok(rows) = stmt.query_map(rusqlite::params![cutoff], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
            ))
        }) else {
            continue;
        };
        for row in rows.flatten() {
            let (id, directory, title, time_created, time_updated) = row;
            if !is_safe_cli_session_id(&id) || directory.is_empty() || by_id.contains_key(&id) {
                continue;
            }
            let dir_path = PathBuf::from(&directory);
            if !path_matches_recovery_workspaces(&dir_path, &expanded) {
                continue;
            }
            let created_secs = normalize_opencode_epoch(time_created);
            if created_secs.saturating_add(skew_seconds) < launched_at {
                continue;
            }
            let updated_secs = normalize_opencode_epoch(time_updated);
            by_id.insert(
                id.clone(),
                (
                    created_secs.abs_diff(launched_at),
                    CliSession {
                        provider: CliProvider::OpenCode,
                        native_id: id.clone(),
                        id,
                        title: title.filter(|t| !t.trim().is_empty()),
                        last_user_message: None,
                        branch: None,
                        updated_at: updated_secs,
                        path: database.to_path_buf(),
                        cwd: Some(dir_path),
                    },
                ),
            );
        }
    }
    let mut matches: Vec<(u64, CliSession)> = by_id.into_values().collect();
    matches.sort_by_key(|(distance, _)| *distance);
    match matches.as_slice() {
        [] => Ok(None),
        [(_, session)] => Ok(Some(session.clone())),
        [(first_distance, session), (second_distance, _), ..]
            if first_distance < second_distance =>
        {
            Ok(Some(session.clone()))
        }
        _ => Err(tr(
            "この管理セッションに一致する OpenCode 履歴が複数あります。誤った会話を復元しないよう、中止します。",
        )
        .into()),
    }
}

pub(crate) fn validate_session_transcript_for_resume(
    provider: CliProvider,
    workspace: &Path,
    session_id: &str,
    recorded_path: Option<&Path>,
) -> TranscriptResumeReadiness {
    let path = recorded_path
        .filter(|p| p.is_file())
        .map(Path::to_path_buf)
        .or_else(|| native_session_path_for_project(provider, workspace, session_id));
    let Some(path) = path else {
        return TranscriptResumeReadiness::EmptyOrMissing;
    };
    check_transcript_resume_readiness(&path)
}

/// Older managed Claude terminals were launched without a caller-chosen
/// `--session-id`. Their full transcript still exists locally, so recover it by
/// the time the conversation *began*, which is the only property that ties a
/// transcript to the terminal that created it. Ranking by file modification
/// time cannot work: the live conversation keeps being written, so it drifts
/// away from the terminal's start while an abandoned older transcript stays
/// frozen next to it and wins. A tie is deliberately rejected.
#[cfg(test)]
pub(crate) fn recover_managed_claude_session_in(
    projects_root: &Path,
    workspace: &Path,
    created_at: u64,
    goal: &str,
) -> UiResult<Option<CliSession>> {
    recover_managed_claude_session_in_workspaces(
        projects_root,
        &[workspace.to_path_buf()],
        created_at,
        goal,
        MANAGED_SESSION_CLOCK_SKEW_SECONDS,
    )
}

pub(crate) fn recover_managed_claude_session_in_workspaces(
    projects_root: &Path,
    workspaces: &[PathBuf],
    created_at: u64,
    goal: &str,
    skew_seconds: u64,
) -> UiResult<Option<CliSession>> {
    let task = session_display_goal(goal);
    let expanded = expanded_recovery_workspaces(workspaces);
    let mut seen_dirs = HashSet::new();
    let mut seen_paths = HashSet::new();
    let mut candidates = Vec::new();
    for workspace in &expanded {
        let encoded = encode_claude_project_path(workspace);
        if !seen_dirs.insert(encoded.clone()) {
            continue;
        }
        let directory = projects_root.join(encoded);
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(tf!(
                    "Claude 履歴 {p0} の読み取り: {error}",
                    error = error,
                    p0 = directory.display()
                ))
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().ok().is_none_or(|kind| !kind.is_file())
                || path
                    .extension()
                    .is_none_or(|extension| extension != "jsonl")
                || path
                    .file_stem()
                    .is_some_and(|stem| stem.to_string_lossy().starts_with("agent-"))
                || !seen_paths.insert(path.clone())
            {
                continue;
            }
            let Ok(modified) = entry.metadata().and_then(|metadata| metadata.modified()) else {
                continue;
            };
            let updated_at = modified
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or_default();
            // A transcript untouched since before this terminal existed cannot hold
            // its conversation. Dropping those first keeps the full parse below
            // bounded without ranking by a time that moves while a session is live.
            if updated_at.saturating_add(skew_seconds) < created_at {
                continue;
            }
            candidates.push((updated_at, workspace.clone(), path));
        }
    }
    candidates.sort_by_key(|(updated_at, _, _)| *updated_at);
    let mut matches = Vec::new();
    let mut remaining_bytes = TRANSCRIPT_SEARCH_BYTE_LIMIT;
    let mut remaining_lines = TRANSCRIPT_SEARCH_LINE_LIMIT;
    for (updated_at, workspace, path) in candidates.into_iter().take(24) {
        if remaining_bytes == 0 || remaining_lines == 0 {
            break;
        }
        let scan = parse_claude_cli_session_limited(
            &path,
            remaining_bytes,
            remaining_lines.min(TRANSCRIPT_FILE_LINE_LIMIT),
        );
        remaining_bytes = remaining_bytes.saturating_sub(scan.bytes_read);
        remaining_lines = remaining_lines.saturating_sub(scan.lines_read);
        // A transcript with no timestamped record of its own can only be dated
        // by the file itself.
        let started_at = scan.started_at.unwrap_or(updated_at);
        if started_at.saturating_add(skew_seconds) < created_at {
            continue;
        }
        if let Some(mut session) = scan.session {
            if session.cwd.is_none() {
                session.cwd = Some(workspace);
            }
            let resumes_the_task = !task.is_empty()
                && session
                    .last_user_message
                    .as_deref()
                    .is_some_and(|message| message.trim() == task);
            matches.push((started_at.abs_diff(created_at), resumes_the_task, session));
        }
    }
    // The launch task confirms a candidate but cannot be required: a terminal
    // that has been used since (or adopted from a plain shell) has no task to match.
    if !task.is_empty()
        && matches
            .iter()
            .any(|(_, resumes_the_task, _)| *resumes_the_task)
    {
        matches.retain(|(_, resumes_the_task, _)| *resumes_the_task);
    }
    matches.sort_by_key(|(distance, _, _)| *distance);
    match matches.as_slice() {
        [] => Ok(None),
        [(_, _, session)] => Ok(Some(session.clone())),
        [(first_distance, _, session), (second_distance, _, _), ..]
            if first_distance < second_distance => Ok(Some(session.clone())),
        _ => Err(tr("この管理セッションに一致する Claude 履歴が複数あります。誤った会話を復元しないよう、中止します。").into()),
    }
}

/// Operon records a managed session before its terminal starts writing, and
/// the two clocks are the same machine's, so only a small allowance is needed.
pub(crate) const MANAGED_SESSION_CLOCK_SKEW_SECONDS: u64 = 5;

/// When no hook reported the Codex conversation ID, recover it by when
/// the conversation *began*, which is the only property that ties a transcript
/// to the terminal that created it. File modification time cannot rank
/// candidates, because a live conversation keeps being written while an
/// abandoned older one stays frozen next to the terminal's start. A tie is
/// deliberately rejected rather than restoring the wrong conversation.
#[cfg(test)]
pub(crate) fn recover_managed_codex_session_in(
    sessions_root: &Path,
    title_index: &Path,
    workspace: &Path,
    created_at: u64,
) -> UiResult<Option<CliSession>> {
    recover_managed_codex_session_in_workspaces(
        sessions_root,
        title_index,
        &[workspace.to_path_buf()],
        created_at,
        MANAGED_SESSION_CLOCK_SKEW_SECONDS,
    )
}

pub(crate) fn recover_managed_codex_session_in_workspaces(
    sessions_root: &Path,
    title_index: &Path,
    workspaces: &[PathBuf],
    created_at: u64,
    skew_seconds: u64,
) -> UiResult<Option<CliSession>> {
    let limits = TranscriptSearchLimits::default();
    let titles = read_codex_session_titles(title_index, limits.bytes, limits.lines);
    let recent = recent_jsonl_files_from_roots(
        &[("Codex".to_owned(), sessions_root.to_path_buf(), 5)],
        limits.candidates,
        limits.visited_entries,
    );
    let allowed_paths = expanded_recovery_workspaces(workspaces);
    let mut matches = Vec::new();
    let mut remaining_bytes = limits.bytes.saturating_sub(titles.scanned_bytes);
    let mut remaining_lines = limits.lines.saturating_sub(titles.scanned_lines);
    for (_, path) in recent.candidates {
        if remaining_bytes == 0 || remaining_lines == 0 {
            break;
        }
        // A transcript untouched since before this terminal existed cannot hold
        // its conversation. Dropping those first keeps the full parse below
        // bounded without ranking by a time that moves while a session is live.
        let updated_at = fs::metadata(&path)
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs())
            .unwrap_or_default();
        if updated_at.saturating_add(skew_seconds) < created_at {
            continue;
        }
        let scan = parse_codex_cli_session_limited_with_matcher(
            &path,
            &titles.titles,
            |cwd| path_matches_recovery_workspaces(cwd, &allowed_paths),
            remaining_bytes,
            remaining_lines.min(TRANSCRIPT_FILE_LINE_LIMIT),
        );
        remaining_bytes = remaining_bytes.saturating_sub(scan.bytes_read);
        remaining_lines = remaining_lines.saturating_sub(scan.lines_read);
        let Some(session) = scan.session else {
            continue;
        };
        // A transcript with no timestamped record of its own can only be dated
        // by the file itself.
        let started_at = scan.started_at.unwrap_or(updated_at);
        if started_at.saturating_add(skew_seconds) < created_at {
            continue;
        }
        matches.push((started_at.abs_diff(created_at), session));
    }
    matches.sort_by_key(|(distance, _)| *distance);
    match matches.as_slice() {
        [] => Ok(None),
        [(_, session)] => Ok(Some(session.clone())),
        // A terminal that has existed for a while is normally outlived by later
        // conversations of the same project, so the nearest start wins. Only an
        // unresolvable tie is refused.
        [(first_distance, session), (second_distance, _), ..]
            if first_distance < second_distance =>
        {
            Ok(Some(session.clone()))
        }
        _ => Err(tr("この管理セッションに一致する Codex 履歴が複数あります。誤った会話を復元しないよう、中止します。").into()),
    }
}

/// Antigravity names a conversation only once its first turn is sent, and a
/// prompt passed on the command line is never recorded, so a managed launch
/// leaves nothing to identify it with at launch time. What the launch does
/// leave from its first moment is a process log naming the workspace it opened,
/// and that log names every conversation the terminal attaches to. The terminal
/// is the `agy` process Operon started for it, which is the first one to
/// begin at or after the launch, and what is on its screen is the last
/// conversation it attached to.
///
/// Verified against `agy` 2026-08-20: launching writes no history entry at all,
/// the first typed turn writes one that names no conversation, and later turns
/// carry the ID — so a terminal whose conversation received a single turn is
/// absent from the history index entirely and exists only in the log. Across
/// this Mac's 686 stored logs, `Streaming conversation` is a strict superset of
/// `Created conversation` (46 logs only reopen conversations, none only create
/// them) and its last occurrence always names the same conversation the process
/// last switched to and redrew.
#[cfg(test)]
pub(crate) fn recover_managed_antigravity_session_in(
    history_path: &Path,
    workspace: &Path,
    launched_at: u64,
) -> UiResult<Option<CliSession>> {
    recover_managed_antigravity_session_in_workspaces(
        history_path,
        &[workspace.to_path_buf()],
        launched_at,
        MANAGED_SESSION_CLOCK_SKEW_SECONDS,
    )
}

pub(crate) fn recover_managed_antigravity_session_in_workspaces(
    history_path: &Path,
    workspaces: &[PathBuf],
    launched_at: u64,
    skew_seconds: u64,
) -> UiResult<Option<CliSession>> {
    let store = history_path.parent().unwrap_or(Path::new("."));
    let allowed_paths = expanded_recovery_workspaces(workspaces);
    if let Some((conversation, matched_cwd)) = antigravity_terminal_conversation_in_workspaces(
        &store.join(ANTIGRAVITY_LOG_DIRECTORY_NAME),
        &allowed_paths,
        launched_at,
        skew_seconds,
    ) {
        let transcript = antigravity_conversation_transcript_in(store, &conversation);
        // Without a transcript there is nothing to restore, and the log alone
        // cannot supply one.
        if let Some((updated_at, title)) = antigravity_transcript_opening(&transcript) {
            return Ok(Some(CliSession {
                provider: CliProvider::Gemini,
                native_id: conversation.clone(),
                id: conversation,
                title,
                last_user_message: None,
                branch: None,
                updated_at,
                path: transcript,
                cwd: matched_cwd,
            }));
        }
    }
    // Logs `agy` has since rotated away leave only the history index, which
    // names a conversation from its second typed turn on. Date each candidate
    // by when its own transcript began: the index entry's time is the time of a
    // typed turn, which says nothing about when the conversation started, so an
    // older conversation the user returned to must not win.
    let (index, cwds) = read_antigravity_history_index_workspaces(history_path, &allowed_paths);
    let mut matches = Vec::new();
    for mut session in antigravity_cli_sessions(store, history_path, index.conversations, 96) {
        if !is_antigravity_conversation_transcript(&session.path) {
            continue;
        }
        let Some(started_at) = antigravity_transcript_started_at(&session.path) else {
            continue;
        };
        if started_at.saturating_add(skew_seconds) < launched_at {
            continue;
        }
        session.cwd = cwds.get(&session.native_id).cloned();
        matches.push((started_at.abs_diff(launched_at), session));
    }
    matches.sort_by_key(|(distance, _)| *distance);
    match matches.as_slice() {
        [] => Ok(None),
        [(_, session)] => Ok(Some(session.clone())),
        [(first_distance, session), (second_distance, _), ..]
            if first_distance < second_distance =>
        {
            Ok(Some(session.clone()))
        }
        _ => Err(tr("この管理セッションに一致する Antigravity の会話が複数あります。誤った会話を復元しないよう、中止します。").into()),
    }
}

/// Read when an Antigravity conversation began and what it opened with, from
/// its transcript's own first record. The store keeps no creation time of its
/// own, and the directory's birth time is not portable across copies of the
/// store. The opening request is the only title a conversation the history
/// index never named can be listed under.
pub(crate) fn antigravity_transcript_opening(path: &Path) -> Option<(u64, Option<String>)> {
    let file = fs::File::open(path).ok()?;
    let mut reader = BufReader::new(file.take(TRANSCRIPT_FILE_MAX_BYTES));
    let mut line = String::new();
    for _ in 0..TRANSCRIPT_FILE_LINE_LIMIT {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {}
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        let Some(started_at) = value
            .get("created_at")
            .and_then(|value| value.as_str())
            .and_then(parse_rfc3339_utc_seconds)
        else {
            continue;
        };
        let title = transcript_value_turn(&value, CliProvider::Gemini)
            .filter(|(role, _)| *role == "user")
            .map(|(_, request)| truncate_chars(&request, ANTIGRAVITY_TRANSCRIPT_TITLE_MAX_CHARS));
        return Some((started_at, title));
    }
    None
}

pub(crate) fn antigravity_transcript_started_at(path: &Path) -> Option<u64> {
    antigravity_transcript_opening(path).map(|(started_at, _)| started_at)
}

/// One entry of Claude Code's session registry: the conversation a CLI process
/// is on right now, the workspace it opened, and when the process started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClaudeRegisteredSession {
    pub(crate) session_id: String,
    pub(crate) workspace: PathBuf,
    pub(crate) started_at: u64,
    pub(crate) tmux: Option<String>,
    pub(crate) updated_at: Option<u64>,
}

/// Read every entry Claude Code has published. An unreadable or absent registry
/// is silence rather than an error: a machine running a Claude Code that
/// predates the registry must keep the behaviour it had, not gain a failure.
pub(crate) fn read_claude_session_registry_in(
    registry_root: &Path,
) -> Vec<ClaudeRegisteredSession> {
    let Ok(entries) = fs::read_dir(registry_root) else {
        return Vec::new();
    };
    let mut sessions = Vec::new();
    for entry in entries.flatten().take(CLAUDE_SESSION_REGISTRY_VISIT_LIMIT) {
        let path = entry.path();
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        if entry
            .metadata()
            .is_ok_and(|metadata| metadata.len() > CLAUDE_SESSION_REGISTRY_FILE_MAX_BYTES)
        {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let Some(session_id) = value
            .get("sessionId")
            .and_then(|value| value.as_str())
            .filter(|id| is_safe_cli_session_id(id))
        else {
            continue;
        };
        let Some(workspace) = value.get("cwd").and_then(|value| value.as_str()) else {
            continue;
        };
        // Claude Code writes the process start as epoch milliseconds; every
        // other time in this module is seconds.
        let Some(started_at) = value
            .get("startedAt")
            .and_then(|value| value.as_u64())
            .map(|millis| millis / 1_000)
        else {
            continue;
        };
        let tmux = value
            .get("tmux")
            .and_then(|value| value.as_str())
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned);
        let updated_at = value
            .get("updatedAt")
            .and_then(|value| value.as_u64())
            .map(|millis| millis / 1_000);
        sessions.push(ClaudeRegisteredSession {
            session_id: session_id.to_owned(),
            workspace: PathBuf::from(workspace),
            started_at,
            tmux,
            updated_at,
        });
    }
    sessions
}

/// What Claude Code's registry has to say about a managed terminal.
///
/// `Unknown` and `Named` are deliberately different answers, for the reason
/// `TRANSCRIPT_VOCABULARY` separates "excluded on purpose" from "never seen":
/// a registry that names the stored conversation has *positively confirmed* the
/// stored identity, and no weaker inference may then overrule it. A registry
/// with nothing to say leaves the older checks to run.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RegisteredConversation {
    Unknown,
    Named(String),
}

/// Richer registry match carrying the entry's recorded workspace and start time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RegisteredConversationMatch {
    Unknown,
    Named {
        session_id: String,
        workspace: PathBuf,
        started_at: u64,
    },
}

#[cfg(test)]
pub(crate) fn registered_claude_conversation_in(
    registry_root: &Path,
    workspace: &Path,
    launched_at: u64,
    recorded_id: Option<&str>,
) -> UiResult<RegisteredConversation> {
    match registered_claude_conversation_in_workspaces(
        registry_root,
        &[workspace.to_path_buf()],
        launched_at,
        recorded_id,
        None,
        MANAGED_SESSION_CLOCK_SKEW_SECONDS,
    )? {
        RegisteredConversationMatch::Unknown => Ok(RegisteredConversation::Unknown),
        RegisteredConversationMatch::Named { session_id, .. } => {
            Ok(RegisteredConversation::Named(session_id))
        }
    }
}

/// Matches a Claude registry entry first by exact `tmux` session name (which
/// survives cwd switches and poll lag), then by expanded workspaces and clock
/// skew allowance.
pub(crate) fn registered_claude_conversation_in_workspaces(
    registry_root: &Path,
    workspaces: &[PathBuf],
    launched_at: u64,
    recorded_id: Option<&str>,
    tmux_name: Option<&str>,
    skew_seconds: u64,
) -> UiResult<RegisteredConversationMatch> {
    let entries = read_claude_session_registry_in(registry_root);
    let pick_unique =
        |mut candidates: Vec<ClaudeRegisteredSession>| -> Option<RegisteredConversationMatch> {
            let mut ids: Vec<String> = candidates.iter().map(|e| e.session_id.clone()).collect();
            ids.sort();
            ids.dedup();
            if ids.is_empty() {
                return None;
            }
            if ids.len() == 1 {
                let entry = candidates
                    .into_iter()
                    .max_by_key(|e| e.updated_at.unwrap_or(e.started_at))?;
                return Some(RegisteredConversationMatch::Named {
                    session_id: entry.session_id,
                    workspace: entry.workspace,
                    started_at: entry.started_at,
                });
            }
            if let Some(id) = recorded_id.filter(|id| ids.iter().any(|named| named == id)) {
                let entry = candidates
                    .into_iter()
                    .filter(|e| e.session_id == id)
                    .max_by_key(|e| e.updated_at.unwrap_or(e.started_at))?;
                return Some(RegisteredConversationMatch::Named {
                    session_id: entry.session_id,
                    workspace: entry.workspace,
                    started_at: entry.started_at,
                });
            }
            candidates.sort_by_key(|e| e.started_at.abs_diff(launched_at));
            if candidates.len() >= 2
                && candidates[0].started_at.abs_diff(launched_at)
                    < candidates[1].started_at.abs_diff(launched_at)
                && candidates[0].session_id != candidates[1].session_id
            {
                let entry = candidates.remove(0);
                return Some(RegisteredConversationMatch::Named {
                    session_id: entry.session_id,
                    workspace: entry.workspace,
                    started_at: entry.started_at,
                });
            }
            None
        };

    // Priority 1: exact tmux session match (survives cwd drift and poll lag).
    if let Some(tmux_name) = tmux_name.filter(|name| !name.is_empty()) {
        let tmux_matches: Vec<ClaudeRegisteredSession> = entries
            .iter()
            .filter(|entry| {
                entry
                    .tmux
                    .as_deref()
                    .is_some_and(|entry_tmux| claude_registry_matches_tmux(entry_tmux, tmux_name))
            })
            .cloned()
            .collect();
        if let Some(found) = pick_unique(tmux_matches) {
            return Ok(found);
        }
    }

    // Priority 2: expanded workspaces + clock skew allowance.
    let expanded = expanded_recovery_workspaces(workspaces);
    let encoded_workspaces: HashSet<String> = expanded
        .iter()
        .map(|workspace| encode_claude_project_path(workspace))
        .collect();
    let matched: Vec<ClaudeRegisteredSession> = entries
        .into_iter()
        .filter(|entry| {
            encoded_workspaces.contains(&encode_claude_project_path(&entry.workspace))
                || path_matches_recovery_workspaces(&entry.workspace, &expanded)
        })
        .filter(|entry| entry.started_at.abs_diff(launched_at) <= skew_seconds)
        .collect();
    let mut named: Vec<String> = matched
        .iter()
        .map(|entry| entry.session_id.clone())
        .collect();
    named.sort();
    named.dedup();
    match named.len() {
        0 => Ok(RegisteredConversationMatch::Unknown),
        1 => {
            let entry = matched
                .into_iter()
                .max_by_key(|e| e.updated_at.unwrap_or(e.started_at))
                .expect("non-empty matched");
            Ok(RegisteredConversationMatch::Named {
                session_id: entry.session_id,
                workspace: entry.workspace,
                started_at: entry.started_at,
            })
        }
        _ => match recorded_id.filter(|id| named.iter().any(|named| named == id)) {
            Some(recorded_id) => {
                let entry = matched
                    .into_iter()
                    .filter(|e| e.session_id == recorded_id)
                    .max_by_key(|e| e.updated_at.unwrap_or(e.started_at))
                    .expect("recorded_id present");
                Ok(RegisteredConversationMatch::Named {
                    session_id: entry.session_id,
                    workspace: entry.workspace,
                    started_at: entry.started_at,
                })
            }
            None => Err(tr("このワークスペースで同時に開始された Claude ターミナルが複数あり、どの会話がこのターミナルのものか判別できません。誤った会話を復元しないよう、中止します。").into()),
        },
    }
}

/// `corrected_managed_claude_conversation_in_workspaces` rooted at the two
/// directories rather than at `HOME`, so that a guard can build one and
/// exercise the whole decision — which evidence is consulted, and in which
/// order — rather than the pieces it is assembled from.
#[cfg(test)]
pub(crate) fn corrected_managed_claude_conversation_in(
    registry_root: &Path,
    projects_root: &Path,
    session: &Session,
    workspace: &Path,
    recorded_transcript: Option<&Path>,
) -> UiResult<Option<CliSession>> {
    corrected_managed_claude_conversation_in_workspaces(
        registry_root,
        projects_root,
        session,
        &[workspace.to_path_buf()],
        recorded_transcript,
    )
}

pub(crate) fn corrected_managed_claude_conversation_in_workspaces(
    registry_root: &Path,
    projects_root: &Path,
    session: &Session,
    workspaces: &[PathBuf],
    recorded_transcript: Option<&Path>,
) -> UiResult<Option<CliSession>> {
    if cli_provider_for_agent(&session.agent) != Some(CliProvider::Claude) {
        return Ok(None);
    }
    let recorded_id = session.native_session_id.as_deref();
    let adopted_from_terminal = terminal_provenance(session).is_some();
    let skew_seconds = if adopted_from_terminal {
        TERMINAL_ADOPT_POLL_SKEW_SECONDS
    } else {
        MANAGED_SESSION_CLOCK_SKEW_SECONDS
    };
    let launched_at = session.launched_at.unwrap_or(session.created_at);
    let expanded = expanded_recovery_workspaces(workspaces);
    let tmux_name = (!session.tmux_name.is_empty()).then_some(session.tmux_name.as_str());
    match registered_claude_conversation_in_workspaces(
        registry_root,
        &expanded,
        launched_at,
        recorded_id,
        tmux_name,
        skew_seconds,
    )? {
        RegisteredConversationMatch::Named {
            session_id: registered,
            ..
        } if Some(registered.as_str()) == recorded_id => {
            return Ok(None);
        }
        RegisteredConversationMatch::Named {
            session_id: registered,
            workspace: reg_workspace,
            ..
        } => {
            let mut search_workspaces = Vec::with_capacity(expanded.len() + 1);
            search_workspaces.push(reg_workspace.clone());
            search_workspaces.extend(expanded.iter().cloned());
            let Some((path, transcript_cwd)) = claude_transcript_path_in_workspaces(
                projects_root,
                &search_workspaces,
                &registered,
            ) else {
                return Err(tr("このターミナルは新しい会話を開始したばかりで、まだ会話ログが書かれていません。1 度メッセージを送ってから、もう一度お試しください。").into());
            };
            let mut found = claude_cli_session_at(&path);
            if found.cwd.is_none() {
                found.cwd = transcript_cwd.or(Some(reg_workspace));
            }
            return Ok(Some(found));
        }
        RegisteredConversationMatch::Unknown => {}
    }
    if is_native_resume_command(&session.agent_command) {
        return Ok(None);
    }
    let Some(recorded_transcript) = recorded_transcript else {
        return Ok(None);
    };
    let reference_time = if adopted_from_terminal {
        launched_at
    } else {
        session.created_at
    };
    if claude_transcript_can_belong_to_managed_session(recorded_transcript, reference_time) {
        return Ok(None);
    }
    if session_display_goal(&session.goal).is_empty() {
        return Err(
            tr("このターミナルに記録されていた Claude 会話は、ターミナルが作られる前に終わった別の会話でした。実際の会話ログを特定できません。「ローカル CLI セッションを検出」から該当する会話を選んでください。")
                .into(),
        );
    }
    match recover_managed_claude_session_in_workspaces(
        projects_root,
        &expanded,
        reference_time,
        &session.goal,
        skew_seconds,
    )? {
        Some(recovered) => Ok(Some(recovered)),
        None => Err(
            tr("このターミナルに記録されていた Claude 会話は、ターミナルが作られる前に終わった別の会話でした。実際の会話ログを特定できません。「ローカル CLI セッションを検出」から該当する会話を選んでください。")
                .into(),
        ),
    }
}

/// Describe one Claude transcript as the session a restore consumes. A file the
/// terminal has only just opened holds no turn to read a title or a last request
/// from, and is still the conversation that terminal is in.
fn claude_cli_session_at(path: &Path) -> CliSession {
    let scan = parse_claude_cli_session_limited(
        path,
        TRANSCRIPT_FILE_MAX_BYTES,
        TRANSCRIPT_FILE_LINE_LIMIT,
    );
    let native_id = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_owned();
    scan.session.unwrap_or_else(|| CliSession {
        provider: CliProvider::Claude,
        native_id: native_id.clone(),
        id: native_id,
        title: None,
        last_user_message: None,
        branch: None,
        updated_at: fs::metadata(path)
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs())
            .unwrap_or_default(),
        path: path.to_path_buf(),
        cwd: claude_transcript_cwd(path),
    })
}

/// Read when a Claude conversation began, from the transcript's own records.
pub(crate) fn claude_transcript_started_at(path: &Path) -> Option<u64> {
    parse_claude_cli_session_limited(path, TRANSCRIPT_FILE_MAX_BYTES, TRANSCRIPT_FILE_LINE_LIMIT)
        .started_at
}

/// A conversation that began before its terminal existed cannot be the
/// conversation that terminal is showing. Older builds matched managed Claude
/// terminals to transcripts by file modification time, which reliably picked an
/// abandoned older conversation over the live one, so a stored identity has to
/// be re-checked before it is used to restore anything.
pub(crate) fn claude_transcript_can_belong_to_managed_session(
    path: &Path,
    created_at: u64,
) -> bool {
    match claude_transcript_started_at(path) {
        Some(started_at) => {
            started_at.saturating_add(MANAGED_SESSION_CLOCK_SKEW_SECONDS) >= created_at
        }
        // Nothing in the transcript contradicts the stored identity.
        None => true,
    }
}

pub(crate) fn shared_session_archive_directory(store_path: &Path) -> PathBuf {
    store_path
        .parent()
        .unwrap_or_else(|| Path::new(".operon"))
        .join("shared-sessions")
}

/// The archive holds whole transcripts — prompts, tool output, source code — so
/// the owner is the only account that may read them. `create_dir_all` applies
/// the process umask, which on a stock Mac leaves `0o755`: every other local
/// account can walk in. Narrowing the directory is what protects the files
/// inside it, including `manifest.json` and `restored-conversation.md`, which
/// other modules write here through `write_file_atomically`.
pub(crate) const SHARED_SESSION_DIRECTORY_MODE: u32 = 0o700;
pub(crate) const SHARED_SESSION_FILE_MODE: u32 = 0o600;

pub(crate) fn create_private_directory(directory: &Path) -> std::io::Result<()> {
    fs::create_dir_all(directory)?;
    fs::set_permissions(
        directory,
        fs::Permissions::from_mode(SHARED_SESSION_DIRECTORY_MODE),
    )
}

/// Copy a provider transcript before importing it. The copy is the durable,
/// provider-neutral source of truth; provider session formats may change or be
/// cleaned up independently after the destination thread is created.
pub(crate) fn snapshot_native_transcript(
    source: &Path,
    archive_root: &Path,
    import_id: Uuid,
) -> Result<PathBuf> {
    let source_file = fs::File::open(source)
        .with_context(|| tf!("元履歴 {p0} を開く処理", p0 = source.display()))?;
    let import_directory = archive_root.join(import_id.to_string());
    // The root is narrowed too: an archive created by an earlier build already
    // exists at the umask default, and a per-import directory inside a
    // world-traversable root is still reachable by path.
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
    let mut destination_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(SHARED_SESSION_FILE_MODE)
        .open(&temporary)
        .with_context(|| tf!("履歴スナップショット {p0} の作成", p0 = temporary.display()))?;
    let mut source_reader = BufReader::new(source_file);
    std::io::copy(&mut source_reader, &mut destination_file)
        .with_context(|| tf!("元履歴 {p0} の複製", p0 = source.display()))?;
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
    Ok(destination)
}

pub(crate) fn scan_codex_cli_sessions_for_resolution(project: &Path) -> CliSessionScan {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return CliSessionScan::default();
    };
    scan_codex_cli_sessions_in_with_limits(
        &home.join(".codex").join("sessions"),
        &home.join(".codex").join("session_index.jsonl"),
        project,
        96,
        TranscriptSearchLimits {
            visited_entries: NATIVE_RESOLUTION_SCAN_VISITED_ENTRIES,
            candidates: 96,
            bytes: NATIVE_RESOLUTION_SCAN_BYTES,
            lines: NATIVE_RESOLUTION_SCAN_LINES,
        },
    )
}

/// Every spelling of the project and its worktrees that another product's
/// record may carry: as Operon or git holds it, and canonicalized. Records are
/// compared against these as written and never resolved themselves, since
/// resolving a record's path is looking inside whatever folder it names
/// (change 265).
pub(crate) fn project_and_worktree_paths(project: &Path) -> HashSet<PathBuf> {
    let mut folders = vec![project.to_path_buf()];
    if let Ok(worktrees) = list_worktrees(project) {
        folders.extend(worktrees.into_iter().map(|worktree| worktree.path));
    }
    folders
        .into_iter()
        .flat_map(|folder| {
            let canonical = folder.canonicalize().ok();
            [Some(folder), canonical]
        })
        .flatten()
        .collect()
}

#[cfg(test)]
pub(crate) fn scan_codex_cli_sessions_in(
    sessions_root: &Path,
    title_index: &Path,
    project: &Path,
    limit: usize,
) -> CliSessionScan {
    scan_codex_cli_sessions_in_with_limits(
        sessions_root,
        title_index,
        project,
        limit,
        TranscriptSearchLimits::default(),
    )
}

pub(crate) fn scan_codex_cli_sessions_in_with_limits(
    sessions_root: &Path,
    title_index: &Path,
    project: &Path,
    limit: usize,
    limits: TranscriptSearchLimits,
) -> CliSessionScan {
    let allowed_paths = project_and_worktree_paths(project);
    scan_codex_cli_sessions_in_with_limits_and_paths(
        sessions_root,
        title_index,
        &allowed_paths,
        limit,
        limits,
    )
}

fn scan_codex_cli_sessions_in_with_limits_and_paths(
    sessions_root: &Path,
    title_index: &Path,
    allowed_paths: &HashSet<PathBuf>,
    limit: usize,
    limits: TranscriptSearchLimits,
) -> CliSessionScan {
    let titles = read_codex_session_titles(title_index, limits.bytes, limits.lines);
    let recent = recent_jsonl_files_from_roots(
        &[("Codex".to_owned(), sessions_root.to_path_buf(), 5)],
        limits.candidates,
        limits.visited_entries,
    );
    let mut sessions = Vec::new();
    let mut truncated = titles.truncated || recent.truncated;
    let mut unreadable_entries = recent.unreadable_entries + usize::from(titles.unreadable);
    let mut remaining_bytes = limits.bytes.saturating_sub(titles.scanned_bytes);
    let mut remaining_lines = limits.lines.saturating_sub(titles.scanned_lines);
    for (_, path) in recent.candidates {
        if remaining_bytes == 0 || remaining_lines == 0 {
            truncated = true;
            break;
        }
        let scan = parse_codex_cli_session_limited(
            &path,
            &titles.titles,
            allowed_paths,
            remaining_bytes,
            remaining_lines.min(TRANSCRIPT_FILE_LINE_LIMIT),
        );
        remaining_bytes = remaining_bytes.saturating_sub(scan.bytes_read);
        remaining_lines = remaining_lines.saturating_sub(scan.lines_read);
        truncated |= scan.truncated;
        unreadable_entries += usize::from(scan.unreadable);
        if let Some(session) = scan.session {
            sessions.push(session);
        }
    }
    sessions.sort_by_key(|session| Reverse(session.updated_at));
    if sessions.len() > limit {
        truncated = true;
    }
    sessions.truncate(limit);
    CliSessionScan {
        sessions,
        truncated,
        unreadable_entries,
    }
}

pub(crate) fn parse_codex_cli_session_limited(
    path: &Path,
    titles: &HashMap<String, String>,
    allowed_paths: &HashSet<PathBuf>,
    max_bytes: u64,
    max_lines: usize,
) -> CliSessionFileScan {
    parse_codex_cli_session_limited_with_matcher(
        path,
        titles,
        |cwd| allowed_paths.contains(cwd),
        max_bytes,
        max_lines,
    )
}

fn parse_codex_cli_session_limited_with_matcher(
    path: &Path,
    titles: &HashMap<String, String>,
    matches_cwd: impl Fn(&Path) -> bool,
    max_bytes: u64,
    max_lines: usize,
) -> CliSessionFileScan {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(_) => {
            return CliSessionFileScan {
                unreadable: true,
                ..CliSessionFileScan::default()
            }
        }
    };
    let metadata = match file.metadata() {
        Ok(metadata) => metadata,
        Err(_) => {
            return CliSessionFileScan {
                unreadable: true,
                ..CliSessionFileScan::default()
            }
        }
    };
    if metadata.len() > TRANSCRIPT_FILE_MAX_BYTES || metadata.len() > max_bytes {
        return CliSessionFileScan {
            truncated: true,
            ..CliSessionFileScan::default()
        };
    }
    let read_limit = metadata.len();
    let mut reader = BufReader::with_capacity(256 * 1024, file.take(read_limit));
    let mut line_buf = Vec::with_capacity(4096);
    let mut session_id = None;
    let mut cwd = None;
    let mut last_user_message = None;
    let mut started_at = None;
    let mut lines_read = 0;
    let mut reached_eof = false;
    let mut unreadable = false;
    while lines_read < max_lines {
        line_buf.clear();
        match reader.read_until(b'\n', &mut line_buf) {
            Ok(0) => {
                reached_eof = true;
                break;
            }
            Ok(_) => {
                if std::str::from_utf8(&line_buf).is_err() {
                    unreadable = true;
                    break;
                }
                lines_read += 1;
            }
            Err(_) => {
                unreadable = true;
                break;
            }
        }
        let Ok(parsed) = parse_codex_session_line(&line_buf) else {
            continue;
        };
        if started_at.is_none() {
            started_at = parsed
                .timestamp
                .as_deref()
                .and_then(parse_rfc3339_utc_seconds);
        }
        if cwd.is_none() {
            cwd = parsed
                .cwd
                .as_deref()
                .filter(|value| !value.is_empty())
                .map(PathBuf::from);
        }
        match parsed.record_type.as_deref() {
            Some("session_meta") => {
                session_id = parsed.payload_session_id.or(session_id);
                cwd = parsed.payload_cwd.map(PathBuf::from).or(cwd);
                if let Some(found_cwd) = cwd.as_deref() {
                    if !matches_cwd(found_cwd) {
                        let bytes_read = read_limit.saturating_sub(reader.get_ref().limit());
                        return CliSessionFileScan {
                            session: None,
                            started_at,
                            bytes_read,
                            lines_read,
                            truncated: false,
                            unreadable: false,
                        };
                    }
                }
            }
            Some("event_msg") => {
                if let Some(goal) = parsed.payload_goal {
                    last_user_message = Some(goal);
                }
            }
            Some("response_item") => {
                if let Some(message) = parsed.payload_user_message {
                    last_user_message = Some(message);
                }
            }
            _ => {}
        }
    }
    let bytes_read = read_limit.saturating_sub(reader.get_ref().limit());
    let grew_while_reading = reader
        .get_ref()
        .get_ref()
        .metadata()
        .map(|latest| latest.len() > read_limit)
        .unwrap_or(true);
    let session = session_id.and_then(|id| {
        let cwd = cwd?;
        matches_cwd(&cwd).then(|| CliSession {
            title: titles.get(&id).cloned(),
            provider: CliProvider::Codex,
            native_id: id.clone(),
            id,
            last_user_message,
            branch: git_branch(&cwd).ok(),
            updated_at: metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs())
                .unwrap_or_default(),
            path: path.to_path_buf(),
            cwd: Some(cwd),
        })
    });
    CliSessionFileScan {
        session,
        started_at,
        bytes_read,
        lines_read,
        truncated: !reached_eof || grew_while_reading,
        unreadable,
    }
}

pub(crate) fn codex_user_message_text(value: &serde_json::Value) -> Option<String> {
    let payload = value.get("payload")?;
    if value.get("type")?.as_str()? != "response_item"
        || payload.get("type")?.as_str()? != "message"
        || payload.get("role")?.as_str()? != "user"
    {
        return None;
    }
    payload
        .get("content")?
        .as_array()?
        .iter()
        .filter(|part| {
            matches!(
                part.get("type").and_then(|value| value.as_str()),
                Some("input_text" | "text")
            )
        })
        .filter_map(|part| part.get("text").and_then(|value| value.as_str()))
        .map(ToOwned::to_owned)
        .reduce(|mut left, right| {
            left.push(' ');
            left.push_str(&right);
            left
        })
}

/// Conversations of one workspace, keyed by ID, each holding the newest time it
/// was seen at and the title to list it under.
/// The index holds one line per submitted turn, not per conversation, so point
/// each session at the transcript `agy` writes for that conversation whenever it
/// exists. A conversation discovered before its first transcript flush keeps the
/// index as its source location.
pub(crate) fn antigravity_cli_sessions(
    store: &Path,
    history_path: &Path,
    conversations: AntigravityConversations,
    limit: usize,
) -> Vec<CliSession> {
    let mut candidates = conversations.into_iter().collect::<Vec<_>>();
    // Conversations arrive from a map, so break ties by ID rather than let the
    // list reorder itself between scans.
    candidates.sort_by(|left, right| {
        Reverse(left.1 .0)
            .cmp(&Reverse(right.1 .0))
            .then_with(|| left.0.cmp(&right.0))
    });
    candidates
        .into_iter()
        .take(limit)
        .map(|(conversation_id, (updated_at, title))| {
            let transcript = antigravity_conversation_transcript_in(store, &conversation_id);
            CliSession {
                provider: CliProvider::Gemini,
                native_id: conversation_id.clone(),
                id: conversation_id.clone(),
                // No stand-in title: a session restored from this one is
                // named after its title first, and "Antigravity の会話 <ID>"
                // would beat the real last request (change 165).
                title,
                last_user_message: None,
                branch: None,
                updated_at,
                path: if transcript.is_file() {
                    transcript
                } else {
                    history_path.to_path_buf()
                },
                cwd: None,
            }
        })
        .collect()
}

/// Read the conversations `agy`'s shared history index attributes to this
/// workspace. Every entry is one submitted turn, and only turns from the second
/// one on carry the conversation they belong to.
pub(crate) fn read_antigravity_history_index(
    history_path: &Path,
    allowed_paths: &HashSet<PathBuf>,
) -> AntigravityIndexScan {
    read_antigravity_history_index_with_matcher(history_path, |workspace| {
        allowed_paths.contains(workspace)
    })
    .0
}

pub(crate) fn read_antigravity_history_index_workspaces(
    history_path: &Path,
    allowed_paths: &[PathBuf],
) -> (AntigravityIndexScan, HashMap<String, PathBuf>) {
    read_antigravity_history_index_with_matcher(history_path, |workspace| {
        path_matches_recovery_workspaces(workspace, allowed_paths)
    })
}

fn read_antigravity_history_index_with_matcher(
    history_path: &Path,
    matches_workspace: impl Fn(&Path) -> bool,
) -> (AntigravityIndexScan, HashMap<String, PathBuf>) {
    let file = match fs::File::open(history_path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (AntigravityIndexScan::default(), HashMap::new())
        }
        Err(_) => {
            return (
                AntigravityIndexScan {
                    unreadable_entries: 1,
                    ..AntigravityIndexScan::default()
                },
                HashMap::new(),
            )
        }
    };
    let metadata = match file.metadata() {
        Ok(metadata) => metadata,
        Err(_) => {
            return (
                AntigravityIndexScan {
                    unreadable_entries: 1,
                    ..AntigravityIndexScan::default()
                },
                HashMap::new(),
            )
        }
    };
    if metadata.len() > TRANSCRIPT_FILE_MAX_BYTES {
        return (
            AntigravityIndexScan {
                truncated: true,
                ..AntigravityIndexScan::default()
            },
            HashMap::new(),
        );
    }
    let mut scan = AntigravityIndexScan::default();
    let mut cwds = HashMap::new();
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    for line_number in 0..TRANSCRIPT_FILE_LINE_LIMIT {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => {
                scan.unreadable_entries += 1;
                break;
            }
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        let Some(workspace) = value.get("workspace").and_then(|value| value.as_str()) else {
            continue;
        };
        if !matches_workspace(Path::new(workspace)) {
            continue;
        }
        let timestamp = value
            .get("timestamp")
            .and_then(|value| value.as_u64())
            .unwrap_or_default();
        let Some(conversation_id) = value
            .get("conversationId")
            .and_then(|value| value.as_str())
            .map(ToOwned::to_owned)
        else {
            continue;
        };
        let timestamp = if timestamp > 100_000_000_000 {
            timestamp / 1_000
        } else {
            timestamp
        };
        let title = value
            .get("display")
            .and_then(|value| value.as_str())
            .map(ToOwned::to_owned);
        let replace = scan
            .conversations
            .get(&conversation_id)
            .is_none_or(|(previous, _)| timestamp >= *previous);
        if replace {
            scan.conversations
                .insert(conversation_id.clone(), (timestamp, title));
            cwds.insert(conversation_id, PathBuf::from(workspace));
        }
        if line_number + 1 == TRANSCRIPT_FILE_LINE_LIMIT {
            scan.truncated = true;
        }
    }
    (scan, cwds)
}

/// List `agy`'s per-process logs, newest process first, with the moment each
/// process started.
///
/// That moment is the file's own creation time. `agy` names the file after the
/// local wall clock, which cannot be compared with a stored timestamp without
/// knowing the timezone, while the creation time is the same instant already in
/// epoch seconds; verified across this Mac's 686 logs, the two never differ by
/// more than a second. A log whose creation time the filesystem does not keep is
/// dropped rather than guessed at.
pub(crate) fn antigravity_process_logs(
    log_directory: &Path,
    scan: &mut AntigravityLogScan,
) -> Vec<(u64, PathBuf)> {
    let entries = match fs::read_dir(log_directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(_) => {
            scan.unreadable_entries += 1;
            return Vec::new();
        }
    };
    let mut logs = Vec::new();
    for (visited, entry) in entries.enumerate() {
        if visited >= ANTIGRAVITY_LOG_VISIT_LIMIT {
            scan.truncated = true;
            break;
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                scan.unreadable_entries += 1;
                continue;
            }
        };
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.starts_with(ANTIGRAVITY_LOG_FILE_PREFIX)
            || !name.ends_with(ANTIGRAVITY_LOG_FILE_SUFFIX)
        {
            continue;
        }
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(_) => {
                scan.unreadable_entries += 1;
                continue;
            }
        };
        // `agy` keeps a `cli.log` symlink to the log of its newest process;
        // following it would read that log a second time.
        if metadata.is_symlink() || !metadata.is_file() {
            continue;
        }
        let Some(started_at) = metadata
            .created()
            .ok()
            .and_then(|created| created.duration_since(UNIX_EPOCH).ok())
            .map(|since_epoch| since_epoch.as_secs())
        else {
            scan.unreadable_entries += 1;
            continue;
        };
        logs.push((started_at, entry.path()));
    }
    logs.sort_by(|left, right| right.cmp(left));
    logs
}

/// Collect every conversation this workspace's `agy` processes attached to,
/// from their own logs.
///
/// The history index cannot answer this alone: `agy` appends a conversation's
/// first turn to it before the conversation has an ID, so a conversation that
/// never received a second turn leaves only an entry naming no conversation and
/// is invisible to discovery. The process log is not: the CLI server names the
/// workspace it opened as it starts, and names every conversation it attaches
/// to afterwards.
pub(crate) fn scan_antigravity_log_conversations(
    log_directory: &Path,
    allowed_paths: &HashSet<PathBuf>,
) -> AntigravityLogScan {
    let mut scan = AntigravityLogScan::default();
    let mut budget = ANTIGRAVITY_LOG_SCAN_BYTE_LIMIT;
    let mut seen = HashSet::new();
    for (_, log) in antigravity_process_logs(log_directory, &mut scan) {
        if budget == 0 {
            scan.truncated = true;
            break;
        }
        let Some(read) = read_antigravity_log_conversations(&log, allowed_paths, &mut budget)
        else {
            scan.unreadable_entries += 1;
            continue;
        };
        scan.truncated |= read.truncated;
        for conversation_id in read.conversation_ids {
            if seen.insert(conversation_id.clone()) {
                scan.conversation_ids.push(conversation_id);
            }
        }
    }
    scan
}

/// Identify the conversation on the screen of the managed terminal launched at
/// `launched_at`, from the log of the `agy` process Operon started for it.
///
/// That process is the first one to open this workspace at or after the launch,
/// and what its terminal shows is the last conversation it attached to: `/clear`
/// leaves the earlier conversation behind. A launch that failed before creating
/// one is skipped rather than treated as the answer, which is what lets a retry
/// resolve to the conversation of its own attempt.
pub(crate) fn antigravity_terminal_conversation_in_workspaces(
    log_directory: &Path,
    allowed_paths: &[PathBuf],
    launched_at: u64,
    skew_seconds: u64,
) -> Option<(String, Option<PathBuf>)> {
    let mut scan = AntigravityLogScan::default();
    let mut logs = antigravity_process_logs(log_directory, &mut scan);
    logs.retain(|(started_at, _)| started_at.saturating_add(skew_seconds) >= launched_at);
    logs.reverse();
    let mut budget = ANTIGRAVITY_LOG_SCAN_BYTE_LIMIT;
    for (_, log) in logs {
        if budget == 0 {
            return None;
        }
        let Some((read, matched_cwd)) =
            read_antigravity_log_conversations_with_matcher(&log, &mut budget, |workspaces| {
                antigravity_log_workspace_matches_recovery(workspaces, allowed_paths)
            })
        else {
            continue;
        };
        if let Some(conversation_id) = read.conversation_ids.last() {
            return Some((conversation_id.clone(), matched_cwd));
        }
    }
    None
}

/// Read one `agy` process log, and only as far as this scan needs it: a log of
/// another workspace is dropped at the line that names the workspace, and a log
/// that names none within its header is not an `agy` process log at all.
/// Returns `None` when the log cannot be opened.
pub(crate) fn read_antigravity_log_conversations(
    path: &Path,
    allowed_paths: &HashSet<PathBuf>,
    budget: &mut u64,
) -> Option<AntigravityLogScan> {
    read_antigravity_log_conversations_with_matcher(path, budget, |workspaces| {
        antigravity_log_workspace_matches(workspaces, allowed_paths)
            .then(|| PathBuf::from(workspaces))
    })
    .map(|(scan, _)| scan)
}

fn read_antigravity_log_conversations_with_matcher(
    path: &Path,
    budget: &mut u64,
    match_workspaces: impl Fn(&str) -> Option<PathBuf>,
) -> Option<(AntigravityLogScan, Option<PathBuf>)> {
    let file = fs::File::open(path).ok()?;
    let readable = (*budget).min(TRANSCRIPT_FILE_MAX_BYTES);
    let mut reader = BufReader::new(file.take(readable));
    let mut line = String::new();
    let mut scan = AntigravityLogScan::default();
    let mut matched_cwd: Option<PathBuf> = None;
    let mut workspace_matched = false;
    let mut read_bytes = 0;
    for line_number in 0..TRANSCRIPT_FILE_LINE_LIMIT {
        line.clear();
        // A log line that is not UTF-8 leaves the reader at an unknown offset;
        // the workspace header and the conversation lines are plain ASCII, so
        // stopping there costs nothing this scan needs.
        let Ok(count) = reader.read_line(&mut line) else {
            break;
        };
        if count == 0 {
            break;
        }
        read_bytes += count as u64;
        if !workspace_matched {
            if let Some(workspaces) = antigravity_log_workspaces(&line) {
                let Some(cwd) = match_workspaces(workspaces) else {
                    break;
                };
                matched_cwd = Some(cwd);
                workspace_matched = true;
                continue;
            }
            if line_number + 1 >= ANTIGRAVITY_LOG_HEAD_LINE_LIMIT {
                break;
            }
            continue;
        }
        if let Some(conversation_id) = antigravity_log_streamed_conversation(&line) {
            scan.conversation_ids.push(conversation_id.to_owned());
        }
        // A log of this workspace that outruns either budget may still name
        // conversations further on, so say so rather than present a partial
        // list as the whole one.
        if read_bytes >= readable || line_number + 1 == TRANSCRIPT_FILE_LINE_LIMIT {
            scan.truncated = true;
        }
    }
    *budget = budget.saturating_sub(read_bytes);
    Some((scan, matched_cwd))
}

pub(crate) fn antigravity_log_workspaces(line: &str) -> Option<&str> {
    line.split_once("workspaceDirs=[")?
        .1
        .split_once(']')
        .map(|(workspaces, _)| workspaces)
}

/// `agy` logs its workspace list the way Go prints a slice, so the bracketed
/// value is either one path or several separated by spaces. A single path may
/// itself contain spaces, so accept the whole value as one path as well as each
/// space-separated part of it.
pub(crate) fn antigravity_log_workspace_matches(
    workspaces: &str,
    allowed_paths: &HashSet<PathBuf>,
) -> bool {
    std::iter::once(workspaces)
        .chain(workspaces.split(' '))
        .any(|candidate| allowed_paths.contains(Path::new(candidate)))
}

fn antigravity_log_workspace_matches_recovery(
    workspaces: &str,
    allowed_paths: &[PathBuf],
) -> Option<PathBuf> {
    std::iter::once(workspaces)
        .chain(workspaces.split(' '))
        .filter(|candidate| !candidate.is_empty())
        .find(|candidate| path_matches_recovery_workspaces(Path::new(candidate), allowed_paths))
        .map(PathBuf::from)
}

/// `agy` logs this line every time its terminal attaches to a conversation, so
/// it names both the conversations a process creates and the ones it reopens.
/// Verified across this Mac's 686 logs: every log that names a created
/// conversation also streams it, 46 logs only stream conversations they did not
/// create, and the last streamed conversation is always the one the process
/// last switched to.
pub(crate) fn antigravity_log_streamed_conversation(line: &str) -> Option<&str> {
    let conversation_id = line
        .split_once("Streaming conversation ")?
        .1
        .split_whitespace()
        .next()?;
    is_safe_cli_session_id(conversation_id).then_some(conversation_id)
}

#[cfg(test)]
pub(crate) fn scan_claude_cli_sessions_in(
    root: &Path,
    project: &Path,
    limit: usize,
) -> CliSessionScan {
    scan_claude_cli_sessions_in_with_limits(root, project, limit, TranscriptSearchLimits::default())
}

#[cfg(test)]
pub(crate) fn scan_claude_cli_sessions_in_with_limits(
    root: &Path,
    project: &Path,
    limit: usize,
    limits: TranscriptSearchLimits,
) -> CliSessionScan {
    let allowed_paths = project_and_worktree_paths(project);
    scan_claude_cli_sessions_in_with_limits_and_paths(root, &allowed_paths, limit, limits)
}

fn scan_claude_cli_sessions_in_with_limits_and_paths(
    root: &Path,
    allowed_paths: &HashSet<PathBuf>,
    limit: usize,
    limits: TranscriptSearchLimits,
) -> CliSessionScan {
    let mut seen_dirs = HashSet::new();
    let mut seen_paths = HashSet::new();
    let candidate_limit = limits.candidates;
    let mut newest = BinaryHeap::<Reverse<(SystemTime, PathBuf, PathBuf)>>::new();
    let mut truncated = false;
    let mut unreadable_entries = 0;
    let mut visited = 0usize;
    let mut workspaces: Vec<PathBuf> = allowed_paths.iter().cloned().collect();
    workspaces.sort();
    for workspace in workspaces {
        let encoded = encode_claude_project_path(&workspace);
        if !seen_dirs.insert(encoded.clone()) {
            continue;
        }
        let directory = root.join(encoded);
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                unreadable_entries += 1;
                continue;
            }
        };
        for entry in entries {
            if visited >= limits.visited_entries {
                truncated = true;
                break;
            }
            visited += 1;
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    unreadable_entries += 1;
                    continue;
                }
            };
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(_) => {
                    unreadable_entries += 1;
                    continue;
                }
            };
            if file_type.is_symlink() || !file_type.is_file() {
                continue;
            }
            let path = entry.path();
            if path
                .extension()
                .is_none_or(|extension| extension != "jsonl")
                || path
                    .file_stem()
                    .is_some_and(|stem| stem.to_string_lossy().starts_with("agent-"))
                || !seen_paths.insert(path.clone())
            {
                continue;
            }
            let modified = match entry.metadata().and_then(|metadata| metadata.modified()) {
                Ok(modified) => modified,
                Err(_) => {
                    unreadable_entries += 1;
                    continue;
                }
            };
            if candidate_limit == 0 {
                truncated = true;
                continue;
            }
            newest.push(Reverse((modified, path, workspace.clone())));
            if newest.len() > candidate_limit {
                newest.pop();
                truncated = true;
            }
        }
    }
    let mut candidates = newest
        .into_iter()
        .map(|Reverse((modified, path, workspace))| (modified, path, workspace))
        .collect::<Vec<_>>();
    candidates.sort_by_key(|(modified, _, _)| Reverse(*modified));
    let mut sessions_by_id: HashMap<String, CliSession> = HashMap::new();
    let mut remaining_bytes = limits.bytes;
    let mut remaining_lines = limits.lines;
    for (_, path, workspace) in candidates {
        if remaining_bytes == 0 || remaining_lines == 0 {
            truncated = true;
            break;
        }
        let file_scan = parse_claude_cli_session_limited(
            &path,
            remaining_bytes,
            remaining_lines.min(TRANSCRIPT_FILE_LINE_LIMIT),
        );
        remaining_bytes = remaining_bytes.saturating_sub(file_scan.bytes_read);
        remaining_lines = remaining_lines.saturating_sub(file_scan.lines_read);
        truncated |= file_scan.truncated;
        if file_scan.unreadable {
            unreadable_entries += 1;
        }
        if let Some(mut session) = file_scan.session {
            if session.cwd.is_none() {
                session.cwd = Some(workspace);
            }
            let replace = sessions_by_id
                .get(&session.native_id)
                .is_none_or(|existing| session.updated_at >= existing.updated_at);
            if replace {
                sessions_by_id.insert(session.native_id.clone(), session);
            }
        }
    }
    let mut sessions: Vec<CliSession> = sessions_by_id.into_values().collect();
    sessions.sort_by_key(|session| std::cmp::Reverse(session.updated_at));
    if sessions.len() > limit {
        truncated = true;
    }
    sessions.truncate(limit);
    CliSessionScan {
        sessions,
        truncated,
        unreadable_entries,
    }
}

/// Claude Code files a conversation under the working directory its process
/// actually resolved, so a project reached through a symlink belongs to the
/// resolved path. Writing or looking for the conversation under the unresolved
/// path silently misses it; an unresolvable path is used as given, which is
/// what discovery did before and what tests exercise.
pub(crate) fn claude_conversation_workspace(project: &Path) -> PathBuf {
    fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf())
}

/// Claude Code replaces every non-alphanumeric position of the path with one
/// dash, counted in UTF-16 code units rather than characters, because it is a
/// JavaScript program. A character outside the Basic Multilingual Plane
/// therefore becomes two dashes, not one. Observed directly from Claude Code
/// 2.1.234: `/private/tmp/operon adv 日本語_probe.v2` becomes
/// `-private-tmp-operon-adv-----probe-v2`, and `/private/tmp/operon🏓adv-emoji`
/// becomes `-private-tmp-operon--adv-emoji`. Counting characters instead would
/// write a restored conversation into a directory Claude Code never reads,
/// which looks like a successful restore that reopens as an empty session.
pub(crate) fn encode_claude_project_path(project: &Path) -> String {
    claude_conversation_workspace(project)
        .display()
        .to_string()
        .encode_utf16()
        .map(|unit| match u8::try_from(unit) {
            Ok(byte) if byte.is_ascii_alphanumeric() => char::from(byte),
            _ => '-',
        })
        .collect()
}

pub(crate) fn claude_message_text(value: &serde_json::Value) -> Option<String> {
    let content = value.get("message")?.get("content")?;
    match content {
        serde_json::Value::String(text) => Some(text.to_owned()),
        serde_json::Value::Array(parts) => parts
            .iter()
            .filter(|part| part.get("type").and_then(|value| value.as_str()) == Some("text"))
            .filter_map(|part| part.get("text").and_then(|value| value.as_str()))
            .map(ToOwned::to_owned)
            .reduce(|mut left, right| {
                left.push(' ');
                left.push_str(&right);
                left
            }),
        _ => None,
    }
}

pub(crate) fn search_local_transcripts(query: &str, limit: usize) -> TranscriptSearchSnapshot {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return TranscriptSearchSnapshot::default();
    };
    let limits = TranscriptSearchLimits::default();
    let title_scan = read_codex_session_titles(
        &home.join(".codex").join("session_index.jsonl"),
        limits.bytes,
        limits.lines,
    );
    let roots = vec![
        ("Codex".to_owned(), home.join(".codex").join("sessions"), 4),
        (
            "Codex".to_owned(),
            home.join(".codex").join("archived_sessions"),
            1,
        ),
        (
            "Claude".to_owned(),
            home.join(CLAUDE_STORE_DIRECTORY)
                .join(CLAUDE_PROJECTS_DIRECTORY),
            2,
        ),
    ];
    let mut snapshot = search_local_transcripts_in(
        &roots,
        &title_scan.titles,
        query,
        limit,
        TranscriptSearchLimits {
            bytes: limits.bytes.saturating_sub(title_scan.scanned_bytes),
            lines: limits.lines.saturating_sub(title_scan.scanned_lines),
            ..limits
        },
    );
    snapshot.truncated |= title_scan.truncated;
    snapshot.unreadable_entries += usize::from(title_scan.unreadable);
    snapshot.scanned_files += usize::from(title_scan.scanned_bytes > 0);
    snapshot.scanned_bytes += title_scan.scanned_bytes;
    snapshot.scanned_lines += title_scan.scanned_lines;
    snapshot
}

struct SpeculativeFileScan {
    file_len: Option<u64>,
    file_scan: TranscriptFileSearch,
}

struct TranscriptSearchWorkerScratch {
    file_buf: Vec<u8>,
    line_buf: Vec<u8>,
    stream_scratch: TranscriptTextScratch,
    lowered_buf: String,
}

impl TranscriptSearchWorkerScratch {
    fn new() -> Self {
        Self {
            file_buf: Vec::with_capacity(512 * 1024),
            line_buf: Vec::with_capacity(8192),
            stream_scratch: TranscriptTextScratch::new(),
            lowered_buf: String::with_capacity(4096),
        }
    }
}

pub(crate) fn search_local_transcripts_in(
    roots: &[(String, PathBuf, usize)],
    codex_titles: &HashMap<String, String>,
    query: &str,
    limit: usize,
    limits: TranscriptSearchLimits,
) -> TranscriptSearchSnapshot {
    let words = query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>();
    if words.is_empty() {
        return TranscriptSearchSnapshot::default();
    }
    let recent = recent_jsonl_files_from_roots(roots, limits.candidates, limits.visited_entries);
    let mut snapshot = TranscriptSearchSnapshot {
        truncated: recent.truncated,
        unreadable_entries: recent.unreadable_entries,
        ..TranscriptSearchSnapshot::default()
    };
    let prefilters = words
        .iter()
        .map(|word| WordPrefilter::new(word))
        .collect::<Vec<_>>();
    let mut remaining_bytes = limits.bytes;
    let mut remaining_lines = limits.lines;
    let workers = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 8);
    let use_parallel = workers > 1
        && recent.candidates.len() >= 4
        && limits.bytes >= 256 * 1024
        && limits.lines > 0
        && limit > 0;

    if !use_parallel {
        let mut scratch = TranscriptSearchWorkerScratch::new();
        for (index, (provider, path)) in recent.candidates.iter().enumerate() {
            if snapshot.matches.len() >= limit {
                snapshot.truncated |= index < recent.candidates.len();
                break;
            }
            if remaining_bytes == 0 || remaining_lines == 0 {
                snapshot.truncated = true;
                break;
            }
            let (_, file_scan) = search_transcript_hit_limited_inner(
                path,
                &words,
                &prefilters,
                remaining_bytes,
                remaining_lines.min(TRANSCRIPT_FILE_LINE_LIMIT),
                &mut scratch,
            );
            commit_transcript_file_scan(
                &mut snapshot,
                &mut remaining_bytes,
                &mut remaining_lines,
                provider,
                path,
                file_scan,
                codex_titles,
            );
        }
        return snapshot;
    }

    let mut fallback_scratch = TranscriptSearchWorkerScratch::new();
    let batch_size = if limit >= recent.candidates.len() {
        recent.candidates.len()
    } else {
        (workers * 2).max(limit)
    };
    let mut batch_start = 0;
    while batch_start < recent.candidates.len() {
        if snapshot.matches.len() >= limit {
            snapshot.truncated = true;
            break;
        }
        if remaining_bytes == 0 || remaining_lines == 0 {
            snapshot.truncated = true;
            break;
        }
        let batch_end = (batch_start + batch_size).min(recent.candidates.len());
        let batch = &recent.candidates[batch_start..batch_end];
        let spec_max_bytes = remaining_bytes;
        let spec_max_lines = remaining_lines.min(TRANSCRIPT_FILE_LINE_LIMIT);
        let thread_count = workers.min(batch.len());
        let next_idx = std::sync::atomic::AtomicUsize::new(0);
        let words_ref = &words;
        let prefilters_ref = &prefilters;
        let next_idx_ref = &next_idx;
        let mut results: Vec<Option<SpeculativeFileScan>> =
            (0..batch.len()).map(|_| None).collect();
        let per_worker = std::thread::scope(|scope| {
            let handles = (0..thread_count)
                .map(|_| {
                    scope.spawn(move || {
                        let mut scratch = TranscriptSearchWorkerScratch::new();
                        let mut local = Vec::new();
                        loop {
                            let idx = next_idx_ref.fetch_add(1, Ordering::Relaxed);
                            if idx >= batch.len() {
                                break;
                            }
                            let (file_len, file_scan) = search_transcript_hit_limited_inner(
                                &batch[idx].1,
                                words_ref,
                                prefilters_ref,
                                spec_max_bytes,
                                spec_max_lines,
                                &mut scratch,
                            );
                            local.push((
                                idx,
                                SpeculativeFileScan {
                                    file_len,
                                    file_scan,
                                },
                            ));
                        }
                        local
                    })
                })
                .collect::<Vec<_>>();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap_or_default())
                .collect::<Vec<_>>()
        });
        for chunk in per_worker {
            for (idx, item) in chunk {
                results[idx] = Some(item);
            }
        }

        let mut done = false;
        for (offset, (provider, path)) in batch.iter().enumerate() {
            let global_index = batch_start + offset;
            if snapshot.matches.len() >= limit {
                snapshot.truncated |= global_index < recent.candidates.len();
                done = true;
                break;
            }
            if remaining_bytes == 0 || remaining_lines == 0 {
                snapshot.truncated = true;
                done = true;
                break;
            }
            let exact_max_bytes = remaining_bytes;
            let exact_max_lines = remaining_lines.min(TRANSCRIPT_FILE_LINE_LIMIT);
            let file_scan = match results[offset].take() {
                Some(spec) => {
                    if spec.file_len.is_some_and(|len| len > exact_max_bytes) {
                        TranscriptFileSearch {
                            truncated: true,
                            ..TranscriptFileSearch::default()
                        }
                    } else if exact_max_lines < spec_max_lines
                        && spec.file_scan.lines_read >= exact_max_lines
                    {
                        search_transcript_hit_limited_inner(
                            path,
                            &words,
                            &prefilters,
                            exact_max_bytes,
                            exact_max_lines,
                            &mut fallback_scratch,
                        )
                        .1
                    } else {
                        spec.file_scan
                    }
                }
                None => {
                    search_transcript_hit_limited_inner(
                        path,
                        &words,
                        &prefilters,
                        exact_max_bytes,
                        exact_max_lines,
                        &mut fallback_scratch,
                    )
                    .1
                }
            };
            commit_transcript_file_scan(
                &mut snapshot,
                &mut remaining_bytes,
                &mut remaining_lines,
                provider,
                path,
                file_scan,
                codex_titles,
            );
        }
        if done {
            break;
        }
        batch_start = batch_end;
    }
    snapshot
}

fn commit_transcript_file_scan(
    snapshot: &mut TranscriptSearchSnapshot,
    remaining_bytes: &mut u64,
    remaining_lines: &mut usize,
    provider: &str,
    path: &Path,
    file_scan: TranscriptFileSearch,
    codex_titles: &HashMap<String, String>,
) {
    *remaining_bytes = remaining_bytes.saturating_sub(file_scan.bytes_read);
    snapshot.scanned_bytes += file_scan.bytes_read;
    snapshot.scanned_files += usize::from(!file_scan.unreadable);
    *remaining_lines = remaining_lines.saturating_sub(file_scan.lines_read);
    snapshot.scanned_lines += file_scan.lines_read;
    if file_scan.truncated {
        snapshot.truncated = true;
    }
    if file_scan.unreadable {
        snapshot.unreadable_entries += 1;
    }
    let session_id = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("session")
        .to_owned();
    let title = file_scan.title.or_else(|| {
        (provider == "Codex")
            .then(|| codex_session_id(&session_id))
            .flatten()
            .and_then(|id| codex_titles.get(&id).cloned())
    });
    if let Some(hit) = file_scan.hit {
        snapshot.matches.push(TranscriptMatch {
            provider: provider.to_owned(),
            session_id,
            title: hit.title.or(title),
            path: path.to_path_buf(),
            snippet: hit.snippet,
            score: None,
        });
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct RecentJsonlScan {
    pub(crate) candidates: Vec<(String, PathBuf)>,
    pub(crate) truncated: bool,
    pub(crate) unreadable_entries: usize,
}

#[cfg(test)]
pub(crate) fn recent_jsonl_files(directory: &Path, max_depth: usize, cap: usize) -> Vec<PathBuf> {
    recent_jsonl_files_from_roots(
        &[(String::new(), directory.to_path_buf(), max_depth)],
        cap,
        FILE_SCAN_VISIT_LIMIT,
    )
    .candidates
    .into_iter()
    .map(|(_, path)| path)
    .collect()
}

#[cfg(test)]
pub(crate) fn search_transcript_hit(path: &Path, words: &[String]) -> Option<TranscriptHit> {
    search_transcript_hit_limited(
        path,
        words,
        TRANSCRIPT_FILE_MAX_BYTES,
        TRANSCRIPT_FILE_LINE_LIMIT,
    )
    .hit
}

#[cfg(test)]
pub(crate) fn search_transcript_hit_limited(
    path: &Path,
    words: &[String],
    max_bytes: u64,
    max_lines: usize,
) -> TranscriptFileSearch {
    let prefilters = words
        .iter()
        .map(|word| WordPrefilter::new(word))
        .collect::<Vec<_>>();
    let mut scratch = TranscriptSearchWorkerScratch::new();
    search_transcript_hit_limited_inner(
        path,
        words,
        &prefilters,
        max_bytes,
        max_lines,
        &mut scratch,
    )
    .1
}

fn search_transcript_hit_limited_inner(
    path: &Path,
    words: &[String],
    prefilters: &[WordPrefilter],
    max_bytes: u64,
    max_lines: usize,
    scratch: &mut TranscriptSearchWorkerScratch,
) -> (Option<u64>, TranscriptFileSearch) {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(_) => {
            return (
                None,
                TranscriptFileSearch {
                    unreadable: true,
                    ..TranscriptFileSearch::default()
                },
            );
        }
    };
    let metadata = match file.metadata() {
        Ok(metadata) => metadata,
        Err(_) => {
            return (
                None,
                TranscriptFileSearch {
                    unreadable: true,
                    ..TranscriptFileSearch::default()
                },
            );
        }
    };
    let file_len = metadata.len();
    if file_len > TRANSCRIPT_FILE_MAX_BYTES || file_len > max_bytes {
        return (
            Some(file_len),
            TranscriptFileSearch {
                truncated: true,
                ..TranscriptFileSearch::default()
            },
        );
    }
    let read_limit = file_len;
    let mut title = None;
    let mut hit_snippet = None;
    let mut lines_read = 0;
    let mut reached_eof = false;
    let mut unreadable = false;

    if file_len <= WHOLE_FILE_FAST_LIMIT && (file_len <= 256 * 1024 || max_lines >= 1_000) {
        scratch.file_buf.clear();
        scratch.file_buf.reserve(file_len as usize);
        let mut take = file.take(read_limit);
        if take.read_to_end(&mut scratch.file_buf).is_err() {
            let bytes_read = read_limit.saturating_sub(take.limit());
            return (
                Some(file_len),
                TranscriptFileSearch {
                    bytes_read,
                    truncated: true,
                    unreadable: true,
                    ..TranscriptFileSearch::default()
                },
            );
        }
        let bytes_read = read_limit.saturating_sub(take.limit());
        let grew_while_reading = take
            .into_inner()
            .metadata()
            .map(|latest| latest.len() > read_limit)
            .unwrap_or(true);
        let buf = scratch.file_buf.as_slice();
        let all_utf8 = std::str::from_utf8(buf).is_ok();
        let total_lines = count_lines(buf);

        if all_utf8 && total_lines < max_lines {
            lines_read = total_lines;
            let any_line_may_match =
                !words.is_empty() && prefilters.iter().all(|p| p.may_match(buf));
            if !any_line_may_match {
                if contains_subslice(buf, b"\"ai-title\"") {
                    title = find_first_ai_title_in_buf(buf);
                }
                return (
                    Some(file_len),
                    TranscriptFileSearch {
                        hit: None,
                        title,
                        bytes_read,
                        lines_read,
                        truncated: grew_while_reading,
                        unreadable: false,
                    },
                );
            }
            for line_bytes in (LineSliceIter { rest: buf }) {
                let want_title = title.is_none() && contains_subslice(line_bytes, b"\"ai-title\"");
                let may_match = if hit_snippet.is_some() || words.is_empty() {
                    false
                } else {
                    prefilters
                        .iter()
                        .all(|prefilter| prefilter.may_match(line_bytes))
                };
                if !want_title && !may_match {
                    continue;
                }
                if may_match {
                    let Ok((is_ai_title, ai_title)) =
                        parse_transcript_text_and_title(line_bytes, &mut scratch.stream_scratch)
                    else {
                        continue;
                    };
                    if is_ai_title {
                        title = ai_title;
                    }
                    let text = scratch.stream_scratch.out.as_str();
                    let lowered: &str = if text.is_ascii() {
                        scratch.lowered_buf.clear();
                        scratch.lowered_buf.push_str(text);
                        scratch.lowered_buf.make_ascii_lowercase();
                        scratch.lowered_buf.as_str()
                    } else {
                        scratch.lowered_buf = text.to_lowercase();
                        scratch.lowered_buf.as_str()
                    };
                    if words.iter().all(|word| lowered.contains(word.as_str())) {
                        hit_snippet = Some(transcript_snippet_with_lowered(text, lowered, words));
                    }
                } else if let Ok((is_ai_title, ai_title)) = parse_ai_title_only(line_bytes) {
                    if is_ai_title {
                        title = ai_title;
                    }
                }
            }
            return (
                Some(file_len),
                TranscriptFileSearch {
                    hit: hit_snippet.map(|snippet| TranscriptHit {
                        snippet,
                        title: title.clone(),
                    }),
                    title,
                    bytes_read,
                    lines_read,
                    truncated: grew_while_reading,
                    unreadable: false,
                },
            );
        }

        let mut iter = LineSliceIter { rest: buf };
        while lines_read < max_lines {
            let Some(line_bytes) = iter.next() else {
                reached_eof = true;
                break;
            };
            if !all_utf8 && std::str::from_utf8(line_bytes).is_err() {
                unreadable = true;
                break;
            }
            lines_read += 1;
            let want_title = title.is_none() && contains_subslice(line_bytes, b"\"ai-title\"");
            let may_match = if hit_snippet.is_some() || words.is_empty() {
                false
            } else {
                prefilters
                    .iter()
                    .all(|prefilter| prefilter.may_match(line_bytes))
            };
            if !want_title && !may_match {
                continue;
            }
            if may_match {
                let Ok((is_ai_title, ai_title)) =
                    parse_transcript_text_and_title(line_bytes, &mut scratch.stream_scratch)
                else {
                    continue;
                };
                if is_ai_title {
                    title = ai_title;
                }
                let text = scratch.stream_scratch.out.as_str();
                let lowered: &str = if text.is_ascii() {
                    scratch.lowered_buf.clear();
                    scratch.lowered_buf.push_str(text);
                    scratch.lowered_buf.make_ascii_lowercase();
                    scratch.lowered_buf.as_str()
                } else {
                    scratch.lowered_buf = text.to_lowercase();
                    scratch.lowered_buf.as_str()
                };
                if words.iter().all(|word| lowered.contains(word.as_str())) {
                    hit_snippet = Some(transcript_snippet_with_lowered(text, lowered, words));
                }
            } else if let Ok((is_ai_title, ai_title)) = parse_ai_title_only(line_bytes) {
                if is_ai_title {
                    title = ai_title;
                }
            }
        }
        return (
            Some(file_len),
            TranscriptFileSearch {
                hit: hit_snippet.map(|snippet| TranscriptHit {
                    snippet,
                    title: title.clone(),
                }),
                title,
                bytes_read,
                lines_read,
                truncated: !reached_eof || grew_while_reading,
                unreadable,
            },
        );
    }

    let mut reader = BufReader::with_capacity(256 * 1024, file.take(read_limit));
    while lines_read < max_lines {
        scratch.line_buf.clear();
        match reader.read_until(b'\n', &mut scratch.line_buf) {
            Ok(0) => {
                reached_eof = true;
                break;
            }
            Ok(_) => {
                if std::str::from_utf8(&scratch.line_buf).is_err() {
                    unreadable = true;
                    break;
                }
                lines_read += 1;
            }
            Err(_) => {
                unreadable = true;
                break;
            }
        }
        let line_bytes = scratch.line_buf.as_slice();
        let want_title = title.is_none() && contains_subslice(line_bytes, b"\"ai-title\"");
        let may_match = if hit_snippet.is_some() || words.is_empty() {
            false
        } else {
            prefilters
                .iter()
                .all(|prefilter| prefilter.may_match(line_bytes))
        };
        if !want_title && !may_match {
            continue;
        }
        if may_match {
            let Ok((is_ai_title, ai_title)) =
                parse_transcript_text_and_title(line_bytes, &mut scratch.stream_scratch)
            else {
                continue;
            };
            if is_ai_title {
                title = ai_title;
            }
            let text = scratch.stream_scratch.out.as_str();
            let lowered: &str = if text.is_ascii() {
                scratch.lowered_buf.clear();
                scratch.lowered_buf.push_str(text);
                scratch.lowered_buf.make_ascii_lowercase();
                scratch.lowered_buf.as_str()
            } else {
                scratch.lowered_buf = text.to_lowercase();
                scratch.lowered_buf.as_str()
            };
            if words.iter().all(|word| lowered.contains(word.as_str())) {
                hit_snippet = Some(transcript_snippet_with_lowered(text, lowered, words));
            }
        } else if let Ok((is_ai_title, ai_title)) = parse_ai_title_only(line_bytes) {
            if is_ai_title {
                title = ai_title;
            }
        }
    }
    let bytes_read = read_limit.saturating_sub(reader.get_ref().limit());
    let grew_while_reading = reader
        .get_ref()
        .get_ref()
        .metadata()
        .map(|latest| latest.len() > read_limit)
        .unwrap_or(true);
    (
        Some(file_len),
        TranscriptFileSearch {
            hit: hit_snippet.map(|snippet| TranscriptHit {
                snippet,
                title: title.clone(),
            }),
            title,
            bytes_read,
            lines_read,
            truncated: !reached_eof || grew_while_reading,
            unreadable,
        },
    )
}

#[derive(Debug, Clone, Default)]
pub(crate) struct CodexTitleScan {
    pub(crate) titles: HashMap<String, String>,
    pub(crate) scanned_bytes: u64,
    pub(crate) scanned_lines: usize,
    pub(crate) truncated: bool,
    pub(crate) unreadable: bool,
}

pub(crate) fn codex_session_id(file_stem: &str) -> Option<String> {
    let suffix = file_stem.rsplit('-').take(5).collect::<Vec<_>>();
    if suffix.len() != 5 {
        return None;
    }
    let id = suffix.into_iter().rev().collect::<Vec<_>>().join("-");
    (id.len() == 36
        && id.chars().enumerate().all(|(index, character)| {
            matches!(index, 8 | 13 | 18 | 23) && character == '-'
                || !matches!(index, 8 | 13 | 18 | 23) && character.is_ascii_hexdigit()
        }))
    .then_some(id)
}
#[allow(dead_code)]
pub(crate) fn transcript_text(value: &serde_json::Value) -> String {
    fn append_text(value: &serde_json::Value, chunks: &mut Vec<String>) {
        match value {
            serde_json::Value::String(text) => chunks.push(text.to_owned()),
            serde_json::Value::Array(values) => {
                values.iter().for_each(|value| append_text(value, chunks))
            }
            serde_json::Value::Object(values) => {
                for key in ["text", "message", "content", "text_elements"] {
                    if let Some(value) = values.get(key) {
                        append_text(value, chunks);
                    }
                }
                if let Some(payload) = values.get("payload") {
                    append_text(payload, chunks);
                }
            }
            _ => {}
        }
    }
    let mut chunks = Vec::new();
    append_text(value, &mut chunks);
    chunks.join(" ")
}
#[allow(dead_code)]
pub(crate) fn transcript_snippet(text: &str, words: &[String]) -> String {
    let lowered = text.to_lowercase();
    transcript_snippet_with_lowered(text, &lowered, words)
}

fn transcript_snippet_with_lowered(text: &str, lowered: &str, words: &[String]) -> String {
    let first_match = words
        .iter()
        .filter_map(|word| lowered.find(word))
        .min()
        .unwrap_or(0);
    let first_match = if text.is_char_boundary(first_match) {
        first_match
    } else {
        0
    };
    let start = text[..first_match]
        .char_indices()
        .rev()
        .nth(100)
        .map(|(index, _)| index)
        .unwrap_or(0);
    let tail = &text[start..];
    let preview = tail.chars().take(360).collect::<String>();
    if start > 0 {
        format!("…{preview}")
    } else {
        preview
    }
}

struct LineSliceIter<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for LineSliceIter<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        match self.rest.iter().position(|&b| b == b'\n') {
            Some(pos) => {
                let (line, tail) = self.rest.split_at(pos + 1);
                self.rest = tail;
                Some(line)
            }
            None => {
                let line = self.rest;
                self.rest = &[];
                Some(line)
            }
        }
    }
}

fn count_lines(buf: &[u8]) -> usize {
    if buf.is_empty() {
        return 0;
    }
    let mut newlines = 0usize;
    let (chunks, remainder) = buf.as_chunks::<64>();
    for chunk in chunks {
        let mut c = 0usize;
        for &b in chunk {
            c += usize::from(b == b'\n');
        }
        newlines += c;
    }
    for &b in remainder {
        newlines += usize::from(b == b'\n');
    }
    if buf.last() != Some(&b'\n') {
        newlines += 1;
    }
    newlines
}

fn find_first_ai_title_in_buf(buf: &[u8]) -> Option<String> {
    let needle = b"\"ai-title\"";
    let mut search_from = 0usize;
    while search_from + needle.len() <= buf.len() {
        let rel = find_subslice_pos(&buf[search_from..], needle)?;
        let hit = search_from + rel;
        let line_start = buf[..hit]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |p| p + 1);
        let line_end = buf[hit..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(buf.len(), |p| hit + p + 1);
        if let Ok((true, Some(ai_title))) = parse_ai_title_only(&buf[line_start..line_end]) {
            return Some(ai_title);
        }
        search_from = line_end;
    }
    None
}

fn ascii_anchor_rarity(b: u8) -> u8 {
    if b >= 0x80 {
        return 0;
    }
    match b {
        b'\\' => 7,
        b'q' | b'z' | b'x' | b'j' => 6,
        b'k' | b'v' | b'b' | b'y' | b'w' | b'g' | b'f' | b'h' => 5,
        b'p' | b'd' | b'c' | b'm' => 4,
        b'0'..=b'9' => 3,
        b'l' | b'r' | b'u' | b'n' | b's' | b'o' | b'i' | b'a' | b't' | b'e' => 2,
        b' ' | b'_' | b'-' | b'=' | b':' | b'"' | b'{' | b'}' | b',' | b'/' => 1,
        _ => 5,
    }
}

fn pick_exact_anchor(needle: &[u8]) -> usize {
    if needle.len() >= 3 && needle[0] >= 0xE0 {
        return 2;
    }
    let mut best_idx = 0usize;
    let mut best_score = 0u8;
    for (idx, &b) in needle.iter().enumerate() {
        let score = if b >= 0x80 {
            if idx >= 2 && (0x80..0xC0).contains(&b) {
                6
            } else {
                4
            }
        } else {
            ascii_anchor_rarity(b)
        };
        if score > best_score {
            best_score = score;
            best_idx = idx;
        }
    }
    best_idx
}

fn find_subslice_pos(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let nlen = needle.len();
    if nlen == 0 {
        return Some(0);
    }
    if haystack.len() < nlen {
        return None;
    }
    if nlen == 1 {
        return haystack.iter().position(|&b| b == needle[0]);
    }
    let anchor_idx = pick_exact_anchor(needle);
    let anchor = needle[anchor_idx];
    let mate_idx = if anchor_idx + 1 < nlen {
        anchor_idx + 1
    } else {
        anchor_idx - 1
    };
    let mate = needle[mate_idx];
    let mut pos = anchor_idx;
    let end = haystack.len() - nlen + anchor_idx;
    while pos <= end {
        let rel = haystack[pos..=end].iter().position(|&b| b == anchor)?;
        let hit_pos = pos + rel;
        let start = hit_pos - anchor_idx;
        if haystack[start + mate_idx] == mate && &haystack[start..start + nlen] == needle {
            return Some(start);
        }
        pos = hit_pos + 1;
    }
    None
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    find_subslice_pos(haystack, needle).is_some()
}

#[derive(Clone)]
struct ByteRunMatcher {
    needle_lower: Vec<u8>,
    anchor_idx: usize,
    mate_idx: usize,
    anchor_is_ascii_letter: bool,
    mate_is_ascii_letter: bool,
    pure_ascii: bool,
    has_ascii_letters: bool,
}

impl ByteRunMatcher {
    fn new(needle_lower: Vec<u8>) -> Self {
        let pure_ascii = needle_lower.is_ascii();
        let has_ascii_letters = needle_lower.iter().any(u8::is_ascii_lowercase);
        let mut anchor_idx = 0usize;
        let mut best_score = 0u8;
        for (idx, &b) in needle_lower.iter().enumerate() {
            let score = if b >= 0x80 {
                if idx >= 2 && (0x80..0xC0).contains(&b) {
                    7
                } else {
                    5
                }
            } else {
                ascii_anchor_rarity(b)
            };
            if score > best_score {
                best_score = score;
                anchor_idx = idx;
            }
        }
        let mate_idx = if anchor_idx + 1 < needle_lower.len() {
            anchor_idx + 1
        } else {
            anchor_idx.saturating_sub(1)
        };
        let anchor_is_ascii_letter = needle_lower
            .get(anchor_idx)
            .is_some_and(u8::is_ascii_lowercase);
        let mate_is_ascii_letter = needle_lower
            .get(mate_idx)
            .is_some_and(u8::is_ascii_lowercase);
        Self {
            needle_lower,
            anchor_idx,
            mate_idx,
            anchor_is_ascii_letter,
            mate_is_ascii_letter,
            pure_ascii,
            has_ascii_letters,
        }
    }

    fn matches(&self, haystack: &[u8]) -> bool {
        if !self.has_ascii_letters {
            return contains_subslice(haystack, &self.needle_lower);
        }
        let nlen = self.needle_lower.len();
        if nlen == 0 {
            return true;
        }
        if haystack.len() < nlen {
            return false;
        }
        let anchor = self.needle_lower[self.anchor_idx];
        let mate = self.needle_lower[self.mate_idx];
        let mut pos = self.anchor_idx;
        let end = haystack.len() - nlen + self.anchor_idx;
        while pos <= end {
            let found = if self.anchor_is_ascii_letter {
                haystack[pos..=end]
                    .iter()
                    .position(|&b| (b | 0x20) == anchor)
            } else {
                haystack[pos..=end].iter().position(|&b| b == anchor)
            };
            let Some(rel) = found else {
                return false;
            };
            let hit_pos = pos + rel;
            let start = hit_pos - self.anchor_idx;
            let hb_mate = haystack[start + self.mate_idx];
            let mate_ok = if self.mate_is_ascii_letter {
                (hb_mate | 0x20) == mate
            } else {
                hb_mate == mate
            };
            if mate_ok {
                let window = &haystack[start..start + nlen];
                let matched = if self.pure_ascii {
                    window.eq_ignore_ascii_case(&self.needle_lower)
                } else {
                    window
                        .iter()
                        .zip(self.needle_lower.iter())
                        .all(|(&h, &n)| h == n || (n.is_ascii_lowercase() && (h | 0x20) == n))
                };
                if matched {
                    return true;
                }
            }
            pos = hit_pos + 1;
        }
        false
    }
}

struct WordPrefilter {
    tokens: Vec<TokenPrefilter>,
    fallback_true: bool,
}

impl WordPrefilter {
    fn new(word: &str) -> Self {
        if !word.contains(' ') {
            return Self {
                tokens: vec![TokenPrefilter::new(word)],
                fallback_true: false,
            };
        }
        let parts: Vec<TokenPrefilter> = word
            .split(' ')
            .filter(|part| !part.is_empty())
            .map(TokenPrefilter::new)
            .collect();
        if parts.is_empty() {
            Self {
                tokens: Vec::new(),
                fallback_true: true,
            }
        } else {
            Self {
                tokens: parts,
                fallback_true: false,
            }
        }
    }

    fn may_match(&self, line: &[u8]) -> bool {
        if self.fallback_true {
            return true;
        }
        self.tokens.iter().all(|token| token.may_match(line))
    }
}

struct TokenPrefilter {
    impossible: bool,
    is_pure_ascii: bool,
    all_non_ascii_caseless: bool,
    has_i: bool,
    has_k: bool,
    escapable_mask: u8,
    ascii_mask: u128,
    matcher: ByteRunMatcher,
    ascii_sub_matchers: Vec<ByteRunMatcher>,
}

impl TokenPrefilter {
    fn new(token: &str) -> Self {
        let impossible = token.chars().any(char::is_uppercase);
        let is_pure_ascii = token.is_ascii();
        let all_non_ascii_caseless = !is_pure_ascii
            && token
                .chars()
                .filter(|c| !c.is_ascii())
                .all(is_guaranteed_caseless_non_ascii);
        let mut has_i = false;
        let mut has_k = false;
        let mut escapable_mask = 0u8;
        let mut ascii_mask = 0u128;
        for &b in token.as_bytes() {
            if b < 128 {
                ascii_mask |= 1u128 << b;
                if b.is_ascii_lowercase() {
                    ascii_mask |= 1u128 << b.to_ascii_uppercase();
                }
                match b {
                    b'i' => has_i = true,
                    b'k' => has_k = true,
                    b'"' => escapable_mask |= 1 << 0,
                    b'\\' => escapable_mask |= 1 << 1,
                    b'/' => escapable_mask |= 1 << 2,
                    b'\n' => escapable_mask |= 1 << 3,
                    b'\r' => escapable_mask |= 1 << 4,
                    b'\t' => escapable_mask |= 1 << 5,
                    0x08 => escapable_mask |= 1 << 6,
                    0x0c => escapable_mask |= 1 << 7,
                    _ => {}
                }
            }
        }
        let mut ascii_sub_matchers = Vec::new();
        if !is_pure_ascii && !all_non_ascii_caseless {
            let mut run = Vec::new();
            for &b in token.as_bytes() {
                if b < 128 {
                    run.push(b);
                } else if !run.is_empty() {
                    ascii_sub_matchers.push(ByteRunMatcher::new(std::mem::take(&mut run)));
                }
            }
            if !run.is_empty() {
                ascii_sub_matchers.push(ByteRunMatcher::new(run));
            }
        }
        Self {
            impossible,
            is_pure_ascii,
            all_non_ascii_caseless,
            has_i,
            has_k,
            escapable_mask,
            ascii_mask,
            matcher: ByteRunMatcher::new(token.as_bytes().to_vec()),
            ascii_sub_matchers,
        }
    }

    fn may_match(&self, line: &[u8]) -> bool {
        if self.impossible {
            return false;
        }
        if self.is_pure_ascii || self.all_non_ascii_caseless {
            if self.matcher.matches(line) {
                return true;
            }
            if line.contains(&b'\\') {
                if self.escapable_mask != 0
                    && line_has_matching_short_escape(line, self.escapable_mask)
                {
                    return true;
                }
                if line_has_relevant_unicode_escape(
                    line,
                    self.ascii_mask,
                    !self.is_pure_ascii,
                    self.has_i,
                    self.has_k,
                ) {
                    return true;
                }
            }
            if (self.has_i && contains_subslice(line, b"\xc4\xb0"))
                || (self.has_k && contains_subslice(line, b"\xe2\x84\xaa"))
            {
                return true;
            }
            return false;
        }
        // Non-ASCII with at least one character outside guaranteed-caseless CJK/Hangul ranges.
        let has_backslash = line.contains(&b'\\');
        let has_u_escape = has_backslash
            && line_has_relevant_unicode_escape(
                line,
                self.ascii_mask,
                true,
                self.has_i,
                self.has_k,
            );
        if line.is_ascii() {
            return has_u_escape;
        }
        if self.ascii_sub_matchers.is_empty() {
            return true;
        }
        let has_short_esc = has_backslash
            && self.escapable_mask != 0
            && line_has_matching_short_escape(line, self.escapable_mask);
        let has_unicode_fold = (self.has_i && contains_subslice(line, b"\xc4\xb0"))
            || (self.has_k && contains_subslice(line, b"\xe2\x84\xaa"));
        if has_short_esc || has_u_escape || has_unicode_fold {
            return true;
        }
        self.ascii_sub_matchers.iter().all(|m| m.matches(line))
    }
}

fn is_guaranteed_caseless_non_ascii(c: char) -> bool {
    matches!(
        c,
        '\u{2E80}'..='\u{9FFF}'
            | '\u{AC00}'..='\u{D7AF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{323AF}'
    )
}

fn line_has_matching_short_escape(line: &[u8], escapable_mask: u8) -> bool {
    if !line.contains(&b'\\') {
        return false;
    }
    (escapable_mask & (1 << 0) != 0 && contains_subslice(line, b"\\\""))
        || (escapable_mask & (1 << 1) != 0 && contains_subslice(line, b"\\\\"))
        || (escapable_mask & (1 << 2) != 0 && contains_subslice(line, b"\\/"))
        || (escapable_mask & (1 << 3) != 0 && contains_subslice(line, b"\\n"))
        || (escapable_mask & (1 << 4) != 0 && contains_subslice(line, b"\\r"))
        || (escapable_mask & (1 << 5) != 0 && contains_subslice(line, b"\\t"))
        || (escapable_mask & (1 << 6) != 0 && contains_subslice(line, b"\\b"))
        || (escapable_mask & (1 << 7) != 0 && contains_subslice(line, b"\\f"))
}

fn parse_hex4(bytes: &[u8]) -> Option<u16> {
    if bytes.len() < 4 {
        return None;
    }
    let mut val = 0u16;
    for &b in &bytes[..4] {
        let d = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            _ => return None,
        };
        val = (val << 4) | u16::from(d);
    }
    Some(val)
}

fn line_has_relevant_unicode_escape(
    line: &[u8],
    ascii_mask: u128,
    allow_non_ascii: bool,
    has_i: bool,
    has_k: bool,
) -> bool {
    if line.len() < 6 {
        return false;
    }
    let mut pos = 0usize;
    let limit = line.len() - 5;
    while pos < limit {
        let Some(rel) = line[pos..limit].iter().position(|&b| b == b'\\') else {
            return false;
        };
        let slash_pos = pos + rel;
        if line[slash_pos + 1] == b'u' {
            if let Some(code) = parse_hex4(&line[slash_pos + 2..]) {
                if code < 128 {
                    if (ascii_mask >> code) & 1 != 0 {
                        return true;
                    }
                } else if allow_non_ascii || (has_i && code == 0x0130) || (has_k && code == 0x212A)
                {
                    return true;
                }
            }
            pos = slash_pos + 2;
        } else {
            pos = slash_pos + 1;
        }
    }
    false
}

const MAX_TRANSCRIPT_STREAM_DEPTH: usize = 48;

#[derive(Default)]
struct TranscriptSlot {
    buf: String,
    has_chunk: bool,
}

impl TranscriptSlot {
    fn clear(&mut self) {
        self.buf.clear();
        self.has_chunk = false;
    }

    fn push_chunk(&mut self, text: &str) {
        if self.has_chunk {
            self.buf.push(' ');
        }
        self.buf.push_str(text);
        self.has_chunk = true;
    }

    fn extend_from_slot(&mut self, child: &TranscriptSlot) {
        if child.has_chunk {
            self.push_chunk(&child.buf);
        }
    }
}

struct TranscriptTextScratch {
    out: String,
    slots: Vec<[TranscriptSlot; 5]>,
}

impl TranscriptTextScratch {
    fn new() -> Self {
        Self {
            out: String::with_capacity(4096),
            slots: Vec::with_capacity(12),
        }
    }

    fn ensure_depth(&mut self, depth: usize) {
        while self.slots.len() <= depth {
            self.slots.push(Default::default());
        }
    }
}

#[derive(Clone, Copy)]
enum TranscriptKey {
    Slot(usize),
    Type,
    AiTitle,
    Other,
}

struct TranscriptKeySeed {
    is_root: bool,
}

impl<'de> serde::de::DeserializeSeed<'de> for TranscriptKeySeed {
    type Value = TranscriptKey;

    fn deserialize<D>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_str(self)
    }
}

impl<'de> serde::de::Visitor<'de> for TranscriptKeySeed {
    type Value = TranscriptKey;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON object key")
    }

    fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        Ok(match v {
            "text" => TranscriptKey::Slot(0),
            "message" => TranscriptKey::Slot(1),
            "content" => TranscriptKey::Slot(2),
            "text_elements" => TranscriptKey::Slot(3),
            "payload" => TranscriptKey::Slot(4),
            "type" if self.is_root => TranscriptKey::Type,
            "aiTitle" if self.is_root => TranscriptKey::AiTitle,
            _ => TranscriptKey::Other,
        })
    }
}

struct IsAiTitleSeed;

impl<'de> serde::de::DeserializeSeed<'de> for IsAiTitleSeed {
    type Value = bool;

    fn deserialize<D>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(self)
    }
}

impl<'de> serde::de::Visitor<'de> for IsAiTitleSeed {
    type Value = bool;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("any JSON value")
    }

    fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E> {
        Ok(v == "ai-title")
    }
    fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
        Ok(false)
    }
    fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
        Ok(false)
    }
    fn visit_i128<E>(self, _: i128) -> std::result::Result<Self::Value, E> {
        Ok(false)
    }
    fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
        Ok(false)
    }
    fn visit_u128<E>(self, _: u128) -> std::result::Result<Self::Value, E> {
        Ok(false)
    }
    fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
        Ok(false)
    }
    fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
        Ok(false)
    }
    fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
        Ok(false)
    }
    fn visit_seq<A>(self, mut seq: A) -> std::result::Result<Self::Value, A::Error>
    where
        A: serde::de::SeqAccess<'de>,
    {
        while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
        Ok(false)
    }
    fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
    where
        A: serde::de::MapAccess<'de>,
    {
        while map
            .next_entry::<serde::de::IgnoredAny, serde::de::IgnoredAny>()?
            .is_some()
        {}
        Ok(false)
    }
}

struct OptionalStringSeed;

impl<'de> serde::de::DeserializeSeed<'de> for OptionalStringSeed {
    type Value = Option<String>;

    fn deserialize<D>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(self)
    }
}

impl<'de> serde::de::Visitor<'de> for OptionalStringSeed {
    type Value = Option<String>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("any JSON value")
    }

    fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E> {
        Ok(Some(v.to_owned()))
    }
    fn visit_string<E>(self, v: String) -> std::result::Result<Self::Value, E> {
        Ok(Some(v))
    }
    fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_i128<E>(self, _: i128) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_u128<E>(self, _: u128) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_seq<A>(self, mut seq: A) -> std::result::Result<Self::Value, A::Error>
    where
        A: serde::de::SeqAccess<'de>,
    {
        while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
        Ok(None)
    }
    fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
    where
        A: serde::de::MapAccess<'de>,
    {
        while map
            .next_entry::<serde::de::IgnoredAny, serde::de::IgnoredAny>()?
            .is_some()
        {}
        Ok(None)
    }
}

fn append_transcript_value_into(value: &serde_json::Value, target: &mut TranscriptSlot) {
    match value {
        serde_json::Value::String(text) => target.push_chunk(text),
        serde_json::Value::Array(values) => {
            for item in values {
                append_transcript_value_into(item, target);
            }
        }
        serde_json::Value::Object(values) => {
            for key in ["text", "message", "content", "text_elements", "payload"] {
                if let Some(child) = values.get(key) {
                    append_transcript_value_into(child, target);
                }
            }
        }
        _ => {}
    }
}

struct TranscriptNodeSeed<'a> {
    scratch: &'a mut TranscriptTextScratch,
    depth: usize,
    target: &'a mut TranscriptSlot,
}

impl<'de, 'a> serde::de::DeserializeSeed<'de> for TranscriptNodeSeed<'a> {
    type Value = ();

    fn deserialize<D>(self, deserializer: D) -> std::result::Result<(), D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(self)
    }
}

impl<'de, 'a> serde::de::Visitor<'de> for TranscriptNodeSeed<'a> {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_str<E>(self, v: &str) -> std::result::Result<(), E> {
        self.target.push_chunk(v);
        Ok(())
    }
    fn visit_bool<E>(self, _: bool) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_i128<E>(self, _: i128) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_u128<E>(self, _: u128) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_unit<E>(self) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_none<E>(self) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_seq<A>(self, mut seq: A) -> std::result::Result<(), A::Error>
    where
        A: serde::de::SeqAccess<'de>,
    {
        while seq
            .next_element_seed(TranscriptNodeSeed {
                scratch: self.scratch,
                depth: self.depth,
                target: self.target,
            })?
            .is_some()
        {}
        Ok(())
    }

    fn visit_map<A>(self, mut map: A) -> std::result::Result<(), A::Error>
    where
        A: serde::de::MapAccess<'de>,
    {
        if self.depth >= MAX_TRANSCRIPT_STREAM_DEPTH {
            let value =
                serde_json::Value::deserialize(serde::de::value::MapAccessDeserializer::new(map))?;
            append_transcript_value_into(&value, self.target);
            return Ok(());
        }
        self.scratch.ensure_depth(self.depth);
        let mut frame = std::mem::take(&mut self.scratch.slots[self.depth]);
        for slot in &mut frame {
            slot.clear();
        }
        while let Some(key) = map.next_key_seed(TranscriptKeySeed { is_root: false })? {
            match key {
                TranscriptKey::Slot(idx) => {
                    frame[idx].clear();
                    map.next_value_seed(TranscriptNodeSeed {
                        scratch: self.scratch,
                        depth: self.depth + 1,
                        target: &mut frame[idx],
                    })?;
                }
                TranscriptKey::Type | TranscriptKey::AiTitle | TranscriptKey::Other => {
                    map.next_value::<serde::de::IgnoredAny>()?;
                }
            }
        }
        for slot in &frame {
            self.target.extend_from_slot(slot);
        }
        self.scratch.slots[self.depth] = frame;
        Ok(())
    }
}

struct RootTranscriptSeed<'a> {
    scratch: &'a mut TranscriptTextScratch,
    is_ai_title: bool,
    ai_title: Option<String>,
}

impl<'de, 'a> serde::de::DeserializeSeed<'de> for &mut RootTranscriptSeed<'a> {
    type Value = ();

    fn deserialize<D>(self, deserializer: D) -> std::result::Result<(), D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(self)
    }
}

impl<'de, 'a> serde::de::Visitor<'de> for &mut RootTranscriptSeed<'a> {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON transcript record")
    }

    fn visit_str<E>(self, v: &str) -> std::result::Result<(), E> {
        self.scratch.out.push_str(v);
        Ok(())
    }
    fn visit_bool<E>(self, _: bool) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_i128<E>(self, _: i128) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_u128<E>(self, _: u128) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_unit<E>(self) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_none<E>(self) -> std::result::Result<(), E> {
        Ok(())
    }
    fn visit_seq<A>(self, mut seq: A) -> std::result::Result<(), A::Error>
    where
        A: serde::de::SeqAccess<'de>,
    {
        let mut slot = TranscriptSlot::default();
        while seq
            .next_element_seed(TranscriptNodeSeed {
                scratch: self.scratch,
                depth: 0,
                target: &mut slot,
            })?
            .is_some()
        {}
        self.scratch.out = slot.buf;
        Ok(())
    }

    fn visit_map<A>(self, mut map: A) -> std::result::Result<(), A::Error>
    where
        A: serde::de::MapAccess<'de>,
    {
        self.scratch.ensure_depth(0);
        let mut frame = std::mem::take(&mut self.scratch.slots[0]);
        for slot in &mut frame {
            slot.clear();
        }
        while let Some(key) = map.next_key_seed(TranscriptKeySeed { is_root: true })? {
            match key {
                TranscriptKey::Slot(idx) => {
                    frame[idx].clear();
                    map.next_value_seed(TranscriptNodeSeed {
                        scratch: self.scratch,
                        depth: 1,
                        target: &mut frame[idx],
                    })?;
                }
                TranscriptKey::Type => {
                    self.is_ai_title = map.next_value_seed(IsAiTitleSeed)?;
                }
                TranscriptKey::AiTitle => {
                    self.ai_title = map.next_value_seed(OptionalStringSeed)?;
                }
                TranscriptKey::Other => {
                    map.next_value::<serde::de::IgnoredAny>()?;
                }
            }
        }
        let mut out_slot = TranscriptSlot {
            buf: std::mem::take(&mut self.scratch.out),
            has_chunk: false,
        };
        out_slot.buf.clear();
        for slot in &frame {
            out_slot.extend_from_slot(slot);
        }
        self.scratch.out = out_slot.buf;
        self.scratch.slots[0] = frame;
        Ok(())
    }
}

fn parse_transcript_text_and_title(
    line_bytes: &[u8],
    scratch: &mut TranscriptTextScratch,
) -> std::result::Result<(bool, Option<String>), serde_json::Error> {
    scratch.out.clear();
    let mut seed = RootTranscriptSeed {
        scratch,
        is_ai_title: false,
        ai_title: None,
    };
    let mut de = serde_json::Deserializer::from_slice(line_bytes);
    serde::de::DeserializeSeed::deserialize(&mut seed, &mut de)?;
    de.end()?;
    Ok((seed.is_ai_title, seed.ai_title))
}

struct AiTitleOnlyVisitor;

impl<'de> serde::de::Visitor<'de> for AiTitleOnlyVisitor {
    type Value = (bool, Option<String>);

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("any JSON value")
    }

    fn visit_str<E>(self, _: &str) -> std::result::Result<Self::Value, E> {
        Ok((false, None))
    }
    fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
        Ok((false, None))
    }
    fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
        Ok((false, None))
    }
    fn visit_i128<E>(self, _: i128) -> std::result::Result<Self::Value, E> {
        Ok((false, None))
    }
    fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
        Ok((false, None))
    }
    fn visit_u128<E>(self, _: u128) -> std::result::Result<Self::Value, E> {
        Ok((false, None))
    }
    fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
        Ok((false, None))
    }
    fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
        Ok((false, None))
    }
    fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
        Ok((false, None))
    }
    fn visit_seq<A>(self, mut seq: A) -> std::result::Result<Self::Value, A::Error>
    where
        A: serde::de::SeqAccess<'de>,
    {
        while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
        Ok((false, None))
    }
    fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
    where
        A: serde::de::MapAccess<'de>,
    {
        let mut is_ai_title = false;
        let mut ai_title = None;
        while let Some(key) = map.next_key_seed(TranscriptKeySeed { is_root: true })? {
            match key {
                TranscriptKey::Type => {
                    is_ai_title = map.next_value_seed(IsAiTitleSeed)?;
                }
                TranscriptKey::AiTitle => {
                    ai_title = map.next_value_seed(OptionalStringSeed)?;
                }
                _ => {
                    map.next_value::<serde::de::IgnoredAny>()?;
                }
            }
        }
        Ok((is_ai_title, ai_title))
    }
}

fn parse_ai_title_only(
    line_bytes: &[u8],
) -> std::result::Result<(bool, Option<String>), serde_json::Error> {
    let mut de = serde_json::Deserializer::from_slice(line_bytes);
    let result = serde::Deserializer::deserialize_any(&mut de, AiTitleOnlyVisitor)?;
    de.end()?;
    Ok(result)
}

#[derive(Default)]
struct ClaudeParsedLine {
    timestamp: Option<String>,
    cwd: Option<String>,
    record_type: Option<String>,
    custom_title: Option<String>,
    ai_title: Option<String>,
    git_branch: Option<String>,
    user_message: Option<String>,
}

fn parse_claude_session_line(
    line_bytes: &[u8],
) -> std::result::Result<ClaudeParsedLine, serde_json::Error> {
    struct ClaudeLineVisitor;
    impl<'de> serde::de::Visitor<'de> for ClaudeLineVisitor {
        type Value = ClaudeParsedLine;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a Claude JSONL record")
        }

        fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            let mut out = ClaudeParsedLine::default();
            while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                match key.as_ref() {
                    "timestamp" => out.timestamp = map.next_value_seed(OptionalStringSeed)?,
                    "cwd" => out.cwd = map.next_value_seed(OptionalStringSeed)?,
                    "type" => out.record_type = map.next_value_seed(OptionalStringSeed)?,
                    "customTitle" => out.custom_title = map.next_value_seed(OptionalStringSeed)?,
                    "aiTitle" => out.ai_title = map.next_value_seed(OptionalStringSeed)?,
                    "gitBranch" => out.git_branch = map.next_value_seed(OptionalStringSeed)?,
                    "message" => {
                        if out
                            .record_type
                            .as_deref()
                            .is_some_and(|kind| kind != "user")
                        {
                            map.next_value::<serde::de::IgnoredAny>()?;
                        } else {
                            out.user_message = map.next_value_seed(ClaudeMessageSeed)?;
                        }
                    }
                    _ => {
                        map.next_value::<serde::de::IgnoredAny>()?;
                    }
                }
            }
            Ok(out)
        }
    }

    struct ClaudeMessageSeed;
    impl<'de> serde::de::DeserializeSeed<'de> for ClaudeMessageSeed {
        type Value = Option<String>;
        fn deserialize<D>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error>
        where
            D: serde::Deserializer<'de>,
        {
            deserializer.deserialize_any(self)
        }
    }
    impl<'de> serde::de::Visitor<'de> for ClaudeMessageSeed {
        type Value = Option<String>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a Claude message object")
        }
        fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i128<E>(self, _: i128) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u128<E>(self, _: u128) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_str<E>(self, _: &str) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_seq<A>(self, mut seq: A) -> std::result::Result<Self::Value, A::Error>
        where
            A: serde::de::SeqAccess<'de>,
        {
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
            Ok(None)
        }
        fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            let mut content = None;
            while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                if key.as_ref() == "content" {
                    content = map.next_value_seed(ClaudeContentSeed)?;
                } else {
                    map.next_value::<serde::de::IgnoredAny>()?;
                }
            }
            Ok(content)
        }
    }

    struct ClaudeContentSeed;
    impl<'de> serde::de::DeserializeSeed<'de> for ClaudeContentSeed {
        type Value = Option<String>;
        fn deserialize<D>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error>
        where
            D: serde::Deserializer<'de>,
        {
            deserializer.deserialize_any(self)
        }
    }
    impl<'de> serde::de::Visitor<'de> for ClaudeContentSeed {
        type Value = Option<String>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("Claude message content")
        }
        fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E> {
            Ok(Some(v.to_owned()))
        }
        fn visit_string<E>(self, v: String) -> std::result::Result<Self::Value, E> {
            Ok(Some(v))
        }
        fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i128<E>(self, _: i128) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u128<E>(self, _: u128) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            while map
                .next_entry::<serde::de::IgnoredAny, serde::de::IgnoredAny>()?
                .is_some()
            {}
            Ok(None)
        }
        fn visit_seq<A>(self, mut seq: A) -> std::result::Result<Self::Value, A::Error>
        where
            A: serde::de::SeqAccess<'de>,
        {
            let mut joined = String::new();
            let mut has_any = false;
            while let Some(part) = seq.next_element_seed(TextPartSeed {
                allow_input_text: false,
            })? {
                if let Some(text) = part {
                    if has_any {
                        joined.push(' ');
                    }
                    joined.push_str(&text);
                    has_any = true;
                }
            }
            Ok(has_any.then_some(joined))
        }
    }

    let mut de = serde_json::Deserializer::from_slice(line_bytes);
    match serde::Deserializer::deserialize_map(&mut de, ClaudeLineVisitor) {
        Ok(parsed) => {
            de.end()?;
            Ok(parsed)
        }
        Err(_) => {
            let value = serde_json::from_slice::<serde_json::Value>(line_bytes)?;
            let record_type = value
                .get("type")
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned);
            Ok(ClaudeParsedLine {
                timestamp: value
                    .get("timestamp")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
                cwd: value
                    .get("cwd")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
                custom_title: value
                    .get("customTitle")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
                ai_title: value
                    .get("aiTitle")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
                git_branch: value
                    .get("gitBranch")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
                user_message: (record_type.as_deref() == Some("user"))
                    .then(|| claude_message_text(&value))
                    .flatten(),
                record_type,
            })
        }
    }
}

struct TextPartSeed {
    allow_input_text: bool,
}

impl<'de> serde::de::DeserializeSeed<'de> for TextPartSeed {
    type Value = Option<String>;
    fn deserialize<D>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(self)
    }
}

impl<'de> serde::de::Visitor<'de> for TextPartSeed {
    type Value = Option<String>;
    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a message content part")
    }
    fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_i128<E>(self, _: i128) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_u128<E>(self, _: u128) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_str<E>(self, _: &str) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_seq<A>(self, mut seq: A) -> std::result::Result<Self::Value, A::Error>
    where
        A: serde::de::SeqAccess<'de>,
    {
        while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
        Ok(None)
    }
    fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
    where
        A: serde::de::MapAccess<'de>,
    {
        let mut part_type = None;
        let mut text = None;
        while let Some(key) = map.next_key::<Cow<'de, str>>()? {
            match key.as_ref() {
                "type" => part_type = map.next_value_seed(OptionalStringSeed)?,
                "text" => text = map.next_value_seed(OptionalStringSeed)?,
                _ => {
                    map.next_value::<serde::de::IgnoredAny>()?;
                }
            }
        }
        let matches_type = match part_type.as_deref() {
            Some("text") => true,
            Some("input_text") => self.allow_input_text,
            _ => false,
        };
        Ok(if matches_type { text } else { None })
    }
}

#[derive(Default)]
struct CodexParsedLine {
    timestamp: Option<String>,
    cwd: Option<String>,
    record_type: Option<String>,
    payload_session_id: Option<String>,
    payload_cwd: Option<String>,
    payload_goal: Option<String>,
    payload_user_message: Option<String>,
}

fn parse_codex_session_line(
    line_bytes: &[u8],
) -> std::result::Result<CodexParsedLine, serde_json::Error> {
    struct CodexLineVisitor;
    impl<'de> serde::de::Visitor<'de> for CodexLineVisitor {
        type Value = CodexParsedLine;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a Codex JSONL record")
        }
        fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            let mut out = CodexParsedLine::default();
            while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                match key.as_ref() {
                    "timestamp" => out.timestamp = map.next_value_seed(OptionalStringSeed)?,
                    "cwd" => out.cwd = map.next_value_seed(OptionalStringSeed)?,
                    "type" => out.record_type = map.next_value_seed(OptionalStringSeed)?,
                    "payload" => {
                        let skip_payload = matches!(
                            out.record_type.as_deref(),
                            Some(kind) if !matches!(kind, "session_meta" | "event_msg" | "response_item")
                        );
                        if skip_payload {
                            map.next_value::<serde::de::IgnoredAny>()?;
                        } else {
                            let payload = map.next_value_seed(CodexPayloadSeed {
                                record_type: out.record_type.as_deref(),
                            })?;
                            out.payload_session_id = payload.session_id;
                            out.payload_cwd = payload.cwd;
                            out.payload_goal = payload.goal;
                            out.payload_user_message = payload.user_message;
                        }
                    }
                    _ => {
                        map.next_value::<serde::de::IgnoredAny>()?;
                    }
                }
            }
            Ok(out)
        }
    }

    #[derive(Default)]
    struct CodexPayload {
        session_id: Option<String>,
        cwd: Option<String>,
        goal: Option<String>,
        user_message: Option<String>,
    }

    struct CodexPayloadSeed<'a> {
        record_type: Option<&'a str>,
    }
    impl<'de, 'a> serde::de::DeserializeSeed<'de> for CodexPayloadSeed<'a> {
        type Value = CodexPayload;
        fn deserialize<D>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error>
        where
            D: serde::Deserializer<'de>,
        {
            deserializer.deserialize_any(self)
        }
    }
    impl<'de, 'a> serde::de::Visitor<'de> for CodexPayloadSeed<'a> {
        type Value = CodexPayload;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a Codex payload object")
        }
        fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
            Ok(CodexPayload::default())
        }
        fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
            Ok(CodexPayload::default())
        }
        fn visit_i128<E>(self, _: i128) -> std::result::Result<Self::Value, E> {
            Ok(CodexPayload::default())
        }
        fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
            Ok(CodexPayload::default())
        }
        fn visit_u128<E>(self, _: u128) -> std::result::Result<Self::Value, E> {
            Ok(CodexPayload::default())
        }
        fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
            Ok(CodexPayload::default())
        }
        fn visit_str<E>(self, _: &str) -> std::result::Result<Self::Value, E> {
            Ok(CodexPayload::default())
        }
        fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
            Ok(CodexPayload::default())
        }
        fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
            Ok(CodexPayload::default())
        }
        fn visit_seq<A>(self, mut seq: A) -> std::result::Result<Self::Value, A::Error>
        where
            A: serde::de::SeqAccess<'de>,
        {
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
            Ok(CodexPayload::default())
        }
        fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            let mut out = CodexPayload::default();
            let mut saw_session_id = false;
            let mut session_id = None;
            let mut id = None;
            let mut payload_type: Option<String> = None;
            let mut role: Option<String> = None;
            let mut content: Option<String> = None;
            while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                match key.as_ref() {
                    "session_id" if matches!(self.record_type, None | Some("session_meta")) => {
                        saw_session_id = true;
                        session_id = map.next_value_seed(OptionalStringSeed)?;
                    }
                    "id" if matches!(self.record_type, None | Some("session_meta")) => {
                        id = map.next_value_seed(OptionalStringSeed)?;
                    }
                    "cwd" if matches!(self.record_type, None | Some("session_meta")) => {
                        out.cwd = map.next_value_seed(OptionalStringSeed)?;
                    }
                    "goal" if matches!(self.record_type, None | Some("event_msg")) => {
                        out.goal = map.next_value_seed(OptionalStringSeed)?;
                    }
                    "type" if matches!(self.record_type, None | Some("response_item")) => {
                        payload_type = map.next_value_seed(OptionalStringSeed)?;
                    }
                    "role" if matches!(self.record_type, None | Some("response_item")) => {
                        role = map.next_value_seed(OptionalStringSeed)?;
                    }
                    "content"
                        if matches!(self.record_type, None | Some("response_item"))
                            && payload_type.as_deref().is_none_or(|t| t == "message")
                            && role.as_deref().is_none_or(|r| r == "user") =>
                    {
                        content = map.next_value_seed(CodexContentSeed)?;
                    }
                    _ => {
                        map.next_value::<serde::de::IgnoredAny>()?;
                    }
                }
            }
            out.session_id = if saw_session_id { session_id } else { id };
            if payload_type.as_deref() == Some("message") && role.as_deref() == Some("user") {
                out.user_message = content;
            }
            Ok(out)
        }
    }

    struct CodexContentSeed;
    impl<'de> serde::de::DeserializeSeed<'de> for CodexContentSeed {
        type Value = Option<String>;
        fn deserialize<D>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error>
        where
            D: serde::Deserializer<'de>,
        {
            deserializer.deserialize_any(self)
        }
    }
    impl<'de> serde::de::Visitor<'de> for CodexContentSeed {
        type Value = Option<String>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("Codex message content")
        }
        fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i128<E>(self, _: i128) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u128<E>(self, _: u128) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_str<E>(self, _: &str) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            while map
                .next_entry::<serde::de::IgnoredAny, serde::de::IgnoredAny>()?
                .is_some()
            {}
            Ok(None)
        }
        fn visit_seq<A>(self, mut seq: A) -> std::result::Result<Self::Value, A::Error>
        where
            A: serde::de::SeqAccess<'de>,
        {
            let mut joined = String::new();
            let mut has_any = false;
            while let Some(part) = seq.next_element_seed(TextPartSeed {
                allow_input_text: true,
            })? {
                if let Some(text) = part {
                    if has_any {
                        joined.push(' ');
                    }
                    joined.push_str(&text);
                    has_any = true;
                }
            }
            Ok(has_any.then_some(joined))
        }
    }

    let mut de = serde_json::Deserializer::from_slice(line_bytes);
    match serde::Deserializer::deserialize_map(&mut de, CodexLineVisitor) {
        Ok(parsed) => {
            de.end()?;
            Ok(parsed)
        }
        Err(_) => {
            let value = serde_json::from_slice::<serde_json::Value>(line_bytes)?;
            let record_type = value
                .get("type")
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned);
            let payload = value.get("payload");
            Ok(CodexParsedLine {
                timestamp: value
                    .get("timestamp")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
                cwd: value
                    .get("cwd")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
                payload_session_id: (record_type.as_deref() == Some("session_meta"))
                    .then(|| {
                        payload
                            .and_then(|p| p.get("session_id").or_else(|| p.get("id")))
                            .and_then(|v| v.as_str())
                            .map(ToOwned::to_owned)
                    })
                    .flatten(),
                payload_cwd: (record_type.as_deref() == Some("session_meta"))
                    .then(|| {
                        payload
                            .and_then(|p| p.get("cwd"))
                            .and_then(|v| v.as_str())
                            .map(ToOwned::to_owned)
                    })
                    .flatten(),
                payload_goal: (record_type.as_deref() == Some("event_msg"))
                    .then(|| {
                        payload
                            .and_then(|p| p.get("goal"))
                            .and_then(|v| v.as_str())
                            .map(ToOwned::to_owned)
                    })
                    .flatten(),
                payload_user_message: codex_user_message_text(&value),
                record_type,
            })
        }
    }
}
