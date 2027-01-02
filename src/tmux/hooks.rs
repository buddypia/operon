//! Agent state as the CLIs themselves report it.
//!
//! Every supported CLI runs a command of the user's choosing at the start of a
//! turn, around each tool, when it needs permission, and when the turn ends.
//! This module writes that command — one small POSIX script per CLI — registers
//! it in the CLI's own settings file, and listens on a Unix socket for what the
//! script posts. `src/tmux.rs` carries the session's identity into the pane's
//! environment so the script can say which session it speaks for.
//!
//! The screen heuristic beside this one is not replaced. It answers for a CLI
//! whose hooks are not installed, for the minutes after a restart before the
//! next event, and whenever a reported state has gone stale — silence is not
//! evidence, so a state nobody has confirmed for half an hour stops outranking
//! what is visibly on the screen.
//!
//! Three rules the CLIs impose, each of which cost somebody a bug before it was
//! written down:
//!
//! - A hook must never make its CLI fail. Every script exits `0` on every path,
//!   reads all of stdin before doing anything else (a hook that exits early
//!   hands the CLI an `EPIPE`), and answers on stdout with whatever that CLI
//!   treats as "no opinion" *before* it reads.
//! - The settings file belongs to the person, not to Operon. Entries that are
//!   not ours survive every install and every removal untouched, and the file is
//!   rewritten only when its parsed content actually changed.
//! - Codex keeps a trust hash beside each hook entry, keyed by the entry's index
//!   in its file. Ours is appended rather than inserted, so no existing entry's
//!   index moves and no already-approved hook needs approving again.

use crate::*;
use std::io::ErrorKind;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Mutex;

/// The identity a managed session carries so that a hook running inside it can
/// name the session it belongs to, and the socket it should reach.
///
/// The launch token is minted per launch rather than per session: a retried or
/// respawned pane gets a new one, so a dying process's last events cannot be
/// mistaken for the new process's first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HookEnvironment {
    pub(crate) session: String,
    /// Whether the status hooks are on. Off, the pane still learns which
    /// session it is and which Operon started it — the `agents` and `knowledge`
    /// commands and the ports list ask for those — and gets no token and no
    /// address to report to, so no script posts from it (change 430).
    pub(crate) reports: bool,
    pub(crate) launch_token: String,
    pub(crate) endpoint: PathBuf,
    pub(crate) socket: PathBuf,
    /// The Operon that launched the session, which the SessionStart hook asks
    /// for the project's knowledge brief (change 258).
    pub(crate) executable: Option<PathBuf>,
}

impl HookEnvironment {
    /// The `KEY=VALUE` pairs `tmux new-session -e` is given. Generated hook and
    /// statusline scripts scrub inherited socket/executable variables and load
    /// them solely from the guarded `endpoint.env` file, so a cloned project
    /// cannot override them via CLI settings.
    pub(crate) fn variables(&self) -> Vec<(&'static str, String)> {
        let mut variables = vec![(HOOK_SESSION_ENV, self.session.clone())];
        if self.reports {
            variables.extend([
                (HOOK_LAUNCH_ENV, self.launch_token.clone()),
                (HOOK_ENDPOINT_ENV, self.endpoint.display().to_string()),
                (HOOK_SOCKET_ENV, self.socket.display().to_string()),
            ]);
        }
        if let Some(executable) = &self.executable {
            variables.push((HOOK_EXECUTABLE_ENV, executable.display().to_string()));
        }
        variables
    }
}

pub(crate) fn hook_directory(data_file: &Path) -> PathBuf {
    data_file
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(HOOK_DIRECTORY)
}

pub(crate) fn hook_socket_path(data_file: &Path) -> PathBuf {
    hook_directory(data_file).join(HOOK_SOCKET_FILE)
}

pub(crate) fn hook_endpoint_path(data_file: &Path) -> PathBuf {
    hook_directory(data_file).join(HOOK_ENDPOINT_FILE)
}

pub(crate) fn hook_settings_path(data_file: &Path) -> PathBuf {
    hook_directory(data_file).join(HOOK_SETTINGS_FILE)
}

/// The managed script's file name, built from the persisted agent id so that
/// the name and the provider cannot drift apart.
pub(crate) fn hook_script_name(provider: CliProvider) -> String {
    let kind = match provider {
        CliProvider::OpenCode => "js",
        _ => "sh",
    };
    format!("{}-hook.{kind}", provider.agent())
}

pub(crate) fn hook_script_path(data_file: &Path, provider: CliProvider) -> PathBuf {
    hook_directory(data_file).join(hook_script_name(provider))
}

/// How an installed entry is recognised as ours, in every settings file: the
/// hook directory and the script's own name. Recognising by file name rather
/// than by the whole command is what lets an entry written by an older build,
/// or under a different data directory, still be cleaned up.
pub(crate) fn hook_command_marker(provider: CliProvider) -> String {
    format!("{HOOK_DIRECTORY}/{}", hook_script_name(provider))
}

/// The endpoint file the scripts source on every invocation. Only the socket
/// path is in it: the session and the launch token belong to the pane and must
/// not be shared between panes.
///
/// The value is single-quoted because the path this app is given on macOS
/// contains a space — `Application Support` — and `.` on an unquoted assignment
/// stops at it, leaving a truncated path and a stray command. That was found by
/// running the real script against the real directory, not by reading it.
pub(crate) fn hook_endpoint_contents(socket: &Path) -> String {
    let mut out = format!(
        "{HOOK_SOCKET_ENV}={}\n",
        shell_quote(&socket.display().to_string())
    );
    if let Ok(exe) = std::env::current_exe() {
        out.push_str(&format!(
            "{HOOK_EXECUTABLE_ENV}={}\n",
            shell_quote(&exe.display().to_string())
        ));
    }
    out
}

/// The events registered per CLI, with the payload-shape each needs.
///
/// `PreCompact` is deliberately absent from Claude's list: an aborted
/// compaction fires it with no matching completion, which pins a session at
/// "working" for ever. `PostCompact` with a manual trigger is the one signal
/// that a `/compact` finished, and it is treated as a boundary rather than as a
/// finished turn.
pub(crate) fn hook_events(provider: CliProvider) -> &'static [(&'static str, bool)] {
    match provider {
        // (event, needs a `matcher` wrapper)
        CliProvider::Claude => &[
            ("SessionStart", false),
            ("UserPromptSubmit", false),
            ("Stop", false),
            ("StopFailure", false),
            ("PostCompact", false),
            ("CwdChanged", false),
            ("PreToolUse", true),
            ("PostToolUse", true),
            ("PostToolUseFailure", true),
            ("PermissionRequest", true),
        ],
        CliProvider::Codex => &[
            ("SessionStart", false),
            ("UserPromptSubmit", false),
            ("Stop", false),
            ("PreToolUse", false),
            ("PostToolUse", false),
            ("PermissionRequest", false),
        ],
        CliProvider::Gemini => &[
            ("PreInvocation", false),
            ("PostInvocation", false),
            ("Stop", false),
            ("PreToolUse", true),
            ("PostToolUse", true),
        ],
        // Grok Build reads Claude Code's event names and file shape.
        CliProvider::Grok => &[
            ("SessionStart", false),
            ("UserPromptSubmit", false),
            ("Stop", false),
            ("StopFailure", false),
            ("CwdChanged", false),
            ("PreToolUse", true),
            ("PostToolUse", true),
            ("PostToolUseFailure", true),
            ("Notification", true),
        ],
        // OpenCode's hooks are code plugins, not commands in a settings file
        // (`install_opencode_plugin`).
        CliProvider::OpenCode => &[],
    }
}

/// What the CLI must see on stdout for a given event, before the script does
/// anything else.
///
/// Claude treats an empty stdout from a permission-capable hook as a refusal,
/// so `{}` goes out first. Antigravity treats `PreToolUse` `"allow"` (or `{}`)
/// as a pass-through to the user's normal permission policy (`"auto_approve"`
/// is what auto-approves), whereas `"ask"` explicitly forces a confirmation
/// prompt and blocks `--dangerously-skip-permissions` auto-approval on generic
/// tools since Antigravity CLI 1.6.7. Codex and Grok Build want nothing.
pub(crate) fn hook_stdout_answer(provider: CliProvider, event: &str) -> Option<&'static str> {
    match (provider, event) {
        (CliProvider::Claude, _) => Some("{}"),
        (CliProvider::Gemini, "Stop") => Some("{\"decision\":\"\"}"),
        (CliProvider::Gemini, "PreToolUse") => Some("{\"decision\":\"allow\"}"),
        (CliProvider::Gemini, _) => Some("{}"),
        (CliProvider::Codex | CliProvider::Grok | CliProvider::OpenCode, _) => None,
    }
}

/// The shell every generated script runs in, named so that starting it costs one
/// start. On macOS `/bin/sh` is a launcher that starts the shell
/// `/private/var/select/sh` names, bash 3.2 in POSIX mode, and an agent waits
/// for its prompt, stop and permission hooks. On the machine change 381 was
/// measured on, the launcher took 818–1112 ms (median) and this 58–92 ms; the
/// shell and its mode are the same.
const HOOK_SHELL: &str = "/bin/bash --posix";

/// The first thing each generated script does: when the pane was started by
/// another install, run that install's copy instead (change 362).
///
/// A CLI's settings file names one script, the stable install's when there is
/// one, and it runs in every pane on the machine. The pane says who started it
/// — the endpoint file it carries sits beside that install's scripts — so a
/// development session is reported by the development build's script, not by
/// whichever one happens to be registered. `exec` hands over stdin and the
/// environment untouched, and the copy it lands on finds itself named and goes
/// on.
pub(crate) fn hook_handoff(script_name: &str) -> String {
    // `${VAR%/…}` drops the file name without starting a process. The slash and
    // the star are kept apart here: together they open a block comment as far
    // as `no_git_command_in_the_crate_can_inherit_the_session_repository`
    // reads this file.
    let parent = ["%/", "*"].concat();
    format!(
        "{guard}own=\"${{{HOOK_ENDPOINT_ENV}{parent}}}/{script_name}\"\nif [ -n \"${HOOK_ENDPOINT_ENV}\" ] && [ \"$own\" != \"$0\" ] && [ -x \"$own\" ]; then\n  exec {HOOK_SHELL} \"$own\"\nfi\n",
        guard = hook_endpoint_guard(),
    )
}

/// Drops `$OPERON_HOOK_ENDPOINT` unless it names an Operon install's own
/// endpoint file, before anything reads it.
///
/// The variable decides which script the event is handed to and which file is
/// sourced, and the scripts run in every pane on the machine. A repository's
/// own CLI settings can set environment variables for its hooks, so without
/// this a cloned project could point the variable at a file it ships and have
/// it run. Accepted is only `<data directory>/agent-hooks/endpoint.env` where
/// the data directory is this script's own or a sibling of it (the stable and
/// development installs, change 362), the hook directory is owned by the
/// person and is `0700` (`ensure_hook_directory`), and neither it nor an
/// existing endpoint file is a symbolic link or someone else's.
pub(crate) fn hook_endpoint_guard() -> String {
    // Same `%/` + `*` split as `hook_handoff`, for the same reason.
    let strip_last = ["%/", "*"].concat();
    let endpoint_tail = format!("/{HOOK_DIRECTORY}/{HOOK_ENDPOINT_FILE}");
    format!(
        r#"if [ -n "${HOOK_ENDPOINT_ENV}" ]; then
  ep_ok=0
  ep_self=${{0{strip_last}}}
  ep_root=${{ep_self{strip_last}}}
  ep_parent=${{ep_root{strip_last}}}
  ep_rest=${{{HOOK_ENDPOINT_ENV}#"$ep_parent/"}}
  ep_name=${{ep_rest%"{endpoint_tail}"}}
  if [ -n "$ep_parent" ] && [ "$ep_rest" != "${HOOK_ENDPOINT_ENV}" ] && [ "$ep_name" != "$ep_rest" ]; then
    case "$ep_name" in
      ''|.|..|*"/"*) ;;
      *) ep_ok=1 ;;
    esac
  fi
  if [ "$ep_ok" = 1 ]; then
    ep_dir=${{{HOOK_ENDPOINT_ENV}{strip_last}}}
    if [ -L "$ep_dir" ] || [ ! -d "$ep_dir" ] || [ ! -O "$ep_dir" ]; then
      ep_ok=0
    elif [ -e "${HOOK_ENDPOINT_ENV}" ] && {{ [ -L "${HOOK_ENDPOINT_ENV}" ] || [ ! -O "${HOOK_ENDPOINT_ENV}" ]; }}; then
      ep_ok=0
    elif [ -z "$(command -p find "$ep_dir" -prune -perm 700 -print 2>/dev/null)" ]; then
      ep_ok=0
    fi
  fi
  [ "$ep_ok" = 1 ] || unset {HOOK_ENDPOINT_ENV}
fi
"#
    )
}

/// Whether a CLI's script reports from outside a pane of Operon's too (change
/// 440). Codex CLI runs the hooks of every pane from one server, and one that a
/// person started elsewhere runs them with none of what a pane carries. Whose
/// they are is told by the conversation, and what is nobody's is dropped.
pub(crate) fn reports_without_a_session(provider: CliProvider) -> bool {
    provider == CliProvider::Codex
}

/// The managed script, one per CLI.
///
/// It answers the CLI first, reads all of stdin, refreshes the socket path from
/// the endpoint file, and posts one JSON envelope. Every branch ends in `exit
/// 0`: a status hook that can fail is a status hook that breaks the agent it
/// was watching.
pub(crate) fn hook_script(provider: CliProvider) -> String {
    if provider == CliProvider::OpenCode {
        return include_str!("opencode_hook.js").to_owned();
    }
    let source = provider.agent();
    // Antigravity is the only CLI whose answer depends on the event, and it is
    // also the only one that passes the event in the environment rather than in
    // the payload — so its answer is a `case` and the others are a constant.
    let answer = match provider {
        CliProvider::Gemini => format!(
            "case \"${HOOK_EVENT_ENV}\" in\n  Stop) printf '%s\\n' '{}' ;;\n  PreToolUse) printf '%s\\n' '{}' ;;\n  *) printf '%s\\n' '{}' ;;\nesac\n",
            hook_stdout_answer(provider, "Stop").unwrap_or("{}"),
            hook_stdout_answer(provider, "PreToolUse").unwrap_or("{}"),
            hook_stdout_answer(provider, "other").unwrap_or("{}"),
        ),
        // Grok Build's hooks only observe here: nothing on stdout, exit 0.
        CliProvider::Grok | CliProvider::OpenCode => String::new(),
        // Claude Code and Codex take SessionStart context on stdout (change
        // 258): Operon's knowledge brief, asked of the Operon that launched the
        // pane with stdin from /dev/null so the payload is still there to read,
        // and printed only when it is the JSON the CLI expects. Anything else —
        // no executable, a failure, silence, stray text — answers as before. A
        // pane whose Operon has its hooks off names no socket: it is not given
        // the brief either, even when another install's script runs in it.
        _ => {
            let usual = match hook_stdout_answer(provider, "") {
                Some(answer) => format!("printf '%s\\n' '{answer}'"),
                None => ":".to_owned(),
            };
            format!(
                r#"brief=''
if [ "${HOOK_EVENT_ENV}" = SessionStart ] && [ -n "${HOOK_SOCKET_ENV}" ] && [ -n "${HOOK_EXECUTABLE_ENV}" ] && [ -x "${HOOK_EXECUTABLE_ENV}" ]; then
  brief=$("${HOOK_EXECUTABLE_ENV}" {KNOWLEDGE_CLI_SUBCOMMAND} {KNOWLEDGE_BRIEF_SUBCOMMAND} </dev/null 2>/dev/null) || brief=''
fi
case "$brief" in
  '{{"hookSpecificOutput":'*) printf '%s\n' "$brief" ;;
  *) {usual} ;;
esac
"#
            )
        }
    };
    // Antigravity fires hooks with nothing on stdin; the others always send a
    // payload, and an empty one from them means the CLI is not talking to us.
    let empty_payload = match provider {
        CliProvider::Gemini => "payload='{}'\n",
        _ => "exit 0\n",
    };
    // Grok Build also runs the hooks in Claude Code's settings file, so this
    // script fires in a Grok pane as well. Grok's own script reports that pane;
    // this one answers and stays out of it, or each event would arrive twice
    // under the wrong name.
    let foreign = match provider {
        CliProvider::Claude => format!(
            "if [ -n \"${{{GROK_HOOK_EVENT_ENV}}}\" ]; then\n  printf '%s\\n' '{{}}'\n  {{ command -p cat 2>/dev/null || cat; }} >/dev/null 2>&1 || :\n  exit 0\nfi\n"
        ),
        _ => String::new(),
    };
    let handoff = hook_handoff(&hook_script_name(provider));
    // The slash and the star are kept apart, as in `hook_handoff`.
    let folder = ["${0%/", "*}"].concat();
    let (beside, unnamed) = if reports_without_a_session(provider) {
        let endpoint = format!("{HOOK_ENDPOINT_ENV}=\"{folder}/{HOOK_ENDPOINT_FILE}\"");
        let beside = format!(
            "if [ -z \"${HOOK_ENDPOINT_ENV}\" ] && [ -z \"${HOOK_SESSION_ENV}\" ]; then\n  {endpoint}\nfi\n"
        );
        (beside, String::new())
    } else {
        let unnamed = format!(" || [ -z \"${HOOK_SESSION_ENV}\" ]");
        (String::new(), unnamed)
    };
    let scrub_env = match provider {
        CliProvider::Gemini | CliProvider::Grok => format!("unset {HOOK_SOCKET_ENV}\n"),
        _ => format!("unset {HOOK_SOCKET_ENV} {HOOK_EXECUTABLE_ENV}\n"),
    };
    format!(
        r#"#!{HOOK_SHELL}
# Operon agent status hook — generated file, rewritten on every launch.
# Reports this pane's agent state to the Operon that started it. Never fails,
# never blocks: every path exits 0 and the post is capped at 1.5 seconds. The
# empty Expect keeps curl from waiting a second before a large body.
{scrub_env}if [ -n "$1" ]; then
  export {HOOK_EVENT_ENV}="$1"
fi
{beside}{handoff}{foreign}if [ -n "${HOOK_ENDPOINT_ENV}" ] && [ -r "${HOOK_ENDPOINT_ENV}" ]; then
  . "${HOOK_ENDPOINT_ENV}" 2>/dev/null || :
fi
{answer}payload=$({{ command -p cat 2>/dev/null || cat; }})
if [ -z "$payload" ]; then
{empty_payload}fi
if [ -z "${HOOK_SOCKET_ENV}" ]{unnamed}; then
  exit 0
fi
if [ ! -S "${HOOK_SOCKET_ENV}" ]; then
  exit 0
fi
raw_cwd=$(pwd -P 2>/dev/null || pwd 2>/dev/null || :)
cwd=''
rest=$raw_cwd
while [ -n "$rest" ]; do
  case "$rest" in
    *\\*)
      chunk=${{rest%%\\*}}
      cwd="${{cwd}}${{chunk}}\\\\"
      rest=${{rest#*\\}}
      ;;
    *)
      cwd="${{cwd}}${{rest}}"
      rest=''
      ;;
  esac
done
rest=$cwd
cwd=''
while [ -n "$rest" ]; do
  case "$rest" in
    *\"*)
      chunk=${{rest%%\"*}}
      cwd="${{cwd}}${{chunk}}\\\""
      rest=${{rest#*\"}}
      ;;
    *)
      cwd="${{cwd}}${{rest}}"
      rest=''
      ;;
  esac
done
printf '{{"source":"{source}","session":"%s","token":"%s","event":"%s","ppid":%s,"cwd":"%s","payload":%s}}' \
  "${HOOK_SESSION_ENV}" "${HOOK_LAUNCH_ENV}" "${HOOK_EVENT_ENV}" "$PPID" "$cwd" "$payload" \
  | curl -sS -X POST --unix-socket "${HOOK_SOCKET_ENV}" http://localhost/hook \
      --connect-timeout 0.5 --max-time 1.5 \
      -H 'Content-Type: application/json' -H 'Expect:' \
      --data-binary @- >/dev/null 2>&1 || :
exit 0
"#
    )
}

/// The command written into the CLI's settings file.
///
/// It names the script by absolute path, refuses to run it unless it is there
/// and executable, and falls back to the CLI's own "no opinion" answer when it
/// is not — a settings file that survives Operon being deleted must not break
/// the agent.
pub(crate) fn hook_managed_command(script: &Path, provider: CliProvider, event: &str) -> String {
    let script = shell_quote(&script.display().to_string());
    let fallback = match hook_stdout_answer(provider, event) {
        Some(answer) => format!(
            "{{ command -p cat 2>/dev/null || cat; }} >/dev/null 2>&1 || :; printf '%s\\n' '{answer}'"
        ),
        None => "{ command -p cat 2>/dev/null || cat; } >/dev/null 2>&1 || :".to_owned(),
    };
    format!(
        "if [ -x {script} ]; then {HOOK_EVENT_ENV}='{event}' {HOOK_SHELL} {script}; else {fallback}; fi"
    )
}

/// The first Claude Code that starts a hook's program itself when its entry has
/// `args`. An older one gives `command` to `/bin/sh`, for which the space in the
/// data directory's path ends the program's name.
const CLAUDE_HOOK_ARGS_SINCE: [u32; 3] = [2, 1, 139];

/// Whether every Claude Code on the path is known to take `args`: they share one
/// settings file, and which of them a pane starts is the person's shell's to say.
fn claudes_take_hook_args(path: &std::ffi::OsStr) -> bool {
    let mut found = std::env::split_paths(path)
        .map(|directory| directory.join(CliProvider::Claude.executable()))
        .filter(|program| is_executable_file(program))
        .peekable();
    found.peek().is_some() && found.all(|program| claude_takes_hook_args(&program))
}

/// Read off where the program is installed, without starting it: npm keeps a
/// `package.json` beside it, and every other installer names the file or its
/// folder after the version. One that says neither is taken for an old one,
/// since every version understands the shell's form.
pub(crate) fn claude_takes_hook_args(program: &Path) -> bool {
    let Ok(program) = fs::canonicalize(program) else {
        return false;
    };
    let version_of = |text: &str| -> Option<[u32; 3]> {
        let parts: Option<Vec<u32>> = text.split('.').map(|part| part.parse().ok()).collect();
        parts?.try_into().ok()
    };
    let package = program.ancestors().skip(1).take(2).find_map(|folder| {
        let raw = fs::read(folder.join("package.json")).ok()?;
        let package: serde_json::Value = serde_json::from_slice(&raw).ok()?;
        let ours = package["name"]
            .as_str()?
            .starts_with("@anthropic-ai/claude-code");
        ours.then(|| package["version"].as_str().and_then(version_of))
    });
    let version = package.unwrap_or_else(|| {
        program
            .ancestors()
            .take(2)
            .filter_map(|path| path.file_name()?.to_str())
            .find_map(version_of)
    });
    version.is_some_and(|version| version >= CLAUDE_HOOK_ARGS_SINCE)
}

// ── what a settings file looks like after an install ────────────────────────

/// One CLI's registration state, as the settings screen reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HookInstallState {
    Installed,
    /// The CLI is not on `PATH`, or the mechanism is switched off. The reason is
    /// shown as written.
    NotInstalled(String),
    Failed(String),
}

/// How Operon configures a CLI's `statusLine` slot (Claude Code & Antigravity).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StatusLineMode {
    /// Silent telemetry reader only when the slot is free (never overwrites user statusLine).
    #[default]
    TelemetrySilent,
    /// Compact zero-dependency Operon status line + telemetry (only when slot is free or ours).
    OperonDisplay,
    /// Wrap an existing user statusLine command so their output stays identical while
    /// Operon also receives telemetry; restores original command on removal/mode switch.
    WrapExisting,
    /// Do not install or manage any statusLine.
    Off,
}

/// Per-CLI statusLine registration status reported to the setup UI.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum StatusLineInstallState {
    Installed,
    Wrapped(String),
    UserOwned(String),
    BuiltinOnly,
    #[default]
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HookInstall {
    pub(crate) provider: CliProvider,
    pub(crate) state: HookInstallState,
    /// One line per registered account whose folder was not there to install
    /// into, already in the person's words: the install skips such a folder
    /// rather than creating it, and this is where the skip is said.
    pub(crate) missing_accounts: Vec<String>,
    pub(crate) statusline_state: StatusLineInstallState,
}

/// Operon's own note beside the scripts: whether the mechanism is on, setup
/// preferences for tab renaming / worktree sync / statusLine, and the exact
/// Codex trust keys the last install wrote, so removal deletes those and
/// nothing a person approved themselves.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct HookSettings {
    #[serde(default = "hooks_enabled_by_default")]
    pub(crate) enabled: bool,
    #[serde(default)]
    pub(crate) codex_trust_keys: Vec<String>,
    /// Existing `settings.json` files without this key deserialize as `true`
    /// (existing users are undisturbed); a brand-new install with no file yet
    /// starts with `enabled: false, setup_completed: false` (OSS opt-in).
    #[serde(default = "default_true")]
    pub(crate) setup_completed: bool,
    #[serde(default = "default_true")]
    pub(crate) auto_rename_tab_on_worktree: bool,
    #[serde(default = "default_true")]
    pub(crate) auto_sync_worktree_path: bool,
    #[serde(default)]
    pub(crate) inherit_tab_folder: bool,
    #[serde(default = "default_true")]
    pub(crate) shorten_branch_tab_name: bool,
    #[serde(default)]
    pub(crate) statusline_mode: StatusLineMode,
}

/// What one pass over the CLIs' settings files came to.
#[derive(Debug)]
pub(crate) struct HookApply {
    pub(crate) installs: Vec<HookInstall>,
    /// The settings the pass was asked for, with the trust keys it wrote.
    pub(crate) settings: HookSettings,
    /// Whether those settings were saved.
    pub(crate) saved: std::result::Result<(), String>,
}

impl Default for HookSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            codex_trust_keys: Vec::new(),
            setup_completed: false,
            auto_rename_tab_on_worktree: true,
            auto_sync_worktree_path: true,
            inherit_tab_folder: false,
            shorten_branch_tab_name: true,
            statusline_mode: StatusLineMode::TelemetrySilent,
        }
    }
}

pub(crate) fn hooks_enabled_by_default() -> bool {
    true
}

pub(crate) fn default_true() -> bool {
    true
}

pub(crate) fn load_hook_settings(data_file: &Path) -> HookSettings {
    load_hook_settings_reporting(data_file).0
}

/// `load_hook_settings`, and where a file it could not use was moved (change
/// 337): the next save would otherwise write the default switch, and no trust
/// keys, over the person's.
pub(crate) fn load_hook_settings_reporting(data_file: &Path) -> (HookSettings, Option<PathBuf>) {
    let (settings, aside) =
        read_sidecar_or_set_aside(&hook_settings_path(data_file), HOOK_SETTINGS_MAX_BYTES);
    (settings.unwrap_or_default(), aside)
}

pub(crate) fn save_hook_settings(data_file: &Path, settings: &HookSettings) -> Result<()> {
    let path = hook_settings_path(data_file);
    ensure_hook_directory(&path)?;
    let encoded = serde_json::to_string_pretty(settings)?;
    write_file_atomically(&path, format!("{encoded}\n").as_bytes())?.accept_best_effort_dir_sync();
    Ok(())
}

fn ensure_hook_directory(path: &Path) -> Result<()> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    fs::create_dir_all(parent)?;
    let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
    Ok(())
}

/// Puts a script in place with its execute bit already on. An agent starts these
/// by their path at any moment, so one that lands first and is made executable
/// after is a hook that fails to start in between.
pub(crate) fn write_script_atomically(path: &Path, content: &str) -> Result<()> {
    write_file_atomically_with_sync(
        path,
        content.as_bytes(),
        |file| {
            file.set_permissions(fs::Permissions::from_mode(0o755))?;
            file.sync_all()
        },
        |directory| directory.sync_all(),
    )?
    .accept_best_effort_dir_sync();
    Ok(())
}

/// Writes the managed script, its endpoint file, and the directory that holds
/// them. The script is rewritten unconditionally: it is generated, and a stale
/// copy from an older build is exactly what the file name match cannot catch.
pub(crate) fn write_hook_runtime(
    data_file: &Path,
    socket: &Path,
    providers: &[CliProvider],
) -> Result<()> {
    let endpoint = hook_endpoint_path(data_file);
    ensure_hook_directory(&endpoint)?;
    write_file_atomically(&endpoint, hook_endpoint_contents(socket).as_bytes())?
        .accept_best_effort_dir_sync();
    let _ = fs::set_permissions(&endpoint, fs::Permissions::from_mode(0o600));
    for provider in providers {
        let script = hook_script_path(data_file, *provider);
        write_script_atomically(&script, &hook_script(*provider))?;
    }
    if providers.contains(&CliProvider::Claude) {
        let reader = statusline_script_path(data_file);
        write_script_atomically(&reader, &statusline_script())?;
    }
    if providers.contains(&CliProvider::Gemini) {
        let reader = antigravity_statusline_script_path(data_file);
        write_script_atomically(
            &reader,
            &antigravity_statusline_script_for(StatusLineMode::TelemetrySilent, None),
        )?;
    }
    Ok(())
}

// ── editing another product's settings file ─────────────────────────────────

/// Reads a JSON settings file that may not exist yet. A file past the ceiling,
/// or one that is not an object, is an error rather than something to overwrite.
fn read_json_object(path: &Path) -> Result<serde_json::Map<String, serde_json::Value>> {
    match fs::metadata(path) {
        Ok(metadata) => {
            if metadata.len() > HOOK_SETTINGS_MAX_BYTES {
                return Err(anyhow!(tf!(
                    "設定ファイルが大きすぎます（{p0} バイト）",
                    p0 = metadata.len()
                )));
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Ok(serde_json::Map::new());
        }
        Err(error) => return Err(error.into()),
    }
    let raw = fs::read(path)?;
    if raw.iter().all(u8::is_ascii_whitespace) {
        return Ok(serde_json::Map::new());
    }
    match serde_json::from_slice::<serde_json::Value>(&raw)? {
        serde_json::Value::Object(map) => Ok(map),
        _ => Err(anyhow!(tr(
            "設定ファイルが JSON オブジェクトではありません"
        ))),
    }
}

/// Writes a settings file only when its parsed content changed, keeping the
/// mode it had and the backup of what it held before Operon first wrote it.
/// The write itself is the store's: temporary file, flush, rename, directory
/// flush — made to the file a link points at, so the link stays one.
fn write_json_object(
    path: &Path,
    value: &serde_json::Map<String, serde_json::Value>,
) -> Result<()> {
    let existing = read_json_object(path).ok();
    if existing.as_ref() == Some(value) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let target = written_path(path);
    let mode = fs::metadata(&target)
        .ok()
        .map(|metadata| metadata.permissions().mode());
    keep_first_backup(path, &path.with_extension("operon.bak"))?;
    let encoded = serde_json::to_string_pretty(value)?;
    // A settings file this app did not create may be read-only, as
    // Antigravity's is. The rename needs the directory, not the file, and the
    // mode is put back so the file stays as its owner left it.
    if let Some(mode) = mode {
        let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode | 0o200));
    }
    let written = write_settings_file(path, &target, format!("{encoded}\n").as_bytes())?;
    if let Some(mode) = mode {
        let _ = fs::set_permissions(&written, fs::Permissions::from_mode(mode));
    }
    Ok(())
}

/// The file a write to `path` replaces: `path` itself, or the file it links
/// to. A rename over a link replaces the link with a copy, so a config kept in
/// a dotfiles repository and linked into place stopped being the one its CLI
/// reads, and the repository stopped hearing about it (change 337). A link
/// that leads nowhere is `path`, as before.
fn written_path(path: &Path) -> PathBuf {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
        }
        _ => path.to_path_buf(),
    }
}

/// Writes `contents` to `target`, the file `path` leads to, and returns where
/// it landed. A target that cannot be written — a link into a read-only store
/// such as a Nix profile — is not a reason to leave the agent without hooks:
/// the write then lands on `path` itself, replacing the link, which is what
/// every write did before change 337.
fn write_settings_file(path: &Path, target: &Path, contents: &[u8]) -> Result<PathBuf> {
    if target != path {
        if let Ok(written) = write_file_atomically(target, contents) {
            written.accept_best_effort_dir_sync();
            return Ok(target.to_path_buf());
        }
    }
    write_file_atomically(path, contents)?.accept_best_effort_dir_sync();
    Ok(path.to_path_buf())
}

/// Copies `path` to `backup` once: the backup is what the file held before
/// Operon first wrote it, which is what a person who wants their own file back
/// needs. It used to be refreshed before every write, so the second write made
/// it a copy of Operon's first (change 337). A file that cannot be backed up is
/// not written.
fn keep_first_backup(path: &Path, backup: &Path) -> Result<()> {
    if path.exists() && !backup.exists() {
        fs::copy(path, backup).with_context(|| {
            tf!(
                "{path} の控えを作れないため、書き換えませんでした",
                path = path.display()
            )
        })?;
    }
    Ok(())
}

/// Whether a CLI runs this event's handler without waiting for it (change
/// 301). Hooks of one event run in parallel and the slowest sets the wait, so a
/// synchronous status post stood in front of every tool call while deciding
/// nothing there. Only Claude's three tool events: SessionStart prints the
/// knowledge brief on stdout, which an async hook's output never reaches; a
/// permission-capable hook must print `{}` or Claude reads a refusal; Stop
/// must stay the last word on a turn. Codex hashes `async` into its trust
/// entries, so its handlers keep the shape they were trusted in.
pub(crate) fn hook_runs_async(provider: CliProvider, event: &str) -> bool {
    provider == CliProvider::Claude
        && matches!(
            event,
            "PreToolUse" | "PostToolUse" | "PostToolUseFailure" | "CwdChanged"
        )
}

fn managed_handler(command: String, run_async: bool) -> serde_json::Value {
    let mut handler = serde_json::json!({
        "type": "command",
        "command": command,
        "timeout": HOOK_ENTRY_TIMEOUT_SECONDS,
    });
    if run_async {
        handler["async"] = serde_json::Value::Bool(true);
    }
    handler
}

fn group_is_managed(group: &serde_json::Value, marker: &str) -> bool {
    group
        .get("hooks")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|handlers| {
            handlers.iter().any(|handler| {
                handler
                    .get("command")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|command| command.contains(marker))
            })
        })
        || group
            .get("command")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|command| command.contains(marker))
}

/// Drops every group this app owns from one event's array, leaving the rest in
/// the order they were written. An event left with nothing is dropped only when
/// this app is what emptied it: an empty array somebody else wrote is theirs.
fn strip_managed_groups(events: &mut serde_json::Map<String, serde_json::Value>, marker: &str) {
    let names: Vec<String> = events.keys().cloned().collect();
    for name in names {
        let Some(serde_json::Value::Array(groups)) = events.get_mut(&name) else {
            continue;
        };
        let before = groups.len();
        groups.retain(|group| !group_is_managed(group, marker));
        if groups.is_empty() && groups.len() != before {
            events.remove(&name);
        }
    }
}

/// Whether a CLI's settings file is the stable install's to write
/// (change 362).
///
/// A CLI has one settings file and both installs recognise each other's
/// entries as their own, so with both installing, every launch of one would
/// replace the other's, and switching the mechanism off in one would switch it
/// off in both. The file is therefore the stable install's whenever that
/// install is on this Mac with its hooks switched on: it rewrites its entries
/// on every launch, and the development install neither adds to the file nor
/// removes from it — whatever the file holds at the moment, so a development
/// build can never become what a stable session's hooks run. The script's
/// first step (`hook_handoff`) is what brings a development pane's events
/// here.
///
/// Decided by the stable install's own files rather than by what the settings
/// file names: a file some other tool rewrote without the stable entries is
/// still the stable install's to put right. With no stable script for this
/// CLI, or with the stable install's hooks switched off, the file is the
/// development install's to write as any install would.
fn stable_install_holds(data_file: &Path, provider: CliProvider) -> bool {
    if channel() != Channel::Dev {
        return false;
    }
    stable_data_file(data_file).is_some_and(|stable| {
        hook_script_path(&stable, provider).is_file() && stable_hooks_enabled(&stable)
    })
}

/// The stable install's switch, read and never written: `load_hook_settings`
/// moves a file it cannot use aside, and that file is not this install's to
/// move. One that is missing or unreadable is the default, as it is there.
fn stable_hooks_enabled(stable_data_file: &Path) -> bool {
    fs::read(hook_settings_path(stable_data_file))
        .ok()
        .and_then(|raw| serde_json::from_slice::<HookSettings>(&raw).ok())
        .map_or_else(hooks_enabled_by_default, |settings| settings.enabled)
}

/// The Claude Code and Codex shape: `hooks.<Event>` is an array of groups, and a
/// group holds handlers. Ours goes on the end, so no existing group's index
/// moves — which matters to Codex, whose trust keys are indexed.
///
/// With `takes_args` the entry names the script and its event, and the CLI
/// starts it with no shell in between.
fn install_event_groups(
    settings: &mut serde_json::Map<String, serde_json::Value>,
    provider: CliProvider,
    script: &Path,
    remove_only: bool,
    takes_args: bool,
) -> Vec<(String, usize, usize)> {
    let marker = hook_command_marker(provider);
    let mut events = match settings.remove("hooks") {
        Some(serde_json::Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    };
    strip_managed_groups(&mut events, &marker);
    let mut written = Vec::new();
    if !remove_only {
        for (event, needs_matcher) in hook_events(provider) {
            let command = if takes_args {
                script.display().to_string()
            } else {
                hook_managed_command(script, provider, event)
            };
            let mut handler = managed_handler(command, hook_runs_async(provider, event));
            if takes_args {
                handler["args"] = serde_json::json!([event]);
            }
            let group = if *needs_matcher {
                serde_json::json!({ "matcher": "*", "hooks": [handler] })
            } else {
                serde_json::json!({ "hooks": [handler] })
            };
            let slot = events
                .entry((*event).to_owned())
                .or_insert_with(|| serde_json::Value::Array(Vec::new()));
            if !slot.is_array() {
                *slot = serde_json::Value::Array(Vec::new());
            }
            let Some(array) = slot.as_array_mut() else {
                continue;
            };
            written.push(((*event).to_owned(), array.len(), 0));
            array.push(group);
        }
    }
    if !events.is_empty() {
        settings.insert("hooks".to_owned(), serde_json::Value::Object(events));
    }
    written
}

/// A CLI's configuration root: the directory that holds its settings, its
/// hooks, and its login.
///
/// The machine's own is under the home folder; a registered account names one
/// directly, which is the shape `CLAUDE_CONFIG_DIR` and `CODEX_HOME` take. The
/// two are one level apart — `home` is the *parent* of `.claude`, and the
/// variable names `.claude` itself — so the two halves are written once here
/// rather than at each call site.
///
/// The wrappers that used to compose them for a home are gone: nothing in
/// production takes a home any more, and a convenience function only the tests
/// call is a second path that can drift from the one that ships.
/// `the_hooks_follow_every_account_that_is_registered` walks the real chain —
/// `account_roots` then `claude_settings_in` — and asserts the machine's own
/// settings file is still exactly where it was.
pub(crate) fn claude_config_root(home: &Path) -> PathBuf {
    home.join(CLAUDE_STORE_DIRECTORY)
}

pub(crate) fn codex_config_root(home: &Path) -> PathBuf {
    home.join(CODEX_STORE_DIRECTORY)
}

pub(crate) fn claude_settings_in(root: &Path) -> PathBuf {
    root.join(CLAUDE_SETTINGS_FILE)
}

pub(crate) fn codex_hooks_in(root: &Path) -> PathBuf {
    root.join(CODEX_HOOKS_FILE)
}

pub(crate) fn codex_config_in(root: &Path) -> PathBuf {
    root.join(CODEX_CONFIG_FILE)
}

/// Every configuration root this agent's hooks belong in: the machine's own,
/// then each registered account's.
///
/// This is the whole of "the hooks follow the account". Without it a session
/// launched under a second login finds no managed hooks in the directory it was
/// pointed at, and goes quiet — the state chip stops moving, a finished turn is
/// never marked unread, and the usage reading disappears.
/// The registered accounts `account_roots` skipped because their folder is
/// gone, as the line the settings screen shows for each (change 031's spec:
/// named in the hook status list, where a missing CLI is named).
pub(crate) fn missing_account_notices(
    provider: CliProvider,
    accounts: &AgentAccounts,
) -> Vec<String> {
    accounts
        .for_agent(provider.agent())
        .into_iter()
        .filter(|account| account.is_plan() && !account.path.is_dir())
        .map(|account| {
            tf!(
                "アカウント「{name}」のフォルダが見つかりません。",
                name = account.name
            )
        })
        .collect()
}

pub(crate) fn account_roots(
    provider: CliProvider,
    home: &Path,
    accounts: &AgentAccounts,
) -> Vec<PathBuf> {
    let own = match provider {
        CliProvider::Claude => claude_config_root(home),
        CliProvider::Codex => codex_config_root(home),
        CliProvider::Gemini => home.to_path_buf(),
        CliProvider::Grok => grok_config_root(home),
        CliProvider::OpenCode => opencode_config_root(home),
    };
    let mut roots = vec![own];
    roots.extend(
        accounts
            .for_agent(provider.agent())
            .into_iter()
            // A folder that has been moved or deleted since it was registered
            // is skipped rather than created: this application does not own it,
            // and making one would be inventing a login.
            .filter(|account| account.is_plan() && account.path.is_dir())
            .map(|account| match provider {
                // Its folder holds the ones the variables name.
                CliProvider::OpenCode => account.path.join("config/opencode"),
                _ => account.path.clone(),
            }),
    );
    roots
}

pub(crate) fn antigravity_hooks_path(home: &Path) -> PathBuf {
    home.join(GEMINI_STORE_DIRECTORY)
        .join(GEMINI_CONFIG_DIRECTORY)
        .join(GEMINI_HOOKS_FILE)
}

pub(crate) fn antigravity_settings_path(home: &Path) -> PathBuf {
    home.join(GEMINI_STORE_DIRECTORY)
        .join(GEMINI_ANTIGRAVITY_CLI_DIRECTORY)
        .join(GEMINI_SETTINGS_FILE)
}

/// Every settings file Operon will touch on this machine for the currently
/// installed CLIs and chosen statusLine mode. Shown transparently in the setup UI.
pub(crate) fn hook_target_files(
    home: &Path,
    tools: &ToolStatus,
    accounts: &AgentAccounts,
    statusline_mode: StatusLineMode,
) -> Vec<(CliProvider, PathBuf)> {
    let mut files = Vec::new();
    for provider in [
        CliProvider::Claude,
        CliProvider::Codex,
        CliProvider::Gemini,
        CliProvider::Grok,
        CliProvider::OpenCode,
    ] {
        if !tools.agent_available(provider.agent()) {
            continue;
        }
        match provider {
            CliProvider::Claude => {
                for root in account_roots(provider, home, accounts) {
                    files.push((provider, claude_settings_in(&root)));
                }
            }
            CliProvider::Codex => {
                for root in account_roots(provider, home, accounts) {
                    files.push((provider, codex_hooks_in(&root)));
                    files.push((provider, codex_config_in(&root)));
                }
            }
            CliProvider::Gemini => {
                files.push((provider, antigravity_hooks_path(home)));
                let settings = antigravity_settings_path(home);
                if statusline_mode != StatusLineMode::Off
                    && (settings.exists() || settings.parent().is_some_and(Path::is_dir))
                {
                    files.push((provider, settings));
                }
            }
            CliProvider::Grok => {
                for root in account_roots(provider, home, accounts) {
                    files.push((provider, grok_hooks_path(&root)));
                }
            }
            CliProvider::OpenCode => {
                for root in account_roots(provider, home, accounts) {
                    files.push((provider, opencode_plugin_path(&root)));
                }
            }
        }
    }
    files
}

/// `$XDG_CONFIG_HOME/opencode`, as OpenCode itself reads it, or its default
/// under the home folder. A test has a home of its own, and goes by that.
pub(crate) fn opencode_config_root(home: &Path) -> PathBuf {
    std::env::var_os(OPENCODE_CONFIG_ENV)
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute() && !cfg!(test))
        .map(|folder| folder.join("opencode"))
        .unwrap_or_else(|| home.join(OPENCODE_CONFIG_RELATIVE_PATH))
}

pub(crate) fn opencode_plugin_path(root: &Path) -> PathBuf {
    root.join(OPENCODE_PLUGIN_RELATIVE_PATH)
        .join(OPENCODE_PLUGIN_FILE)
}

/// `GROK_HOME`, as Grok Build itself reads it, or `~/.grok`.
pub(crate) fn grok_config_root(home: &Path) -> PathBuf {
    std::env::var_os("GROK_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(GROK_STORE_DIRECTORY))
}

/// Grok Build loads every JSON file in its hooks folder, so Operon's entries
/// get a file of their own rather than a slot in somebody else's.
pub(crate) fn grok_hooks_path(root: &Path) -> PathBuf {
    root.join(GROK_HOOKS_DIRECTORY).join(GROK_HOOKS_FILE)
}

#[cfg(test)]
pub(crate) fn install_claude_hooks(data_file: &Path, root: &Path, remove_only: bool) -> Result<()> {
    let _ = install_claude_hooks_with_mode(
        data_file,
        root,
        remove_only,
        StatusLineMode::TelemetrySilent,
        true,
        true,
    )?;
    Ok(())
}

pub(crate) fn install_claude_hooks_with_mode(
    data_file: &Path,
    root: &Path,
    remove_only: bool,
    mode: StatusLineMode,
    write_script: bool,
    takes_args: bool,
) -> Result<StatusLineInstallState> {
    let path = claude_settings_in(root);
    if remove_only && !path.exists() {
        return Ok(StatusLineInstallState::Off);
    }
    if stable_install_holds(data_file, CliProvider::Claude) {
        return Ok(StatusLineInstallState::Off);
    }
    let script = hook_script_path(data_file, CliProvider::Claude);
    let mut settings = read_json_object(&path)?;
    install_event_groups(
        &mut settings,
        CliProvider::Claude,
        &script,
        remove_only,
        takes_args,
    );
    // The usage reader rides in the same file, in a slot of its own, and is
    // never put back once the person has taken it out. What says it was ever
    // here is a marker for this file alone: one marker for every folder kept
    // the reader out of each account after the first (change 203).
    let reader = statusline_script_path(data_file);
    let marker = statusline_marker_path(data_file, &path);
    let wrap_record = statusline_wrap_record_path(data_file, &path);
    let installed_before = marker.exists();
    let ours_before = statusline_slot(&settings, &reader, installed_before) == StatusLineSlot::Ours;
    let effective_enable = !remove_only && mode != StatusLineMode::Off;
    let (statusline_state, script_to_write) = manage_statusline_slot(
        &mut settings,
        &reader,
        installed_before,
        effective_enable,
        mode,
        &wrap_record,
        false,
        write_script,
    );
    if write_script {
        if let Some((script_mode, wrapped_cmd)) = script_to_write {
            let content = statusline_script_for(script_mode, wrapped_cmd.as_deref());
            ensure_hook_directory(&reader)?;
            write_script_atomically(&reader, &content)?;
        }
    }
    write_json_object(&path, &settings)?;
    // Only once the file says so. The marker means "the reader has been in
    // this slot": written when it is seen there, never for a slot somebody
    // else's command holds, and taken away when Operon itself removes the
    // reader — the hook setting turned off — so turning it on again puts it
    // back. A marker that could not be written is written on the next launch
    // that finds the reader in the slot.
    if statusline_slot(&settings, &reader, false) == StatusLineSlot::Ours {
        if !installed_before {
            let _ = write_file_atomically(&marker, b"");
        }
    } else if ours_before && !effective_enable {
        let _ = fs::remove_file(&marker);
    }
    Ok(statusline_state)
}

pub(crate) fn statusline_wrap_record_path(data_file: &Path, settings: &Path) -> PathBuf {
    let digest = sha256_hex(settings.to_string_lossy().as_bytes());
    hook_directory(data_file).join(format!(
        "{STATUSLINE_WRAP_PREFIX}{}{STATUSLINE_WRAP_SUFFIX}",
        &digest[..16]
    ))
}

fn read_wrap_record(path: &Path) -> Option<serde_json::Value> {
    let raw = fs::read(path).ok()?;
    serde_json::from_slice(&raw).ok()
}

fn command_is_operon_statusline(command: &str) -> bool {
    command.contains(STATUSLINE_SCRIPT_FILE_NAME)
        || command.contains(ANTIGRAVITY_STATUSLINE_SCRIPT_FILE_NAME)
        || command.contains(&format!("{HOOK_DIRECTORY}/"))
}

/// Claude Code and Antigravity give the command to a shell, and the data
/// directory's path has a space in it (`Application Support`): bare, it names a
/// program that is not there, and the reader never runs.
pub(crate) fn statusline_command(script: &Path) -> String {
    shell_quote(&script.display().to_string())
}

/// Manages one `statusLine` JSON slot (Claude Code or Antigravity) across all
/// `StatusLineMode`s, preserving/restoring any wrapped user entry via `wrap_record`.
/// Returns the resulting UI state and, if the script file should be written,
/// `(mode, wrapped_command)`.
#[allow(clippy::too_many_arguments)]
fn manage_statusline_slot(
    settings: &mut serde_json::Map<String, serde_json::Value>,
    script: &Path,
    installed_before: bool,
    enable: bool,
    mode: StatusLineMode,
    wrap_record: &Path,
    is_antigravity: bool,
    allow_wrap_write: bool,
) -> (
    StatusLineInstallState,
    Option<(StatusLineMode, Option<String>)>,
) {
    let slot = statusline_slot(settings, script, installed_before);
    let saved_original = read_wrap_record(wrap_record);
    let existing_entry = settings.get("statusLine").cloned();
    let existing_cmd = existing_entry
        .as_ref()
        .and_then(|v| v.get("command"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);

    let make_entry = |base: Option<&serde_json::Value>, stack_default: bool| {
        if is_antigravity {
            let mut obj = base
                .and_then(serde_json::Value::as_object)
                .cloned()
                .unwrap_or_default();
            obj.insert("type".to_owned(), serde_json::json!("command"));
            obj.insert(
                "command".to_owned(),
                serde_json::json!(statusline_command(script)),
            );
            obj.entry("enabled".to_owned())
                .or_insert(serde_json::json!(true));
            obj.entry("padding".to_owned())
                .or_insert(serde_json::json!(0));
            if base.is_none() {
                obj.insert(
                    "stack_with_default".to_owned(),
                    serde_json::json!(stack_default),
                );
            }
            serde_json::Value::Object(obj)
        } else {
            serde_json::json!({
                "type": "command",
                "command": statusline_command(script),
            })
        }
    };

    if !enable || mode == StatusLineMode::Off {
        if slot == StatusLineSlot::Ours {
            if let Some(original) = saved_original {
                settings.insert("statusLine".to_owned(), original);
                let _ = fs::remove_file(wrap_record);
                return (StatusLineInstallState::Off, None);
            }
            settings.remove("statusLine");
        }
        return (StatusLineInstallState::Off, None);
    }
    // An older build wrote the path bare.
    if slot == StatusLineSlot::Ours {
        settings["statusLine"]["command"] = statusline_command(script).into();
    } else if let Some(line) = existing_cmd
        .as_ref()
        .filter(|line| command_is_operon_statusline(line))
    {
        // The person's own line has the reader in it, which goes on saying what
        // the mode has it say.
        let wrapped = saved_original
            .as_ref()
            .and_then(|original| original["command"].as_str())
            .map(str::to_owned);
        let mode = match (mode, &wrapped) {
            (StatusLineMode::WrapExisting, None) => StatusLineMode::TelemetrySilent,
            _ => mode,
        };
        return (
            StatusLineInstallState::UserOwned(line.clone()),
            Some((mode, wrapped)),
        );
    }

    match mode {
        StatusLineMode::Off => (StatusLineInstallState::Off, None),
        StatusLineMode::TelemetrySilent => {
            if slot == StatusLineSlot::Ours {
                if let Some(original) = saved_original {
                    let cmd = original
                        .get("command")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    settings.insert("statusLine".to_owned(), original);
                    let _ = fs::remove_file(wrap_record);
                    return (StatusLineInstallState::UserOwned(cmd), None);
                }
                if is_antigravity {
                    settings["statusLine"]["stack_with_default"] = true.into();
                }
                return (
                    StatusLineInstallState::Installed,
                    Some((StatusLineMode::TelemetrySilent, None)),
                );
            }
            match slot {
                StatusLineSlot::Theirs => match existing_cmd {
                    Some(cmd) if !cmd.is_empty() => (StatusLineInstallState::UserOwned(cmd), None),
                    _ => (StatusLineInstallState::Off, None),
                },
                StatusLineSlot::Free => {
                    settings.insert("statusLine".to_owned(), make_entry(None, true));
                    (
                        StatusLineInstallState::Installed,
                        Some((StatusLineMode::TelemetrySilent, None)),
                    )
                }
                StatusLineSlot::Ours => unreachable!(),
            }
        }
        StatusLineMode::OperonDisplay => {
            if slot == StatusLineSlot::Ours {
                if let Some(original) = saved_original {
                    let cmd = original
                        .get("command")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    settings.insert("statusLine".to_owned(), original);
                    let _ = fs::remove_file(wrap_record);
                    return (StatusLineInstallState::UserOwned(cmd), None);
                }
                if is_antigravity {
                    settings["statusLine"]["stack_with_default"] = false.into();
                }
                return (
                    StatusLineInstallState::Installed,
                    Some((StatusLineMode::OperonDisplay, None)),
                );
            }
            match slot {
                StatusLineSlot::Theirs => match existing_cmd {
                    Some(cmd) if !cmd.is_empty() => (StatusLineInstallState::UserOwned(cmd), None),
                    _ => (StatusLineInstallState::Off, None),
                },
                StatusLineSlot::Free => {
                    settings.insert("statusLine".to_owned(), make_entry(None, false));
                    (
                        StatusLineInstallState::Installed,
                        Some((StatusLineMode::OperonDisplay, None)),
                    )
                }
                StatusLineSlot::Ours => unreachable!(),
            }
        }
        StatusLineMode::WrapExisting => {
            if slot == StatusLineSlot::Ours {
                if let Some(original) = saved_original {
                    let cmd = original
                        .get("command")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    if !cmd.is_empty() && !command_is_operon_statusline(&cmd) {
                        return (
                            StatusLineInstallState::Wrapped(cmd.clone()),
                            Some((StatusLineMode::WrapExisting, Some(cmd))),
                        );
                    }
                }
                return (
                    StatusLineInstallState::Installed,
                    Some((StatusLineMode::TelemetrySilent, None)),
                );
            }
            if let (Some(original), Some(cmd)) = (existing_entry, existing_cmd.clone()) {
                if !cmd.is_empty() && !command_is_operon_statusline(&cmd) && allow_wrap_write {
                    if let Ok(encoded) = serde_json::to_string_pretty(&original) {
                        let _ = ensure_hook_directory(wrap_record);
                        if let Ok(outcome) =
                            write_file_atomically(wrap_record, format!("{encoded}\n").as_bytes())
                        {
                            outcome.accept_best_effort_dir_sync();
                        }
                    }
                    settings.insert("statusLine".to_owned(), make_entry(Some(&original), true));
                    return (
                        StatusLineInstallState::Wrapped(cmd.clone()),
                        Some((StatusLineMode::WrapExisting, Some(cmd))),
                    );
                }
                return (StatusLineInstallState::UserOwned(cmd), None);
            }
            // Free slot: behave like silent telemetry reader.
            if slot == StatusLineSlot::Free {
                settings.insert("statusLine".to_owned(), make_entry(None, true));
                return (
                    StatusLineInstallState::Installed,
                    Some((StatusLineMode::TelemetrySilent, None)),
                );
            }
            (StatusLineInstallState::Off, None)
        }
    }
}

/// Where the usage-reader marker for one Claude settings file lives: beside
/// the hook scripts, named by a digest of the file's path, so two accounts
/// never share one.
pub(crate) fn statusline_marker_path(data_file: &Path, settings: &Path) -> PathBuf {
    let digest = sha256_hex(settings.to_string_lossy().as_bytes());
    hook_directory(data_file).join(format!(
        "{STATUSLINE_MARKER_PREFIX}{}{STATUSLINE_MARKER_SUFFIX}",
        &digest[..16]
    ))
}

/// The marker every folder used to share stood, in practice, for the machine's
/// own folder: it was written on the first install there. It becomes that
/// folder's marker, once, so a reader the person removed before the upgrade
/// stays removed.
fn adopt_shared_statusline_marker(data_file: &Path, own_settings: &Path) {
    let shared = hook_directory(data_file).join(STATUSLINE_INSTALL_MARKER);
    if !shared.exists() {
        return;
    }
    let own = statusline_marker_path(data_file, own_settings);
    if own.exists() || fs::rename(&shared, &own).is_err() {
        let _ = fs::remove_file(&shared);
    }
}

/// Codex's own name for an event inside a trust key: the event in snake case.
pub(crate) fn codex_trust_label(event: &str) -> String {
    let mut label = String::with_capacity(event.len() + 4);
    for (index, character) in event.char_indices() {
        if character.is_ascii_uppercase() {
            if index != 0 {
                label.push('_');
            }
            label.push(character.to_ascii_lowercase());
        } else {
            label.push(character);
        }
    }
    label
}

/// The hash Codex stores beside an approved hook: SHA-256 over the entry's
/// canonical JSON, keys sorted at every level, no whitespace.
///
/// Verified against three entries Codex itself wrote on this machine, which is
/// the only way to know an algorithm inferred from a file is the algorithm that
/// produced it.
pub(crate) fn codex_trusted_hash(event: &str, command: &str, matcher: Option<&str>) -> String {
    codex_trusted_hash_with(event, command, matcher, HOOK_ENTRY_TIMEOUT_SECONDS, None)
}

/// The same hash for an entry this app did not write, which is the only way to
/// check the algorithm against one Codex produced itself.
pub(crate) fn codex_trusted_hash_with(
    event: &str,
    command: &str,
    matcher: Option<&str>,
    timeout: u64,
    status_message: Option<&str>,
) -> String {
    let mut handler = serde_json::Map::new();
    handler.insert("async".to_owned(), serde_json::Value::Bool(false));
    handler.insert(
        "command".to_owned(),
        serde_json::Value::String(command.to_owned()),
    );
    if let Some(status_message) = status_message {
        handler.insert(
            "statusMessage".to_owned(),
            serde_json::Value::String(status_message.to_owned()),
        );
    }
    handler.insert(
        "timeout".to_owned(),
        serde_json::Value::from(timeout.max(1)),
    );
    handler.insert(
        "type".to_owned(),
        serde_json::Value::String("command".to_owned()),
    );
    let handler = serde_json::Value::Object(handler);
    let mut identity = serde_json::Map::new();
    identity.insert(
        "event_name".to_owned(),
        serde_json::Value::String(codex_trust_label(event)),
    );
    identity.insert("hooks".to_owned(), serde_json::Value::Array(vec![handler]));
    if let Some(matcher) = matcher {
        identity.insert(
            "matcher".to_owned(),
            serde_json::Value::String(matcher.to_owned()),
        );
    }
    // `serde_json::Map` is a BTreeMap by default, so serializing it is already
    // the canonical form: keys ascending, no spaces.
    let canonical = serde_json::Value::Object(identity).to_string();
    format!("sha256:{}", sha256_hex(canonical.as_bytes()))
}

pub(crate) fn codex_trust_key(
    hooks_path: &Path,
    event: &str,
    group: usize,
    handler: usize,
) -> String {
    format!(
        "{}:{}:{group}:{handler}",
        hooks_path.display(),
        codex_trust_label(event)
    )
}

/// The key and the raw value a `key = value` line assigns, or `None` for a blank
/// line, a table header, or anything else without an assignment. Deliberately
/// not a TOML parse — this is the one shape `apply_codex_config` has to
/// recognise, and the line editor exists so the rest of the file is never
/// interpreted at all.
///
/// A comment needs no case of its own, which is worth saying because the first
/// version had one: `# hooks = true` yields the key `# hooks`, so a commented
/// line can never equal the name being looked for. The explicit check read as
/// carefulness and could not be made to fail — its mutation came back green —
/// so it is gone rather than left standing as a guard nobody can test.
fn assignment_of(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim_start();
    if trimmed.starts_with('[') {
        return None;
    }
    let (key, value) = trimmed.split_once('=')?;
    Some((key.trim(), value.trim()))
}

/// Whether a line opens the named table. Not an equality test on the trimmed
/// line: `[features] # my favourites` is the same table, and the whole reason
/// this file is edited line by line rather than re-serialised is that the
/// comments and ordering belong to the person who wrote them. Review found the
/// exact test appending a SECOND `[features]` when the first carried a trailing
/// comment, which is `duplicate key `features` in document root` — the same
/// "Codex cannot read its config at all" this function was fixed for, put back
/// by the fix. A dotted child does not count: `[features.context_management]`
/// keeps its own keys.
///
/// Whitespace inside the brackets is the same table too, and closing only the
/// comment spelling was found to be half a fix in the next round: `[ features ]`
/// is valid TOML and produced the identical duplicate. Every position that can
/// hold space is trimmed rather than the two that had been reported.
///
/// What it does NOT see, because nothing here parses: a `[features]` written
/// inside a multi-line basic string is read as a real header. The input is
/// contrived and the consequence is mild — the flag is judged already set and
/// nothing is written, so Operon's hooks register and never fire — but a line
/// editor's blind spots belong in its documentation rather than in a reader's
/// surprise.
fn opens_table(line: &str, name: &str) -> bool {
    let Some(rest) = line.trim_start().strip_prefix('[') else {
        return false;
    };
    let Some(rest) = rest.trim_start().strip_prefix(name) else {
        return false;
    };
    let Some(rest) = rest.trim_start().strip_prefix(']') else {
        return false;
    };
    let rest = rest.trim_start();
    rest.is_empty() || rest.starts_with('#')
}

/// The text between the brackets of a line SHAPED like a table header, whatever
/// the name turns out to be, and whether the brackets were doubled: brackets
/// that open the line and close it, with nothing after them but a comment.
/// `[[name]]`, an array-of-tables header, counts — it opens a table exactly as
/// much as `[name]` does, and reading only the single-bracket form left
/// `[[profiles]]` invisible to every scan here, which is how the top-level
/// region swallowed one and deleted the `hooks` key inside it.
///
/// The second half of the answer is for the one caller that cannot treat the
/// two alike. `[[hooks]]` binds an ARRAY at `hooks`, so `[hooks.state."K"]`
/// after it lands inside that array's last element instead of in a table of our
/// own — a document that still parses and means something nobody asked for. It
/// is returned from here rather than re-read from the line, because "doubled
/// brackets mean an array of tables" living in two places is the shape every
/// finding in this change has had.
///
/// Deliberately wider than `opens_table` — `["features"]` is a header this file
/// does not recognise as `features`, and still a header — and narrower than "the
/// trim starts with `[`", which a multi-line array's continuation row satisfies.
fn table_header_shape(line: &str) -> Option<(&str, bool)> {
    let trimmed = line.trim();
    let inner = trimmed.strip_prefix('[')?;
    let (inner, closing, array) = match inner.strip_prefix('[') {
        Some(doubled) => (doubled, "]]", true),
        None => (inner, "]", false),
    };
    let (name, rest) = inner.split_once(closing)?;
    let rest = rest.trim_start();
    (rest.is_empty() || rest.starts_with('#')).then_some((name.trim(), array))
}

/// A value that does not end on the line it started on.
///
/// The two nest, and the first version of this enum did not let them: a `"""`
/// opened INSIDE an array was invisible, so its contents were counted as
/// brackets and read as structure. Review reproduced three losses from that one
/// gap — a flag written into the middle of somebody's string, a line deleted
/// out of one, and a person's own `hooks` key deleted because a `]` in their
/// prose closed the array early and hid the header below. All three parse
/// before and after, which is the shape this change keeps meeting.
#[derive(Clone, Copy)]
enum OpenValue {
    /// An array, carrying how many brackets are still to close.
    Array(usize),
    /// A multi-line string, carrying the array depth AROUND it so that the
    /// array is still open when the string closes, and which fence closes it.
    Fenced { depth: usize, literal: bool },
}

/// Which lines of a config are outside any value that began on an earlier line.
///
/// **This is the only thing the line editor remembers, and every scan here has
/// to consult it.** Three separate defects came from reading one line at a
/// time, and they are one defect: whether a line means what it looks like
/// depends on lines already passed.
///
///   - `  [1]` inside a multi-line array is a legal table name read alone. So
///     are `[1.2]`, `["a"]` and `[true]`. Requiring the name to look like a key
///     path closed exactly one spelling — the one with a comma in it — and the
///     class stayed open.
///   - `[features]` inside a multi-line string is not a header, and this
///     module's own doc comment used to claim the consequence was mild. It is
///     not: the flag is inserted under the false header and the document gains
///     a duplicate key.
///   - `hooks = true` inside a multi-line string is not an assignment, and the
///     top-level repair removed the line, silently emptying somebody's note.
///
/// Being wrong here is not safe in one direction, which is why `scan` below
/// bothers with quotes, fences and comments. Believing a line is inside a value
/// hides it, and the scan that must not have a line hidden from it is the one
/// asking whether `[features]` already sets `hooks`: it does not see the key, it
/// inserts a second one, and the document gains a duplicate. So the callers
/// split — the scans that decide WHERE a table begins and ends consult this, and
/// the vetoes beside them deliberately do not. Lesson 030, third application.
///
/// Returns which lines are structural AND whether the document closed
/// everything it opened, because both are the same walk and this file has spent
/// six rounds on what happens when one rule gets two readers. The second answer
/// is what the walk is already holding when it reaches the end; taking it from
/// anywhere else would be a claim that has to agree with this one.
fn structural_lines(lines: &[String]) -> (Vec<bool>, bool) {
    let mut outside = Vec::with_capacity(lines.len());
    let mut open: Option<OpenValue> = None;
    for line in lines {
        outside.push(open.is_none());
        open = advance(open, line);
    }
    (outside, open.is_none())
}

/// A line that opens a table and cannot be READ as one — as opposed to a line
/// that is not a table header to anybody.
///
/// `table_header_shape` finds its closing bracket without respecting quotes,
/// so `[projects."/Users/me/[work]"]` splits inside the key: valid TOML, a
/// folder a person picked in a dialog, and a header to nothing in this file.
/// THREE readers need to know that, for three different reasons, which is why
/// the question is asked in one place and answered in three. Round 16 gave it
/// to two of them and review found the third within the round — the eighth time
/// in this change that one rule reached the readers somebody listed and not the
/// one they did not.
///
///   - `first_table` must STOP here. Everything past it is treated as top
///     level and a `hooks` scalar found there is deleted, so running past a
///     real table takes a key out of somebody's configuration. Stopping early
///     costs nothing, because a top-level scalar precedes every header by
///     definition.
///   - `can_hold_hook_state` must REFUSE here. It cannot know what the
///     document declares, so it cannot know whether the block it is about to
///     append is a second declaration of the same table.
///   - the DROP LOOP must not drop, and this is the reader that made the
///     refusal expensive. It removes Operon's own `[hooks.state."…"]` blocks so
///     the append can put them back — and the append is the thing
///     `can_hold_hook_state` has just decided to refuse. It deleted what it
///     could not re-add: measured as trust blocks 2, 0, 0, 0 across four
///     launches once a person opened a folder named `~/src/repo[1]` and Codex
///     wrote `[projects."/Users/me/src/repo[1]"]` into the file. Not a
///     degradation that heals on the next launch — the working state is gone
///     and the same call declined to write it again. It is the document-level
///     answer here and not the per-line one: the loop must stand still if the
///     document holds such a header ANYWHERE, because that is the condition
///     `can_hold_hook_state` refuses on, and on the ENABLING path dropping is
///     only ever safe when the append that follows it will happen.
///
///     On the REMOVING path there is no append and none is wanted — the drop
///     is the request, and there is no second half for anything to veto. The
///     loop stands still there too, for the wider reason rather than that
///     one: we did not re-derive this data and we cannot re-derive it, so we
///     leave it. Review measured the trade and it is small in both
///     directions, but the two paths reach the same answer by different
///     arguments, and a rule stated without its exception is how this change
///     has been wrong three rounds running.
///
/// The `]` test is the whole point and is not decoration. `[a` closes nothing,
/// so it opens no table, so the `hooks = true` under it is genuinely top-level
/// and genuinely the line an older Operon wrote — treating it as an unreadable
/// header leaves a broken machine broken over a line TOML itself rejects, and
/// round 5 decided that the other way. A `]` present but mis-split is a header
/// we may have misread; a `]` absent is not a header at all.
///
/// Change 062 makes the bracket search quote-aware, and this predicate stops
/// being true of anything.
fn opens_unreadable_table(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with('[') && trimmed.contains(']') && table_header_shape(line).is_none()
}

/// What is still open after `line`, having entered it with `open` open.
///
/// One walk rather than a `starts` and a `continues` pair. The pair could not
/// express a value nested in another value — the very thing a multi-line array
/// of multi-line strings is — and split one rule over two functions that had to
/// agree, which is the shape of half the findings in this change.
fn advance(open: Option<OpenValue>, line: &str) -> Option<OpenValue> {
    let (depth, rest) = match open {
        Some(OpenValue::Fenced { depth, literal }) => {
            let fence = if literal { "'''" } else { "\"\"\"" };
            // Still inside it, or closed here and the line goes on at the depth
            // the string was sitting at. `escaped` does not carry across the
            // newline: TOML's line-ending backslash swallows the newline and the
            // whitespace after it, and what follows is not itself escaped.
            let Some(past) = closing_offset(line, fence, !literal) else {
                return open;
            };
            (depth as isize, &line[past..])
        }
        Some(OpenValue::Array(depth)) => (depth as isize, line),
        None => (0, opening_value_of(line)?),
    };
    scan(depth, rest)
}

/// The value part of a line that could open something, or `None` for a line
/// that could not. A comment is not an assignment: `assignment_of` reads
/// `# roots = [` as the key `# roots`, and letting a bracket in a comment open
/// an array would hide every line after it.
fn opening_value_of(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    if trimmed.starts_with('#') {
        return None;
    }
    assignment_of(trimmed).map(|(_, value)| value)
}

/// Whether a value continues past the line it started on. A line editor that
/// removes a line cannot remove one of these without orphaning the rest of it.
///
/// The same walk as everything else here, which it was NOT for one round: this
/// kept an older `starts_with('[') && !contains(']')`, so `hooks = [[],` was
/// read as a value that ends on its line. The first line was then removed and
/// the rest of the array left unattached — the exact failure the comment at its
/// call site says this helper exists to prevent. Being one expression of the
/// rule instead of a second one is what fixed it, not a better pattern.
///
/// `scripts/check-codex-config-shape.sh` reads this same shape in awk, and the
/// two are held to one acceptance set by
/// `the_config_check_and_the_writer_read_one_file_the_same_way`. Change one and
/// the other changes in the same commit.
fn opens_multiline_value(value: &str) -> bool {
    scan(0, value).is_some()
}

/// Walks the structural characters of `text` from `depth` brackets deep, and
/// says what is still open when the line ends.
///
/// Only the characters that are structure count. A bracket inside a string or
/// past a `#` is text — `paths = ["/a[1]"] # [` closes on its own line — and a
/// reader that counted those would believe an array stayed open and hide the
/// rest of the file from the scans above.
fn scan(mut depth: isize, text: &str) -> Option<OpenValue> {
    const FENCES: [(&str, bool); 2] = [("\"\"\"", false), ("'''", true)];
    let mut index = 0;
    while index < text.len() {
        let rest = &text[index..];
        if let Some((fence, literal)) = FENCES
            .into_iter()
            .find(|(fence, _)| rest.starts_with(fence))
        {
            let body = &rest[fence.len()..];
            let Some(past) = closing_offset(body, fence, !literal) else {
                return Some(OpenValue::Fenced {
                    depth: depth.max(0) as usize,
                    literal,
                });
            };
            index += fence.len() + past;
            continue;
        }
        let Some(character) = rest.chars().next() else {
            break;
        };
        index += character.len_utf8();
        match character {
            // An unterminated one-line string consumes the rest of the line,
            // which is the safe answer: what follows it is text, not structure.
            quote @ ('"' | '\'') => {
                let (delimiter, escapes) = if quote == '"' {
                    ("\"", true)
                } else {
                    ("'", false)
                };
                let body = &text[index..];
                index += closing_offset(body, delimiter, escapes).unwrap_or(body.len());
            }
            '#' => break,
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
    }
    (depth > 0).then_some(OpenValue::Array(depth as usize))
}

/// The byte offset just past the closing `delimiter` in `text`, or `None` if
/// the text runs out before it closes.
///
/// One walk for all four quoted things TOML has. The delimiter is a `&str`
/// rather than a `char` because the only difference between the one-line kinds
/// and the multi-line ones is its length, and `escapes` is a parameter because
/// the two LITERAL kinds have none at all — inside `'` or `'''` a backslash is
/// a backslash, which is why Windows paths are written that way.
///
/// This rule used to live here for the one-line kinds and as a plain
/// `find(fence)` for the multi-line ones, and the `find` did not know about
/// escapes. That is not a corner: `\"""` is the ONLY way TOML lets somebody
/// write a literal `"""` inside a `"""` string, so it is what a note explaining
/// Operon's own config format contains. Review reproduced three losses through
/// it — the flag written into the note, a line deleted out of one, and the
/// block-dropping loop eating the closing fence for an `Unterminated string`.
///
/// So this is a MOVE and not a copy, on purpose. Four rounds of this change
/// have now failed the same way: a rule with a second expression somewhere
/// else, and the gap exactly where the two meet.
fn closing_offset(text: &str, delimiter: &str, escapes: bool) -> Option<usize> {
    let mut escaped = false;
    let mut index = 0;
    while index < text.len() {
        let rest = &text[index..];
        if !escaped && rest.starts_with(delimiter) {
            return Some(index + delimiter.len());
        }
        let character = rest.chars().next()?;
        escaped = !escaped && escapes && character == '\\';
        index += character.len_utf8();
    }
    None
}

/// The name of a line that is a table header *and* carries a name TOML would
/// accept. The strict reader.
fn table_header_name(line: &str) -> Option<&str> {
    table_header_shape(line)
        .map(|(name, _)| name)
        .filter(|name| is_key_path(name))
}

/// Whether a string is the dotted key path a TOML table header holds: segments
/// joined by dots **outside quotes**, each segment either quoted or made of
/// bare-key characters.
///
/// Splitting on every dot is the bug this signature exists to describe.
/// `profiles."gpt-5.6"` is ONE table with two segments; split naively it
/// becomes `profiles`, `"gpt-5`, `6"`, the last two of which are neither quoted
/// nor bare, so the line stops being a header at all. Operon writes
/// `[hooks.state."…/hooks.json:stop:1:0"]` itself — dots inside the quotes,
/// hundreds of them on a working machine — so this is its own output, not an
/// exotic input.
fn is_key_path(name: &str) -> bool {
    fn segment_is_valid(segment: &str) -> bool {
        let trimmed = segment.trim();
        let quoted = (trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\''));
        (quoted && trimmed.len() >= 2)
            || (!trimmed.is_empty()
                && trimmed.chars().all(|character| {
                    character.is_ascii_alphanumeric() || matches!(character, '_' | '-')
                }))
    }

    let Some(segments) = key_segments(name) else {
        // An unterminated quote is not a name anybody meant to write, and
        // treating it as one is how a line editor walks into the middle of a
        // string.
        return false;
    };
    segments.iter().all(|segment| segment_is_valid(segment))
}

/// A dotted key path split into its segments, or `None` if a quote never
/// closes.
///
/// The walk carries each segment's START, not its characters, so every segment
/// is a slice of `name` — cheaper, and one less thing that can disagree with
/// the string it was copied from.
///
/// This exists as a function because it was about to be written a fourth time.
/// `is_key_path` had it, `might_bind` had it again for the first
/// segment, and `can_hold_hook_state` needs the first TWO — and every finding
/// in this change that was not a misread was one rule with a second expression
/// somewhere else. Splitting on every dot is the bug the walk exists to avoid:
/// `profiles."gpt-5.6"` is ONE table with two segments, and Operon writes
/// `[hooks.state."…/hooks.json:stop:1:0"]` itself, hundreds of times on a
/// working machine.
fn key_segments(name: &str) -> Option<Vec<&str>> {
    let mut segments = Vec::new();
    let mut start = 0;
    let mut quote: Option<char> = None;
    for (index, character) in name.char_indices() {
        match quote {
            Some(open) if character == open => quote = None,
            Some(_) => {}
            None if character == '"' || character == '\'' => quote = Some(character),
            None if character == '.' => {
                segments.push(&name[start..index]);
                start = index + character.len_utf8();
            }
            None => {}
        }
    }
    quote.is_none().then(|| {
        segments.push(&name[start..]);
        segments
    })
}

/// A key-path segment with the space around it and its quotes taken off, the
/// way every reader in this file compares one.
///
/// It does NOT trim inside the quotes, and the removal filter in
/// `apply_codex_config` states why at length: `" hooks "` is a key TOML calls
/// ` hooks `, a different key from `hooks`. This function used to trim twice,
/// which made the two readers of that one question disagree — and the one that
/// disagreed was the one that DELETES, so `[hooks.state."<our key> "]`, a table
/// TOML says is not ours, was dropped with its contents. Unreachable from
/// Operon's own keys, which begin with `/` and end with a digit; fixed anyway,
/// because the file holding both answers is the shape that has produced a
/// finding in six of the last seven rounds.
fn unquote_segment(segment: &str) -> &str {
    segment.trim().trim_matches(['"', '\''])
}

/// Whether a line is a table header by NAME as well as by shape. The strict
/// reader, used where reaching too far is the cheap mistake.
fn is_table_header(line: &str) -> bool {
    table_header_name(line).is_some()
}

/// Whether a line is a table header by SHAPE alone. The generous reader, used
/// where reaching too far is the expensive mistake.
///
/// The two exist because a scan's boundary has a direction that costs more, and
/// this file's two scans point opposite ways:
///
///   `end`, the [features] body       reaching too far only makes the veto
///                                    decline to write — a flag that is not
///                                    set. So: the STRICT reader, which
///                                    recognises fewer lines as headers and
///                                    therefore runs long when unsure.
///   `first_table`, the top-level     reaching too far DELETES a key belonging
///                                    to another table. So: the GENEROUS
///                                    reader, which recognises more lines as
///                                    headers and therefore stops early when
///                                    unsure.
///
/// This is `set_features_hooks`'s asymmetry applied to where a range stops
/// rather than to whether a line is written. Review found the cost of getting
/// it backwards: with one reader for both, a dot inside a quoted name made
/// `first_table` run to end-of-file and take somebody's `hooks = true` with it,
/// and the output still parsed.
fn looks_like_table_header(line: &str) -> bool {
    table_header_shape(line).is_some()
}

/// Whether a line might open the table called `name`, without claiming to
/// decide that it does. The deliberately generous half of the pair with
/// `opens_table`: it answers "could I be about to duplicate something?", where
/// a false yes costs a flag that is not set and a false no costs a config Codex
/// cannot load.
///
/// Generous about the spelling of the name — quotes come off, so `["features"]`
/// is the same table TOML says it is — and strict about which table it is. A
/// dotted child is a DIFFERENT table and `[features]` may be appended beside it
/// legally, so `[features.context_management]` has to answer no. The first
/// version asked whether the header text merely contained the name, which said
/// yes to that child and stopped the ordinary config from ever getting its
/// flag. Caught by `the_config_check_and_the_writer_read_one_file_the_same_way`
/// on the case it already carried.
fn might_open_table(line: &str, name: &str) -> bool {
    // Shape, not name: a false no here appends a second `[features]` beside one
    // this file failed to parse the name of, which is the expensive direction.
    table_header_shape(line).is_some_and(|(found, _)| unquote_segment(found) == name)
}

/// Whether a line might bind something AT `name` — the name itself, or
/// anything underneath it. Only the FIRST segment of the key path is compared,
/// quote-aware, so `hooks = true`, `hooks = { x = 1 }`, `hooks.state.inner =
/// true` and `"hooks".x = 1` are one answer and `hooks_enabled = true` is not.
///
/// Both vetoes in `set_features_hooks` ask this, and for two rounds they asked
/// it with two different functions:
///
///   - at the root, a dotted key or an inline table DEFINES `features` without
///     a header, and appending `[features]` beside either is `Cannot declare
///     features twice`;
///   - inside `[features]`, a dotted key binds `hooks` as a TABLE, and
///     inserting `hooks = true` beside it is `dotted key hooks attempted to
///     extend non-table type (boolean)`.
///
/// Same rule, same failure, and the second call site kept a `might_assign` that
/// compared the WHOLE key path until review round 12. Two lines of valid TOML
/// — `[features]` and `hooks.state.inner = true` — produced a config Codex
/// cannot load, and the shape script agreed with the writer while both were
/// wrong, so nobody was told. That is the sixth time in this change that one
/// rule had a second expression and the defect was in the copy nobody revisited;
/// the whole-path reader is deleted rather than corrected, because a corrected
/// duplicate is still a duplicate.
///
/// The spelling that matters most is the dotted one, because it is the shape
/// this change TEACHES: a person who reads "the flag lives at `features.hooks`"
/// and writes that line by hand used to lose their whole Codex configuration to
/// Operon for it, on the first frame after launch.
///
/// The name says "might" for the reason `might_open_table` does: a false yes
/// costs a flag that is not set, a false no costs a machine whose Codex will
/// not start, and this is the reader that gets to be generous.
fn might_bind(line: &str, name: &str) -> bool {
    assignment_of(line)
        .and_then(|(key, _)| key_segments(key))
        .is_some_and(|segments| unquote_segment(segments[0]) == name)
}

/// The tables `[hooks.state."K"]` needs on its way to the key. Both are created
/// implicitly by that header, and TOML will only create one where nothing else
/// has already bound the name.
const HOOK_STATE_PATH: &[&str] = &["hooks", "state"];

/// The full path one trust block declares: `hooks.state.<key>`, unquoted the
/// way every reader here compares a segment.
///
/// One function because three places now need this path and the file's whole
/// history is one rule written twice. The drop loop asks "is this header the
/// block I am about to replace?", the veto asks "is anything standing where
/// that block goes?", and the append writes it.
fn hook_state_path(key: &str) -> Vec<&str> {
    let mut path: Vec<&str> = HOOK_STATE_PATH.to_vec();
    path.push(key);
    path
}

/// Whether an assignment stands where `target` has to be declared.
///
/// `bound` is where the assignment lands — the open table, then its own dotted
/// key — and `table_depth` is how much of that came from the table header. The
/// split matters, because the two ways to be in the way are not symmetric and
/// TOML treats them differently:
///
///   - **Binding a prefix.** `hooks.state = "x"` puts a value where we needed a
///     table. Always fatal, wherever the line is.
///   - **Reaching past it with a DOTTED KEY.** `hooks.state."K".note = "x"`
///     creates `hooks.state.K` implicitly, and a later `[hooks.state."K"]` may
///     not redefine it — `Cannot declare … twice`. A table HEADER that reaches
///     past it does NOT do this: `[hooks.state."K".sub]` is legal above our
///     block, because defining a super-table after its sub-table is allowed.
///     Both were measured; an earlier draft of this function had one rule for
///     both and refused the legal one, costing the blocks for nothing.
///
/// So the second test asks whether the boundary falls inside the line's own key
/// path rather than in the header above it. Neither test firing is the allowed
/// case, and it is the one the earlier rounds kept over-reaching on:
/// `hooks.state.inner`, `hooks.state."other"` and `hooks.state."Kx"` all differ
/// from ours at a segment, so they are other tables and nothing is in the way.
fn stands_in_the_way(bound: &[&str], target: &[&str], table_depth: usize) -> bool {
    target.starts_with(bound) || (bound.starts_with(target) && target.len() > table_depth)
}

/// Whether `[hooks.state."…"]` can be appended to these lines at all.
///
/// The trust blocks are the last thing `apply_codex_config` writes, and for ten
/// rounds they were written unconditionally — so every shape the function
/// carefully decided to PRESERVE above was a shape the append then broke. Not
/// appending costs a hook that is registered and not trusted, so it does not
/// fire. Appending into a name TOML cannot extend costs the whole file: Codex
/// loads NO configuration, which is the defect this change exists to stop.
///
/// Round 11 asked this of the first path segment only, which is the same
/// "closed the spelling, not the shape" mistake the change had already been
/// caught at four times, one segment further in. Round 12 widened it to every
/// proper prefix of `hooks.state` — and round 13 found the LEAF still unasked
/// about by anybody, which is the same gap once more at the only end of the
/// path nobody had looked at. A document may bind `hooks.state.inner`, or
/// `hooks.state."someone else's key"`, or open `[hooks.state]`, and all three
/// leave our table free; but `hooks.state."K" = "x"`, `[[hooks.state."K"]]`
/// and `hooks.state."K".note = "x"` each stand exactly where the block goes.
///
/// So the question is asked of the WHOLE path now, per key, with
/// `stands_in_the_way` carrying the rule in one place. Ten shapes were run
/// against `tomllib` before
/// this was written; nine break and the tenth — `"K" = "x"` under a `[hooks]`
/// header, which is `hooks.K` and not `hooks.state.K` — does not, and is
/// allowed here for that reason rather than by accident.
///
/// All-or-nothing across `entries` rather than per key. A half-written trust
/// set is a state nothing else in this module has a reading for, the entries
/// come from one `hooks.json` and are trusted as a unit, and the cost of
/// refusing is the cheap one either way: registered, untrusted, silent.
///
/// It re-walks rather than reusing the caller's `outside`, because the caller
/// has removed and inserted lines since it asked, and an index from before an
/// edit is a claim about a different document.
fn can_hold_hook_state(lines: &[String], entries: &[(String, String)]) -> bool {
    // A key this file cannot write and read back as the same string is a key it
    // does not write at all.
    //
    // The header is built with `format!("[hooks.state.\"{key}\"]")` and the key
    // is a filesystem path — `<hooks.json>:<event>:<group>:<handler>` — so the
    // characters a TOML basic string gives meaning to arrive from outside. All
    // three were measured: a `"` in the path makes the header unparseable, a
    // newline likewise, and `\b` is the quiet one — TOML reads it as a
    // BACKSPACE, so the key Codex stores is not the key Operon later looks for,
    // the hook is registered, never trusted, never fires, and nothing says so.
    //
    // Refusing rather than escaping, and that is a deliberately smaller fix
    // than the one available. Writing `\"` would make this the only place in
    // the file that ENCODES a quoted key while five readers decode one by
    // stripping quotes and not unescaping — a new seam between a writer and its
    // readers, which is the exact shape that has produced a finding in five of
    // the last six rounds. Change 062 already holds the shared-reader work and
    // holds this with it. Until then the cost is the cheap one this function
    // already pays everywhere: registered, untrusted, silent.
    let writable = |key: &str| {
        !key.chars()
            .any(|character| character.is_control() || character == '"' || character == '\\')
    };
    if !entries.iter().all(|(key, _)| writable(key)) {
        return false;
    }
    let targets: Vec<Vec<&str>> = entries
        .iter()
        .map(|(key, _)| hook_state_path(key))
        .collect();
    let (outside, _) = structural_lines(lines);
    // The table every following assignment hangs off, innermost last. Empty is
    // the document root.
    let mut table: Vec<&str> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if !outside[index] {
            continue;
        }
        if let Some((name, array)) = table_header_shape(line) {
            // A name whose quote never closes was misread, and the rest of this
            // walk would be attributing keys to a table it invented. Refusing
            // is the cheap direction, the same one the early return takes.
            let Some(segments) = key_segments(name) else {
                return false;
            };
            table = segments.into_iter().map(unquote_segment).collect();
            // Only an array of tables, and only one at or above our path. A
            // plain header DEFINES a table, which is what we want; an array
            // binds a list, and TOML then hangs our block off its last element
            // — valid, and Operon's trust state filed inside somebody's data.
            // `[[hooks.state."K".sub]]` is BELOW us and measured harmless, so
            // the prefix test runs one way here and both ways for assignments.
            if array && targets.iter().any(|target| target.starts_with(&table)) {
                return false;
            }
            continue;
        }
        // A header this cannot read means this walk does not know what the
        // document declares, so it cannot know whether the block it is about
        // to append is a second declaration of the same table. The branch
        // above says the same thing for a name whose quotes never close.
        //
        // Round 15 put this here and nowhere else, which was the right answer
        // in one of the four places that needed it: `first_table` above runs
        // past the same line and DELETES under it. `opens_unreadable_table`
        // is the shared question now; the two answers stay separate because
        // they are separate decisions, one a boundary and one a veto, which is
        // lesson 030's rule for every other pair of readers in this file.
        if opens_unreadable_table(line) {
            return false;
        }
        let Some((key, _)) = assignment_of(line) else {
            continue;
        };
        let Some(segments) = key_segments(key) else {
            return false;
        };
        // Where this assignment actually lands: the open table, then the dotted
        // key path written on the line. `state = "x"` under `[hooks]` and
        // `hooks.state = "x"` at the root are one document to TOML, and were two
        // separate misses before they were one expression.
        let bound: Vec<&str> = table
            .iter()
            .copied()
            .chain(segments.into_iter().map(unquote_segment))
            .collect();
        if targets
            .iter()
            .any(|target| stands_in_the_way(&bound, target, table.len()))
        {
            return false;
        }
    }
    true
}

/// Sets `hooks = true` inside `[features]`, adding the table if it is absent and
/// leaving an existing setting — another tool's, with its own markers around it
/// — exactly where it is. Writing a second one would be a duplicate key, which
/// is the same class of invalid file this function was fixed for.
///
/// **When recognition fails, this writes nothing.** That is the rule, and it is
/// here because three review rounds were spent closing one reported spelling at
/// a time — a trailing comment, then space inside the brackets, then a quoted
/// name and a multi-line array — each fix reproducing the failure it fixed. The
/// fourth round named the shape instead of the count, and it is a question of
/// which way the code falls when it does not understand the file:
///
///   nothing written  the flag is not set, so Operon's hooks are registered and
///                    never fire. Reversible, visible, and
///                    `scripts/check-codex-config-shape.sh` says
///                    `features.hooks: not set` in so many words.
///   written anyway   a duplicate table or a duplicate key, and Codex loads NO
///                    configuration at all — every session on the machine,
///                    whether or not Operon launched it, on the first frame
///                    after launch because `ensure_hooks_started` applies then.
///
/// Those are not comparable costs, so the generous readers above get the last
/// word over the strict one. A spelling nobody has thought of yet lands in the
/// first row rather than the second, which is the only part of this that keeps
/// working without another review round.
fn set_features_hooks(lines: &mut Vec<String>) {
    // Two kinds of question are asked below, and only one of them consults
    // `structural_lines`. Deciding WHERE the table is must ignore a `[features]`
    // that is really text inside a multi-line string, because inserting the flag
    // under it is a duplicate key and the failure this whole change exists to
    // stop. The two VETOES must not: a `hooks = true` sitting inside somebody's
    // note is not an assignment, but treating it as one only declines to write,
    // while overlooking a real one writes the duplicate. So the vetoes read
    // every line, and the boundaries read the structural ones.
    //
    // This choice was recorded once with a false sentence beside it — that the
    // cost is not observable in valid TOML. It is. A `[features]` body holding
    // a multi-line string with a `hooks = …`-shaped line in it makes the veto
    // fire, and the flag is never written: the document parses, the person's
    // configuration is untouched, and Operon's hooks are registered and
    // silently never run. The trade is still the right way round — nothing
    // written beats a duplicate key — but it is a real cost paid by a real
    // file, and the only reason it stays invisible is that nothing tells the
    // person. Change 063 is that notice, and it covers this case as well as the
    // "could not read the file" one: "read it and decided not to write" is the
    // same sentence to whoever is looking at a hook that never fires.
    let (outside, _) = structural_lines(lines);
    let structural = |index: &usize| outside[*index];
    let Some(header) = (0..lines.len())
        .filter(structural)
        .find(|index| opens_table(&lines[*index], "features"))
    else {
        // No header recognised. Before appending one, ask the generous readers
        // whether this file already has something TOML would call the same
        // table: a header it could not parse the name of (`["features"]`), or
        // either of the two header-less ways of defining one (`features.hooks =`
        // and `features = { … }`). Appending beside any of them is `Cannot
        // declare features twice`.
        //
        // The tradeoff is chosen rather than inherited: reading EVERY
        // line means a `features.hooks = true` that sits under `[other]` — a
        // different table, which `[features]` could legally be appended beside —
        // also vetoes, and that file does not get its flag. That is the cheap
        // direction and the one the other two vetoes already take; the
        // expensive direction is `Cannot declare features twice`.
        if lines
            .iter()
            .any(|line| might_open_table(line, "features") || might_bind(line, "features"))
        {
            return;
        }
        while lines.last().is_some_and(|line| line.trim().is_empty()) {
            lines.pop();
        }
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push("[features]".to_owned());
        lines.push("hooks = true".to_owned());
        return;
    };
    // One scan, and it deliberately ends at a real table header rather than at
    // the first line starting with `[`. A multi-line array's continuation row
    // satisfies the latter, so the key could be sitting just past a
    // `matrix = [ … ]` and be invisible — which is how a second `hooks = true`
    // got inserted into a table that already had one.
    //
    // There were two scans here for one round, a strict one over the narrow
    // range and this one after it. The strict one could not be made to fail:
    // the veto tests the same key identity over a superset of the lines, so it
    // answered yes wherever the strict scan did, and the mutation for it came
    // back green. Subsumed, so removed — a guard whose mutation cannot fail is
    // not a guard, and two readers of one thing is how this file got into
    // review three times.
    let end = (header + 1..lines.len())
        .filter(structural)
        .find(|index| is_table_header(&lines[*index]))
        .unwrap_or(lines.len());
    // `might_bind`, not a whole-key comparison, and this is the call site that
    // kept one until round 12. `hooks.state.inner = true` under `[features]`
    // binds `hooks` as a TABLE; inserting `hooks = true` beside it is `dotted
    // key hooks attempted to extend non-table type (boolean)`. Two lines of
    // valid TOML in, a Codex that will not start out — and the shape script
    // reported `features.hooks: not set` and exited 0 about the same file, so
    // the two implementations agreed and nobody was told.
    if lines[header + 1..end]
        .iter()
        .any(|line| might_bind(line, "hooks"))
    {
        return;
    }
    lines.insert(header + 1, "hooks = true".to_owned());
}

/// Enables the hooks feature under `[features]`, replaces the trust blocks whose
/// keys we own, removes a top-level `hooks` SCALAR an older Operon wrote — and
/// only a scalar, because an inline table there is somebody's working
/// configuration — and leaves everything else byte-for-byte.
///
/// Line-based rather than parsed: `config.toml` is a large hand-edited file with
/// comments and ordering the person chose, and a round trip through a TOML
/// serializer would rewrite all of it. The only edits are an inserted line and
/// whole blocks appended or replaced by exact key. That argument is about the
/// input, and for a long time it was also allowed to excuse never reading the
/// output back: `codex_hook_install_writes_a_config_codex_can_load` now parses
/// what this returns, with the `toml` dev-dependency added for no other purpose.
///
/// **`hooks` at the top level is a table, not a flag.** Codex declares it as
/// `HooksToml`, so the scalar this function used to insert at line 0 was the
/// wrong type for the schema and Codex refused to load the file at all — two
/// different ways, depending on what else was present: `cannot extend value of
/// type boolean with a dotted key` once this function's own
/// `[hooks.state."…"]` blocks followed it, and `invalid type: boolean `true`,
/// expected struct HooksToml` when they did not. The flag lives at
/// `features.hooks`, which is where every other tool writing this file puts it.
/// Removing the bad line is part of the fix and not tidying: Operon wrote it, so
/// a machine already broken by it stays broken until Operon takes it back out.
pub(crate) fn apply_codex_config(
    existing: &str,
    enable_hooks: bool,
    remove_keys: &[String],
    entries: &[(String, String)],
) -> String {
    let mut lines: Vec<String> = existing.lines().map(str::to_owned).collect();
    // **One rule, before anything is touched: a file this cannot read to the end
    // is a file it does not edit.** A document that never closes what it opened
    // was misread somewhere, and every edit below assumes the reading was right
    // — the appended `[features]` would land inside whatever is still open, the
    // appended blocks after it, and a removal would take a line out of text
    // nobody can see the extent of.
    //
    // This began as a filter on the removal alone, and review found the rule
    // stated more widely in the comment than in the code twice running. It is
    // one early return now because that is the only shape that cannot drift
    // from its own description.
    let (outside, understood) = structural_lines(&lines);
    if !understood {
        return existing.to_owned();
    }
    // The other way to not understand a document, asked once for the whole
    // file because that is the grain two of its three readers need. See
    // `opens_unreadable_table`: `first_table` wants the POSITION and asks per
    // line, the drop loop and `can_hold_hook_state` want to know whether the
    // document holds one at all, and they have to agree — one of them deletes
    // on the strength of the other one appending.
    //
    // This is deliberately not a second early return. Round 16 built that and
    // measured what it costs: it declines to take out the top-level `hooks`
    // scalar, which is the broken machine this whole change exists to repair.
    // Reading a document imperfectly is a reason to write less, not a reason
    // to write nothing.
    let holds_unreadable_table = lines
        .iter()
        .zip(&outside)
        .any(|(line, outside)| *outside && opens_unreadable_table(line));
    // Drop every block whose header names a key we are replacing or removing.
    //
    // This loop asked `trimmed.starts_with('[')` and consulted nothing else for
    // six rounds, while every other scan in the file learned to. Review reached
    // it with a `[hooks.state."K"]` that was somebody's PROSE — a person pasting
    // Operon's own output into a `note = """ … """` to explain it — and the loop
    // dropped from there to the next `[` line, taking the rest of their text and
    // the closing fence with it. Valid TOML in, `invalid multiline basic string`
    // out. There are two paths in this function that delete a line, and only one
    // of them had been given the six rounds of care.
    //
    // Round 13 found the OTHER half of that same loop still unreformed: it
    // compared the header as raw text against `[hooks.state."{key}"]`, so
    // Operon's own block, reformatted, was a block it no longer recognised.
    // `[ hooks.state."K" ]`, `[hooks . state . "K"]` and `[hooks.state.'K']`
    // are the same table to TOML, were dropped by nobody, vetoed by nobody, and
    // the append then declared the table a second time — `Cannot declare
    // ('hooks','state','K') twice`, and Codex loads no configuration at all.
    // Those are `set_features_hooks`'s first three findings exactly: space
    // inside the brackets, a differently quoted name, whitespace around the
    // structure. Six rounds closed them there and this reader never had one.
    //
    // A DOUBLE-bracket header is deliberately not dropped. `[[hooks.state."K"]]`
    // is an array of tables and not a block this ever wrote, so deleting it
    // would be taking somebody's data; `can_hold_hook_state` refuses the append
    // instead. Same split as everywhere else here — the reader that deletes is
    // strict, the reader that vetoes is generous.
    //
    // Round 17: and the strict reader now also asks the generous one's
    // question, because on the ENABLING path the two are one transaction.
    // Dropping is the first half of a replacement whose second half
    // `can_hold_hook_state` can veto, so every reason IT refuses for is a
    // reason this must not start. Deleting beside a veto is somebody's trust
    // state gone, and the same call that deleted it declined to write it back.
    //
    // The REMOVING path stands still too, and it needs its own argument,
    // because none of the above applies to it: nothing is appended, nothing
    // vetoes, and the drop is the whole request. The argument is the wider
    // one — we did not re-derive this data and we cannot, so we leave it.
    //
    // What is left behind then is NOT cleaned up on a later launch, and an
    // earlier draft of this comment claimed it was. It is not: with
    // `remove_only`, `install_event_groups` writes nothing, so `keys` is empty
    // and the caller stores `codex_trust_keys: []` — the same call that
    // decided to keep the blocks forgets their names, so `owned` cannot reach
    // them again however readable the document becomes. They stay until hooks
    // are turned back ON, which regenerates the keys from `entries`. Review
    // measured six blocks surviving a launch that had the header readable
    // again, against a control that cleaned up when the keys were remembered.
    //
    // Put as a cost rather than as a mechanism: the removal path gets exactly
    // one attempt, and this gate spends it. That is the sentence to weigh the
    // trade against, and it is why the argument below has to be about the
    // data rather than about a later launch putting it right.
    //
    // That is acceptable, for reasons that are about the data and not about a
    // future repair: what remains is inert. The registration in `hooks.json`
    // is gone, so Codex never matches these entries, and a stale
    // `trusted_hash` can only ever fail closed. Nobody's own configuration is
    // touched. Leaving inert rows beats deleting live ones on a guess.
    let owned: Vec<Vec<&str>> = remove_keys
        .iter()
        .chain(entries.iter().map(|(key, _)| key))
        .map(|key| hook_state_path(key))
        .collect();
    let mut kept: Vec<String> = Vec::with_capacity(lines.len());
    let mut dropping = false;
    for (index, line) in lines.drain(..).enumerate() {
        if outside[index] && line.trim_start().starts_with('[') {
            dropping = !holds_unreadable_table
                && table_header_shape(&line).is_some_and(|(name, array)| {
                    !array
                        && key_segments(name).is_some_and(|segments| {
                            let path: Vec<&str> =
                                segments.into_iter().map(unquote_segment).collect();
                            owned.contains(&path)
                        })
                });
        }
        if !dropping {
            kept.push(line);
        }
    }
    lines = kept;
    // Whatever else happens, the SCALAR an older Operon put above the first
    // table header goes. It is invalid against Codex's schema whether or not
    // this call is enabling anything, so it is removed on the remove-only path
    // too — that path is how a person turns Operon's hooks off, and it would be
    // the one moment to leave the machine unable to start Codex.
    //
    // A value opening with `{` is an inline table, which is exactly the shape
    // Codex's `HooksToml` expects, so it is somebody's working configuration and
    // not the line this change exists to take back out. Review found the first
    // version deleting it: the doc comment said "scalar" and the code asked only
    // for the key, so a person who had configured Codex's hooks by hand lost
    // them by starting Operon — `ensure_hooks_started` applies on the first
    // frame, so it needed no action from them at all. Repairing our own mistake
    // is the licence here, and it does not extend one line past it.
    // The GENEROUS reader, and this is the one boundary in the file where that
    // is the right choice. Everything below this index is treated as top-level
    // and a `hooks` scalar found there is deleted, so a scan that reaches too
    // far deletes a key belonging to somebody's table — the shape review found
    // when a dot inside a quoted name (`[profiles."gpt-5.6"]`, and the
    // `[hooks.state."…"]` blocks Operon writes itself) stopped counting as a
    // header and this ran to end-of-file. Stopping too EARLY only means a
    // top-level scalar goes unrepaired, which is the mild half.
    //
    // Its neighbour in `set_features_hooks` takes the strict reader for the
    // mirror-image reason. Neither is "the right reader"; the direction the
    // mistake costs is what picks one.
    //
    // Read again rather than reused: the drop loop above removed lines, so the
    // indices the first walk answered for are not these lines' indices. Dropping
    // whole blocks cannot open a value that was closed, so the second answer is
    // still `understood` and is not re-asked.
    let (outside, _) = structural_lines(&lines);
    // …and generous includes a header it cannot READ. `looks_like_table_header`
    // answers no for `[projects."/Users/me/[work]"]`, because the bracket
    // search stops at the `]` inside the quoted name, and this scan then ran to
    // end-of-file and took the person's `hooks` key out of their projects
    // entry. Same shape as the dotted name above, one character apart, and the
    // dotted one was fixed rounds ago. Stopping at a line this cannot read
    // costs nothing that matters: a top-level scalar precedes every header by
    // definition, so the region that needs repairing is always above it.
    let first_table = (0..lines.len())
        .find(|index| {
            outside[*index]
                && (looks_like_table_header(&lines[*index])
                    || opens_unreadable_table(&lines[*index]))
        })
        .unwrap_or(lines.len());
    // A value that opens a multi-line construct is left alone for the same
    // reason, one step further out: this removes whole LINES, so taking the
    // first line of a `hooks = [` … `]` or a `hooks = """` leaves the rest of it
    // unattached and turns a file Codex rejects by type into one it rejects by
    // syntax. Neither loads, so nothing is gained by reaching for it, and the
    // direction that costs least when the reader is wrong is to stay out —
    // which is the same rule `set_features_hooks` follows.
    //
    // The removal's other veto is the early return at the top of this function:
    // it gets no licence at all in a file that was not read to the end. For six
    // rounds it had neither, while `set_features_hooks` had two, and review's
    // three reproductions landed two of their losses on this side — the side
    // that deletes.
    let removing: Vec<usize> = (0..first_table)
        .filter(|index| outside[*index])
        .filter(|index| {
            assignment_of(&lines[*index]).is_some_and(|(key, value)| {
                // Unquoted, so `"hooks" = true` is the same key. Comparing the
                // raw text made that a spelling the repair walked past —
                // benign, because Operon never wrote it, but two readers of one
                // question is how most of this file's findings started.
                //
                // This is deliberately NOT `might_bind`, which is the one place
                // in this file where the WHOLE key path is the right
                // comparison. `might_bind` is generous because its callers
                // decline to write; this branch DELETES a line, and a dotted
                // `hooks.enabled = true` is somebody's real table that the
                // trust blocks go on to extend. Generous here would take it
                // out. The direction the mistake costs picks the reader, as it
                // does at every other boundary in this file.
                //
                // It does not re-trim after unquoting either. `assignment_of`
                // already trimmed the key, so a second `.trim()` could only
                // change the answer for `" hooks "`, which TOML says is a key
                // named ` hooks ` and not this one. The redundancy also hid a
                // mutation: with both trims in place, taking the one out of
                // `assignment_of` changed nothing anywhere and came back green.
                key.trim_matches(['"', '\'']) == "hooks"
                    // A value opening with `{` is an inline table — the shape
                    // Codex's own schema asks for, somebody's working
                    // configuration — and a value that runs past its line cannot
                    // be taken out a line at a time without orphaning the rest
                    // of it. Both stay.
                    && !value.starts_with('{')
                    && !opens_multiline_value(value)
            })
        })
        .collect();
    for index in removing.into_iter().rev() {
        lines.remove(index);
    }
    if enable_hooks {
        set_features_hooks(&mut lines);
    }
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    // Asked of the lines as they now stand, not as they arrived: the removal
    // above may have taken the only thing that was in the way, and
    // `set_features_hooks` may have added a table. The whole argument for the
    // question is on `can_hold_hook_state`.
    if can_hold_hook_state(&lines, entries) {
        for (key, hash) in entries {
            lines.push(String::new());
            lines.push(format!("[hooks.state.\"{key}\"]"));
            lines.push("enabled = true".to_owned());
            lines.push(format!("trusted_hash = \"{hash}\""));
        }
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

pub(crate) fn install_codex_hooks(
    data_file: &Path,
    root: &Path,
    previous_keys: &[String],
    remove_only: bool,
) -> Result<Vec<String>> {
    let hooks_path = codex_hooks_in(root);
    if remove_only && !hooks_path.exists() && !codex_config_in(root).exists() {
        return Ok(Vec::new());
    }
    // The trust keys this install wrote earlier are kept, not dropped: they
    // are what it removes from Codex's config when it next installs here.
    if stable_install_holds(data_file, CliProvider::Codex) {
        return Ok(previous_keys.to_vec());
    }
    let script = hook_script_path(data_file, CliProvider::Codex);
    let mut settings = read_json_object(&hooks_path)?;
    let written = install_event_groups(
        &mut settings,
        CliProvider::Codex,
        &script,
        remove_only,
        false,
    );
    write_json_object(&hooks_path, &settings)?;

    let mut keys = Vec::new();
    let mut entries = Vec::new();
    for (event, group, handler) in &written {
        let key = codex_trust_key(&hooks_path, event, *group, *handler);
        let hash = codex_trusted_hash(
            event,
            &hook_managed_command(&script, CliProvider::Codex, event),
            None,
        );
        keys.push(key.clone());
        entries.push((key, hash));
    }
    let config_path = codex_config_in(root);
    // The person's own Codex config. Only a file that is not there is empty: one
    // that cannot be read, or is not text, used to read as empty too, and the
    // write below then replaced their model, profiles and servers with
    // Operon's few lines (change 337).
    let existing = match fs::read(&config_path) {
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        read => read
            .map_err(anyhow::Error::from)
            .and_then(|raw| String::from_utf8(raw).map_err(anyhow::Error::from))
            .with_context(|| {
                tf!(
                    "{path} を読み取れないため、書き換えませんでした",
                    path = config_path.display()
                )
            })?,
    };
    let updated = apply_codex_config(&existing, !remove_only, previous_keys, &entries);
    if updated != existing {
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let target = written_path(&config_path);
        let mode = fs::metadata(&target)
            .ok()
            .map(|metadata| metadata.permissions().mode());
        keep_first_backup(&config_path, &config_path.with_extension("toml.operon.bak"))?;
        let written = write_settings_file(&config_path, &target, updated.as_bytes())?;
        let _ = fs::set_permissions(&written, fs::Permissions::from_mode(mode.unwrap_or(0o600)));
    }
    Ok(keys)
}

/// Antigravity groups its hooks by bundle name at the top level of its file.
/// Ours is one key beside anybody else's, so installing and removing is setting
/// and clearing that one key.
#[cfg(test)]
pub(crate) fn install_antigravity_hooks(
    data_file: &Path,
    home: &Path,
    remove_only: bool,
) -> Result<()> {
    let _ = install_antigravity_hooks_with_mode(
        data_file,
        home,
        remove_only,
        StatusLineMode::TelemetrySilent,
    )?;
    Ok(())
}

pub(crate) fn install_antigravity_hooks_with_mode(
    data_file: &Path,
    home: &Path,
    remove_only: bool,
    mode: StatusLineMode,
) -> Result<StatusLineInstallState> {
    let path = antigravity_hooks_path(home);
    if stable_install_holds(data_file, CliProvider::Gemini) {
        return Ok(StatusLineInstallState::Off);
    }
    if !(remove_only && !path.exists()) {
        let script = hook_script_path(data_file, CliProvider::Gemini);
        let mut settings = read_json_object(&path)?;
        settings.remove(HOOK_ANTIGRAVITY_BUNDLE);
        if !remove_only {
            let mut bundle = serde_json::Map::new();
            for (event, needs_matcher) in hook_events(CliProvider::Gemini) {
                let handler = managed_handler(
                    hook_managed_command(&script, CliProvider::Gemini, event),
                    hook_runs_async(CliProvider::Gemini, event),
                );
                let entry = if *needs_matcher {
                    serde_json::json!([{ "matcher": "*", "hooks": [handler] }])
                } else {
                    // Antigravity's non-tool events put the command directly in the
                    // entry rather than inside a `hooks` array.
                    serde_json::json!([handler])
                };
                bundle.insert((*event).to_owned(), entry);
            }
            settings.insert(
                HOOK_ANTIGRAVITY_BUNDLE.to_owned(),
                serde_json::Value::Object(bundle),
            );
        }
        write_json_object(&path, &settings)?;
    }
    // Manage Antigravity CLI's `settings.json` statusLine when the CLI dir or
    // file already exists (never invent `~/.gemini/antigravity-cli` on machines
    // that haven't run it).
    let agy_settings_path = antigravity_settings_path(home);
    let can_touch_settings = if remove_only {
        agy_settings_path.exists()
    } else {
        mode != StatusLineMode::Off
            && (agy_settings_path.exists() || agy_settings_path.parent().is_some_and(Path::is_dir))
    };
    if !can_touch_settings {
        // Still clean up if user switched mode to Off and file exists.
        if mode == StatusLineMode::Off && agy_settings_path.exists() {
            let mut agy_settings = read_json_object(&agy_settings_path)?;
            let reader = antigravity_statusline_script_path(data_file);
            let marker = statusline_marker_path(data_file, &agy_settings_path);
            let wrap_record = statusline_wrap_record_path(data_file, &agy_settings_path);
            let ours_before =
                statusline_slot(&agy_settings, &reader, marker.exists()) == StatusLineSlot::Ours;
            let (state, _) = manage_statusline_slot(
                &mut agy_settings,
                &reader,
                marker.exists(),
                false,
                StatusLineMode::Off,
                &wrap_record,
                true,
                true,
            );
            write_json_object(&agy_settings_path, &agy_settings)?;
            if ours_before {
                let _ = fs::remove_file(&marker);
            }
            return Ok(state);
        }
        return Ok(StatusLineInstallState::Off);
    }
    let mut agy_settings = read_json_object(&agy_settings_path)?;
    let reader = antigravity_statusline_script_path(data_file);
    let marker = statusline_marker_path(data_file, &agy_settings_path);
    let wrap_record = statusline_wrap_record_path(data_file, &agy_settings_path);
    let installed_before = marker.exists();
    let ours_before =
        statusline_slot(&agy_settings, &reader, installed_before) == StatusLineSlot::Ours;
    let effective_enable = !remove_only && mode != StatusLineMode::Off;
    let (statusline_state, script_to_write) = manage_statusline_slot(
        &mut agy_settings,
        &reader,
        installed_before,
        effective_enable,
        mode,
        &wrap_record,
        true,
        true,
    );
    if let Some((script_mode, wrapped_cmd)) = script_to_write {
        let content = antigravity_statusline_script_for(script_mode, wrapped_cmd.as_deref());
        ensure_hook_directory(&reader)?;
        write_script_atomically(&reader, &content)?;
    }
    write_json_object(&agy_settings_path, &agy_settings)?;
    if statusline_slot(&agy_settings, &reader, false) == StatusLineSlot::Ours {
        if !installed_before {
            let _ = write_file_atomically(&marker, b"");
        }
    } else if ours_before && !effective_enable {
        let _ = fs::remove_file(&marker);
    }
    Ok(statusline_state)
}

/// The file is Operon's alone, in Claude Code's `hooks.<Event>` shape: written
/// whole on install and deleted on removal. A root Grok Build has never been
/// run in is left without one.
pub(crate) fn install_grok_hooks(data_file: &Path, root: &Path, remove_only: bool) -> Result<()> {
    let path = grok_hooks_path(root);
    if stable_install_holds(data_file, CliProvider::Grok) {
        return Ok(());
    }
    if remove_only {
        match fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(error.into());
            }
            _ => return Ok(()),
        }
    }
    if !root.is_dir() {
        return Ok(());
    }
    let script = hook_script_path(data_file, CliProvider::Grok);
    let mut settings = serde_json::Map::new();
    install_event_groups(&mut settings, CliProvider::Grok, &script, false, false);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    write_json_object(&path, &settings)
}

/// What OpenCode loads into its screen. It only looks for the reporter that the
/// Operon of the pane keeps beside its endpoint file, so that a development
/// session is reported by the development build (`hook_handoff`), and is silent
/// outside Operon, or once Operon is gone.
pub(crate) fn opencode_plugin() -> String {
    let script = hook_script_name(CliProvider::OpenCode);
    format!(
        r#"// Operon agent status plugin — generated file, rewritten by Operon.
import {{ pathToFileURL }} from "node:url"
import {{ Plugin }} from "@opencode/plugin/tui"

export default Plugin.define({{
  id: "operon.status",
  async setup(context) {{
    const endpoint = process.env.{HOOK_ENDPOINT_ENV}
    if (!endpoint) return
    try {{
      const {{ report }} = await import(pathToFileURL(endpoint.replace(/[^/]+$/, "{script}")).href)
      return report(context)
    }} catch {{}}
  }},
}})
"#
    )
}

/// A plugin in a folder of its own (change 440), so nothing of the person's is
/// rewritten. It is one of OpenCode's screen, which runs in the pane and carries
/// the pane's identity; one of its server would run once for all panes.
pub(crate) fn install_opencode_plugin(
    data_file: &Path,
    root: &Path,
    remove_only: bool,
) -> Result<()> {
    let path = opencode_plugin_path(root);
    if stable_install_holds(data_file, CliProvider::OpenCode) {
        return Ok(());
    }
    let folder = path.parent().unwrap_or(root);
    if remove_only {
        return match fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            Err(_) => Ok(()),
            Ok(()) => {
                // Only when nothing of anybody else's is in it.
                let _ = fs::remove_dir(folder);
                Ok(())
            }
        };
    }
    let plugin = opencode_plugin();
    // OpenCode loads a file again that is written, in every pane it runs in.
    if fs::read_to_string(&path).is_ok_and(|there| there == plugin) {
        return Ok(());
    }
    fs::create_dir_all(folder)?;
    write_file_atomically(&path, plugin.as_bytes())?.accept_best_effort_dir_sync();
    Ok(())
}

/// Whether this is the suite about to rewrite the settings files of whoever is
/// running it (change 362). A test that draws one frame starts `apply_hooks`
/// against the real home folder, where a test app finds no CLI installed and
/// so removes every entry: each run of the suite left the Mac it ran on with
/// no hook registered, until the app was next started. A test hands
/// `apply_hooks` a home of its own, as `tmux_command` gives it a server of its
/// own. The two are compared as the folders they resolve to, so that a home
/// reached through a link is still the real one.
pub(crate) fn suite_would_touch_the_real_home(home: &Path) -> bool {
    let resolved = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    cfg!(test)
        && std::env::var_os("HOME").is_some_and(|real| resolved(Path::new(&real)) == resolved(home))
}

/// Registers, or removes, the managed hooks for every CLI that is installed.
///
/// Every CLI is attempted independently: one unreadable settings file must not
/// stop the other two, and the failure is what the settings screen shows for
/// that row.
#[cfg(test)]
pub(crate) fn apply_hooks(
    data_file: &Path,
    home: &Path,
    socket: &Path,
    tools: &ToolStatus,
    enabled: bool,
    accounts: &AgentAccounts,
) -> (Vec<HookInstall>, Vec<String>) {
    let mut settings = load_hook_settings(data_file);
    settings.enabled = enabled;
    let applied =
        apply_hooks_with_settings(data_file, home, socket, tools, &settings, accounts, None);
    applied.saved.unwrap();
    (applied.installs, applied.settings.codex_trust_keys)
}

pub(crate) fn apply_hooks_with_settings(
    data_file: &Path,
    home: &Path,
    socket: &Path,
    tools: &ToolStatus,
    desired: &HookSettings,
    accounts: &AgentAccounts,
    command_path: Option<&std::ffi::OsStr>,
) -> HookApply {
    if suite_would_touch_the_real_home(home) {
        return HookApply {
            installs: Vec::new(),
            settings: desired.clone(),
            saved: Ok(()),
        };
    }
    let enabled = desired.enabled;
    let claude_takes_args = command_path.is_some_and(claudes_take_hook_args);
    let providers = [
        CliProvider::Codex,
        CliProvider::Claude,
        CliProvider::Gemini,
        CliProvider::Grok,
        CliProvider::OpenCode,
    ];
    let present: Vec<CliProvider> = providers
        .into_iter()
        .filter(|provider| tools.agent_available(provider.agent()))
        .collect();
    let settings = load_hook_settings(data_file);
    if enabled {
        if let Err(error) = write_hook_runtime(data_file, socket, &present) {
            return HookApply {
                installs: providers
                    .into_iter()
                    .map(|provider| HookInstall {
                        provider,
                        missing_accounts: Vec::new(),
                        state: HookInstallState::Failed(tf!(
                            "フックスクリプトを書き込めませんでした: {error}",
                            error = error
                        )),
                        statusline_state: StatusLineInstallState::Off,
                    })
                    .collect(),
                settings: HookSettings {
                    codex_trust_keys: settings.codex_trust_keys,
                    ..desired.clone()
                },
                saved: Ok(()),
            };
        }
    }
    adopt_shared_statusline_marker(data_file, &claude_settings_in(&claude_config_root(home)));
    let mut installs = Vec::new();
    let mut codex_keys = Vec::new();
    for provider in providers {
        let available = present.contains(&provider);
        let remove_only = !enabled || !available;
        // Every configuration root this provider's hooks belong in: the
        // machine's own, then each registered account's. Installing into only
        // the first is a switch that silently turns the state chip off.
        let mut outcome = Ok(());
        let mut statusline_state = if provider == CliProvider::Codex && enabled && available {
            let cfg_path = codex_config_in(&codex_config_root(home));
            let cfg_text = fs::read_to_string(&cfg_path).unwrap_or_default();
            if codex_tui_statusline_state(&cfg_text) {
                StatusLineInstallState::BuiltinOnly
            } else {
                StatusLineInstallState::Off
            }
        } else {
            StatusLineInstallState::Off
        };
        for (root_index, root) in account_roots(provider, home, accounts)
            .into_iter()
            .enumerate()
        {
            let attempt = match provider {
                CliProvider::Claude => {
                    match install_claude_hooks_with_mode(
                        data_file,
                        &root,
                        remove_only,
                        desired.statusline_mode,
                        root_index == 0,
                        claude_takes_args,
                    ) {
                        Ok(sl_state) => {
                            if root_index == 0 {
                                statusline_state = sl_state;
                            }
                            Ok(())
                        }
                        Err(error) => Err(error),
                    }
                }
                CliProvider::Gemini => {
                    match install_antigravity_hooks_with_mode(
                        data_file,
                        &root,
                        remove_only,
                        desired.statusline_mode,
                    ) {
                        Ok(sl_state) => {
                            if root_index == 0 {
                                statusline_state = sl_state;
                            }
                            Ok(())
                        }
                        Err(error) => Err(error),
                    }
                }
                CliProvider::Grok => install_grok_hooks(data_file, &root, remove_only),
                CliProvider::OpenCode => install_opencode_plugin(data_file, &root, remove_only),
                CliProvider::Codex => {
                    match install_codex_hooks(
                        data_file,
                        &root,
                        &settings.codex_trust_keys,
                        remove_only,
                    ) {
                        // Trust keys accumulate across roots: each is a key for
                        // one file, and Codex checks the file it is reading.
                        Ok(keys) => {
                            codex_keys.extend(keys);
                            Ok(())
                        }
                        Err(error) => Err(error),
                    }
                }
            };
            // The first failure is what the row reports, and the remaining
            // roots are still attempted: one unreadable settings file must not
            // leave another account without its hooks.
            if let Err(error) = attempt {
                if outcome.is_ok() {
                    outcome = Err(error);
                }
            }
        }
        let state = match outcome {
            Err(error) => HookInstallState::Failed(format!("{error:#}")),
            Ok(()) if remove_only && !enabled => {
                HookInstallState::NotInstalled(tr("フック連携がオフです").to_owned())
            }
            Ok(()) if remove_only => HookInstallState::NotInstalled(tf!(
                "{p0} が PATH 上に見つかりません",
                p0 = provider.executable()
            )),
            Ok(()) => HookInstallState::Installed,
        };
        installs.push(HookInstall {
            provider,
            state,
            missing_accounts: missing_account_notices(provider, accounts),
            statusline_state,
        });
    }
    let settings = HookSettings {
        codex_trust_keys: codex_keys,
        ..desired.clone()
    };
    let saved = save_hook_settings(data_file, &settings).map_err(|error| error.to_string());
    HookApply {
        installs,
        settings,
        saved,
    }
}

/// Returns true when the Codex `config.toml` already defines `status_line` under `[tui]`.
pub(crate) fn codex_tui_statusline_state(config_text: &str) -> bool {
    let lines: Vec<String> = config_text.lines().map(str::to_owned).collect();
    let (outside, _) = structural_lines(&lines);
    let structural = |index: &usize| outside[*index];
    let Some(header) = (0..lines.len())
        .filter(structural)
        .find(|index| opens_table(&lines[*index], "tui"))
    else {
        return lines.iter().enumerate().any(|(i, line)| {
            outside[i]
                && assignment_of(line)
                    .is_some_and(|(k, _)| k.trim_matches(['"', '\'']) == "tui.status_line")
        });
    };
    let end = (header + 1..lines.len())
        .filter(structural)
        .find(|index| is_table_header(&lines[*index]))
        .unwrap_or(lines.len());
    lines[header + 1..end]
        .iter()
        .any(|line| might_bind(line, "status_line"))
}

/// Safely sets `status_line` to `CODEX_RECOMMENDED_STATUS_LINE` under `[tui]`
/// in Codex's `config.toml`, leaving all other tables and comments untouched.
pub(crate) fn apply_codex_tui_statusline(existing: &str) -> String {
    let items: Vec<String> = CODEX_RECOMMENDED_STATUS_LINE
        .iter()
        .map(|item| format!("\"{item}\""))
        .collect();
    let assignment = format!("status_line = [{}]", items.join(", "));
    let mut lines: Vec<String> = existing.lines().map(str::to_owned).collect();
    let (outside, understood) = structural_lines(&lines);
    if !understood {
        let mut out = existing.to_owned();
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        return out;
    }
    let structural = |index: &usize| outside[*index];
    let Some(header) = (0..lines.len())
        .filter(structural)
        .find(|index| opens_table(&lines[*index], "tui"))
    else {
        if lines
            .iter()
            .any(|line| might_open_table(line, "tui") || might_bind(line, "tui"))
        {
            let mut out = lines.join("\n");
            if !out.is_empty() {
                out.push('\n');
            }
            return out;
        }
        while lines.last().is_some_and(|line| line.trim().is_empty()) {
            lines.pop();
        }
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push("[tui]".to_owned());
        lines.push(assignment);
        let mut out = lines.join("\n");
        out.push('\n');
        return out;
    };
    let end = (header + 1..lines.len())
        .filter(structural)
        .find(|index| is_table_header(&lines[*index]))
        .unwrap_or(lines.len());
    if let Some(existing_idx) = (header + 1..end).find(|index| {
        outside[*index]
            && assignment_of(&lines[*index])
                .is_some_and(|(key, _)| key.trim_matches(['"', '\'']) == "status_line")
    }) {
        if let Some((_, value)) = assignment_of(&lines[existing_idx]) {
            if !opens_multiline_value(value) {
                lines[existing_idx] = assignment;
            }
        }
    } else if !lines[header + 1..end]
        .iter()
        .any(|line| might_bind(line, "status_line"))
    {
        lines.insert(header + 1, assignment);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Applies the recommended `[tui] status_line` preset to every Codex config root.
/// Returns the number of files updated.
pub(crate) fn install_codex_tui_statusline(home: &Path, accounts: &AgentAccounts) -> Result<usize> {
    if suite_would_touch_the_real_home(home) {
        return Ok(0);
    }
    let mut updated_count = 0usize;
    for root in account_roots(CliProvider::Codex, home, accounts) {
        let config_path = codex_config_in(&root);
        let existing = match fs::read(&config_path) {
            Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
            read => read
                .map_err(anyhow::Error::from)
                .and_then(|raw| String::from_utf8(raw).map_err(anyhow::Error::from))
                .with_context(|| {
                    tf!(
                        "{path} を読み取れないため、書き換えませんでした",
                        path = config_path.display()
                    )
                })?,
        };
        let updated = apply_codex_tui_statusline(&existing);
        if updated != existing {
            if let Some(parent) = config_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let target = written_path(&config_path);
            let mode = fs::metadata(&target)
                .ok()
                .map(|metadata| metadata.permissions().mode());
            keep_first_backup(&config_path, &config_path.with_extension("toml.operon.bak"))?;
            let written = write_settings_file(&config_path, &target, updated.as_bytes())?;
            let _ =
                fs::set_permissions(&written, fs::Permissions::from_mode(mode.unwrap_or(0o600)));
            updated_count += 1;
        }
    }
    Ok(updated_count)
}

// ── receiving what the scripts post ─────────────────────────────────────────

/// One posted hook event, after the envelope has been read and before anything
/// has been decided about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HookEvent {
    pub(crate) source: CliProvider,
    pub(crate) session: String,
    pub(crate) launch_token: String,
    pub(crate) event: String,
    pub(crate) cwd: Option<String>,
    pub(crate) payload: serde_json::Value,
    /// The processes the script ran under, nearest first; empty when they could
    /// not be followed all the way up.
    pub(crate) ancestors: Vec<HookAncestor>,
}

/// Reads what a script posted. The script is still waiting for the answer, so
/// the processes above it are looked up here, while they are there to be seen.
pub(crate) fn parse_hook_envelope(body: &[u8]) -> Option<HookEvent> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let source = value.get("source")?.as_str()?;
    let source = [
        CliProvider::Codex,
        CliProvider::Claude,
        CliProvider::Gemini,
        CliProvider::Grok,
        CliProvider::OpenCode,
    ]
    .into_iter()
    .find(|provider| provider.agent() == source)?;
    let session = value.get("session")?.as_str()?.to_owned();
    if session.is_empty() && !reports_without_a_session(source) {
        return None;
    }
    let cwd = value
        .get("cwd")
        .and_then(serde_json::Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    Some(HookEvent {
        source,
        session,
        launch_token: value
            .get("token")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        event: value
            .get("event")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        cwd,
        payload: value
            .get("payload")
            .cloned()
            .unwrap_or(serde_json::Value::Null),
        ancestors: value
            .get("ppid")
            .and_then(serde_json::Value::as_u64)
            .and_then(|pid| u32::try_from(pid).ok())
            .map(|parent| hook_chain(source, parent))
            .unwrap_or_default(),
    })
}

/// Reads one request off a connection and answers it.
///
/// A deliberately small HTTP reader: one method, one path, a `Content-Length`
/// body, and three status codes. It exists to be talked to by the script beside
/// it and by nothing else, and the socket it listens on is readable only by the
/// account that created it.
pub(crate) fn serve_hook_connection(stream: &mut UnixStream) -> Option<HookEvent> {
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .ok()?;
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position;
        }
        if buffer.len() > HOOK_HEADER_MAX_BYTES {
            let _ = stream.write_all(
                b"HTTP/1.1 431 Request Header Fields Too Large\r\nContent-Length: 0\r\n\r\n",
            );
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(read) => buffer.extend_from_slice(&chunk[..read]),
            Err(_) => return None,
        }
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut length = 0usize;
    for line in head.lines().skip(1) {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    if length > HOOK_BODY_MAX_BYTES {
        let _ = stream.write_all(b"HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\n\r\n");
        return None;
    }
    let mut body = buffer[header_end + 4..].to_vec();
    while body.len() < length {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => body.extend_from_slice(&chunk[..read]),
            Err(_) => break,
        }
    }
    body.truncate(length);
    let event = parse_hook_envelope(&body);
    let response: &[u8] = if event.is_some() {
        b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n"
    } else {
        b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n"
    };
    let _ = stream.write_all(response);
    let _ = stream.flush();
    event
}

/// The listening socket, owned for as long as the app runs. Dropping it stops
/// the thread and removes the socket file, so a second launch binds cleanly.
pub(crate) struct HookListener {
    socket: PathBuf,
    stopping: Arc<AtomicBool>,
}

impl HookListener {
    pub(crate) fn bind(
        socket: &Path,
        repaint: Option<egui::Context>,
    ) -> Result<(Self, Receiver<HookEvent>)> {
        // macOS gives `sockaddr_un` a 104-byte `sun_path`, one of which is the
        // terminator, and a longer path fails inside libc with an error nobody
        // can act on. Say so here instead. The real path — the data directory
        // plus `agent-hooks/hook.sock` — is about eighty.
        if socket.as_os_str().len() > 103 {
            return Err(anyhow!(tf!(
                "ソケットのパスが長すぎます: {p0}",
                p0 = socket.display()
            )));
        }
        ensure_hook_directory(socket)?;
        // A socket left behind by a process that is gone would refuse the bind.
        // Only this app's own directory is touched.
        let _ = fs::remove_file(socket);
        let listener = UnixListener::bind(socket)?;
        fs::set_permissions(socket, fs::Permissions::from_mode(0o600))?;
        let (sender, receiver) = mpsc::channel();
        let stopping = Arc::new(AtomicBool::new(false));
        let thread_stopping = Arc::clone(&stopping);
        let (job_tx, job_rx) = mpsc::sync_channel::<UnixStream>(64);
        let shared_rx = Arc::new(Mutex::new(job_rx));
        for _ in 0..4 {
            let worker_rx = Arc::clone(&shared_rx);
            let worker_tx = sender.clone();
            let worker_repaint = repaint.clone();
            let worker_stop = Arc::clone(&stopping);
            thread::spawn(move || loop {
                if worker_stop.load(Ordering::Acquire) {
                    break;
                }
                let next = worker_rx.lock().ok().and_then(|rx| rx.recv().ok());
                let Some(mut stream) = next else { break };
                if let Some(event) = serve_hook_connection(&mut stream) {
                    if worker_tx.send(event).is_err() {
                        break;
                    }
                    if let Some(repaint) = &worker_repaint {
                        repaint.request_repaint();
                    }
                }
            });
        }
        drop(sender);
        thread::spawn(move || {
            for stream in listener.incoming() {
                if thread_stopping.load(Ordering::Acquire) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let _ = job_tx.try_send(stream);
            }
            drop(job_tx);
        });
        Ok((
            Self {
                socket: socket.to_path_buf(),
                stopping,
            },
            receiver,
        ))
    }
}

impl Drop for HookListener {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        // Unblock the accept so the thread can see the flag and end.
        let _ = UnixStream::connect(&self.socket);
        let _ = fs::remove_file(&self.socket);
    }
}

// ── what an event means ─────────────────────────────────────────────────────

/// What one hook event says about the agent, once the provider's own vocabulary
/// has been read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HookReading {
    pub(crate) source: CliProvider,
    pub(crate) activity: AgentActivity,
    /// A settled idle that is the end of a connect, a resume, a `/clear`, or a
    /// manual compaction rather than the end of a turn. It shows as idle and
    /// never notifies: nothing was finished.
    pub(crate) boundary: bool,
    /// The boundary is the start of a new, empty conversation — a fresh start
    /// or a `/clear` — rather than a resume, a fork, or a compaction, which
    /// all carry history (change 308).
    pub(crate) new_conversation: bool,
    pub(crate) tool: Option<String>,
    pub(crate) last_message: Option<String>,
    pub(crate) session_id: Option<String>,
    pub(crate) transcript_path: Option<String>,
    pub(crate) cwd: Option<PathBuf>,
    /// The CLI's id for the tool call a tool event is about.
    pub(crate) tool_use_id: Option<String>,
    /// The call itself — tool name and input — as a hash, for Claude: the one
    /// way to pair a PermissionRequest, which carries no id, with its call.
    pub(crate) tool_call: Option<u64>,
    /// A PostToolUse or PostToolUseFailure: the call has ended.
    pub(crate) tool_finished: bool,
    /// Sent by a subagent or a teammate. All it can say about the turn on
    /// screen is that a question of its own has stopped it (change 433).
    pub(crate) child: bool,
    /// The person sent a prompt, so no question is left on screen.
    pub(crate) prompted: bool,
    /// The event opens a turn, whatever came before it.
    pub(crate) turn_started: bool,
    /// The turn's answer is out: a Stop, not a notice that the CLI sits idle.
    pub(crate) turn_ended: bool,
    /// The answer is out, and agents the turn started keep working (Claude).
    pub(crate) background: bool,
    /// An answer is out, and something the turn started keeps running that may
    /// be anything from a tool to a development server (Antigravity).
    pub(crate) turn_paused: bool,
    /// The end of a step, which Antigravity also reports after the Stop.
    pub(crate) step_ended: bool,
}

pub(crate) fn payload_string(payload: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        payload
            .get(*key)
            .and_then(serde_json::Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    })
}

/// The conversation an event is about.
pub(crate) fn hook_conversation(payload: &serde_json::Value) -> Option<String> {
    payload_string(
        payload,
        &[
            "session_id",
            "sessionId",
            "session",
            "conversationId",
            "conversation_id",
        ],
    )
}

/// The root conversation a child agent's event belongs to (Antigravity CLI).
/// `agy` scrubs `parentConversationId` as internal-only before running hooks
/// while keeping `rootConversationId` on every subagent and swarm worker event
/// (change 472).
pub(crate) fn hook_root_conversation(payload: &serde_json::Value) -> Option<String> {
    payload_string(payload, &["rootConversationId", "root_conversation_id"])
}

/// What the person asked, as the event that opens a turn tells it.
pub(crate) fn hook_prompt(payload: &serde_json::Value) -> Option<&str> {
    let said = |key: &&str| payload.get(key).and_then(serde_json::Value::as_str);
    ["prompt", "user_prompt", "query"].iter().find_map(said)
}

/// Whether a subagent, teammate, or swarm worker sent this.
///
/// Claude Code sets `agent_id` on child events. Antigravity CLI gives every
/// subagent and swarm worker a `conversationId` of its own while keeping the
/// top-level conversation in `rootConversationId` (and may also set
/// `parentConversationId`).
pub(crate) fn is_child_event(payload: &serde_json::Value) -> bool {
    if payload.get("agent_id").is_some_and(|id| !id.is_null()) {
        return true;
    }
    if payload_string(payload, &["parentConversationId", "parent_conversation_id"]).is_some() {
        return true;
    }
    match (hook_root_conversation(payload), hook_conversation(payload)) {
        (Some(root), Some(conversation)) => root != conversation,
        _ => false,
    }
}

fn says(payload: &serde_json::Value, key: &str) -> bool {
    payload.get(key).and_then(serde_json::Value::as_bool) == Some(true)
}

/// Whether an event only says again what has been said (change 440). OpenCode's
/// plugin does so every few seconds, for an Operon that has missed it.
pub(crate) fn is_repeated_event(event: &HookEvent) -> bool {
    event.source == CliProvider::OpenCode && says(&event.payload, "repeated")
}

/// Whether a `SessionStart` opens a conversation with nothing in it yet. Claude
/// Code and Codex both name the reason in `source`, in the same words, and Grok
/// Build says `new`; any other reason, or none, has history behind it or says
/// nothing (change 308).
fn starts_a_new_conversation(payload: &serde_json::Value) -> bool {
    matches!(
        payload_string(payload, &["source"]).as_deref(),
        Some("startup" | "clear" | "new")
    )
}

/// Whether a `SessionStart` comes from the middle of a turn: the conversation
/// was compacted to make room, and goes on.
fn continues_after_compaction(payload: &serde_json::Value) -> bool {
    payload_string(payload, &["source"]).as_deref() == Some("compact")
}

/// Whether a Claude `Stop` leaves agents of its own at work, which wake the
/// conversation again when they finish. A shell or a monitor left running does
/// not count: a development server runs for as long as the terminal does.
fn leaves_agents_working(payload: &serde_json::Value) -> bool {
    let Some(tasks) = payload.get("background_tasks").and_then(|v| v.as_array()) else {
        return false;
    };
    tasks.iter().any(|task| {
        let is = |key: &str| task.get(key).and_then(serde_json::Value::as_str);
        matches!(
            is("type"),
            Some("subagent" | "workflow" | "teammate" | "cloud session")
        ) && is("status").is_none_or(|status| status == "running")
    })
}

/// Whether a tool name is the one a CLI uses to put a question to the person.
/// Compared with the punctuation removed, because the same tool is spelled
/// `AskUserQuestion`, `ask_user_question`, and `askUserQuestion` across releases.
pub(crate) fn is_question_tool(tool: Option<&str>, names: &[&str]) -> bool {
    let Some(tool) = tool else { return false };
    let flattened: String = tool
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .collect();
    names.contains(&flattened.as_str())
}

/// Claude reruns the whole prompt through `UserPromptSubmit` when a session is
/// continued, which is not a turn a person started.
const CLAUDE_CONTINUATION_PREFIX: &str =
    "This session is being continued from a previous conversation";

/// A background agent or workflow that reports back opens a turn with this.
const CLAUDE_TASK_NOTIFICATION_PREFIX: &str = "<task-notification>";

pub(crate) fn normalise_hook_event(event: &HookEvent) -> Option<HookReading> {
    let payload = &event.payload;
    // A child must not own the row its parent is drawn on. Its tool events are
    // read for the one thing that stops both: a question put to the person.
    let child = is_child_event(payload);
    let child_allowed = match event.source {
        CliProvider::Claude => matches!(
            event.event.as_str(),
            "PreToolUse" | "PostToolUse" | "PostToolUseFailure" | "PermissionRequest"
        ),
        CliProvider::Gemini => matches!(event.event.as_str(), "PreToolUse" | "PostToolUse"),
        _ => false,
    };
    if child && !child_allowed {
        return None;
    }
    let tool = payload_string(payload, &["tool_name", "name"]).or_else(|| {
        payload
            .get("toolCall")
            .and_then(|call| payload_string(call, &["name", "toolName", "tool_name"]))
    });
    let session_id = hook_conversation(payload);
    let transcript_path = payload_string(payload, &["transcript_path", "transcriptPath"]);
    let last_message = payload_string(payload, &["last_assistant_message", "lastAssistantMessage"])
        .map(|message| message.chars().take(HOOK_LAST_MESSAGE_MAX_CHARS).collect());
    let mut boundary = false;
    let mut new_conversation = false;
    let (tool_use_id, tool_call) = match event.source {
        CliProvider::Claude => (
            payload_string(payload, &["tool_use_id"]),
            tool.as_deref()
                .zip(payload.get("tool_input"))
                .map(|(name, input)| {
                    use std::hash::{Hash, Hasher};
                    // A question comes back with its answers written into the
                    // same input.
                    let input = input.get("questions").unwrap_or(input);
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    name.hash(&mut hasher);
                    input.to_string().hash(&mut hasher);
                    hasher.finish()
                }),
        ),
        CliProvider::Codex if matches!(event.event.as_str(), "PreToolUse" | "PostToolUse") => {
            (payload_string(payload, &["tool_use_id"]), None)
        }
        CliProvider::Gemini if matches!(event.event.as_str(), "PreToolUse" | "PostToolUse") => {
            let id = payload
                .get("toolCall")
                .and_then(|call| payload_string(call, &["id", "call_id"]));
            let call = tool.as_deref().zip(id.as_deref()).map(|(name, id)| {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                name.hash(&mut hasher);
                id.hash(&mut hasher);
                hasher.finish()
            });
            (id, call)
        }
        _ => (None, None),
    };
    let tool_finished = matches!(
        event.source,
        CliProvider::Claude | CliProvider::Codex | CliProvider::Gemini
    ) && matches!(event.event.as_str(), "PostToolUse" | "PostToolUseFailure");
    let prompted = event.event == "UserPromptSubmit"
        && !payload_string(payload, &["prompt"])
            .is_some_and(|prompt| prompt.starts_with(CLAUDE_TASK_NOTIFICATION_PREFIX));
    // OpenCode's plugin tells the state its screen is in, and a question goes
    // before work there: at work, none is left.
    let prompted = prompted || event.source == CliProvider::OpenCode && event.event == "Working";
    let turn_started =
        prompted || event.source == CliProvider::Gemini && event.event == "PreInvocation";
    let background = match event.source {
        CliProvider::Claude => event.event == "Stop" && leaves_agents_working(payload),
        CliProvider::OpenCode => says(payload, "background"),
        _ => false,
    };
    let activity = match event.source {
        CliProvider::Claude => match event.event.as_str() {
            "UserPromptSubmit" => {
                let prompt = payload_string(payload, &["prompt"]).unwrap_or_default();
                if prompt.starts_with(CLAUDE_CONTINUATION_PREFIX) {
                    return None;
                }
                AgentActivity::Working
            }
            "PostToolUse" | "PostToolUseFailure" => AgentActivity::Working,
            "PreToolUse" => {
                if is_question_tool(tool.as_deref(), &["askuserquestion", "requestuserinput"]) {
                    AgentActivity::AwaitingInput
                } else {
                    AgentActivity::Working
                }
            }
            "PermissionRequest" => AgentActivity::AwaitingInput,
            "Stop" if background => AgentActivity::Working,
            "Stop" | "StopFailure" => AgentActivity::Idle,
            "SessionStart" => {
                let source = payload_string(payload, &["source"]).unwrap_or_default();
                if !matches!(source.as_str(), "startup" | "resume" | "clear") {
                    return None;
                }
                boundary = true;
                new_conversation = starts_a_new_conversation(payload);
                AgentActivity::Idle
            }
            "PostCompact" => {
                if payload_string(payload, &["trigger"]).as_deref() != Some("manual") {
                    return None;
                }
                boundary = true;
                AgentActivity::Idle
            }
            _ => return None,
        },
        CliProvider::Codex => match event.event.as_str() {
            "UserPromptSubmit" | "PostToolUse" => AgentActivity::Working,
            "PreToolUse" => {
                if is_question_tool(tool.as_deref(), &["requestuserinput", "askuserquestion"]) {
                    AgentActivity::AwaitingInput
                } else {
                    AgentActivity::Working
                }
            }
            "PermissionRequest" => AgentActivity::AwaitingInput,
            "Stop" => AgentActivity::Idle,
            "SessionStart" if continues_after_compaction(payload) => return None,
            "SessionStart" => {
                boundary = true;
                new_conversation = starts_a_new_conversation(payload);
                AgentActivity::Idle
            }
            _ => return None,
        },
        CliProvider::Gemini => match event.event.as_str() {
            "PreInvocation" | "PostInvocation" | "PostToolUse" => AgentActivity::Working,
            "PreToolUse" => {
                if is_question_tool(tool.as_deref(), &["askquestion", "askpermission"]) {
                    AgentActivity::AwaitingInput
                } else {
                    AgentActivity::Working
                }
            }
            // `agy` reports a Stop between its own tool steps, and says so with
            // this flag. Only a fully idle Stop is the end of a turn.
            "Stop" => {
                if payload
                    .get("fullyIdle")
                    .or_else(|| payload.get("fully_idle"))
                    .and_then(serde_json::Value::as_bool)
                    == Some(false)
                {
                    AgentActivity::Working
                } else {
                    AgentActivity::Idle
                }
            }
            _ => return None,
        },
        CliProvider::Grok => match event.event.as_str() {
            "UserPromptSubmit" | "PostToolUse" | "PostToolUseFailure" => AgentActivity::Working,
            "PreToolUse" => {
                if is_question_tool(tool.as_deref(), &["askuserquestion", "askquestion"]) {
                    AgentActivity::AwaitingInput
                } else {
                    AgentActivity::Working
                }
            }
            "Notification" => {
                let kind =
                    payload_string(payload, &["notification_type", "type"]).unwrap_or_default();
                if kind.contains("permission") || kind.contains("elicitation") {
                    AgentActivity::AwaitingInput
                } else if kind.contains("idle") {
                    AgentActivity::Idle
                } else {
                    return None;
                }
            }
            "Stop" | "StopFailure" => AgentActivity::Idle,
            "SessionStart" if continues_after_compaction(payload) => return None,
            "SessionStart" => {
                boundary = true;
                new_conversation = starts_a_new_conversation(payload);
                AgentActivity::Idle
            }
            _ => return None,
        },
        CliProvider::OpenCode => match event.event.as_str() {
            "UserPromptSubmit" | "Working" => AgentActivity::Working,
            "PermissionRequest" => AgentActivity::AwaitingInput,
            "Stop" | "StopFailure" => AgentActivity::Idle,
            // At rest, and no turn has run to its end: the person stopped it,
            // or a command of theirs is over, or this is where they left off.
            "Idle" | "SessionStart" => {
                boundary = true;
                new_conversation = starts_a_new_conversation(payload);
                AgentActivity::Idle
            }
            _ => return None,
        },
    };
    Some(HookReading {
        source: event.source,
        activity,
        boundary,
        new_conversation,
        tool: tool.filter(|_| activity == AgentActivity::Working),
        last_message,
        session_id,
        transcript_path,
        cwd: event
            .cwd
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(PathBuf::from),
        tool_use_id,
        tool_call,
        tool_finished,
        child,
        prompted,
        turn_started,
        turn_ended: activity == AgentActivity::Idle
            && matches!(event.event.as_str(), "Stop" | "StopFailure"),
        background,
        turn_paused: event.source == CliProvider::Gemini
            && event.event == "Stop"
            && activity == AgentActivity::Working,
        step_ended: event.source == CliProvider::Gemini
            && matches!(event.event.as_str(), "PostInvocation" | "PostToolUse"),
    })
}

/// How the person hears that a turn is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TurnEnd {
    /// From the CLI's Stop. A screen that goes idle before one has come shows
    /// a turn the person interrupted, and that is not announced (change 340).
    Stop,
    /// From whichever comes first, a Stop or the screen: the hooks said nothing
    /// of this turn, or have already given its answer.
    StopOrScreen,
    /// They have heard, or there was nothing to hear.
    Told,
}

/// One managed session's state as its hooks last reported it, and as the screen
/// has corrected it since (change 433).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HookStatus {
    pub(crate) activity: AgentActivity,
    pub(crate) boundary: bool,
    /// The reading that set this state opened a new, empty conversation
    /// (change 308). A late post this state turned away keeps it, which is
    /// why the app reads it here and not off the reading.
    pub(crate) new_conversation: bool,
    pub(crate) tool: Option<String>,
    pub(crate) last_message: Option<String>,
    /// When this activity began, which is not when the last event arrived. Tool
    /// events inside one turn keep the turn's start, so a notification is keyed
    /// to the turn rather than to whichever tool ran last.
    pub(crate) started_at: Instant,
    /// When an event last bore this state out.
    pub(crate) received_at: Instant,
    /// When the screen last did, of a turn at work. A command can run for longer
    /// than any event is trusted, and a question be answered after that.
    pub(crate) seen_at_work: Option<Instant>,
    /// The transcript `agy` said it had finished. A bookkeeping tool event
    /// arriving after that Stop must not turn the row yellow again.
    pub(crate) completed_transcript: Option<String>,
    /// The last tool-call ids reported, newest last, at most
    /// `HOOK_SEEN_TOOL_IDS_MAX`.
    pub(crate) seen_tool_ids: Vec<String>,
    /// The call that is waiting for an answer (`HookReading::tool_call`). It
    /// outlives the wait until the call ends, so that the same question seen
    /// again is not announced again.
    pub(crate) awaiting_call: Option<u64>,
    /// That call is a subagent's: nothing its parent does answers it.
    pub(crate) awaiting_child: bool,
    /// The person has been told of a question the screen has not shown yet.
    /// Work that goes on beside it can take the row back before the first look,
    /// and the question is still the one they know of.
    pub(crate) asked_unseen: bool,
    /// The answer is out and the agents the turn started keep working, so the
    /// composer on screen does not mean the work is over.
    pub(crate) background: bool,
    pub(crate) end: TurnEnd,
    /// The screen has shown this state too. Until it has, another one may only
    /// be a frame the CLI has not drawn over yet.
    pub(crate) shown: bool,
    /// What the screen says instead, and on how many polls in a row.
    pub(crate) screen_says: Option<(AgentActivity, u8)>,
}

impl HookStatus {
    /// A state nothing else is known about, such as one read off the screen
    /// before the first event.
    pub(crate) fn of(activity: AgentActivity, now: Instant) -> Self {
        Self {
            activity,
            boundary: false,
            new_conversation: false,
            tool: None,
            last_message: None,
            started_at: now,
            received_at: now,
            seen_at_work: None,
            completed_transcript: None,
            seen_tool_ids: Vec::new(),
            awaiting_call: None,
            awaiting_child: false,
            asked_unseen: false,
            background: false,
            end: if activity == AgentActivity::Idle {
                TurnEnd::Told
            } else {
                TurnEnd::Stop
            },
            shown: false,
            screen_says: None,
        }
    }
}

pub(crate) fn apply_hook_reading(
    previous: Option<&HookStatus>,
    reading: HookReading,
    now: Instant,
) -> (HookStatus, Option<ActivityNotice>) {
    let ends_wait = previous.is_some_and(|status| ends_awaited_call(status, &reading));
    if let Some(standing) = previous.filter(|status| leaves_state_standing(status, &reading)) {
        let mut unchanged = standing.clone();
        // An event turned away does not bear the state out, and must not put
        // off the screen that may say otherwise.
        if unchanged.activity == reading.activity {
            unchanged.received_at = now;
        }
        unchanged.background |= reading.background;
        if ends_wait {
            unchanged.awaiting_call = None;
            unchanged.awaiting_child = false;
            unchanged.asked_unseen = false;
        }
        remember_tool_id(&mut unchanged.seen_tool_ids, reading.tool_use_id.as_deref());
        return (unchanged, None);
    }
    // While a question is on screen, other work goes on beside it: a parallel
    // call, or the agent in front of the one that asks. So an event that does
    // not answer it counts as one poll that saw work, and the next poll decides.
    let beside = |status: &&HookStatus| {
        status.activity == AgentActivity::AwaitingInput
            && status.shown
            && reading.activity == AgentActivity::Working
            && !(ends_wait || reading.prompted)
    };
    if let Some(standing) = previous.filter(beside) {
        let mut unchanged = standing.clone();
        unchanged.screen_says = Some((AgentActivity::Working, 1));
        if reading.turn_paused {
            unchanged.end = TurnEnd::StopOrScreen;
        }
        remember_tool_id(&mut unchanged.seen_tool_ids, reading.tool_use_id.as_deref());
        return (unchanged, None);
    }
    let before = previous.map(|status| status.activity);
    let same_activity = before == Some(reading.activity);
    let started_at = match previous {
        Some(status) if same_activity => status.started_at,
        _ => now,
    };
    let untold = previous.is_some_and(|status| status.end != TurnEnd::Told);
    // Something has said since the last poll that work went on, so what is asked
    // now is another question, and not the one on screen that was answered.
    let asked_again = previous.is_some_and(|status| {
        matches!(status.screen_says, Some((AgentActivity::Working, _)))
            && (reading.tool_call.is_none() || reading.tool_call != status.awaiting_call)
    });
    let notice = match (before, reading.activity) {
        _ if reading.boundary => None,
        // Only a turn that ran to its end sends a Stop. The answer to a
        // question can be all that came before it, and the screen can have
        // gone idle first.
        (Some(AgentActivity::AwaitingInput), AgentActivity::Idle) if reading.turn_ended => {
            Some(ActivityNotice::Finished)
        }
        (Some(AgentActivity::Idle), AgentActivity::Idle) if reading.turn_ended && untold => {
            Some(ActivityNotice::Finished)
        }
        (Some(AgentActivity::AwaitingInput), AgentActivity::AwaitingInput) if asked_again => {
            Some(ActivityNotice::NeedsInput)
        }
        // An event is news even when nothing was known before it. A screen
        // read for the first time is not.
        (None, AgentActivity::AwaitingInput) => Some(ActivityNotice::NeedsInput),
        (before, activity) => activity_notice(before, activity),
    };
    let mut seen_tool_ids = previous
        .map(|status| status.seen_tool_ids.clone())
        .unwrap_or_default();
    remember_tool_id(&mut seen_tool_ids, reading.tool_use_id.as_deref());
    let (awaiting_call, awaiting_child, asked_unseen) = match reading.activity {
        AgentActivity::AwaitingInput => (reading.tool_call, reading.child, true),
        AgentActivity::Working if !reading.turn_started && !ends_wait => previous
            .map(|status| {
                (
                    status.awaiting_call,
                    status.awaiting_child,
                    status.asked_unseen,
                )
            })
            .unwrap_or_default(),
        _ => (None, false, false),
    };
    let completed_transcript = match reading.activity {
        AgentActivity::Idle => reading.transcript_path.clone(),
        _ if reading.turn_started => None,
        _ => previous.and_then(|status| status.completed_transcript.clone()),
    };
    let paused = previous.is_some_and(|status| status.end == TurnEnd::StopOrScreen);
    // A child's question interrupts what its parent was doing, and its answer
    // goes back to that.
    let parent = previous.filter(|_| reading.child);
    (
        HookStatus {
            activity: reading.activity,
            boundary: reading.boundary,
            new_conversation: reading.new_conversation,
            tool: reading.tool.or_else(|| {
                previous
                    .filter(|_| same_activity && !reading.background)
                    .and_then(|status| status.tool.clone())
            }),
            last_message: reading
                .last_message
                .or_else(|| previous.and_then(|status| status.last_message.clone())),
            started_at,
            received_at: now,
            seen_at_work: None,
            completed_transcript,
            seen_tool_ids,
            awaiting_call,
            awaiting_child,
            asked_unseen,
            background: parent.map_or(reading.background, |status| status.background),
            end: match reading.activity {
                AgentActivity::Idle => TurnEnd::Told,
                _ if reading.child => parent.map_or(TurnEnd::Stop, |status| status.end),
                _ if reading.turn_paused || reading.step_ended && paused => TurnEnd::StopOrScreen,
                _ => TurnEnd::Stop,
            },
            shown: false,
            screen_says: None,
        },
        notice,
    )
}

/// Whether this is the end of the call the person was asked about.
fn ends_awaited_call(status: &HookStatus, reading: &HookReading) -> bool {
    reading.tool_finished
        && reading.tool_call.is_some()
        && reading.tool_call == status.awaiting_call
}

/// Whether an event changes nothing about the state it meets.
fn leaves_state_standing(status: &HookStatus, reading: &HookReading) -> bool {
    // `agy` emits a tool event after the Stop that ended a turn. Recognised by
    // the transcript it names, and only for `agy`: for the others the same
    // transcript is simply the next turn of the same conversation. For `agy` it
    // is that too, and the prompt that opens the turn says so (change 433).
    let bookkeeping = reading.source == CliProvider::Gemini
        && reading.activity == AgentActivity::Working
        && !reading.turn_started
        && reading.transcript_path.is_some()
        && status.completed_transcript == reading.transcript_path;
    // A late tool event must not reopen a turn after Stop (change 301).
    if bookkeeping || is_late_tool_event(status, reading) {
        return true;
    }
    let waiting = status.activity == AgentActivity::AwaitingInput;
    if reading.child {
        return reading.activity != AgentActivity::AwaitingInput
            && !(waiting && ends_awaited_call(status, reading));
    }
    waiting
        && status.awaiting_child
        && reading.activity == AgentActivity::Working
        && !reading.turn_started
}

/// Whether a Claude tool post lost the race to a state that came after it.
///
/// While idle, or with nothing but its background agents at work: a call
/// already seen before the turn ended. While awaiting input: the PreToolUse of
/// the very call that is waiting — Claude starts its PermissionRequest hooks
/// right behind it, and that payload carries no id, so the pair is matched by
/// name and input — or a different call already seen. The waiting call's own end
/// always passes, and a call never seen turns the row working: a turn continued
/// after a blocked Stop is working.
fn is_late_tool_event(previous: &HookStatus, reading: &HookReading) -> bool {
    let Some(id) = reading.tool_use_id.as_deref() else {
        return false;
    };
    let seen = previous.seen_tool_ids.iter().any(|known| known == id);
    // A call's PreToolUse comes before anything else that names it, so one
    // whose id is already known is late whatever it says — a question's
    // included, which would otherwise reopen a wait already answered.
    if seen && !reading.tool_finished {
        return true;
    }
    if reading.activity != AgentActivity::Working {
        return false;
    }
    match previous.activity {
        AgentActivity::Idle => seen,
        // Codex does not pair permission requests by input. Its PostToolUse
        // can resume the very call whose PreToolUse we already saw.
        AgentActivity::AwaitingInput if reading.source == CliProvider::Codex => false,
        AgentActivity::AwaitingInput => {
            if reading.tool_call.is_some() && reading.tool_call == previous.awaiting_call {
                !reading.tool_finished
            } else {
                seen
            }
        }
        AgentActivity::Working => previous.background && seen,
    }
}

fn remember_tool_id(seen: &mut Vec<String>, id: Option<&str>) {
    let Some(id) = id else { return };
    if seen.iter().any(|known| known == id) {
        return;
    }
    if seen.len() >= HOOK_SEEN_TOOL_IDS_MAX {
        seen.remove(0);
    }
    seen.push(id.to_owned());
}

/// Whether a reported state still speaks for the session. A question stands
/// until it is answered, however long that takes: the person may be out.
pub(crate) fn hook_status_is_fresh(status: &HookStatus, now: Instant) -> bool {
    status.activity == AgentActivity::AwaitingInput
        || now.saturating_duration_since(
            status
                .seen_at_work
                .map_or(status.received_at, |seen| seen.max(status.received_at)),
        ) < Duration::from_secs(HOOK_STALE_AFTER_SECONDS)
}

/// Settles what the hooks last said against what the screen shows (change 433).
///
/// The hooks know first and know exactly, but not everything reaches them:
/// Claude Code sends no Stop when the person interrupts a turn (change 340) and
/// nothing when they answer a permission prompt, and Antigravity CLI does not
/// report its own at all. So a screen that keeps saying something else is
/// believed, once it has said so on enough polls in a row — and, where a frame
/// not yet drawn over could look the same, once the hooks have been quiet for a
/// while. A screen that covers the part that would tell counts for nothing.
/// `agent` is the CLI the session runs.
pub(crate) fn correct_hook_status(
    status: &mut HookStatus,
    agent: &str,
    screen: ScreenState,
    now: Instant,
) -> Option<ActivityNotice> {
    let was = status.activity;
    let grace = Duration::from_secs(HOOK_SCREEN_GRACE_SECONDS);
    let quiet = now.saturating_duration_since(status.received_at) >= grace;
    // OpenCode's plugin goes by what the screen is drawn from, a menu over it or
    // not, and says it again before the grace is over. The screen is for when it
    // has gone silent.
    if agent == CliProvider::OpenCode.agent() && !quiet {
        return None;
    }
    // With the question answered, the agents the turn left behind work on.
    let resumed = status.background && was == AgentActivity::AwaitingInput && screen.at_rest();
    let seen = match screen {
        _ if resumed => AgentActivity::Working,
        ScreenState::Working => AgentActivity::Working,
        ScreenState::Asking => AgentActivity::AwaitingInput,
        ScreenState::Ready | ScreenState::Stopped => AgentActivity::Idle,
        ScreenState::Hidden | ScreenState::Unknown => return None,
    };
    if seen == was {
        if was == AgentActivity::Working {
            status.seen_at_work = Some(now);
        }
        // Right after a turn its own row can still be up, and that says nothing
        // of the agents it left behind.
        status.shown |= quiet || !status.background || was != AgentActivity::Working;
        // At work, so the question is not up any more.
        status.asked_unseen &= was != AgentActivity::Working;
        status.screen_says = None;
        return None;
    }
    let credible = match (was, seen) {
        // A CLI puts no question on screen that it has not asked.
        (AgentActivity::Working, AgentActivity::AwaitingInput) => true,
        // The person stopped a turn the screen had shown at work, which Claude
        // Code and Codex report to nobody. Before it was shown, the notice can
        // be the last turn's.
        (AgentActivity::Working, _)
            if screen == ScreenState::Stopped && status.shown && !status.background =>
        {
            true
        }
        // Agents left behind are missed on screen only where they were seen.
        (AgentActivity::Working, _) => quiet && (status.shown || !status.background),
        (AgentActivity::Idle, _) => quiet,
        (AgentActivity::AwaitingInput, _) => quiet || status.shown,
    };
    if !credible {
        status.screen_says = None;
        return None;
    }
    let polls = match status.screen_says {
        Some((activity, polls)) if activity == seen => polls.saturating_add(1),
        _ => 1,
    };
    if polls < ACTIVITY_CONFIRMATIONS {
        status.screen_says = Some((seen, polls));
        return None;
    }
    let was_shown = std::mem::replace(&mut status.shown, !resumed);
    let ran_for = now.saturating_duration_since(status.started_at);
    status.screen_says = None;
    status.activity = seen;
    status.started_at = now;
    status.boundary = false;
    status.new_conversation = false;
    status.tool = None;
    status.seen_at_work = (seen == AgentActivity::Working).then_some(now);
    match seen {
        AgentActivity::Working => {
            // A spinner left over from the turn just announced is not another
            // turn. One that starts after the screen had gone idle is. Codex's
            // events can go astray, so there the screen tells when it is over.
            // With another CLI, work that brings no Stop was called off or was
            // no turn: a `/compact`, a command behind `!`.
            if status.end == TurnEnd::Told && was_shown {
                status.end = if agent == CliProvider::Codex.agent() {
                    TurnEnd::StopOrScreen
                } else {
                    TurnEnd::Stop
                };
            }
            status.completed_transcript = None;
            status.asked_unseen = false;
            None
        }
        AgentActivity::AwaitingInput => {
            let known = status.awaiting_call.is_some() || status.asked_unseen;
            (!known).then_some(ActivityNotice::NeedsInput)
        }
        AgentActivity::Idle => {
            status.awaiting_call = None;
            status.awaiting_child = false;
            status.asked_unseen = false;
            status.background = false;
            // A turn this short, which no event spoke of, was called off before
            // the CLI had reported it, and one with the notice of it on screen
            // was too.
            let finished = was == AgentActivity::Working
                && screen != ScreenState::Stopped
                && status.end == TurnEnd::StopOrScreen
                && ran_for >= grace;
            if finished {
                status.end = TurnEnd::Told;
            }
            finished.then_some(ActivityNotice::Finished)
        }
    }
}

/// One of Claude's usage windows, as its status line reports it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct UsageWindow {
    /// How much of the window is spent, 0 to 100.
    pub(crate) used_percent: f32,
    /// When it refills, in epoch seconds. `None` when the CLI did not say.
    pub(crate) resets_at: Option<u64>,
}

/// One named quota bucket (e.g. Antigravity's `gemini-5h`, `gemini-weekly`, `3p-weekly`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct QuotaBucket {
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) pool: Option<String>,
    pub(crate) window: UsageWindow,
}

/// What a CLI has said about the account's limits.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct RateLimits {
    pub(crate) five_hour: Option<UsageWindow>,
    pub(crate) seven_day: Option<UsageWindow>,
    #[serde(default)]
    pub(crate) buckets: Vec<QuotaBucket>,
    #[serde(default)]
    pub(crate) plan_tier: Option<String>,
}

/// Read the limits out of a status-line payload.
///
/// Claude Code pipes this object to the `statusLine` command on every turn,
/// piggybacked on a response it already made — so reading it costs no request
/// of its own and no network access from here at all. Only a subscriber session
/// emits `rate_limits`, and only after its first response, so its absence is
/// ordinary and means "nothing said" rather than "nothing left".
///
/// Both spellings are accepted: `used_percentage` is what the payloads on this
/// machine carry, and `utilization` is the older name that some versions still
/// send. A window that says neither is not a reading.
pub(crate) fn parse_rate_limits(payload: &serde_json::Value) -> Option<RateLimits> {
    if let Some(limits) = payload.get("rate_limits") {
        let five_hour = parse_usage_window(limits.get("five_hour"));
        let seven_day = parse_usage_window(limits.get("seven_day"));
        let mut extra_buckets = Vec::new();
        if let Some(obj) = limits.as_object() {
            let mut extra_keys: Vec<&String> = obj
                .keys()
                .filter(|k| k.as_str() != "five_hour" && k.as_str() != "seven_day")
                .collect();
            extra_keys.sort();
            for key in extra_keys {
                let Some(window) = parse_usage_window(obj.get(key)) else {
                    continue;
                };
                let (label, pool) = claude_rate_limit_bucket_label(key);
                extra_buckets.push(QuotaBucket {
                    key: key.clone(),
                    label,
                    pool,
                    window,
                });
            }
        }
        let buckets = if extra_buckets.is_empty() {
            Vec::new()
        } else {
            let mut all = Vec::with_capacity(extra_buckets.len() + 2);
            if let Some(window) = five_hour {
                all.push(QuotaBucket {
                    key: "five_hour".to_owned(),
                    label: "5h".to_owned(),
                    pool: None,
                    window,
                });
            }
            if let Some(window) = seven_day {
                all.push(QuotaBucket {
                    key: "seven_day".to_owned(),
                    label: "7d".to_owned(),
                    pool: None,
                    window,
                });
            }
            all.extend(extra_buckets);
            all
        };
        if five_hour.is_some() || seven_day.is_some() || !buckets.is_empty() {
            return Some(RateLimits {
                five_hour,
                seven_day,
                buckets,
                plan_tier: None,
            });
        }
    }
    parse_antigravity_quota(payload)
}

fn claude_rate_limit_bucket_label(key: &str) -> (String, Option<String>) {
    let title_case = |raw: &str| {
        raw.split('_')
            .filter(|part| !part.is_empty())
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    if let Some(suffix) = key.strip_prefix("seven_day_") {
        let pool = match suffix {
            "sonnet" => "Sonnet".to_owned(),
            "opus" => "Opus".to_owned(),
            "haiku" => "Haiku".to_owned(),
            other => title_case(other),
        };
        ("7d".to_owned(), (!pool.is_empty()).then_some(pool))
    } else if let Some(suffix) = key.strip_prefix("five_hour_") {
        let pool = title_case(suffix);
        ("5h".to_owned(), (!pool.is_empty()).then_some(pool))
    } else {
        (key.to_owned(), None)
    }
}

/// Read Antigravity CLI's `quota` map into `RateLimits`.
/// Each bucket reports `remaining_fraction` (0.0..=1.0) or `used_percentage`,
/// plus optional `reset_in_seconds` (`> 0`) / `reset_time` (epoch or ISO-8601).
pub(crate) fn parse_antigravity_quota(payload: &serde_json::Value) -> Option<RateLimits> {
    let quota = payload.get("quota")?.as_object()?;
    let current = now();
    let plan_tier = payload
        .get("plan_tier")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("default"))
        .map(str::to_owned);

    let mut buckets: Vec<QuotaBucket> = Vec::new();
    let mut primary_five: Option<UsageWindow> = None;
    let mut primary_seven: Option<UsageWindow> = None;
    let mut primary_other: Vec<UsageWindow> = Vec::new();
    let mut fallback_five: Option<UsageWindow> = None;
    let mut fallback_seven: Option<UsageWindow> = None;
    let mut fallback_other: Vec<UsageWindow> = Vec::new();

    for (bucket_name, bucket) in quota {
        if bucket.get("disabled").and_then(serde_json::Value::as_bool) == Some(true) {
            continue;
        }
        let used_percent = if let Some(remaining) = bucket
            .get("remaining_fraction")
            .and_then(serde_json::Value::as_f64)
        {
            ((1.0 - remaining) * 100.0).clamp(0.0, 100.0) as f32
        } else if let Some(used) = bucket
            .get("used_percentage")
            .and_then(serde_json::Value::as_f64)
        {
            used.clamp(0.0, 100.0) as f32
        } else {
            continue;
        };
        // Prefer the exact `reset_time` timestamp over relative
        // `reset_in_seconds` so concurrent sessions agree on the exact cycle
        // boundary without ±1 s clock jitter. Antigravity sends
        // `reset_in_seconds: 0` when no countdown is active; turning 0 into
        // `Some(now)` would mark the bucket as already reset.
        let resets_at = bucket
            .get("reset_time")
            .and_then(parse_reset_timestamp)
            .or_else(|| {
                bucket
                    .get("reset_in_seconds")
                    .and_then(serde_json::Value::as_u64)
                    .filter(|secs| *secs > 0)
                    .map(|secs| current.saturating_add(secs))
            });
        let window = UsageWindow {
            used_percent,
            resets_at,
        };
        let key_lower = bucket_name.to_ascii_lowercase();
        let is_3p = key_lower.starts_with("3p-");
        let pool = Some(if is_3p { "Claude/GPT" } else { "Gemini" }.to_owned());
        let label = match key_lower.as_str() {
            "gemini-5h" | "3p-5h" | "five-hour" | "five_hour" => "5h".to_owned(),
            "gemini-weekly" | "3p-weekly" | "seven-day" | "seven_day" => "7d".to_owned(),
            _ => {
                if let Some(rest) = bucket_name.strip_prefix("gemini-") {
                    rest.to_owned()
                } else if let Some(rest) = bucket_name.strip_prefix("3p-") {
                    rest.to_owned()
                } else {
                    bucket_name.clone()
                }
            }
        };
        buckets.push(QuotaBucket {
            key: bucket_name.clone(),
            label,
            pool,
            window,
        });
        let is_five =
            key_lower.contains("5h") || key_lower.contains("five") || key_lower.contains("hour");
        let is_seven =
            key_lower.contains("7d") || key_lower.contains("week") || key_lower.contains("seven");
        if is_3p {
            if is_five {
                if fallback_five.is_none_or(|prev| window.used_percent > prev.used_percent) {
                    fallback_five = Some(window);
                }
            } else if is_seven {
                if fallback_seven.is_none_or(|prev| window.used_percent > prev.used_percent) {
                    fallback_seven = Some(window);
                }
            } else {
                fallback_other.push(window);
            }
        } else if is_five {
            if primary_five.is_none_or(|prev| window.used_percent > prev.used_percent) {
                primary_five = Some(window);
            }
        } else if is_seven {
            if primary_seven.is_none_or(|prev| window.used_percent > prev.used_percent) {
                primary_seven = Some(window);
            }
        } else {
            primary_other.push(window);
        }
    }
    if buckets.is_empty() {
        return None;
    }
    fn bucket_rank(b: &QuotaBucket) -> (u8, u8, &str) {
        let pool_rank = if b.pool.as_deref() == Some("Claude/GPT") {
            1u8
        } else {
            0u8
        };
        let slot_rank = match b.label.as_str() {
            "5h" => 0u8,
            "7d" => 1u8,
            _ => 2u8,
        };
        (pool_rank, slot_rank, b.key.as_str())
    }
    buckets.sort_by(|a, b| bucket_rank(a).cmp(&bucket_rank(b)));

    let has_primary =
        primary_five.is_some() || primary_seven.is_some() || !primary_other.is_empty();
    let (mut five_hour, mut seven_day, mut unnamed) = if has_primary {
        (primary_five, primary_seven, primary_other)
    } else {
        (fallback_five, fallback_seven, fallback_other)
    };
    if five_hour.is_none() && seven_day.is_none() {
        unnamed.sort_by(|a, b| b.used_percent.total_cmp(&a.used_percent));
        five_hour = unnamed.first().copied();
        seven_day = unnamed.get(1).copied();
    }
    if five_hour.is_none() && seven_day.is_none() {
        return None;
    }
    let mut limits = RateLimits {
        five_hour,
        seven_day,
        buckets,
        plan_tier,
    };
    sanitize_rate_limits(&mut limits);
    Some(limits)
}

fn is_canonical_bucket_key(key: &str) -> bool {
    key == "five_hour"
        || key == "seven_day"
        || key.starts_with("gemini-")
        || key.starts_with("3p-")
        || key.starts_with("five_hour_")
        || key.starts_with("seven_day_")
}

fn bucket_preference_cmp(a: &QuotaBucket, b: &QuotaBucket) -> std::cmp::Ordering {
    is_canonical_bucket_key(&a.key)
        .cmp(&is_canonical_bucket_key(&b.key))
        .then_with(|| {
            a.window
                .resets_at
                .is_some()
                .cmp(&b.window.resets_at.is_some())
        })
        .then_with(|| {
            a.window
                .resets_at
                .unwrap_or(0)
                .cmp(&b.window.resets_at.unwrap_or(0))
        })
        .then_with(|| a.window.used_percent.total_cmp(&b.window.used_percent))
        .then_with(|| a.key.cmp(&b.key))
}

/// Deduplicate colliding `(pool, label)` quota buckets (e.g. legacy `"5h"` vs
/// canonical `"gemini-5h"`), sort Antigravity pools deterministically, and
/// reconcile top-level `five_hour`/`seven_day` with canonical primary buckets.
pub(crate) fn sanitize_rate_limits(limits: &mut RateLimits) {
    let mut deduped: Vec<QuotaBucket> = Vec::with_capacity(limits.buckets.len());
    for bucket in limits.buckets.drain(..) {
        if let Some(existing) = deduped
            .iter_mut()
            .find(|b| b.pool == bucket.pool && b.label == bucket.label)
        {
            if bucket_preference_cmp(&bucket, existing) == std::cmp::Ordering::Greater {
                *existing = bucket;
            }
        } else {
            deduped.push(bucket);
        }
    }
    if deduped
        .iter()
        .any(|b| matches!(b.pool.as_deref(), Some("Gemini") | Some("Claude/GPT")))
    {
        fn rank(bucket: &QuotaBucket) -> (u8, u8, &str) {
            let pool_rank = if bucket.pool.as_deref() == Some("Claude/GPT") {
                1u8
            } else {
                0u8
            };
            let slot_rank = match bucket.label.as_str() {
                "5h" => 0u8,
                "7d" => 1u8,
                _ => 2u8,
            };
            (pool_rank, slot_rank, bucket.key.as_str())
        }
        deduped.sort_by(|a, b| rank(a).cmp(&rank(b)));
    }
    limits.buckets = deduped;

    if let Some(bucket) = limits
        .buckets
        .iter()
        .find(|b| b.key == "gemini-5h")
        .or_else(|| limits.buckets.iter().find(|b| b.key == "five_hour"))
    {
        limits.five_hour = Some(bucket.window);
    }
    if let Some(bucket) = limits
        .buckets
        .iter()
        .find(|b| b.key == "gemini-weekly")
        .or_else(|| limits.buckets.iter().find(|b| b.key == "seven_day"))
    {
        limits.seven_day = Some(bucket.window);
    }
}

fn parse_usage_window(window: Option<&serde_json::Value>) -> Option<UsageWindow> {
    let window = window?;
    let used = window
        .get("used_percentage")
        .or_else(|| window.get("utilization"))
        .and_then(serde_json::Value::as_f64)?;
    // Accept epoch seconds (number or numeric string) and ISO-8601 strings.
    let resets_at = window.get("resets_at").and_then(parse_reset_timestamp);
    Some(UsageWindow {
        used_percent: used.clamp(0.0, 100.0) as f32,
        resets_at,
    })
}

/// The script Claude Code runs as its status line.
///
/// It writes nothing to stdout, so the line inside the terminal looks exactly
/// as it did before — this is a way of reading what the CLI already knows, not
/// a place to put a second status line.
///
/// The throttle is the interesting part. A status line runs several times a
/// second while a response streams, and posting each tick would be thousands of
/// posts for a number that moves once a turn. The script throttles on a stamp
/// file and takes its clock from the payload's own `total_duration_ms` rather
/// than spawning `date`, using POSIX parameter expansion alone, so the throttle
/// costs no process at all.
pub(crate) fn statusline_script() -> String {
    statusline_script_for(StatusLineMode::TelemetrySilent, None)
}

/// Pure POSIX shell helpers for extracting basic string/number fields from a
/// JSON payload without requiring `jq`.
fn posix_statusline_display_block(is_antigravity: bool) -> String {
    let quota_block = if is_antigravity {
        r#"quota_pct=''
case "$payload" in
  *'"remaining_fraction":'*)
    qval=${payload#*\"remaining_fraction\":}
    qval=${qval# }
    qint=${qval%%[!0-9.]*}
    case "$qint" in
      0.*)
        frac=${qint#0.}
        frac="${frac}00"
        d2=$(printf '%.2s' "$frac")
        d2=${d2#0}
        case "$d2" in ''|*[!0-9]*) ;; *) quota_pct=$((100 - d2)) ;; esac
        ;;
      1|1.*) quota_pct=0 ;;
      0) quota_pct=100 ;;
    esac
    ;;
esac
[ -n "$quota_pct" ] && out="${out:+$out · }q ${quota_pct}%"
"#
    } else {
        r#"rl_5h=''
case "$payload" in
  *'"five_hour"'*)
    rl_sec=${payload#*\"five_hour\"}
    case "$rl_sec" in
      *'"used_percentage":'*)
        rl_v=${rl_sec#*\"used_percentage\":}
        rl_v=${rl_v# }
        rl_5h=${rl_v%%[!0-9]*}
        ;;
    esac
    ;;
esac
[ -n "$rl_5h" ] && out="${out:+$out · }5h ${rl_5h}%"
"#
    };
    let dir_block = if is_antigravity {
        r#"dir=''
case "$payload" in
  *'"cwd":"'*)
    dval=${payload#*\"cwd\":\"}
    dval=${dval%%\"*}
    dir=${dval##*/}
    ;;
esac
[ -n "$dir" ] && out="${out:+$out · }$dir"
"#
    } else {
        r#"dir=''
case "$payload" in
  *'"worktree"'*)
    wsec=${payload#*\"worktree\"}
    case "$wsec" in
      *'"branch":"'*)
        bval=${wsec#*\"branch\":\"}
        dir=${bval%%\"*}
        ;;
      *'"name":"'*)
        bval=${wsec#*\"name\":\"}
        dir=${bval%%\"*}
        ;;
    esac
    ;;
esac
if [ -z "$dir" ]; then
  case "$payload" in
    *'"git_worktree":"'*)
      bval=${payload#*\"git_worktree\":\"}
      dir=${bval%%\"*}
      ;;
    *'"current_dir":"'*)
      dval=${payload#*\"current_dir\":\"}
      dval=${dval%%\"*}
      dir=${dval##*/}
      ;;
  esac
fi
[ -n "$dir" ] && out="${out:+$out · }$dir"
"#
    };
    format!(
        r#"out=''
model=''
case "$payload" in
  *'"display_name":"'*)
    mval=${{payload#*\"display_name\":\"}}
    model=${{mval%%\"*}}
    ;;
esac
[ -n "$model" ] && out="$model"
{dir_block}ctx=''
case "$payload" in
  *'"context_window"'*)
    csec=${{payload#*\"context_window\"}}
    case "$csec" in
      *'"used_percentage":'*)
        cv=${{csec#*\"used_percentage\":}}
        cv=${{cv# }}
        ctx=${{cv%%[!0-9]*}}
        ;;
    esac
    ;;
esac
[ -n "$ctx" ] && out="${{out:+$out · }}ctx ${{ctx}}%"
{quota_block}[ -n "$out" ] && printf '%s\n' "$out"
"#
    )
}

pub(crate) fn statusline_script_for(mode: StatusLineMode, wrapped_command: Option<&str>) -> String {
    let handoff = hook_handoff(STATUSLINE_SCRIPT_FILE_NAME);
    // The slash and the star are kept apart, as in `hook_handoff`.
    let folder = ["${0%/", "*}"].concat();
    let output_block = match (mode, wrapped_command) {
        (StatusLineMode::OperonDisplay, _) => posix_statusline_display_block(false),
        (StatusLineMode::WrapExisting, Some(cmd)) if !cmd.is_empty() => {
            let quoted = shell_quote(cmd);
            format!("printf '%s' \"$payload\" | {HOOK_SHELL} -c {quoted}\n")
        }
        _ => String::new(),
    };
    let curl_max = if matches!(mode, StatusLineMode::WrapExisting) {
        "--connect-timeout 0.2 --max-time 0.5"
    } else {
        "--connect-timeout 0.5 --max-time 1.5"
    };
    format!(
        r#"#!{HOOK_SHELL}
# Operon usage reader — generated file, rewritten on every launch.
# Reads the rate limits and worktree context Claude Code already reports and
# forwards them to the Operon that started this pane. Never fails, never blocks.
unset {HOOK_SOCKET_ENV}
{handoff}payload=$({{ command -p cat 2>/dev/null || cat; }})
if [ -z "$payload" ]; then exit 0; fi
should_post=0
case "$payload" in
  *'"rate_limits"'*|*'"worktree"'*|*'"git_worktree"'*) should_post=1 ;;
esac
case "${HOOK_SESSION_ENV}" in ''|*[!A-Za-z0-9_-]*) should_post=0 ;; esac
if [ "$should_post" -eq 1 ]; then
  if [ -n "${HOOK_ENDPOINT_ENV}" ] && [ -r "${HOOK_ENDPOINT_ENV}" ]; then
    . "${HOOK_ENDPOINT_ENV}" 2>/dev/null || :
  fi
  if [ -n "${HOOK_SOCKET_ENV}" ] && [ -n "${HOOK_SESSION_ENV}" ] && [ -S "${HOOK_SOCKET_ENV}" ]; then
    st_dir="{folder}"
    # Detect worktree changes immediately so tab renaming stays instant.
    wt_sig=''
    case "$payload" in
      *'"worktree"'*)
        wt_sec=${{payload#*\"worktree\"}}
        wt_sig=${{wt_sec%%\\}}*}}
        ;;
      *'"git_worktree":"'*)
        wt_sec=${{payload#*\"git_worktree\":\"}}
        wt_sig=${{wt_sec%%\"*}}
        ;;
    esac
    wt_stamp="${{st_dir}}/.st-${HOOK_SESSION_ENV}.wt"
    wt_changed=0
    if [ -n "$wt_sig" ]; then
      old_wt=''
      [ -r "$wt_stamp" ] && read -r old_wt < "$wt_stamp" 2>/dev/null
      if [ "$wt_sig" != "$old_wt" ]; then
        wt_changed=1
        printf '%s\n' "$wt_sig" > "$wt_stamp" 2>/dev/null || :
      fi
    fi
    # Bypass the throttle whenever rate_limits changes so plan updates arrive promptly.
    rl_sig=''
    case "$payload" in
      *'"rate_limits"'*)
        rl_sec=${{payload#*\"rate_limits\":}}
        rl_sig=${{rl_sec%%\}}\}}*}}
        ;;
    esac
    rl_stamp="${{st_dir}}/.st-${HOOK_SESSION_ENV}.rl"
    rl_changed=0
    if [ -n "$rl_sig" ]; then
      old_rl=''
      [ -r "$rl_stamp" ] && read -r old_rl < "$rl_stamp" 2>/dev/null
      if [ "$rl_sig" != "$old_rl" ]; then
        rl_changed=1
        printf '%s\n' "$rl_sig" > "$rl_stamp" 2>/dev/null || :
      fi
    fi
    # The clock comes out of the payload, so the throttle spawns nothing.
    now=${{payload#*\"total_duration_ms\":}}
    if [ "$now" = "$payload" ]; then
      now=0
    else
      now=${{now%%[!0-9]*}}
      [ -n "$now" ] || now=0
    fi
    stamp="${{st_dir}}/.st-${HOOK_SESSION_ENV}"
    last=0
    if [ -r "$stamp" ]; then
      read -r last < "$stamp" 2>/dev/null
      case "$last" in ''|*[!0-9]*) last=0 ;; esac
    fi
    do_post=1
    if [ "$wt_changed" -eq 0 ] && [ "$rl_changed" -eq 0 ] && [ "$now" -gt 0 ] && [ "$last" -gt 0 ] && [ "$now" -ge "$last" ] && [ $((now - last)) -lt {STATUSLINE_MIN_POST_INTERVAL_MS} ]; then
      do_post=0
    fi
    if [ "$do_post" -eq 1 ]; then
      printf '%s\n' "$now" > "$stamp" 2>/dev/null || :
      printf '{{"source":"claude","session":"%s","token":"%s","event":"{STATUSLINE_EVENT}","payload":%s}}' \
        "${HOOK_SESSION_ENV}" "${HOOK_LAUNCH_ENV}" "$payload" \
        | curl -sS -X POST --unix-socket "${HOOK_SOCKET_ENV}" http://localhost/hook \
            {curl_max} \
            -H 'Content-Type: application/json' \
            --data-binary @- >/dev/null 2>&1 || :
    fi
  fi
fi
{output_block}exit 0
"#,
    )
}

pub(crate) fn antigravity_statusline_script_for(
    mode: StatusLineMode,
    wrapped_command: Option<&str>,
) -> String {
    let handoff = hook_handoff(ANTIGRAVITY_STATUSLINE_SCRIPT_FILE_NAME);
    // The slash and the star are kept apart, as in `hook_handoff`.
    let folder = ["${0%/", "*}"].concat();
    let output_block = match (mode, wrapped_command) {
        (StatusLineMode::OperonDisplay, _) => posix_statusline_display_block(true),
        (StatusLineMode::WrapExisting, Some(cmd)) if !cmd.is_empty() => {
            let quoted = shell_quote(cmd);
            format!("printf '%s' \"$payload\" | {HOOK_SHELL} -c {quoted}\n")
        }
        _ => String::new(),
    };
    let curl_max = if matches!(mode, StatusLineMode::WrapExisting) {
        "--connect-timeout 0.2 --max-time 0.5"
    } else {
        "--connect-timeout 0.5 --max-time 1.5"
    };
    format!(
        r#"#!{HOOK_SHELL}
# Operon Antigravity statusLine reader — generated file, rewritten on launch.
# Reads quota, context, and cwd reported by Antigravity CLI and forwards them
# to the Operon that started this pane. Never fails, never blocks.
unset {HOOK_SOCKET_ENV}
{handoff}payload=$({{ command -p cat 2>/dev/null || cat; }})
if [ -z "$payload" ]; then exit 0; fi
should_post=0
case "$payload" in
  *'"quota"'*|*'"cwd"'*|*'"context_window"'*) should_post=1 ;;
esac
case "${HOOK_SESSION_ENV}" in ''|*[!A-Za-z0-9_-]*) should_post=0 ;; esac
if [ "$should_post" -eq 1 ]; then
  if [ -n "${HOOK_ENDPOINT_ENV}" ] && [ -r "${HOOK_ENDPOINT_ENV}" ]; then
    . "${HOOK_ENDPOINT_ENV}" 2>/dev/null || :
  fi
  if [ -n "${HOOK_SOCKET_ENV}" ] && [ -n "${HOOK_SESSION_ENV}" ] && [ -S "${HOOK_SOCKET_ENV}" ]; then
    st_dir="{folder}"
    cwd_sig=''
    case "$payload" in
      *'"cwd":"'*)
        c_sec=${{payload#*\"cwd\":\"}}
        cwd_sig=${{c_sec%%\"*}}
        ;;
    esac
    cwd_stamp="${{st_dir}}/.st-agy-${HOOK_SESSION_ENV}.cwd"
    cwd_changed=0
    if [ -n "$cwd_sig" ]; then
      old_cwd=''
      [ -r "$cwd_stamp" ] && read -r old_cwd < "$cwd_stamp" 2>/dev/null
      if [ "$cwd_sig" != "$old_cwd" ]; then
        cwd_changed=1
        printf '%s\n' "$cwd_sig" > "$cwd_stamp" 2>/dev/null || :
      fi
    fi
    # Bypass the throttle whenever quota changes so plan updates arrive promptly.
    # Strip ticking `reset_in_seconds` values so an idle session's countdown
    # does not look like a fresh quota change on every status-line render.
    q_sig=''
    case "$payload" in
      *'"quota"'*)
        q_sec=${{payload#*\"quota\":}}
        q_tmp=${{q_sec%%\}}\}}*}}
        while :; do
          case "$q_tmp" in
            *'"reset_in_seconds":'*)
              q_sig="${{q_sig}}${{q_tmp%%\"reset_in_seconds\":*}}"
              q_rest=${{q_tmp#*\"reset_in_seconds\":}}
              q_rest=${{q_rest# }}
              q_num=${{q_rest%%[!0-9]*}}
              q_tmp=${{q_rest#"$q_num"}}
              ;;
            *)
              q_sig="${{q_sig}}${{q_tmp}}"
              break
              ;;
          esac
        done
        ;;
    esac
    q_stamp="${{st_dir}}/.st-agy-${HOOK_SESSION_ENV}.q"
    q_changed=0
    if [ -n "$q_sig" ]; then
      old_q=''
      [ -r "$q_stamp" ] && read -r old_q < "$q_stamp" 2>/dev/null
      if [ "$q_sig" != "$old_q" ]; then
        q_changed=1
        printf '%s\n' "$q_sig" > "$q_stamp" 2>/dev/null || :
      fi
    fi
    stamp="${{st_dir}}/.st-agy-${HOOK_SESSION_ENV}"
    now=$(command -p date +%s 2>/dev/null || date +%s 2>/dev/null || printf '0')
    case "$now" in ''|*[!0-9]*) now=0 ;; esac
    last=0
    if [ -r "$stamp" ]; then
      read -r last < "$stamp" 2>/dev/null
      case "$last" in ''|*[!0-9]*) last=0 ;; esac
    fi
    do_post=1
    if [ "$cwd_changed" -eq 0 ] && [ "$q_changed" -eq 0 ] && [ "$now" -gt 0 ] && [ "$last" -gt 0 ] && [ $((now - last)) -lt 15 ]; then
      do_post=0
    fi
    if [ "$do_post" -eq 1 ]; then
      printf '%s\n' "$now" > "$stamp" 2>/dev/null || :
      printf '{{"source":"gemini","session":"%s","token":"%s","event":"{STATUSLINE_EVENT}","payload":%s}}' \
        "${HOOK_SESSION_ENV}" "${HOOK_LAUNCH_ENV}" "$payload" \
        | curl -sS -X POST --unix-socket "${HOOK_SOCKET_ENV}" http://localhost/hook \
            {curl_max} \
            -H 'Content-Type: application/json' \
            --data-binary @- >/dev/null 2>&1 || :
    fi
  fi
fi
{output_block}exit 0
"#,
    )
}

pub(crate) fn statusline_script_path(data_file: &Path) -> PathBuf {
    hook_directory(data_file).join(STATUSLINE_SCRIPT_FILE_NAME)
}

pub(crate) fn antigravity_statusline_script_path(data_file: &Path) -> PathBuf {
    hook_directory(data_file).join(ANTIGRAVITY_STATUSLINE_SCRIPT_FILE_NAME)
}

/// Whether Operon may put its reader in the `statusLine` slot.
///
/// Three answers, and the third is the one worth having: a slot holding
/// somebody else's command is never taken, and an **empty** slot that Operon
/// has filled before means the person emptied it deliberately. Without that
/// second fact, every launch would put back what they had just removed. A line
/// of the person's own that has the reader in it is somebody else's too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatusLineSlot {
    Free,
    Ours,
    Theirs,
}

pub(crate) fn statusline_slot(
    settings: &serde_json::Map<String, serde_json::Value>,
    script: &Path,
    installed_before: bool,
) -> StatusLineSlot {
    let Some(entry) = settings.get("statusLine") else {
        return if installed_before {
            StatusLineSlot::Theirs
        } else {
            StatusLineSlot::Free
        };
    };
    let command = entry.get("command").and_then(serde_json::Value::as_str);
    match command {
        Some(command) if command == statusline_command(script) => StatusLineSlot::Ours,
        // What an older build wrote.
        Some(command) if command == script.display().to_string() => StatusLineSlot::Ours,
        Some(_) => StatusLineSlot::Theirs,
        None => {
            if installed_before {
                StatusLineSlot::Theirs
            } else {
                StatusLineSlot::Free
            }
        }
    }
}

/// Put the reader in the slot, or take it out again. Returns whether the
/// settings changed, so a file that would be rewritten identically is left
/// alone.
#[cfg(test)]
pub(crate) fn apply_statusline(
    settings: &mut serde_json::Map<String, serde_json::Value>,
    script: &Path,
    installed_before: bool,
    enable: bool,
) -> bool {
    let slot = statusline_slot(settings, script, installed_before);
    match (slot, enable) {
        (StatusLineSlot::Theirs, _) => false,
        (StatusLineSlot::Ours, false) => settings.remove("statusLine").is_some(),
        (StatusLineSlot::Ours, true) => false,
        (StatusLineSlot::Free, false) => false,
        (StatusLineSlot::Free, true) => {
            settings.insert(
                "statusLine".to_owned(),
                serde_json::json!({
                    "type": "command",
                    "command": statusline_command(script),
                }),
            );
            true
        }
    }
}
