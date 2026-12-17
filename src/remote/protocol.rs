use crate::models::TerminalInput;
use crate::prelude::*;
use crate::remote::config::*;
use crate::tmux::control::{AgentEntry, AgentProject, AgentSnapshot};

pub(crate) const REMOTE_MAX_FRAME_BYTES: usize = 65_536;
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
    },
    ResizeTerminal {
        request_id: String,
        session_id: Uuid,
        cols: u16,
        rows: u16,
    },
    Ping {
        ts: u64,
    },
}

impl RemoteCommand {
    pub(crate) fn action_name(&self) -> &'static str {
        match self {
            Self::GetSnapshot { .. } => "get_snapshot",
            Self::GetSessionDetail { .. } => "get_session_detail",
            Self::SubscribeTerminal { .. } => "subscribe_terminal",
            Self::UnsubscribeTerminal { .. } => "unsubscribe_terminal",
            Self::SendPrompt { .. } => "send_prompt",
            Self::SendApproval { .. } => "send_approval",
            Self::SendRawInput { .. } => "send_raw_input",
            Self::ResizeTerminal { .. } => "resize_terminal",
            Self::Ping { .. } => "ping",
        }
    }

    pub(crate) fn request_id(&self) -> Option<&str> {
        match self {
            Self::GetSnapshot { request_id }
            | Self::GetSessionDetail { request_id, .. }
            | Self::SubscribeTerminal { request_id, .. }
            | Self::UnsubscribeTerminal { request_id, .. }
            | Self::SendPrompt { request_id, .. }
            | Self::SendApproval { request_id, .. }
            | Self::SendRawInput { request_id, .. }
            | Self::ResizeTerminal { request_id, .. } => Some(request_id),
            Self::Ping { .. } => None,
        }
    }

    pub(crate) fn target_session_id(&self) -> Option<Uuid> {
        match self {
            Self::GetSessionDetail { session_id, .. }
            | Self::SubscribeTerminal { session_id, .. }
            | Self::UnsubscribeTerminal { session_id, .. }
            | Self::SendPrompt { session_id, .. }
            | Self::SendApproval { session_id, .. }
            | Self::SendRawInput { session_id, .. }
            | Self::ResizeTerminal { session_id, .. } => Some(*session_id),
            Self::GetSnapshot { .. } | Self::Ping { .. } => None,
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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RemoteProjectEntry {
    pub(crate) id: Uuid,
    pub(crate) name: String,
}

impl From<&AgentProject> for RemoteProjectEntry {
    fn from(project: &AgentProject) -> Self {
        Self {
            id: project.id,
            name: project.name.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct ConversationPreviewDto {
    pub(crate) user: Option<String>,
    pub(crate) assistant: Option<String>,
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
    },
    CommandResult {
        request_id: String,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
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
        | RemoteCommand::Ping { .. } => Ok(()),
        RemoteCommand::SendPrompt { .. } | RemoteCommand::SendApproval { .. } => {
            if mode.allows_chat_and_approve() {
                Ok(())
            } else {
                Err((
                    "PERMISSION_DENIED",
                    "Remote access is currently in read-only mode",
                ))
            }
        }
        RemoteCommand::SendRawInput { .. } | RemoteCommand::ResizeTerminal { .. } => {
            if mode.allows_full_control() {
                Ok(())
            } else {
                Err((
                    "PERMISSION_DENIED",
                    "Raw terminal control requires Full Control permission mode",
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
