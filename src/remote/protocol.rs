use crate::agents::AgentModelOption;
use crate::models::TerminalInput;
use crate::prelude::*;
use crate::remote::agent_view::{AgentDigestDto, PendingPromptDto};
use crate::remote::config::*;
use crate::tmux::control::{AgentEntry, AgentProject, AgentSnapshot};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const REMOTE_MAX_FRAME_BYTES: usize = 65_536;
/// The most a snapshot may hold before encryption: Base64 grows it by a third,
/// and what no longer fits `REMOTE_MAX_FRAME_BYTES` is not sent at all.
pub(crate) const REMOTE_MAX_SNAPSHOT_BYTES: usize = 48_000;
pub(crate) const REMOTE_MAX_PROMPT_BYTES: usize = 16_384;
pub(crate) const REMOTE_MAX_RAW_BYTES: usize = 4_096;
pub(crate) const REMOTE_MAX_TAIL_LINES: usize = 400;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum RelayFrame {
    RelayPolicy {
        pairing_gate_hash: Option<String>,
        pairing_open_until: u64,
        allowed_client_hashes: Vec<String>,
    },
    PeerConnected {
        peer_id: String,
    },
    PeerFrame {
        peer_id: String,
        frame: serde_json::Value,
    },
    PeerDisconnected {
        peer_id: String,
    },
    DisconnectPeer {
        peer_id: String,
    },
    PushWakeup {
        waiting_count: usize,
    },
    RelayError {
        code: String,
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ApprovalAction {
    Approve,
    Deny,
    Enter,
    Escape,
    CtrlC,
    Up,
    Down,
    Tab,
    BackTab,
    Space,
    // `snake_case` puts no underscore before a digit: without these names the
    // host read only `digit1`, and dropped every choice a client sent
    // (change 396).
    #[serde(rename = "digit_1")]
    Digit1,
    #[serde(rename = "digit_2")]
    Digit2,
    #[serde(rename = "digit_3")]
    Digit3,
    #[serde(rename = "digit_4")]
    Digit4,
}

impl ApprovalAction {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Deny => "deny",
            Self::Enter => "enter",
            Self::Escape => "escape",
            Self::CtrlC => "ctrl_c",
            Self::Up => "up",
            Self::Down => "down",
            Self::Tab => "tab",
            Self::BackTab => "back_tab",
            Self::Space => "space",
            Self::Digit1 => "digit_1",
            Self::Digit2 => "digit_2",
            Self::Digit3 => "digit_3",
            Self::Digit4 => "digit_4",
        }
    }

    pub(crate) fn to_terminal_inputs(self) -> Vec<TerminalInput> {
        match self {
            Self::Approve => vec![
                TerminalInput::Text("y".to_owned()),
                TerminalInput::Key("Enter".to_owned()),
            ],
            Self::Deny => vec![
                TerminalInput::Text("n".to_owned()),
                TerminalInput::Key("Enter".to_owned()),
            ],
            Self::Enter => vec![TerminalInput::Key("Enter".to_owned())],
            Self::Escape => vec![TerminalInput::Key("Escape".to_owned())],
            Self::CtrlC => vec![TerminalInput::Key("C-c".to_owned())],
            Self::Up => vec![TerminalInput::Key("Up".to_owned())],
            Self::Down => vec![TerminalInput::Key("Down".to_owned())],
            Self::Tab => vec![TerminalInput::Key("Tab".to_owned())],
            Self::BackTab => vec![TerminalInput::Key("BTab".to_owned())],
            Self::Space => vec![TerminalInput::Key("Space".to_owned())],
            Self::Digit1 => vec![TerminalInput::Text("1".to_owned())],
            Self::Digit2 => vec![TerminalInput::Text("2".to_owned())],
            Self::Digit3 => vec![TerminalInput::Text("3".to_owned())],
            Self::Digit4 => vec![TerminalInput::Text("4".to_owned())],
        }
    }
}

fn default_tail_lines() -> usize {
    120
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum RemoteCommand {
    GetSnapshot {
        request_id: String,
    },
    GetSessionDetail {
        request_id: String,
        session_id: Uuid,
        #[serde(default = "default_tail_lines")]
        tail_lines: usize,
    },
    SubscribeTerminal {
        request_id: String,
        session_id: Uuid,
    },
    UnsubscribeTerminal {
        request_id: String,
        session_id: Uuid,
    },
    /// Fetches an older chunk of normal-screen scrollback above `before_line`
    /// lines from the bottom of the trimmed capture.
    GetTerminalHistory {
        request_id: String,
        session_id: Uuid,
        before_line: usize,
    },
    SendPrompt {
        request_id: String,
        session_id: Uuid,
        text: String,
    },
    SendApproval {
        request_id: String,
        session_id: Uuid,
        action: ApprovalAction,
    },
    SendRawInput {
        request_id: String,
        session_id: Uuid,
        data: String,
        #[serde(default)]
        paste: bool,
    },
    ResizeTerminal {
        request_id: String,
        session_id: Uuid,
        cols: u16,
        rows: u16,
    },
    /// Scrolls an alternate-screen terminal pane by `lines` wheel notches:
    /// positive scrolls up toward older output, negative scrolls down.
    ScrollTerminal {
        request_id: String,
        session_id: Uuid,
        lines: i16,
    },
    /// Starts `agent` (a `WORKSPACE_LAUNCH_CHOICES` value) in the project's
    /// own folder (change 358), optionally overriding its `--model`.
    CreateSession {
        request_id: String,
        project_id: Uuid,
        agent: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    },
    /// A new, empty project group named `name` (change 358).
    CreateGroup {
        request_id: String,
        name: String,
    },
    /// Registers the Mac folder `path` as a project, inside `group_id` when
    /// one is named (change 358).
    AddProject {
        request_id: String,
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        group_id: Option<Uuid>,
    },
    /// Archives (closes the Mac workspace tab) or unarchives (reopens it) for
    /// a live session without stopping its tmux process.
    SetSessionArchived {
        request_id: String,
        session_id: Uuid,
        archived: bool,
    },
    /// Stops a running session's tmux process.
    StopSession {
        request_id: String,
        session_id: Uuid,
    },
    /// Restarts (relaunches) a session on the Mac host.
    RestartSession {
        request_id: String,
        session_id: Uuid,
    },
    /// Names a session, as the rename on its Mac tab does (change 434).
    RenameSession {
        request_id: String,
        session_id: Uuid,
        name: String,
    },
    /// Requests the structured waiting/approval inbox across all open projects.
    GetWaitingInbox {
        request_id: String,
    },
    /// Triggers a local refresh of plan usage and token meters on the Mac host.
    RefreshUsage {
        request_id: String,
    },
    /// Triggers a local refresh of discovered CLI agent models on the Mac host.
    RefreshModels {
        request_id: String,
    },
    /// Reads a chunk of a file within a session's workspace folder.
    ReadRemoteFile {
        request_id: String,
        session_id: Uuid,
        path: String,
        #[serde(default)]
        offset: u64,
        #[serde(default)]
        max_bytes: Option<u32>,
    },
    /// Lists non-sensitive files within a session's workspace folder.
    ListSessionFiles {
        request_id: String,
        session_id: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
    },
    Ping {
        ts: u64,
    },
}

/// What a remote client asks the window itself to change (change 358). The
/// bridge thread cannot touch the store, so it hands these to the window and
/// answers the client with the window's reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RemoteWorkspaceAction {
    CreateSession {
        project_id: Uuid,
        agent: String,
        model: Option<String>,
    },
    CreateGroup {
        name: String,
    },
    AddProject {
        path: String,
        group_id: Option<Uuid>,
    },
    SetSessionArchived {
        session_id: Uuid,
        archived: bool,
    },
    StopSession {
        session_id: Uuid,
    },
    RestartSession {
        session_id: Uuid,
    },
    RenameSession {
        session_id: Uuid,
        name: String,
    },
    RefreshUsage,
    RefreshModels,
}

impl RemoteWorkspaceAction {
    pub(crate) fn from_command(command: &RemoteCommand) -> Option<Self> {
        match command {
            RemoteCommand::CreateSession {
                project_id,
                agent,
                model,
                ..
            } => Some(Self::CreateSession {
                project_id: *project_id,
                agent: agent.clone(),
                model: model.clone(),
            }),
            RemoteCommand::CreateGroup { name, .. } => {
                Some(Self::CreateGroup { name: name.clone() })
            }
            RemoteCommand::AddProject { path, group_id, .. } => Some(Self::AddProject {
                path: path.clone(),
                group_id: *group_id,
            }),
            RemoteCommand::SetSessionArchived {
                session_id,
                archived,
                ..
            } => Some(Self::SetSessionArchived {
                session_id: *session_id,
                archived: *archived,
            }),
            RemoteCommand::StopSession { session_id, .. } => Some(Self::StopSession {
                session_id: *session_id,
            }),
            RemoteCommand::RestartSession { session_id, .. } => Some(Self::RestartSession {
                session_id: *session_id,
            }),
            RemoteCommand::RenameSession {
                session_id, name, ..
            } => Some(Self::RenameSession {
                session_id: *session_id,
                name: name.clone(),
            }),
            RemoteCommand::RefreshUsage { .. } => Some(Self::RefreshUsage),
            RemoteCommand::RefreshModels { .. } => Some(Self::RefreshModels),
            _ => None,
        }
    }
}

/// The column's arrangement as the window draws it (change 358): its groups
/// in order with their members, every project in column order, which agent
/// CLIs can be started now, and which live sessions have their tab archived
/// (closed) on the Mac host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RemoteLayout {
    pub(crate) groups: Vec<RemoteGroupEntry>,
    pub(crate) project_order: Vec<Uuid>,
    pub(crate) appearances: BTreeMap<Uuid, RemoteAppearance>,
    pub(crate) session_order: BTreeMap<Uuid, usize>,
    pub(crate) pinned: BTreeSet<Uuid>,
    pub(crate) unread: BTreeSet<Uuid>,
    pub(crate) launch_choices: Vec<String>,
    pub(crate) launch_models: BTreeMap<String, Vec<AgentModelOption>>,
    pub(crate) archived_sessions: Vec<Uuid>,
    pub(crate) account_usage: Vec<RemoteAccountUsageEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RemoteGroupEntry {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) projects: Vec<Uuid>,
    /// Position among groups and standalone projects, excluding Unsorted.
    /// Even an empty group has a place in the column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) position: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) appearance: Option<RemoteAppearance>,
}

/// Only display data crosses the wire. In particular, a custom icon is never
/// the sidecar's filename or the original uploaded image.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RemoteAppearance {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) art: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) glyph: Option<char>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) rgb: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) thumbnail: Option<String>,
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

fn is_zero_usize(v: &usize) -> bool {
    *v == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RemoteUsageWindow {
    /// Percentage spent in tenths (0..=1000), keeping `RemoteLayout: Eq`.
    pub(crate) used_tenths: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) resets_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RemoteQuotaBucket {
    pub(crate) key: String,
    pub(crate) label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pool: Option<String>,
    pub(crate) window: RemoteUsageWindow,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RemoteTokenWindow {
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub(crate) calls: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub(crate) input_tokens: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub(crate) cached_tokens: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub(crate) output_tokens: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub(crate) cost_milli_usd: u64,
}

impl RemoteTokenWindow {
    pub(crate) fn is_empty(&self) -> bool {
        self.calls == 0 && self.input_tokens == 0 && self.output_tokens == 0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RemoteProviderTokens {
    #[serde(default)]
    pub(crate) last_5h: RemoteTokenWindow,
    #[serde(default)]
    pub(crate) last_24h: RemoteTokenWindow,
    #[serde(default)]
    pub(crate) last_7d: RemoteTokenWindow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum RemoteCodexCredits {
    Unlimited,
    Balance { milli_usd: i64 },
    Available,
}

/// Wire snapshot of one account's AI plan, quota windows, and local token
/// totals. Never carries local folder paths, config paths, or API env names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RemoteAccountUsageEntry {
    pub(crate) id: String,
    pub(crate) agent: String,
    pub(crate) name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) badge: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) accent_rgb: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) is_api: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) plan: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) source: Option<String>,
    /// Epoch seconds when the limits reading was recorded (never relative age).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) recorded_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) five_hour: Option<RemoteUsageWindow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) seven_day: Option<RemoteUsageWindow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) buckets: Vec<RemoteQuotaBucket>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) limit_reached: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) extra_usage: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) credits: Option<RemoteCodexCredits>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) api_cost_milli_usd: Option<u64>,
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    pub(crate) active_sessions: usize,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub(crate) active_tokens: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub(crate) active_cost_milli_usd: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) provider_tokens: Option<RemoteProviderTokens>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) reports_usage: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) has_alternative: bool,
    /// Optional non-sensitive reason telemetry is missing (`statusline_user_owned` or `hooks_disabled`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) telemetry_hint: Option<String>,
}

impl RemoteCommand {
    pub(crate) fn action_name(&self) -> &'static str {
        match self {
            Self::GetSnapshot { .. } => "get_snapshot",
            Self::GetSessionDetail { .. } => "get_session_detail",
            Self::SubscribeTerminal { .. } => "subscribe_terminal",
            Self::UnsubscribeTerminal { .. } => "unsubscribe_terminal",
            Self::GetTerminalHistory { .. } => "get_terminal_history",
            Self::SendPrompt { .. } => "send_prompt",
            Self::SendApproval { .. } => "send_approval",
            Self::SendRawInput { .. } => "send_raw_input",
            Self::ResizeTerminal { .. } => "resize_terminal",
            Self::ScrollTerminal { .. } => "scroll_terminal",
            Self::CreateSession { .. } => "create_session",
            Self::CreateGroup { .. } => "create_group",
            Self::AddProject { .. } => "add_project",
            Self::SetSessionArchived { .. } => "set_session_archived",
            Self::StopSession { .. } => "stop_session",
            Self::RestartSession { .. } => "restart_session",
            Self::RenameSession { .. } => "rename_session",
            Self::GetWaitingInbox { .. } => "get_waiting_inbox",
            Self::RefreshUsage { .. } => "refresh_usage",
            Self::RefreshModels { .. } => "refresh_models",
            Self::ReadRemoteFile { .. } => "read_remote_file",
            Self::ListSessionFiles { .. } => "list_session_files",
            Self::Ping { .. } => "ping",
        }
    }

    pub(crate) fn request_id(&self) -> Option<&str> {
        match self {
            Self::GetSnapshot { request_id }
            | Self::GetSessionDetail { request_id, .. }
            | Self::SubscribeTerminal { request_id, .. }
            | Self::UnsubscribeTerminal { request_id, .. }
            | Self::GetTerminalHistory { request_id, .. }
            | Self::SendPrompt { request_id, .. }
            | Self::SendApproval { request_id, .. }
            | Self::SendRawInput { request_id, .. }
            | Self::ResizeTerminal { request_id, .. }
            | Self::ScrollTerminal { request_id, .. }
            | Self::CreateSession { request_id, .. }
            | Self::CreateGroup { request_id, .. }
            | Self::AddProject { request_id, .. }
            | Self::SetSessionArchived { request_id, .. }
            | Self::StopSession { request_id, .. }
            | Self::RestartSession { request_id, .. }
            | Self::RenameSession { request_id, .. }
            | Self::GetWaitingInbox { request_id }
            | Self::RefreshUsage { request_id }
            | Self::RefreshModels { request_id }
            | Self::ReadRemoteFile { request_id, .. }
            | Self::ListSessionFiles { request_id, .. } => Some(request_id),
            Self::Ping { .. } => None,
        }
    }

    pub(crate) fn target_session_id(&self) -> Option<Uuid> {
        match self {
            Self::GetSessionDetail { session_id, .. }
            | Self::SubscribeTerminal { session_id, .. }
            | Self::UnsubscribeTerminal { session_id, .. }
            | Self::GetTerminalHistory { session_id, .. }
            | Self::SendPrompt { session_id, .. }
            | Self::SendApproval { session_id, .. }
            | Self::SendRawInput { session_id, .. }
            | Self::ResizeTerminal { session_id, .. }
            | Self::ScrollTerminal { session_id, .. }
            | Self::SetSessionArchived { session_id, .. }
            | Self::StopSession { session_id, .. }
            | Self::RestartSession { session_id, .. }
            | Self::RenameSession { session_id, .. }
            | Self::ReadRemoteFile { session_id, .. }
            | Self::ListSessionFiles { session_id, .. } => Some(*session_id),
            Self::GetSnapshot { .. }
            | Self::CreateSession { .. }
            | Self::CreateGroup { .. }
            | Self::AddProject { .. }
            | Self::GetWaitingInbox { .. }
            | Self::RefreshUsage { .. }
            | Self::RefreshModels { .. }
            | Self::Ping { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RemoteSessionEntry {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) name: String,
    pub(crate) agent: String,
    pub(crate) branch: Option<String>,
    pub(crate) state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) working_since: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) context_percent: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) archived: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) pinned: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) unread: bool,
}

impl From<&AgentEntry> for RemoteSessionEntry {
    fn from(entry: &AgentEntry) -> Self {
        Self {
            id: entry.id,
            project_id: entry.project_id,
            name: entry.name.clone(),
            agent: entry.agent.clone(),
            branch: entry.branch.clone(),
            state: entry.state.clone(),
            working_since: entry.working_since,
            context_percent: entry.context_percent,
            archived: false,
            pinned: false,
            unread: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RemoteProjectEntry {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    /// The 「未分類」 project of change 330 (change 358).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) unsorted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) appearance: Option<RemoteAppearance>,
}

impl From<&AgentProject> for RemoteProjectEntry {
    fn from(project: &AgentProject) -> Self {
        Self {
            id: project.id,
            name: project.name.clone(),
            unsorted: project.id == crate::UNSORTED_PROJECT_ID,
            appearance: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct ConversationPreviewDto {
    pub(crate) user: Option<String>,
    pub(crate) assistant: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WaitingInboxItemDto {
    pub(crate) session_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) project_name: String,
    pub(crate) session_name: String,
    pub(crate) agent: String,
    pub(crate) state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pending_prompt: Option<PendingPromptDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RemoteFileEntry {
    pub(crate) path: String,
    pub(crate) file_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum RemoteEvent {
    Welcome {
        host_id: Uuid,
        host_name: String,
        permission_mode: RemotePermissionMode,
        protocol_version: u32,
    },
    Snapshot {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        permission_mode: RemotePermissionMode,
        projects: Vec<RemoteProjectEntry>,
        sessions: Vec<RemoteSessionEntry>,
        /// Change 358: the column's groups, and what can be started.
        #[serde(default)]
        groups: Vec<RemoteGroupEntry>,
        #[serde(default)]
        launch_choices: Vec<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        launch_models: BTreeMap<String, Vec<AgentModelOption>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        account_usage: Vec<RemoteAccountUsageEntry>,
    },
    SessionDetail {
        request_id: String,
        session_id: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preview: Option<ConversationPreviewDto>,
        tail: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diff_summary: Option<String>,
    },
    TerminalFrame {
        session_id: Uuid,
        fingerprint: u64,
        output: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cursor: Option<(u16, u16)>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        digest: Option<AgentDigestDto>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        alternate_screen: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        has_more_history: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        omitted_lines: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        total_lines: Option<u32>,
    },
    TerminalHistory {
        request_id: String,
        session_id: Uuid,
        output: String,
        has_more: bool,
        omitted_lines: u32,
        total_lines: u32,
    },
    WaitingInbox {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        items: Vec<WaitingInboxItemDto>,
    },
    RemoteFileChunk {
        request_id: String,
        session_id: Uuid,
        path: String,
        name: String,
        file_kind: String,
        mime_type: String,
        total_bytes: u64,
        offset: u64,
        #[serde(default)]
        next_offset: Option<u64>,
        is_text: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data_b64: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        truncated: bool,
    },
    SessionFiles {
        request_id: String,
        session_id: Uuid,
        files: Vec<RemoteFileEntry>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        truncated: bool,
    },
    CommandResult {
        request_id: String,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
        /// The session, group or project a workspace action created
        /// (change 358), so the client can open it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        created_id: Option<Uuid>,
    },
    Pong {
        ts: u64,
    },
    Revoked {
        reason: String,
    },
}

pub(crate) fn check_command_permission(
    mode: RemotePermissionMode,
    command: &RemoteCommand,
) -> std::result::Result<(), (&'static str, &'static str)> {
    match command {
        RemoteCommand::GetSnapshot { .. }
        | RemoteCommand::GetSessionDetail { .. }
        | RemoteCommand::SubscribeTerminal { .. }
        | RemoteCommand::UnsubscribeTerminal { .. }
        | RemoteCommand::GetTerminalHistory { .. }
        | RemoteCommand::GetWaitingInbox { .. }
        | RemoteCommand::RefreshUsage { .. }
        | RemoteCommand::RefreshModels { .. }
        | RemoteCommand::ReadRemoteFile { .. }
        | RemoteCommand::ListSessionFiles { .. }
        | RemoteCommand::Ping { .. } => Ok(()),
        RemoteCommand::SendPrompt { .. }
        | RemoteCommand::SendApproval { .. }
        | RemoteCommand::ScrollTerminal { .. } => {
            if mode.allows_chat_and_approve() {
                Ok(())
            } else {
                Err((
                    "PERMISSION_DENIED",
                    "Remote access is currently in read-only mode",
                ))
            }
        }
        RemoteCommand::SendRawInput { .. }
        | RemoteCommand::ResizeTerminal { .. }
        | RemoteCommand::CreateSession { .. }
        | RemoteCommand::CreateGroup { .. }
        | RemoteCommand::AddProject { .. }
        | RemoteCommand::SetSessionArchived { .. }
        | RemoteCommand::StopSession { .. }
        | RemoteCommand::RestartSession { .. }
        | RemoteCommand::RenameSession { .. } => {
            if mode.allows_full_control() {
                Ok(())
            } else {
                Err((
                    "PERMISSION_DENIED",
                    "Raw terminal control and workspace changes require Full Control permission mode",
                ))
            }
        }
    }
}

pub(crate) fn resolve_session_tmux(
    snapshot: &AgentSnapshot,
    session_id: Uuid,
) -> Option<&AgentEntry> {
    snapshot.sessions.iter().find(|s| s.id == session_id)
}

#[derive(Debug, Clone)]
pub(crate) struct PeerRateLimiter {
    tokens: f64,
    last_refill: Instant,
}

impl PeerRateLimiter {
    const RATE_PER_SEC: f64 = 30.0;
    const BURST_MAX: f64 = 60.0;

    pub(crate) fn new() -> Self {
        Self {
            tokens: Self::BURST_MAX,
            last_refill: Instant::now(),
        }
    }

    pub(crate) fn allow(&mut self, now: Instant) -> bool {
        let elapsed = now
            .saturating_duration_since(self.last_refill)
            .as_secs_f64();
        self.last_refill = now;
        self.tokens = (self.tokens + elapsed * Self::RATE_PER_SEC).min(Self::BURST_MAX);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}
