//! What is listening, and which worktree it belongs to.
//!
//! Running the same task in several worktrees at once is what this application
//! is for, and it is what fills a machine with dev servers on 5173, 5174, and
//! 5175 handed out in start order. Every listening socket has a process, every
//! process has a working directory, and that directory is inside exactly one
//! worktree. This module is the join.
//!
//! A child of `src/git.rs` for what it answers rather than for what it runs:
//! the question is "which worktree owns this", and a worktree is a git idea
//! that the parent already holds. The scan itself is not git, and if a better
//! parent appears this should move — said here so the next reader knows it was
//! a judgement rather than an accident. A top-level module would be a line in
//! `src/main.rs`, which `docs/sdlc/risk.yaml` holds at `paused`.

use crate::*;
use std::sync::{Mutex, OnceLock};

/// One listening socket, already in a form a person can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListeningPort {
    pub(crate) pid: u32,
    pub(crate) process: String,
    pub(crate) port: u16,
    /// The host to connect to, not the host that was bound: a wildcard bind is
    /// `localhost` by the time it gets here, because `*` is not something a
    /// browser can open.
    pub(crate) host: String,
}

/// A folder a listener can be credited to: a session's worktree, one of a
/// project's git worktrees, or a project's root (change 262).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PortRoot {
    /// Canonical, because that is the form `lsof` reports a working directory
    /// in and `git worktree list` reports a worktree in. A stored path spelled
    /// through a symlink would otherwise contain nothing `lsof` ever names.
    pub(crate) path: PathBuf,
    /// Every stored path that resolved to `path`, and `path` itself. A session
    /// is matched against these in the frame, which may not touch the
    /// filesystem to canonicalise its `worktree_path` there.
    pub(crate) spellings: Vec<PathBuf>,
    pub(crate) project_id: Uuid,
    /// How the list names the folder: empty for the project's root, the path
    /// relative to the root when inside it, the folder's own name when not.
    pub(crate) label: String,
}

/// One listener, with where it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AttributedPort {
    pub(crate) port: ListeningPort,
    /// The process's working directory, when `lsof` could read it. Shown in
    /// the confirmation before the process is stopped.
    pub(crate) directory: Option<PathBuf>,
    /// Shared, because the frame clones a session's ports every time it draws
    /// them and the folder is the same for every port in it.
    pub(crate) root: Option<Arc<PortRoot>>,
    /// What `ps` said about the process (change 318). `None` only where no
    /// scan produced this entry; a scan whose `ps` failed still fills it, with
    /// nothing read.
    pub(crate) process: Option<Arc<ListenerProcess>>,
}

/// What the environment of a listener says about the Operon session that
/// started it (change 318).
///
/// A managed session exports `HOOK_SESSION_ENV`, and a process started under
/// it inherits the variable whether or not its parent is still alive — which
/// is the point: a server left behind has usually lost its parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SessionTag {
    /// The value, read from a whole line of `ps -E`.
    Found(String),
    /// A whole line was read and carried no such variable.
    Absent,
    /// No whole line for this PID: `ps` failed, was cut at its ceiling, or the
    /// process had gone. Never taken as `Absent`, so never as "not Operon's".
    Unread,
}

/// One listener's process, as `ps` saw it during the scan (change 318).
/// Every field is optional: a field that did not parse is left out rather
/// than guessed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListenerProcess {
    pub(crate) parent_pid: Option<u32>,
    /// Seconds since the epoch, from the scan's clock minus `ps`'s `etime`.
    pub(crate) started_at: Option<u64>,
    /// The local wall clock `ps` printed, as `MM/DD HH:MM`.
    pub(crate) started: Option<String>,
    /// Already redacted (`redact_command_line`) and capped: the raw line is
    /// never kept, so the frame cannot draw it.
    pub(crate) command: Option<String>,
    pub(crate) session_tag: SessionTag,
}

impl ListenerProcess {
    pub(crate) fn unread() -> Self {
        Self {
            parent_pid: None,
            started_at: None,
            started: None,
            command: None,
            session_tag: SessionTag::Unread,
        }
    }
}

/// The columns of the details read, apart from the tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProcessDetails {
    pub(crate) parent_pid: Option<u32>,
    pub(crate) elapsed_seconds: Option<u64>,
    pub(crate) started: Option<String>,
    pub(crate) command: Option<String>,
}

/// Each asked-about PID's record in `ps` output: the text after the PID.
///
/// `ps` prints arguments and environment values raw, so one process can span
/// several lines. A record therefore runs until the next line that opens with
/// a PID that was asked about, and a line opening with any other number is a
/// continuation. A PID that opens two records is dropped: text inside another
/// process's line spelled it, and which record is real cannot be told. The
/// record a ceiling cut is dropped whole — half a command, or half a session
/// name, is a wrong answer where no answer is an honest one.
fn ps_records(output: &str, truncated: bool, pids: &[u32]) -> HashMap<u32, String> {
    let mut records: Vec<(u32, String)> = Vec::new();
    for line in output.lines() {
        let line = line.trim_start();
        let (first, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match first.parse::<u32>().ok().filter(|pid| pids.contains(pid)) {
            Some(pid) => records.push((pid, rest.to_owned())),
            None => {
                if let Some((_, text)) = records.last_mut() {
                    text.push(' ');
                    text.push_str(line);
                }
            }
        }
    }
    if truncated {
        records.pop();
    }
    let mut opened: HashMap<u32, usize> = HashMap::new();
    for (pid, _) in &records {
        *opened.entry(*pid).or_default() += 1;
    }
    records
        .into_iter()
        .filter(|(pid, _)| opened.get(pid) == Some(&1))
        .collect()
}

/// Read `ps -ww -o pid=,ppid=,etime=,lstart=,command=` run under `LC_ALL=C`.
///
/// `lstart` is five words under the `C` locale (`Tue Nov 24 19:30:42 2026`),
/// so the command starts at the eighth word after the PID; its own spacing is
/// not kept, which is fine for something shown and never run.
pub(crate) fn parse_ps_details(
    output: &str,
    truncated: bool,
    pids: &[u32],
) -> HashMap<u32, ProcessDetails> {
    ps_records(output, truncated, pids)
        .into_iter()
        .map(|(pid, record)| {
            let words: Vec<&str> = record.split_whitespace().collect();
            let command = words
                .get(7..)
                .filter(|rest| !rest.is_empty())
                .map(|rest| redact_command_line(&rest.join(" ")));
            let details = ProcessDetails {
                parent_pid: words.first().and_then(|word| word.parse::<u32>().ok()),
                elapsed_seconds: words.get(1).and_then(|word| parse_elapsed(word)),
                started: words.get(2..7).and_then(parse_lstart),
                command,
            };
            (pid, details)
        })
        .collect()
}

/// `ps`'s `etime`: `[[dd-]hh:]mm:ss`, to seconds.
pub(crate) fn parse_elapsed(text: &str) -> Option<u64> {
    let (days, clock) = match text.split_once('-') {
        Some((days, clock)) => (days.parse::<u64>().ok()?, clock),
        None => (0, text),
    };
    let parts: Vec<u64> = clock
        .split(':')
        .map(|part| part.parse::<u64>().ok())
        .collect::<Option<_>>()?;
    let (hours, minutes, seconds) = match parts.as_slice() {
        [minutes, seconds] => (0, *minutes, *seconds),
        [hours, minutes, seconds] => (*hours, *minutes, *seconds),
        _ => return None,
    };
    if minutes >= 60 || seconds >= 60 || (text.contains('-') && hours >= 24) {
        return None;
    }
    days.checked_mul(24)?
        .checked_add(hours)?
        .checked_mul(60)?
        .checked_add(minutes)?
        .checked_mul(60)?
        .checked_add(seconds)
}

/// `Tue Nov 24 19:30:42 2026` to `11/24 19:30`.
fn parse_lstart(words: &[&str]) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let [_, month, day, clock, _] = words else {
        return None;
    };
    let month = MONTHS.iter().position(|name| name == month)? + 1;
    let day = day
        .parse::<u8>()
        .ok()
        .filter(|day| (1..=31).contains(day))?;
    let mut clock = clock.split(':');
    let hour = clock.next()?.parse::<u8>().ok().filter(|hour| *hour < 24)?;
    let minute = clock
        .next()?
        .parse::<u8>()
        .ok()
        .filter(|minute| *minute < 60)?;
    Some(format!("{month:02}/{day:02} {hour:02}:{minute:02}"))
}

/// Read `ps -E -ww -o pid=,command=`: the arguments, then the environment.
/// Only the session tag is kept; nothing else of the environment leaves this
/// function. The **last** token wins, because the environment follows the
/// arguments and an argument may itself spell the variable; and only a value
/// that passes `is_safe_tmux_name` — the gate every managed name passes —
/// counts, so stray text naming the variable is not taken for a session.
pub(crate) fn parse_ps_environment(
    output: &str,
    truncated: bool,
    pids: &[u32],
) -> HashMap<u32, SessionTag> {
    let prefix = format!("{HOOK_SESSION_ENV}=");
    ps_records(output, truncated, pids)
        .into_iter()
        .map(|(pid, record)| {
            let tag = record
                .split_whitespace()
                .filter_map(|word| word.strip_prefix(prefix.as_str()))
                .next_back()
                .filter(|value| is_safe_tmux_name(value))
                .map_or(SessionTag::Absent, |value| {
                    SessionTag::Found(value.to_owned())
                });
            (pid, tag)
        })
        .collect()
}

/// Words that make the value beside them a secret, matched in any case.
pub(crate) const SECRET_NAME_WORDS: [&str; 8] = [
    "KEY",
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "AUTH",
    "CREDENTIAL",
    "COOKIE",
];

/// Shapes of tokens that are secrets on their own, whatever names them. Kept
/// in step with `match_known_secret_prefix` in `src/remote/agent_view.rs`,
/// which masks the same shapes in what leaves the Mac.
pub(crate) const SECRET_VALUE_PREFIXES: [&str; 33] = [
    "sk-",
    // Stripe secret, restricted and webhook signing keys.
    "sk_live_",
    "sk_test_",
    "rk_live_",
    "rk_test_",
    "whsec_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "xapp-",
    "AKIA",
    "ASIA",
    "AIza",
    "ya29.",
    "GOCSPX-",
    "npm_",
    "pypi-",
    "SG.",
    "shpat_",
    "sbp_",
    "dop_v1_",
    "lin_api_",
    "PMAK-",
    "AGE-SECRET-KEY-1",
    // A JWT's header, and a PEM block's first line.
    "eyJ",
    "-----BEGIN",
];

const REDACTED: &str = "***";

fn names_a_secret(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    SECRET_NAME_WORDS.iter().any(|word| upper.contains(word))
}

fn looks_like_a_secret(value: &str) -> bool {
    SECRET_VALUE_PREFIXES
        .iter()
        .any(|prefix| value.starts_with(prefix))
}

/// A command line with what looks like a secret replaced by `***`, cut to
/// `PORT_COMMAND_MAX_CHARS` characters (change 318).
///
/// A pattern list, so it over-hides rather than under-hides: `--no-auth x`
/// hides `x`. Something shown that should not have been is the failure; a
/// harmless word shown as `***` is not.
pub(crate) fn redact_command_line(command: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut hide_next = false;
    for word in command.split_whitespace() {
        // A hidden word is still read for what it says about the next one:
        // `--auth Bearer x` hides `Bearer` and, through it, `x`.
        let (shown, hides_next) = redact_word(word);
        words.push(if hide_next {
            REDACTED.to_owned()
        } else {
            shown
        });
        hide_next = hides_next;
    }
    let joined = words.join(" ");
    if joined.chars().count() <= PORT_COMMAND_MAX_CHARS {
        return joined;
    }
    let mut cut: String = joined.chars().take(PORT_COMMAND_MAX_CHARS).collect();
    cut.push('…');
    cut
}

/// One word, and whether the word after it is a secret.
fn redact_word(word: &str) -> (String, bool) {
    // `Bearer x`, `Authorization:Bearer x`, `Basic x`: the credential is next.
    let lower = word.to_ascii_lowercase();
    if lower.ends_with("bearer") || lower.ends_with("basic") {
        return (word.to_owned(), true);
    }
    if looks_like_a_secret(word) {
        return (REDACTED.to_owned(), false);
    }
    // `--api-key=x` or `--api-key x`; any other flag's value is read on its
    // own, so `--env=API_KEY=x` and `--db=postgres://u:p@h` are caught too.
    let body = word.trim_start_matches('-');
    let dashes = &word[..word.len() - body.len()];
    if !dashes.is_empty() {
        return match body.split_once('=') {
            Some((name, _)) if names_a_secret(name) => {
                (format!("{dashes}{name}={REDACTED}"), false)
            }
            Some((name, value)) => {
                let (value, hides_next) = redact_word(value);
                (format!("{dashes}{name}={value}"), hides_next)
            }
            None => (word.to_owned(), names_a_secret(body)),
        };
    }
    // `X-Api-Key: x`, `Cookie: a=b`: the header's value is the next word.
    if word.strip_suffix(':').is_some_and(names_a_secret) {
        return (word.to_owned(), true);
    }
    // `API_KEY=x`, and a header written `X-Api-Key:x`.
    for separator in ['=', ':'] {
        if let Some((name, value)) = word.split_once(separator) {
            if !value.is_empty() && !value.starts_with("//") && names_a_secret(name) {
                return (format!("{name}{separator}{REDACTED}"), false);
            }
            if looks_like_a_secret(value) {
                return (format!("{name}{separator}{REDACTED}"), false);
            }
        }
    }
    (redact_url(word), false)
}

/// A URL with its user information and its secret-named query values hidden:
/// `https://u:p@h/?a=1&token=x` to `https://***@h/?a=1&token=***`.
fn redact_url(word: &str) -> String {
    let word = redact_url_user(word);
    let Some((head, query)) = word.split_once('?') else {
        return word;
    };
    let pairs: Vec<String> = query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((name, value)) if names_a_secret(name) || looks_like_a_secret(value) => {
                format!("{name}={REDACTED}")
            }
            _ => pair.to_owned(),
        })
        .collect();
    format!("{head}?{}", pairs.join("&"))
}

/// `https://user:pass@host/` to `https://***@host/`.
fn redact_url_user(word: &str) -> String {
    let Some(scheme_end) = word.find("://") else {
        return word.to_owned();
    };
    let authority_start = scheme_end + 3;
    let rest = &word[authority_start..];
    let authority_end = rest.find('/').unwrap_or(rest.len());
    match rest[..authority_end].rfind('@') {
        Some(at) => format!("{}{REDACTED}{}", &word[..authority_start], &rest[at..]),
        None => word.to_owned(),
    }
}

/// Read `lsof`'s field-per-line output.
///
/// `-F` exists so that nobody has to parse columns, and a command name with a
/// space in it is why that matters. A process block opens with `p<pid>` and
/// carries `c<command>`; the files under it each open with `f<fd>` and are
/// described by `d<device>` and `n<address>`. The address forms seen on this
/// machine are `*:5173`, `127.0.0.1:5173`, and `[::1]:5173`.
///
/// A process that binds the same port on both stacks prints it twice. That is
/// one listener: the identity is the process and the port, not the socket.
pub(crate) fn parse_lsof_listeners(output: &str) -> Vec<ListeningPort> {
    let mut ports: Vec<ListeningPort> = Vec::new();
    let mut pid = None;
    let mut process = String::new();
    for line in output.lines() {
        let Some((field, value)) = line.split_at_checked(1) else {
            continue;
        };
        match field {
            "p" => {
                pid = value.trim().parse::<u32>().ok();
                process.clear();
            }
            "c" => process = value.trim().to_owned(),
            "n" => {
                let (Some(pid), Some(port)) = (pid, parse_listening_port(value.trim())) else {
                    continue;
                };
                if ports
                    .iter()
                    .any(|seen| seen.pid == pid && seen.port == port.0)
                {
                    continue;
                }
                if ports.len() >= PORT_SCAN_MAX_ENTRIES {
                    break;
                }
                ports.push(ListeningPort {
                    pid,
                    process: process.clone(),
                    port: port.0,
                    host: port.1,
                });
            }
            _ => {}
        }
    }
    ports
}

/// Split an address into its port and the host to connect to.
///
/// The port is what follows the last colon, because an IPv6 address is full of
/// them. A wildcard or an unspecified address becomes `localhost`: `*` and `::`
/// say what was bound, and this is what will be opened.
fn parse_listening_port(address: &str) -> Option<(u16, String)> {
    let (host, port) = address.rsplit_once(':')?;
    let port = port.parse::<u16>().ok()?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let host = match host {
        "*" | "" | "::" | "0.0.0.0" => "localhost",
        other => other,
    };
    Some((port, host.to_owned()))
}

/// Read `lsof -a -p <pids> -d cwd -Fn`: a `p<pid>` block whose one file is the
/// working directory.
pub(crate) fn parse_lsof_working_directories(output: &str) -> HashMap<u32, PathBuf> {
    let mut directories = HashMap::new();
    let mut pid = None;
    for line in output.lines() {
        let Some((field, value)) = line.split_at_checked(1) else {
            continue;
        };
        match field {
            "p" => pid = value.trim().parse::<u32>().ok(),
            "n" => {
                if let Some(pid) = pid {
                    directories.insert(pid, PathBuf::from(value.trim()));
                }
            }
            _ => {}
        }
    }
    directories
}

/// Every folder a listener could be credited to, once per canonical path.
///
/// Projects first, so that a project's root and its git worktrees are named
/// relative to that root; then sessions, whose folders are usually one of
/// those already and only add a spelling. Both lookups are parameters so that
/// a test can say what `git worktree list` and the filesystem answer.
pub(crate) fn port_roots(
    projects: &[(Uuid, PathBuf)],
    sessions: &[(Uuid, PathBuf)],
    worktrees_of: impl Fn(&Path) -> Vec<PathBuf>,
    canonical: impl Fn(&Path) -> PathBuf,
) -> Vec<Arc<PortRoot>> {
    let mut roots: Vec<PortRoot> = Vec::new();
    let mut add = |project_id: Uuid, project_root: Option<&Path>, stored: &Path| {
        let path = canonical(stored);
        if let Some(root) = roots.iter_mut().find(|root| root.path == path) {
            if !root.spellings.iter().any(|spelling| spelling == stored) {
                root.spellings.push(stored.to_path_buf());
            }
            return;
        }
        let label = port_root_label(project_root, &path);
        let mut spellings = vec![path.clone()];
        if stored != path {
            spellings.push(stored.to_path_buf());
        }
        roots.push(PortRoot {
            path,
            spellings,
            project_id,
            label,
        });
    };
    for (project_id, project) in projects {
        let root = canonical(project);
        add(*project_id, Some(&root), project);
        for worktree in worktrees_of(project) {
            add(*project_id, Some(&root), &worktree);
        }
    }
    for (project_id, worktree) in sessions {
        let root = projects
            .iter()
            .find(|(id, _)| id == project_id)
            .map(|(_, project)| canonical(project));
        add(*project_id, root.as_deref(), worktree);
    }
    roots.into_iter().map(Arc::new).collect()
}

/// Empty for the root itself, which the list names in words; relative inside
/// the root; the folder's own name for a worktree living elsewhere, which is
/// where `worktree_destination` puts the ones Operon creates.
fn port_root_label(project_root: Option<&Path>, path: &Path) -> String {
    if let Some(root) = project_root {
        if path == root {
            return String::new();
        }
        if let Ok(relative) = path.strip_prefix(root) {
            return relative.display().to_string();
        }
    }
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Give each listener the folder its process is working in.
///
/// The **deepest** containing folder wins. A worktree living inside its own
/// project would otherwise be claimed by both, and the project — which contains
/// everything — would claim every port on the machine that happened to be
/// started underneath it. Since change 262 the project's git worktrees are
/// folders too, whether or not a session is open on them, so a session at the
/// root no longer collects a worktree's servers by default.
pub(crate) fn attribute_ports(
    ports: &[ListeningPort],
    directories: &HashMap<u32, PathBuf>,
    roots: &[Arc<PortRoot>],
) -> Vec<AttributedPort> {
    ports
        .iter()
        .map(|port| {
            let directory = directories.get(&port.pid).cloned();
            let root = directory.as_ref().and_then(|directory| {
                roots
                    .iter()
                    .filter(|root| directory.starts_with(&root.path))
                    .max_by_key(|root| root.path.components().count())
                    .cloned()
            });
            AttributedPort {
                port: port.clone(),
                directory,
                root,
                process: None,
            }
        })
        .collect()
}

/// 443 and 8443 are the two ports a person means `https` by. Everything else is
/// guessed as `http`, which is what a dev server is, and a wrong guess costs a
/// redirect rather than a mystery.
pub(crate) fn port_url(port: &ListeningPort) -> String {
    let scheme = if matches!(port.port, 443 | 8443) {
        "https"
    } else {
        "http"
    };
    format!("{scheme}://{}:{}/", port.host, port.port)
}

/// One reading of what is listening, attributed.
///
/// Returns a reading rather than a `Result` because every way this can fail —
/// no `lsof`, no permission, a timeout — means the same thing to every caller:
/// nothing is known. A `Result` here would be a decision each caller made
/// separately, and they would not make it the same way.
pub(crate) fn scan_listening_ports(
    projects: &[(Uuid, PathBuf)],
    sessions: &[(Uuid, PathBuf)],
) -> Vec<AttributedPort> {
    scan_listening_ports_with(PORT_SCAN_PROGRAM, PORT_PROCESS_PROGRAM, projects, sessions)
}

/// The reading, with the program named.
///
/// The name is a parameter so that a test can point it at something that is not
/// there and watch the whole path answer "nothing known". The alternative — a
/// test that empties `PATH` — reaches every other test running beside it, and
/// did: it took out the launch test that needs to find `tmux`.
///
/// The projects' git worktrees are listed only once something is listening:
/// a machine serving nothing costs one `lsof` and no `git`. `ps` is asked only
/// about listeners credited to a folder, since nothing else is ever shown.
fn cached_worktrees_for_project(project: &Path) -> Vec<PathBuf> {
    struct Entry {
        git_dir_mtime: Option<SystemTime>,
        worktrees_mtime: Option<SystemTime>,
        checked_at: Instant,
        paths: Vec<PathBuf>,
    }
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Entry>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let git_dir = project.join(".git");
    let git_dir_mtime = fs::metadata(&git_dir).and_then(|m| m.modified()).ok();
    let worktrees_mtime = fs::metadata(git_dir.join("worktrees"))
        .and_then(|m| m.modified())
        .ok();
    if let Ok(map) = cache.lock() {
        if let Some(entry) = map.get(project) {
            if entry.checked_at.elapsed() < Duration::from_secs(5)
                && entry.git_dir_mtime == git_dir_mtime
                && entry.worktrees_mtime == worktrees_mtime
            {
                return entry.paths.clone();
            }
        }
    }
    let paths: Vec<PathBuf> = list_worktrees(project)
        .map(|worktrees| {
            worktrees
                .into_iter()
                .map(|worktree| worktree.path)
                .collect()
        })
        .unwrap_or_default();
    if let Ok(mut map) = cache.lock() {
        if map.len() >= 64 {
            map.clear();
        }
        map.insert(
            project.to_path_buf(),
            Entry {
                git_dir_mtime,
                worktrees_mtime,
                checked_at: Instant::now(),
                paths: paths.clone(),
            },
        );
    }
    paths
}

pub(crate) fn scan_listening_ports_with(
    program: &str,
    process_program: &str,
    projects: &[(Uuid, PathBuf)],
    sessions: &[(Uuid, PathBuf)],
) -> Vec<AttributedPort> {
    let scan_timeout = Duration::from_secs(PORT_SCAN_TIMEOUT_SECONDS);
    let Some(listing) = lsof_output(
        program,
        &["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pcnd"],
        scan_timeout,
    ) else {
        return Vec::new();
    };
    let ports = parse_lsof_listeners(&listing);
    if ports.is_empty() {
        return Vec::new();
    }
    let mut pids: Vec<String> = ports.iter().map(|port| port.pid.to_string()).collect();
    pids.sort();
    pids.dedup();
    let mut arguments = vec!["-a".to_owned()];
    for pid in &pids {
        arguments.push("-p".to_owned());
        arguments.push(pid.clone());
    }
    arguments.extend(["-d".to_owned(), "cwd".to_owned(), "-Fn".to_owned()]);
    let borrowed: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let directories = lsof_output(program, &borrowed, scan_timeout)
        .map(|output| parse_lsof_working_directories(&output))
        .unwrap_or_default();
    // A project whose listing fails still contributes its root.
    let roots = port_roots(projects, sessions, cached_worktrees_for_project, |path| {
        path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
    });
    let mut attributed = attribute_ports(&ports, &directories, &roots);
    let mut shown: Vec<u32> = attributed
        .iter()
        .filter(|port| port.root.is_some())
        .map(|port| port.port.pid)
        .collect();
    shown.sort_unstable();
    shown.dedup();
    if shown.is_empty() {
        return attributed;
    }
    let processes = read_listener_processes(process_program, &shown, now());
    for port in &mut attributed {
        if port.root.is_some() {
            port.process = processes.get(&port.port.pid).cloned();
        }
    }
    attributed
}

/// Both `ps` reads for every listed PID at once — two children per scan,
/// however many listeners (change 318). A PID neither read answered for gets
/// `ListenerProcess::unread()`.
fn read_listener_processes(
    program: &str,
    pids: &[u32],
    scanned_at: u64,
) -> HashMap<u32, Arc<ListenerProcess>> {
    let timeout = Duration::from_secs(PORT_SCAN_TIMEOUT_SECONDS);
    let list = pids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let read = |arguments: &[&str], ceiling: usize| {
        let mut command = Command::new(program);
        // `lstart` in the `C` locale is five fixed English words; in the
        // person's locale it is whatever their language makes of a weekday.
        command.env("LC_ALL", "C").args(arguments);
        run_command_with_output_limit(&mut command, timeout, ceiling, COMMAND_ERROR_MAX_BYTES)
            .ok()
            .map(|limited| {
                (
                    String::from_utf8_lossy(&limited.output.stdout).into_owned(),
                    limited.stdout_truncated,
                )
            })
    };
    let details = read(
        &[
            "-ww",
            "-o",
            "pid=,ppid=,etime=,lstart=,command=",
            "-p",
            &list,
        ],
        PORT_SCAN_MAX_BYTES,
    )
    .map(|(output, truncated)| parse_ps_details(&output, truncated, pids))
    .unwrap_or_default();
    let tags = read(
        &["-E", "-ww", "-o", "pid=,command=", "-p", &list],
        PORT_ENVIRONMENT_MAX_BYTES,
    )
    .map(|(output, truncated)| parse_ps_environment(&output, truncated, pids))
    .unwrap_or_default();
    pids.iter()
        .map(|pid| {
            let mut process = ListenerProcess::unread();
            if let Some(found) = details.get(pid) {
                process.parent_pid = found.parent_pid;
                process.started_at = found
                    .elapsed_seconds
                    .map(|elapsed| scanned_at.saturating_sub(elapsed));
                process.started = found.started.clone();
                process.command = found.command.clone();
            }
            if let Some(tag) = tags.get(pid) {
                process.session_tag = tag.clone();
            }
            (*pid, Arc::new(process))
        })
        .collect()
}

fn lsof_run(program: &str, arguments: &[&str], timeout: Duration) -> Option<Output> {
    let mut command = Command::new(program);
    command.args(arguments);
    run_command_with_output_limit(
        &mut command,
        timeout,
        PORT_SCAN_MAX_BYTES,
        COMMAND_ERROR_MAX_BYTES,
    )
    .ok()
    .map(|limited| limited.output)
}

fn lsof_output(program: &str, arguments: &[&str], timeout: Duration) -> Option<String> {
    // `lsof` exits non-zero when some of what it was asked about has gone away,
    // which is normal here and not a reason to throw away what it did print.
    lsof_run(program, arguments, timeout)
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// What became of a request to stop a listener (change 262).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PortStopOutcome {
    /// Signalled, and a successful read then showed the port free.
    Stopped,
    /// Signalled, and every successful read until the deadline still saw it.
    StillListening,
    /// Signalled, and no read after the signal succeeded.
    Unconfirmed,
    /// The PID no longer listens on that port under that name. Nothing sent.
    NotListening,
    /// The listener could not be read before signalling. Nothing sent.
    Unverified,
    /// PID 0, PID 1, a number no process can have, or Operon itself.
    Refused,
    /// `kill` refused, with what it said.
    Failed(String),
}

/// Who holds `port.port` on `port.pid`, as one read of `lsof` sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListenerRead {
    /// The PID listens on the port under the name the person confirmed.
    Same,
    /// The PID listens on the port under another name. Before the signal that
    /// is not the confirmed listener; after it, the port is still not free.
    Renamed,
    /// The PID does not listen on the port.
    Free,
}

/// Read who holds `port.port` on `port.pid`.
///
/// `None` when the answer is not known: `lsof` could not run, timed out, or
/// found nothing while saying something on stderr — an absence it complained
/// about may be its failure rather than the port's, and "stopped" is never
/// reported on the strength of one.
pub(crate) fn read_listener(program: &str, port: &ListeningPort) -> Option<ListenerRead> {
    let pid = port.pid.to_string();
    let address = format!("-iTCP:{}", port.port);
    let output = lsof_run(
        program,
        &[
            "-nP",
            "-a",
            "-p",
            &pid,
            &address,
            "-sTCP:LISTEN",
            "-F",
            "pcn",
        ],
        Duration::from_secs(PORT_STOP_CHECK_TIMEOUT_SECONDS),
    )?;
    let listeners = parse_lsof_listeners(&String::from_utf8_lossy(&output.stdout));
    let mut holders = listeners
        .iter()
        .filter(|seen| seen.pid == port.pid && seen.port == port.port);
    if let Some(first) = holders.next() {
        let same =
            first.process == port.process || holders.any(|seen| seen.process == port.process);
        return Some(if same {
            ListenerRead::Same
        } else {
            ListenerRead::Renamed
        });
    }
    // `lsof` exits 1 and prints nothing when nothing matched.
    let quiet = output.stderr.iter().all(u8::is_ascii_whitespace);
    (output.status.success() || quiet).then_some(ListenerRead::Free)
}

/// Ask `pid` to exit with SIGTERM. The PID is a number formatted here, after
/// `--`, so nothing that reaches `kill` can be read as an option.
pub(crate) fn send_terminate(program: &str, pid: u32) -> Result<(), String> {
    let mut command = Command::new(program);
    command.args(["-s", "TERM", "--", &pid.to_string()]);
    let output = run_command_with_timeout(
        &mut command,
        Duration::from_secs(PORT_STOP_SIGNAL_TIMEOUT_SECONDS),
    )
    .map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    Err(if said.is_empty() {
        output.status.to_string()
    } else {
        said
    })
}

/// Stop the listener the person confirmed, and only that one.
pub(crate) fn stop_listening_port(port: &ListeningPort) -> PortStopOutcome {
    stop_listening_port_with(
        port,
        std::process::id(),
        Duration::from_millis(PORT_STOP_WAIT_MILLIS),
        |port| read_listener(PORT_SCAN_PROGRAM, port),
        |pid| send_terminate(PORT_STOP_PROGRAM, pid),
    )
}

/// The sequence, with the read and the signal named so that a test can drive
/// it without a process.
///
/// The listener is read again immediately before the signal: the list the
/// person confirmed from may be thirty seconds old, and a PID freed since then
/// can belong to anything. Same PID, same port, same name, or nothing is sent.
/// What remains is a PID reused under the same name in the milliseconds
/// between the read and the signal. After the signal only a free port counts
/// as stopped: a PID still holding it under another name has not stopped.
pub(crate) fn stop_listening_port_with(
    port: &ListeningPort,
    operon_pid: u32,
    wait: Duration,
    mut read: impl FnMut(&ListeningPort) -> Option<ListenerRead>,
    signal: impl FnOnce(u32) -> Result<(), String>,
) -> PortStopOutcome {
    if port.pid <= 1 || port.pid > i32::MAX.unsigned_abs() || port.pid == operon_pid {
        return PortStopOutcome::Refused;
    }
    match read(port) {
        None => return PortStopOutcome::Unverified,
        Some(ListenerRead::Renamed | ListenerRead::Free) => return PortStopOutcome::NotListening,
        Some(ListenerRead::Same) => {}
    }
    if let Err(error) = signal(port.pid) {
        return PortStopOutcome::Failed(error);
    }
    let deadline = Instant::now() + wait;
    let mut seen_held = false;
    loop {
        thread::sleep(Duration::from_millis(PORT_STOP_POLL_MILLIS));
        match read(port) {
            Some(ListenerRead::Free) => return PortStopOutcome::Stopped,
            Some(ListenerRead::Same | ListenerRead::Renamed) => seen_held = true,
            None => {}
        }
        if Instant::now() >= deadline {
            break;
        }
    }
    if seen_held {
        PortStopOutcome::StillListening
    } else {
        PortStopOutcome::Unconfirmed
    }
}

/// One session's ports, split by where they run (change 262).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SessionPorts {
    /// Credited to the folder the session works in.
    pub(crate) own: Vec<AttributedPort>,
    /// Credited to another folder of the same project.
    pub(crate) elsewhere: Vec<AttributedPort>,
    /// Who started each listed PID (change 318).
    pub(crate) origins: HashMap<u32, PortOrigin>,
}

impl SessionPorts {
    pub(crate) fn origin(&self, pid: u32) -> &PortOrigin {
        self.origins.get(&pid).unwrap_or(&PortOrigin::Unread)
    }

    /// Listed ports, in either section, whose server looks left behind.
    pub(crate) fn leftovers(&self) -> usize {
        self.own
            .iter()
            .chain(&self.elsewhere)
            .filter(|port| self.origin(port.port.pid).is_leftover())
            .count()
    }
}

/// Which Operon session started a listener, resolved against the store when
/// it is shown (change 318): a session can stop or be removed between scans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PortOrigin {
    /// `running` is `Starting` or `Active`.
    Session { name: String, running: bool },
    /// The tag names a session the store no longer has.
    RemovedSession,
    /// The environment was read and named no session.
    Unknown,
    /// The environment could not be read.
    Unread,
}

impl PortOrigin {
    /// 「終了忘れ?」: claimed only from a tag that was read. A server nobody can
    /// place is not called forgotten.
    pub(crate) fn is_leftover(&self) -> bool {
        matches!(
            self,
            PortOrigin::Session { running: false, .. } | PortOrigin::RemovedSession
        )
    }
}

/// Resolve a listener's tag against the sessions in the store.
pub(crate) fn port_origin(process: Option<&ListenerProcess>, sessions: &[Session]) -> PortOrigin {
    let Some(process) = process else {
        return PortOrigin::Unread;
    };
    match &process.session_tag {
        SessionTag::Unread => PortOrigin::Unread,
        SessionTag::Absent => PortOrigin::Unknown,
        SessionTag::Found(tmux_name) => sessions
            .iter()
            .find(|session| &session.tmux_name == tmux_name)
            .map_or(PortOrigin::RemovedSession, |session| PortOrigin::Session {
                name: session.name.clone(),
                running: matches!(
                    session.status,
                    SessionStatus::Starting | SessionStatus::Active
                ),
            }),
    }
}

/// What the person is told when a stop finishes.
pub(crate) fn port_stop_notice(port: &ListeningPort, outcome: &PortStopOutcome) -> String {
    let process = port.process.as_str();
    let number = port.port;
    match outcome {
        PortStopOutcome::Stopped => tf!(
            "{process} を停止しました（:{port}）。",
            process = process,
            port = number
        ),
        PortStopOutcome::StillListening => tf!(
            "{process} に停止を求めましたが、まだ :{port} で動いています。",
            process = process,
            port = number
        ),
        PortStopOutcome::Unconfirmed => tf!(
            "{process} に停止を求めましたが、止まったか確かめられませんでした。",
            process = process
        ),
        PortStopOutcome::NotListening => tf!(
            ":{port} はもう {process} が使っていないため、何もしませんでした。",
            port = number,
            process = process
        ),
        PortStopOutcome::Unverified => {
            tr("ポートの持ち主を確かめられなかったため、停止しませんでした。").to_owned()
        }
        PortStopOutcome::Refused => tr("このプロセスは停止できません。").to_owned(),
        PortStopOutcome::Failed(error) => tf!(
            "{process} を停止できませんでした: {error}",
            process = process,
            error = error
        ),
    }
}
