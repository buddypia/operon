use crate::remote::agent_view::{
    approval_inputs, extract_agent_digest, redact_remote_secrets, reply_inputs,
};
use crate::remote::config::*;
use crate::remote::crypto::*;
use crate::remote::protocol::*;
use crate::remote::relay_link::*;
use crate::remote::ui::is_blocked_remote_project_path;
use crate::terminal_output::terminal_output_fingerprint;
use crate::*;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::io::{Seek, SeekFrom};
use std::sync::mpsc::{self, Receiver, Sender};
use tungstenite::{client::IntoClientRequest, http::HeaderValue, Error as WsError, Message};

const BRIDGE_POLL_INTERVAL: Duration = Duration::from_millis(80);
const TERMINAL_STREAM_INTERVAL: Duration = Duration::from_millis(180);
const MAX_BACKOFF_SECS: u64 = 30;
const MAX_TERMINAL_OUTPUT_BYTES: usize = 24 * 1024;
const MAX_TERMINAL_OUTPUT_JSON_BYTES: usize = 34 * 1024;
const MAX_DIGEST_INPUT_BYTES: usize = 128 * 1024;
const MAX_DETAIL_TAIL_BYTES: usize = 16 * 1024;
const MAX_DETAIL_DIFF_BYTES: usize = 8 * 1024;
pub(crate) const MAX_DECRYPTED_JSON_BYTES: usize = 32 * 1024;
pub(crate) const REMOTE_FILE_CHUNK_BYTES: usize = 24_576;
pub(crate) const REMOTE_FILE_TEXT_MAX_BYTES: u64 = 512 * 1024;
pub(crate) const REMOTE_FILE_BINARY_MAX_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) const REMOTE_SESSION_FILES_LIMIT: usize = 200;
pub(crate) const REMOTE_SESSION_FILES_MAX_BYTES: usize = 32_768;
const PENDING_HANDSHAKE_TTL: Duration = Duration::from_secs(30);
const MAX_PENDING_PEERS: usize = 16;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RemoteBridgeStatus {
    pub(crate) connected_to_relay: bool,
    pub(crate) active_clients: usize,
    pub(crate) active_client_names: Vec<String>,
    pub(crate) last_error: Option<String>,
    pub(crate) pairing_active: bool,
    pub(crate) pairing_expires_at: Option<u64>,
    pub(crate) pairing_uri: Option<String>,
}

pub(crate) enum BridgeControl {
    UpdateConfig(RemoteSettings),
    UpdateSnapshot(AgentSnapshot),
    /// The column's groups and order, and what can be started (change 358).
    UpdateLayout(RemoteLayout),
    /// The window's answer to a `BridgeEvent::WorkspaceRequest`: what it
    /// created, or why it did not.
    WorkspaceReply {
        request: RemoteWorkspaceRequest,
        result: std::result::Result<Option<Uuid>, String>,
    },
    NotifyWaiting(usize),
    StartPairing,
    CancelPairing,
    RevokeDevice(Uuid),
    KillSwitch,
    Shutdown,
}

#[derive(Debug, Clone)]
pub(crate) enum BridgeEvent {
    Status(RemoteBridgeStatus),
    DevicePaired(PairedDevice),
    DeviceSeen {
        client_id: Uuid,
        seen_at: u64,
    },
    AuditLogged(AuditEntry),
    Error(String),
    /// A permitted workspace action for the window to carry out (change 358).
    WorkspaceRequest(RemoteWorkspaceRequest),
    /// A remote prompt was delivered to a session's tmux pane.
    PromptSent {
        session_id: Uuid,
        prompt: String,
    },
}

/// One client's workspace action on its way to the window and back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RemoteWorkspaceRequest {
    pub(crate) peer_id: String,
    pub(crate) client_id: Uuid,
    pub(crate) device_name: String,
    pub(crate) request_id: String,
    pub(crate) action: RemoteWorkspaceAction,
}

pub(crate) struct RemoteFileReadRequest<'a> {
    pub(crate) request_id: &'a str,
    pub(crate) session_id: Uuid,
    pub(crate) session_folder: &'a Path,
    pub(crate) path: &'a str,
    pub(crate) offset: u64,
    pub(crate) max_bytes: Option<u32>,
    pub(crate) redact_secrets: bool,
}

pub(crate) trait RemoteTargetHost {
    fn send_input(&mut self, tmux_name: &str, input: &[TerminalInput]) -> Result<()>;
    fn resize(&mut self, tmux_name: &str, size: (u16, u16)) -> Result<()>;
    fn capture_with_cursor(&mut self, tmux_name: &str) -> Result<TerminalCapture>;
    fn capture_with_cursor_shallow(&mut self, tmux_name: &str) -> Result<TerminalCapture> {
        self.capture_with_cursor(tmux_name)
    }
    fn diff_summary(&mut self, folder: &Path) -> Option<String>;
    fn read_remote_file(
        &mut self,
        _req: RemoteFileReadRequest<'_>,
    ) -> std::result::Result<RemoteEvent, (&'static str, String)> {
        Err((
            "UNSUPPORTED",
            "Remote file access is not supported by this host".to_owned(),
        ))
    }
    fn list_session_files(
        &mut self,
        _request_id: &str,
        _session_id: Uuid,
        _session_folder: &Path,
        _query: Option<&str>,
    ) -> std::result::Result<RemoteEvent, (&'static str, String)> {
        Err((
            "UNSUPPORTED",
            "Remote file listing is not supported by this host".to_owned(),
        ))
    }
}

pub(crate) struct LiveRemoteTargetHost;

impl RemoteTargetHost for LiveRemoteTargetHost {
    fn send_input(&mut self, tmux_name: &str, input: &[TerminalInput]) -> Result<()> {
        tmux_send_input(tmux_name, input)
    }

    fn resize(&mut self, tmux_name: &str, size: (u16, u16)) -> Result<()> {
        tmux_resize(tmux_name, size)
    }

    fn capture_with_cursor(&mut self, tmux_name: &str) -> Result<TerminalCapture> {
        tmux_capture_with_cursor(tmux_name)
    }

    fn capture_with_cursor_shallow(&mut self, tmux_name: &str) -> Result<TerminalCapture> {
        tmux_capture_with_cursor_lines(tmux_name, 250)
    }

    fn diff_summary(&mut self, folder: &Path) -> Option<String> {
        let diff = git_working_tree_diff(folder, None).ok()?;
        let trimmed = diff.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(truncate_head_utf8(trimmed, MAX_DETAIL_DIFF_BYTES))
        }
    }

    fn read_remote_file(
        &mut self,
        req: RemoteFileReadRequest<'_>,
    ) -> std::result::Result<RemoteEvent, (&'static str, String)> {
        read_session_remote_file(&req)
    }

    fn list_session_files(
        &mut self,
        request_id: &str,
        session_id: Uuid,
        session_folder: &Path,
        query: Option<&str>,
    ) -> std::result::Result<RemoteEvent, (&'static str, String)> {
        list_session_remote_files(request_id, session_id, session_folder, query)
    }
}

pub(crate) struct RemoteBridgeHandle {
    control_tx: Sender<BridgeControl>,
    event_rx: Receiver<BridgeEvent>,
    thread: Option<thread::JoinHandle<()>>,
}

impl RemoteBridgeHandle {
    pub(crate) fn start(
        data_file: PathBuf,
        identity: HostIdentity,
        initial_settings: RemoteSettings,
        initial_snapshot: AgentSnapshot,
    ) -> Self {
        Self::start_timed(
            data_file,
            identity,
            initial_settings,
            initial_snapshot,
            LinkTiming::LIVE,
        )
    }

    /// `start`, with how long the relay may take over things: the tests have
    /// no minute to wait for a connection to be given up.
    pub(crate) fn start_timed(
        data_file: PathBuf,
        identity: HostIdentity,
        initial_settings: RemoteSettings,
        initial_snapshot: AgentSnapshot,
        timing: LinkTiming,
    ) -> Self {
        let (control_tx, control_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let thread = thread::spawn(move || {
            run_bridge_loop(
                data_file,
                identity,
                initial_settings,
                initial_snapshot,
                timing,
                control_rx,
                event_tx,
            );
        });
        Self {
            control_tx,
            event_rx,
            thread: Some(thread),
        }
    }

    pub(crate) fn send(&self, control: BridgeControl) {
        let _ = self.control_tx.send(control);
    }

    pub(crate) fn drain_events(&self) -> Vec<BridgeEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub(crate) fn shutdown(&mut self) {
        let _ = self.control_tx.send(BridgeControl::Shutdown);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for RemoteBridgeHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

enum PeerState {
    Pending {
        handshake: PendingHostHandshake,
        created_at: Instant,
    },
    Established(EstablishedPeer),
}

struct EstablishedPeer {
    client_id: Uuid,
    device_name: String,
    session: E2eeSession,
    rate_limiter: PeerRateLimiter,
    subscribed_sessions: HashSet<Uuid>,
    last_terminal_fingerprints: HashMap<Uuid, u64>,
}

struct RawCaptureCacheEntry {
    raw_hash: u64,
    fp: u64,
    prepared: PreparedTerminalOutput,
    cursor: Option<(u16, u16)>,
    alternate_screen: bool,
    state: String,
    digest: Option<crate::remote::agent_view::AgentDigestDto>,
    captured_at: Instant,
}

struct BridgeRuntime {
    data_file: PathBuf,
    identity: HostIdentity,
    settings: RemoteSettings,
    snapshot: AgentSnapshot,
    layout: RemoteLayout,
    active_offer: Option<PairingOffer>,
    peers: HashMap<String, PeerState>,
    last_raw_captures: HashMap<Uuid, RawCaptureCacheEntry>,
    last_status: RemoteBridgeStatus,
    last_error: Option<String>,
}

impl BridgeRuntime {
    fn evict_pending_pair_peers(&mut self, mut ws: Option<&mut RelaySocket>) {
        let stale: Vec<String> = self
            .peers
            .iter()
            .filter_map(|(peer_id, peer)| match peer {
                PeerState::Pending { handshake, .. } if handshake.mode == HandshakeMode::Pair => {
                    Some(peer_id.clone())
                }
                _ => None,
            })
            .collect();
        for peer_id in stale {
            self.peers.remove(&peer_id);
            if let Some(socket) = ws.as_deref_mut() {
                let _ = send_relay_frame(socket, &RelayFrame::DisconnectPeer { peer_id });
            }
        }
    }
    fn build_policy(&self, now_secs: u64) -> RelayFrame {
        let active_offer = self.active_offer.as_ref().filter(|o| o.is_active(now_secs));
        let allowed_client_hashes = self
            .settings
            .paired_devices
            .iter()
            .filter(|d| !d.revoked)
            .filter_map(|d| decode_b64url(&d.public_key_b64).ok())
            .filter(|pk| pk.len() == 65 && pk[0] == 0x04)
            .map(|pk| client_allow_hash(&pk))
            .collect();
        RelayFrame::RelayPolicy {
            pairing_gate_hash: active_offer.map(PairingOffer::pairing_gate_hash),
            pairing_open_until: active_offer.map_or(0, |o| o.expires_at),
            allowed_client_hashes,
        }
    }

    fn status_snapshot(&self, connected: bool, now_secs: u64) -> RemoteBridgeStatus {
        let mut active_client_names = Vec::new();
        for peer in self.peers.values() {
            if let PeerState::Established(est) = peer {
                active_client_names.push(est.device_name.clone());
            }
        }
        let offer = self.active_offer.as_ref().filter(|o| o.is_active(now_secs));
        let pairing_uri = offer.and_then(|o| {
            o.pairing_uri(
                &self.settings.relay_url,
                &self.identity.channel_id,
                &self.identity.public_key_b64,
                &host_display_name(),
            )
            .ok()
        });
        RemoteBridgeStatus {
            connected_to_relay: connected,
            active_clients: active_client_names.len(),
            active_client_names,
            last_error: self.last_error.clone(),
            pairing_active: offer.is_some(),
            pairing_expires_at: offer.map(|o| o.expires_at),
            pairing_uri,
        }
    }

    fn emit_status(&mut self, connected: bool, event_tx: &Sender<BridgeEvent>, now_secs: u64) {
        let status = self.status_snapshot(connected, now_secs);
        if status != self.last_status {
            self.last_status = status.clone();
            let _ = event_tx.send(BridgeEvent::Status(status));
        }
    }

    fn record_audit(&self, event_tx: &Sender<BridgeEvent>, entry: AuditEntry) {
        let _ = append_audit_entry(&self.data_file, &entry);
        let _ = event_tx.send(BridgeEvent::AuditLogged(entry));
    }
}

fn run_bridge_loop(
    data_file: PathBuf,
    identity: HostIdentity,
    initial_settings: RemoteSettings,
    initial_snapshot: AgentSnapshot,
    timing: LinkTiming,
    control_rx: Receiver<BridgeControl>,
    event_tx: Sender<BridgeEvent>,
) {
    let mut rt = BridgeRuntime {
        data_file,
        identity,
        settings: initial_settings,
        snapshot: initial_snapshot,
        layout: RemoteLayout::default(),
        active_offer: None,
        peers: HashMap::new(),
        last_raw_captures: HashMap::new(),
        last_status: RemoteBridgeStatus::default(),
        last_error: None,
    };
    let mut target_host = LiveRemoteTargetHost;
    let mut backoff_secs = 1u64;
    rt.emit_status(false, &event_tx, crate::now());

    loop {
        if drain_controls_when_disconnected(&mut rt, &control_rx, &event_tx) {
            return;
        }
        if !rt.settings.enabled || validate_relay_url(&rt.settings.relay_url).is_err() {
            if rt.settings.enabled && !rt.settings.relay_url.trim().is_empty() {
                if let Err(err) = validate_relay_url(&rt.settings.relay_url) {
                    rt.last_error = Some(err.to_string());
                    rt.emit_status(false, &event_tx, crate::now());
                }
            } else {
                rt.last_error = None;
                rt.emit_status(false, &event_tx, crate::now());
            }
            match control_rx.recv_timeout(Duration::from_millis(200)) {
                Ok(ctrl) => {
                    if apply_disconnected_control(&mut rt, ctrl, &event_tx) {
                        return;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            continue;
        }

        let ws_url = match relay_host_ws_url(&rt.settings.relay_url, &rt.identity.channel_id) {
            Ok(url) => url,
            Err(err) => {
                rt.last_error = Some(err.to_string());
                rt.emit_status(false, &event_tx, crate::now());
                if wait_interruptible(&mut rt, &control_rx, &event_tx, Duration::from_secs(2)) {
                    return;
                }
                continue;
            }
        };

        match connect_relay(
            &ws_url,
            &rt.identity,
            &rt.settings.relay_deploy_token,
            &timing,
        ) {
            Ok(mut ws) => {
                let opened = Instant::now();
                rt.last_error = None;
                let now_secs = crate::now();
                let _ = send_relay_frame(&mut ws, &rt.build_policy(now_secs));
                rt.emit_status(true, &event_tx, now_secs);

                let should_exit = run_connected_session(
                    &mut rt,
                    &mut ws,
                    &control_rx,
                    &event_tx,
                    &mut target_host,
                    &timing,
                );
                rt.peers.clear();
                let _ = ws.close(None);
                rt.emit_status(false, &event_tx, crate::now());
                if should_exit {
                    return;
                }
                // One that held is worth calling again at once. One the relay
                // keeps ending is not: a second Mac on the same channel would
                // otherwise take turns with this one every second.
                if opened.elapsed() >= Duration::from_secs(MAX_BACKOFF_SECS) {
                    backoff_secs = 1;
                }
            }
            Err(err) => {
                rt.last_error = Some(err.to_string());
                rt.emit_status(false, &event_tx, crate::now());
            }
        }

        if rt.settings.enabled {
            let delay = Duration::from_secs(backoff_secs);
            backoff_secs = (backoff_secs * 2).min(MAX_BACKOFF_SECS);
            if wait_interruptible(&mut rt, &control_rx, &event_tx, delay) {
                return;
            }
        }
    }
}

fn connect_relay(
    ws_url: &str,
    identity: &HostIdentity,
    deploy_token: &str,
    timing: &LinkTiming,
) -> Result<RelaySocket> {
    let mut request = ws_url.into_client_request()?;
    let bearer = format!("Bearer {}", identity.host_token);
    request
        .headers_mut()
        .insert("Authorization", HeaderValue::from_str(&bearer)?);
    let trimmed_token = deploy_token.trim();
    if !trimmed_token.is_empty() {
        request.headers_mut().insert(
            "X-Operon-Relay-Token",
            HeaderValue::from_str(trimmed_token)?,
        );
    }
    open_relay_link(request, timing, BRIDGE_POLL_INTERVAL)
}

fn send_relay_frame(ws: &mut RelaySocket, frame: &RelayFrame) -> Result<()> {
    let json = serde_json::to_string(frame)?;
    if json.len() > REMOTE_MAX_FRAME_BYTES {
        return Err(anyhow!("outgoing relay frame exceeds size limit"));
    }
    ws.send(Message::Text(json.into()))?;
    Ok(())
}

fn drain_controls_when_disconnected(
    rt: &mut BridgeRuntime,
    control_rx: &Receiver<BridgeControl>,
    event_tx: &Sender<BridgeEvent>,
) -> bool {
    while let Ok(ctrl) = control_rx.try_recv() {
        if apply_disconnected_control(rt, ctrl, event_tx) {
            return true;
        }
    }
    false
}

fn apply_disconnected_control(
    rt: &mut BridgeRuntime,
    ctrl: BridgeControl,
    event_tx: &Sender<BridgeEvent>,
) -> bool {
    match ctrl {
        BridgeControl::Shutdown => return true,
        BridgeControl::UpdateConfig(settings) => {
            rt.settings = settings;
            if !rt.settings.enabled {
                rt.active_offer = None;
            }
        }
        BridgeControl::UpdateSnapshot(snapshot) => {
            rt.snapshot = snapshot;
        }
        BridgeControl::UpdateLayout(layout) => {
            rt.layout = layout;
        }
        // The client that asked is gone with the connection.
        BridgeControl::NotifyWaiting(_) | BridgeControl::WorkspaceReply { .. } => {}
        BridgeControl::StartPairing => {
            rt.evict_pending_pair_peers(None);
            if rt.settings.enabled && validate_relay_url(&rt.settings.relay_url).is_ok() {
                rt.active_offer = Some(PairingOffer::new(crate::now()));
            }
        }
        BridgeControl::CancelPairing => {
            rt.evict_pending_pair_peers(None);
            rt.active_offer = None;
        }
        BridgeControl::RevokeDevice(client_id) => {
            revoke_device_in_settings(&mut rt.settings, client_id);
        }
        BridgeControl::KillSwitch => {
            rt.settings.enabled = false;
            rt.active_offer = None;
            rt.peers.clear();
        }
    }
    rt.emit_status(false, event_tx, crate::now());
    false
}

fn wait_interruptible(
    rt: &mut BridgeRuntime,
    control_rx: &Receiver<BridgeControl>,
    event_tx: &Sender<BridgeEvent>,
    duration: Duration,
) -> bool {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let step = remaining.min(Duration::from_millis(100));
        match control_rx.recv_timeout(step) {
            Ok(ctrl) => {
                let was_enabled = rt.settings.enabled;
                if apply_disconnected_control(rt, ctrl, event_tx) {
                    return true;
                }
                if !was_enabled && rt.settings.enabled {
                    return false;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return true,
        }
    }
    false
}

fn run_connected_session(
    rt: &mut BridgeRuntime,
    ws: &mut RelaySocket,
    control_rx: &Receiver<BridgeControl>,
    event_tx: &Sender<BridgeEvent>,
    target_host: &mut dyn RemoteTargetHost,
    timing: &LinkTiming,
) -> bool {
    let mut last_stream_tick = Instant::now();
    let mut heartbeat = Heartbeat::new();
    loop {
        while let Ok(ctrl) = control_rx.try_recv() {
            match ctrl {
                BridgeControl::Shutdown => {
                    disconnect_all_peers(rt, ws, "host_shutdown");
                    return true;
                }
                BridgeControl::KillSwitch => {
                    disconnect_all_peers(rt, ws, "kill_switch");
                    rt.settings.enabled = false;
                    rt.active_offer = None;
                    let _ = send_relay_frame(ws, &rt.build_policy(crate::now()));
                    rt.record_audit(
                        event_tx,
                        AuditEntry {
                            timestamp: crate::now(),
                            client_id: "host".to_owned(),
                            device_name: "Operon".to_owned(),
                            action: "kill_switch".to_owned(),
                            target_session: None,
                            allowed: true,
                            detail: "All remote connections terminated by user".to_owned(),
                        },
                    );
                    rt.emit_status(true, event_tx, crate::now());
                    return false;
                }
                BridgeControl::UpdateConfig(new_settings) => {
                    let prev_url = rt.settings.relay_url.clone();
                    let prev_token = rt.settings.relay_deploy_token.clone();
                    let prev_mode = rt.settings.permission_mode;
                    rt.settings = new_settings;
                    if !rt.settings.enabled {
                        disconnect_all_peers(rt, ws, "disabled");
                        rt.active_offer = None;
                        let _ = send_relay_frame(ws, &rt.build_policy(crate::now()));
                        return false;
                    }
                    if rt.settings.relay_url != prev_url
                        || rt.settings.relay_deploy_token != prev_token
                    {
                        disconnect_all_peers(rt, ws, "relay_reconfigured");
                        return false;
                    }
                    let _ = send_relay_frame(ws, &rt.build_policy(crate::now()));
                    if rt.settings.permission_mode != prev_mode {
                        broadcast_snapshot(rt, ws);
                    }
                }
                BridgeControl::UpdateSnapshot(snapshot) => {
                    rt.snapshot = snapshot;
                    broadcast_snapshot(rt, ws);
                    broadcast_waiting_inbox(rt, ws, target_host);
                }
                BridgeControl::UpdateLayout(layout) => {
                    if rt.layout != layout {
                        rt.layout = layout;
                        broadcast_snapshot(rt, ws);
                        broadcast_waiting_inbox(rt, ws, target_host);
                    }
                }
                BridgeControl::WorkspaceReply { request, result } => {
                    answer_workspace_request(rt, ws, event_tx, &request, result);
                }
                BridgeControl::NotifyWaiting(waiting_count) => {
                    if waiting_count > 0 {
                        let _ = send_relay_frame(ws, &RelayFrame::PushWakeup { waiting_count });
                    }
                }
                BridgeControl::StartPairing => {
                    rt.evict_pending_pair_peers(Some(ws));
                    let now_secs = crate::now();
                    rt.active_offer = Some(PairingOffer::new(now_secs));
                    let _ = send_relay_frame(ws, &rt.build_policy(now_secs));
                    rt.emit_status(true, event_tx, now_secs);
                }
                BridgeControl::CancelPairing => {
                    rt.evict_pending_pair_peers(Some(ws));
                    rt.active_offer = None;
                    let now_secs = crate::now();
                    let _ = send_relay_frame(ws, &rt.build_policy(now_secs));
                    rt.emit_status(true, event_tx, now_secs);
                }
                BridgeControl::RevokeDevice(client_id) => {
                    revoke_device_in_settings(&mut rt.settings, client_id);
                    disconnect_client_by_id(rt, ws, client_id, "revoked");
                    let now_secs = crate::now();
                    let _ = send_relay_frame(ws, &rt.build_policy(now_secs));
                    rt.record_audit(
                        event_tx,
                        AuditEntry {
                            timestamp: now_secs,
                            client_id: client_id.to_string(),
                            device_name: "Paired Device".to_owned(),
                            action: "revoke_device".to_owned(),
                            target_session: None,
                            allowed: true,
                            detail: "Device revoked by host".to_owned(),
                        },
                    );
                    rt.emit_status(true, event_tx, now_secs);
                }
            }
        }

        let now_secs = crate::now();
        if rt
            .active_offer
            .as_ref()
            .is_some_and(|o| !o.is_active(now_secs))
        {
            rt.active_offer = None;
            let _ = send_relay_frame(ws, &rt.build_policy(now_secs));
            rt.emit_status(true, event_tx, now_secs);
        }

        let incoming = ws.read();
        if incoming.is_ok() {
            heartbeat.heard();
        }
        match incoming {
            Ok(Message::Text(text)) => {
                if text.len() > REMOTE_MAX_FRAME_BYTES {
                    rt.last_error = Some("incoming relay frame exceeded 64 KiB limit".to_owned());
                    continue;
                }
                if let Ok(frame) = serde_json::from_str::<RelayFrame>(&text) {
                    handle_relay_frame(rt, ws, frame, event_tx, target_host);
                    rt.emit_status(true, event_tx, crate::now());
                }
            }
            Ok(Message::Ping(payload)) => {
                let _ = ws.send(Message::Pong(payload));
            }
            Ok(Message::Close(frame)) => {
                rt.last_error = frame
                    .filter(|frame| !frame.reason.is_empty())
                    .map(|frame| frame.reason.to_string());
                return false;
            }
            Ok(_) => {}
            Err(WsError::Io(ref err)) if err.kind() == std::io::ErrorKind::WouldBlock => {
                if !heartbeat.still_there(ws, timing) {
                    rt.last_error =
                        Some(tr("リレーからの応答が途絶えたため、接続し直しています。").to_owned());
                    return false;
                }
            }
            Err(err) => {
                rt.last_error = Some(err.to_string());
                return false;
            }
        }

        if last_stream_tick.elapsed() >= TERMINAL_STREAM_INTERVAL {
            last_stream_tick = Instant::now();
            poll_subscribed_terminals(rt, ws, target_host);
        }
    }
}

fn handle_relay_frame(
    rt: &mut BridgeRuntime,
    ws: &mut RelaySocket,
    frame: RelayFrame,
    event_tx: &Sender<BridgeEvent>,
    target_host: &mut dyn RemoteTargetHost,
) {
    match frame {
        RelayFrame::PeerConnected { peer_id } => {
            rt.peers.remove(&peer_id);
        }
        RelayFrame::PeerDisconnected { peer_id } => {
            rt.peers.remove(&peer_id);
        }
        RelayFrame::RelayError { code, message } => {
            let msg = format!("{code}: {message}");
            rt.last_error = Some(msg.clone());
            let _ = event_tx.send(BridgeEvent::Error(msg));
        }
        RelayFrame::PeerFrame { peer_id, frame } => {
            handle_peer_frame(rt, ws, &peer_id, frame, event_tx, target_host);
        }
        RelayFrame::RelayPolicy { .. }
        | RelayFrame::DisconnectPeer { .. }
        | RelayFrame::PushWakeup { .. } => {}
    }
}

fn handle_peer_frame(
    rt: &mut BridgeRuntime,
    ws: &mut RelaySocket,
    peer_id: &str,
    frame: serde_json::Value,
    event_tx: &Sender<BridgeEvent>,
    target_host: &mut dyn RemoteTargetHost,
) {
    let msg_type = frame.get("type").and_then(serde_json::Value::as_str);
    if msg_type == Some("hello") {
        if matches!(rt.peers.get(peer_id), Some(PeerState::Established(_))) {
            let client_id = match rt.peers.remove(peer_id) {
                Some(PeerState::Established(est)) => est.client_id.to_string(),
                _ => String::new(),
            };
            rt.record_audit(
                event_tx,
                AuditEntry {
                    timestamp: crate::now(),
                    client_id,
                    device_name: "Unknown".to_owned(),
                    action: "handshake_hello".to_owned(),
                    target_session: None,
                    allowed: false,
                    detail: "Unexpected hello on established peer".to_owned(),
                },
            );
            let _ = send_relay_frame(
                ws,
                &RelayFrame::DisconnectPeer {
                    peer_id: peer_id.to_owned(),
                },
            );
            return;
        }
        let expired_pending: Vec<String> = rt
            .peers
            .iter()
            .filter_map(|(pid, state)| match state {
                PeerState::Pending { created_at, .. }
                    if created_at.elapsed() > PENDING_HANDSHAKE_TTL =>
                {
                    Some(pid.clone())
                }
                _ => None,
            })
            .collect();
        for expired_id in expired_pending {
            rt.peers.remove(&expired_id);
            let _ = send_relay_frame(
                ws,
                &RelayFrame::DisconnectPeer {
                    peer_id: expired_id,
                },
            );
        }
        let pending_count = rt
            .peers
            .values()
            .filter(|state| matches!(state, PeerState::Pending { .. }))
            .count();
        if pending_count >= MAX_PENDING_PEERS
            && !matches!(rt.peers.get(peer_id), Some(PeerState::Pending { .. }))
        {
            let _ = send_relay_frame(
                ws,
                &RelayFrame::DisconnectPeer {
                    peer_id: peer_id.to_owned(),
                },
            );
            return;
        }
        let Ok(hello) = serde_json::from_value::<ClientHelloMsg>(frame) else {
            let _ = send_relay_frame(
                ws,
                &RelayFrame::DisconnectPeer {
                    peer_id: peer_id.to_owned(),
                },
            );
            return;
        };
        let now_secs = crate::now();
        match PendingHostHandshake::accept_client_hello(
            &rt.identity,
            &hello,
            &rt.settings.paired_devices,
            rt.active_offer.as_ref(),
            now_secs,
        ) {
            Ok((server_hello, pending)) => {
                if let Ok(val) = serde_json::to_value(server_hello) {
                    let _ = send_relay_frame(
                        ws,
                        &RelayFrame::PeerFrame {
                            peer_id: peer_id.to_owned(),
                            frame: val,
                        },
                    );
                }
                rt.peers.insert(
                    peer_id.to_owned(),
                    PeerState::Pending {
                        handshake: pending,
                        created_at: Instant::now(),
                    },
                );
            }
            Err(err) => {
                rt.record_audit(
                    event_tx,
                    AuditEntry {
                        timestamp: crate::now(),
                        client_id: hello.client_id.to_string(),
                        device_name: hello.device_name.as_deref().unwrap_or("Unknown").to_owned(),
                        action: "handshake_hello".to_owned(),
                        target_session: None,
                        allowed: false,
                        detail: err.to_string(),
                    },
                );
                let _ = send_relay_frame(
                    ws,
                    &RelayFrame::DisconnectPeer {
                        peer_id: peer_id.to_owned(),
                    },
                );
            }
        }
        return;
    }

    if msg_type != Some("enc") {
        return;
    }
    let Ok(env) = serde_json::from_value::<EncryptedEnvelope>(frame) else {
        return;
    };

    match rt.peers.remove(peer_id) {
        Some(PeerState::Pending {
            handshake: pending,
            created_at,
        }) => {
            if created_at.elapsed() > PENDING_HANDSHAKE_TTL {
                rt.record_audit(
                    event_tx,
                    AuditEntry {
                        timestamp: crate::now(),
                        client_id: pending.client_id.to_string(),
                        device_name: "Unknown".to_owned(),
                        action: "handshake_finish".to_owned(),
                        target_session: None,
                        allowed: false,
                        detail: "Handshake timed out".to_owned(),
                    },
                );
                let _ = send_relay_frame(
                    ws,
                    &RelayFrame::DisconnectPeer {
                        peer_id: peer_id.to_owned(),
                    },
                );
                return;
            }
            let mode = pending.mode;
            let client_id = pending.client_id;
            let client_pub_b64 = pending.client_pub_b64.clone();
            let pending_pair_code = pending.pairing_code().copied();
            let resume_secret = pending.resume_secret().map(ResumeSecret::from_bytes);
            match pending.finish(&env) {
                Ok((mut session, device_name)) => {
                    let now_secs = crate::now();
                    if mode == HandshakeMode::Pair {
                        // The device that holds the registered key may pair
                        // again: a new QR code is how it gets a resume secret,
                        // or comes back after a revocation. Nobody else may
                        // take over its client_id.
                        let taken_client_id = rt.settings.paired_devices.iter().any(|d| {
                            d.client_id == client_id && d.public_key_b64 != client_pub_b64
                        });
                        let code_matches = {
                            use subtle::ConstantTimeEq;
                            match (rt.active_offer.as_ref(), pending_pair_code.as_ref()) {
                                (Some(offer), Some(pending_code)) if offer.is_active(now_secs) => {
                                    bool::from(offer.pairing_code.ct_eq(pending_code))
                                }
                                _ => false,
                            }
                        };
                        if taken_client_id || !code_matches {
                            let _ = send_relay_frame(
                                ws,
                                &RelayFrame::DisconnectPeer {
                                    peer_id: peer_id.to_owned(),
                                },
                            );
                            rt.record_audit(
                                event_tx,
                                AuditEntry {
                                    timestamp: now_secs,
                                    client_id: client_id.to_string(),
                                    device_name: device_name.clone(),
                                    action: "pair_device".to_owned(),
                                    target_session: None,
                                    allowed: false,
                                    detail: if taken_client_id {
                                        "Rejected pairing: client_id belongs to another key"
                                            .to_owned()
                                    } else {
                                        "Rejected stale or replaced pairing offer".to_owned()
                                    },
                                },
                            );
                            return;
                        }
                        let consumed = rt.active_offer.as_mut().is_some_and(PairingOffer::consume);
                        if !consumed {
                            let _ = send_relay_frame(
                                ws,
                                &RelayFrame::DisconnectPeer {
                                    peer_id: peer_id.to_owned(),
                                },
                            );
                            return;
                        }
                        rt.active_offer = None;
                        rt.evict_pending_pair_peers(Some(ws));
                        let device = PairedDevice {
                            client_id,
                            name: device_name.clone(),
                            public_key_b64: client_pub_b64,
                            paired_at: now_secs,
                            last_seen_at: Some(now_secs),
                            revoked: false,
                            resume_secret,
                        };
                        upsert_paired_device(&mut rt.settings.paired_devices, device.clone());
                        let _ = send_relay_frame(ws, &rt.build_policy(now_secs));
                        let _ = event_tx.send(BridgeEvent::DevicePaired(device));
                        rt.record_audit(
                            event_tx,
                            AuditEntry {
                                timestamp: now_secs,
                                client_id: client_id.to_string(),
                                device_name: device_name.clone(),
                                action: "pair_device".to_owned(),
                                target_session: None,
                                allowed: true,
                                detail: "Device paired via E2EE handshake".to_owned(),
                            },
                        );
                    } else {
                        let _ = event_tx.send(BridgeEvent::DeviceSeen {
                            client_id,
                            seen_at: now_secs,
                        });
                        rt.record_audit(
                            event_tx,
                            AuditEntry {
                                timestamp: now_secs,
                                client_id: client_id.to_string(),
                                device_name: device_name.clone(),
                                action: "connect_session".to_owned(),
                                target_session: None,
                                allowed: true,
                                detail: "Authenticated session resumed".to_owned(),
                            },
                        );
                    }

                    let welcome = RemoteEvent::Welcome {
                        host_id: rt.identity.host_id,
                        host_name: host_display_name(),
                        permission_mode: rt.settings.permission_mode,
                        protocol_version: PROTOCOL_VERSION,
                    };
                    send_encrypted_event(ws, &mut rt.last_error, peer_id, &mut session, &welcome);
                    let snap =
                        snapshot_event(None, rt.settings.permission_mode, &rt.snapshot, &rt.layout);
                    send_encrypted_event(ws, &mut rt.last_error, peer_id, &mut session, &snap);
                    let inbox_items = build_waiting_inbox(
                        &rt.snapshot,
                        &rt.layout,
                        rt.settings.redact_secrets,
                        target_host,
                    );
                    if !inbox_items.is_empty() {
                        let inbox = RemoteEvent::WaitingInbox {
                            request_id: None,
                            items: inbox_items,
                        };
                        send_encrypted_event(ws, &mut rt.last_error, peer_id, &mut session, &inbox);
                    }

                    rt.peers.insert(
                        peer_id.to_owned(),
                        PeerState::Established(EstablishedPeer {
                            client_id,
                            device_name,
                            session,
                            rate_limiter: PeerRateLimiter::new(),
                            subscribed_sessions: HashSet::new(),
                            last_terminal_fingerprints: HashMap::new(),
                        }),
                    );
                }
                Err(err) => {
                    rt.record_audit(
                        event_tx,
                        AuditEntry {
                            timestamp: crate::now(),
                            client_id: client_id.to_string(),
                            device_name: "Unknown".to_owned(),
                            action: "handshake_finish".to_owned(),
                            target_session: None,
                            allowed: false,
                            detail: err.to_string(),
                        },
                    );
                    let _ = send_relay_frame(
                        ws,
                        &RelayFrame::DisconnectPeer {
                            peer_id: peer_id.to_owned(),
                        },
                    );
                }
            }
        }
        Some(PeerState::Established(mut peer)) => {
            let Ok(plaintext) = peer.session.decrypt_bytes(&env) else {
                rt.record_audit(
                    event_tx,
                    AuditEntry {
                        timestamp: crate::now(),
                        client_id: peer.client_id.to_string(),
                        device_name: peer.device_name.clone(),
                        action: "decrypt_frame".to_owned(),
                        target_session: None,
                        allowed: false,
                        detail: "AES-GCM verification or sequence check failed; dropping peer"
                            .to_owned(),
                    },
                );
                let _ = send_relay_frame(
                    ws,
                    &RelayFrame::DisconnectPeer {
                        peer_id: peer_id.to_owned(),
                    },
                );
                return;
            };
            if plaintext.len() > MAX_DECRYPTED_JSON_BYTES {
                rt.record_audit(
                    event_tx,
                    AuditEntry {
                        timestamp: crate::now(),
                        client_id: peer.client_id.to_string(),
                        device_name: peer.device_name.clone(),
                        action: "frame_too_large".to_owned(),
                        target_session: None,
                        allowed: false,
                        detail: "Decrypted frame exceeds 32 KiB limit".to_owned(),
                    },
                );
                let _ = send_relay_frame(
                    ws,
                    &RelayFrame::DisconnectPeer {
                        peer_id: peer_id.to_owned(),
                    },
                );
                return;
            }
            if !peer.rate_limiter.allow(Instant::now()) {
                let err_ev = RemoteEvent::CommandResult {
                    request_id: String::new(),
                    ok: false,
                    code: Some("RATE_LIMITED".to_owned()),
                    message: Some("Too many remote commands".to_owned()),
                    created_id: None,
                };
                send_encrypted_event(ws, &mut rt.last_error, peer_id, &mut peer.session, &err_ev);
                rt.peers
                    .insert(peer_id.to_owned(), PeerState::Established(peer));
                return;
            }
            if let Ok(cmd) = serde_json::from_slice::<RemoteCommand>(&plaintext) {
                // A workspace action is the window's to carry out; it answers
                // through `BridgeControl::WorkspaceReply`.
                if let Some(action) = RemoteWorkspaceAction::from_command(&cmd)
                    .filter(|_| check_command_permission(rt.settings.permission_mode, &cmd).is_ok())
                {
                    let _ = event_tx.send(BridgeEvent::WorkspaceRequest(RemoteWorkspaceRequest {
                        peer_id: peer_id.to_owned(),
                        client_id: peer.client_id,
                        device_name: peer.device_name.clone(),
                        request_id: cmd.request_id().unwrap_or_default().to_owned(),
                        action,
                    }));
                    rt.peers
                        .insert(peer_id.to_owned(), PeerState::Established(peer));
                    return;
                }
                let (events, audit) = execute_remote_command_with_redaction(
                    &cmd,
                    rt.settings.permission_mode,
                    rt.settings.redact_secrets,
                    &rt.snapshot,
                    &rt.layout,
                    &peer.client_id.to_string(),
                    &peer.device_name,
                    &mut peer.subscribed_sessions,
                    &mut peer.last_terminal_fingerprints,
                    target_host,
                );
                if let RemoteCommand::SendPrompt {
                    session_id, text, ..
                } = &cmd
                {
                    if events
                        .iter()
                        .any(|ev| matches!(ev, RemoteEvent::CommandResult { ok: true, .. }))
                    {
                        let _ = event_tx.send(BridgeEvent::PromptSent {
                            session_id: *session_id,
                            prompt: text.trim().to_owned(),
                        });
                    }
                }
                for ev in events {
                    send_encrypted_event(ws, &mut rt.last_error, peer_id, &mut peer.session, &ev);
                }
                if let Some(entry) = audit {
                    let _ = append_audit_entry(&rt.data_file, &entry);
                    let _ = event_tx.send(BridgeEvent::AuditLogged(entry));
                }
            } else {
                let (event, entry) =
                    refuse_unreadable_command(&plaintext, &peer.client_id, &peer.device_name);
                send_encrypted_event(ws, &mut rt.last_error, peer_id, &mut peer.session, &event);
                rt.record_audit(event_tx, entry);
            }
            rt.peers
                .insert(peer_id.to_owned(), PeerState::Established(peer));
        }
        // A phone from before this connection. Its keys went with the old one,
        // so it is told to come back and make new ones; dropping its frames in
        // silence left it on "connected" with nothing it did arriving.
        None => {
            let _ = send_relay_frame(
                ws,
                &RelayFrame::DisconnectPeer {
                    peer_id: peer_id.to_owned(),
                },
            );
        }
    }
}

/// The answer to a command this host cannot read, and its audit entry. Dropping
/// it in silence is how every choice made on a phone went missing with nothing
/// to see on either side (change 396). Only the command's type is logged: the
/// rest may hold what the person typed.
pub(crate) fn refuse_unreadable_command(
    plaintext: &[u8],
    client_id: &Uuid,
    device_name: &str,
) -> (RemoteEvent, AuditEntry) {
    let command: serde_json::Value = serde_json::from_slice(plaintext).unwrap_or_default();
    let field = |name: &str| command[name].as_str().unwrap_or_default();
    let kind: String = field("type")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(40)
        .collect();
    (
        RemoteEvent::CommandResult {
            request_id: field("request_id").to_owned(),
            ok: false,
            code: Some("UNREADABLE_COMMAND".to_owned()),
            message: Some(
                tr("Mac の Operon がこの操作を読み取れませんでした。Mac とこの端末の Operon を、どちらも最新版にしてください。")
                    .to_owned(),
            ),
            created_id: None,
        },
        AuditEntry {
            timestamp: crate::now(),
            client_id: client_id.to_string(),
            device_name: device_name.to_owned(),
            action: "unreadable_command".to_owned(),
            target_session: None,
            allowed: false,
            detail: format!("Could not read a command of type {kind:?}"),
        },
    )
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_remote_command(
    command: &RemoteCommand,
    mode: RemotePermissionMode,
    snapshot: &AgentSnapshot,
    layout: &RemoteLayout,
    client_id: &str,
    device_name: &str,
    subscribed_sessions: &mut HashSet<Uuid>,
    last_terminal_fingerprints: &mut HashMap<Uuid, u64>,
    target_host: &mut dyn RemoteTargetHost,
) -> (Vec<RemoteEvent>, Option<AuditEntry>) {
    execute_remote_command_with_redaction(
        command,
        mode,
        true,
        snapshot,
        layout,
        client_id,
        device_name,
        subscribed_sessions,
        last_terminal_fingerprints,
        target_host,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_remote_command_with_redaction(
    command: &RemoteCommand,
    mode: RemotePermissionMode,
    redact_secrets: bool,
    snapshot: &AgentSnapshot,
    layout: &RemoteLayout,
    client_id: &str,
    device_name: &str,
    subscribed_sessions: &mut HashSet<Uuid>,
    last_terminal_fingerprints: &mut HashMap<Uuid, u64>,
    target_host: &mut dyn RemoteTargetHost,
) -> (Vec<RemoteEvent>, Option<AuditEntry>) {
    if let Err((code, msg)) = check_command_permission(mode, command) {
        let req_id = command.request_id().unwrap_or_default().to_owned();
        let audit = AuditEntry {
            timestamp: crate::now(),
            client_id: client_id.to_owned(),
            device_name: device_name.to_owned(),
            action: command.action_name().to_owned(),
            target_session: command.target_session_id().map(|id| id.to_string()),
            allowed: false,
            detail: msg.to_owned(),
        };
        return (
            vec![RemoteEvent::CommandResult {
                request_id: req_id,
                ok: false,
                code: Some(code.to_owned()),
                message: Some(msg.to_owned()),
                created_id: None,
            }],
            Some(audit),
        );
    }

    match command {
        RemoteCommand::Ping { ts } => (vec![RemoteEvent::Pong { ts: *ts }], None),
        RemoteCommand::GetSnapshot { request_id } => (
            vec![snapshot_event(
                Some(request_id.clone()),
                mode,
                snapshot,
                layout,
            )],
            None,
        ),
        RemoteCommand::GetWaitingInbox { request_id } => {
            let items = build_waiting_inbox(snapshot, layout, redact_secrets, target_host);
            (
                vec![RemoteEvent::WaitingInbox {
                    request_id: Some(request_id.clone()),
                    items,
                }],
                None,
            )
        }
        RemoteCommand::GetSessionDetail {
            request_id,
            session_id,
            tail_lines,
        } => {
            let Some(entry) = resolve_session_tmux(snapshot, *session_id) else {
                let audit = AuditEntry {
                    timestamp: crate::now(),
                    client_id: client_id.to_owned(),
                    device_name: device_name.to_owned(),
                    action: "get_session_detail".to_owned(),
                    target_session: Some(session_id.to_string()),
                    allowed: false,
                    detail: "Unknown or inactive session_id".to_owned(),
                };
                return (
                    vec![RemoteEvent::CommandResult {
                        request_id: request_id.clone(),
                        ok: false,
                        code: Some("SESSION_NOT_FOUND".to_owned()),
                        message: Some("Session not found in managed workspace".to_owned()),
                        created_id: None,
                    }],
                    Some(audit),
                );
            };
            let capped_lines = (*tail_lines).clamp(1, REMOTE_MAX_TAIL_LINES);
            let capture = target_host.capture_with_cursor(&entry.target()).ok();
            let (preview, tail) = if let Some(cap) = capture {
                let sanitized = maybe_redact(&cap.output, redact_secrets);
                // The parser reads a line by its first glyph, and a coloured
                // pane puts an escape in front of it.
                let conv =
                    read_conversation_preview(&entry.agent, &crate::strip_ansi_codes(&sanitized));
                let preview = if conv.is_empty() {
                    None
                } else {
                    Some(ConversationPreviewDto {
                        user: conv.request,
                        assistant: conv.reply,
                    })
                };
                let tail = tail_last_lines_utf8(&sanitized, capped_lines, MAX_DETAIL_TAIL_BYTES);
                (preview, tail)
            } else {
                (None, String::new())
            };
            let diff_summary = target_host
                .diff_summary(&entry.folder)
                .map(|d| maybe_redact(&d, redact_secrets));
            (
                vec![RemoteEvent::SessionDetail {
                    request_id: request_id.clone(),
                    session_id: *session_id,
                    preview,
                    tail,
                    diff_summary,
                }],
                None,
            )
        }
        RemoteCommand::SubscribeTerminal {
            request_id,
            session_id,
        } => {
            let Some(entry) = resolve_session_tmux(snapshot, *session_id) else {
                return (
                    vec![RemoteEvent::CommandResult {
                        request_id: request_id.clone(),
                        ok: false,
                        code: Some("SESSION_NOT_FOUND".to_owned()),
                        message: Some("Session not found in managed workspace".to_owned()),
                        created_id: None,
                    }],
                    None,
                );
            };
            subscribed_sessions.insert(*session_id);
            let mut events = vec![RemoteEvent::CommandResult {
                request_id: request_id.clone(),
                ok: true,
                code: None,
                message: None,
                created_id: None,
            }];
            if let Ok(cap) = target_host.capture_with_cursor(&entry.target()) {
                let sanitized = maybe_redact(&cap.output, redact_secrets);
                let prepared = prepare_sanitized_terminal_output_with_meta(&sanitized);
                let alternate_screen = cap.cursor.is_some_and(|c| c.mouse.alternate);
                let fp =
                    terminal_frame_fingerprint(&prepared.output, alternate_screen, &entry.state);
                let digest = extract_agent_digest(
                    &entry.agent,
                    &entry.state,
                    digest_input_slice(&sanitized),
                );
                last_terminal_fingerprints.insert(*session_id, fp);
                events.push(build_terminal_frame_event(
                    *session_id,
                    fp,
                    prepared,
                    cap.cursor.map(|c| (c.x, c.y)),
                    digest,
                    alternate_screen,
                ));
            }
            (events, None)
        }
        RemoteCommand::GetTerminalHistory {
            request_id,
            session_id,
            before_line,
        } => {
            let Some(entry) = resolve_session_tmux(snapshot, *session_id) else {
                return (
                    vec![RemoteEvent::CommandResult {
                        request_id: request_id.clone(),
                        ok: false,
                        code: Some("SESSION_NOT_FOUND".to_owned()),
                        message: Some("Session not found in managed workspace".to_owned()),
                        created_id: None,
                    }],
                    None,
                );
            };
            match target_host.capture_with_cursor(&entry.target()) {
                Ok(cap) => {
                    let (output, has_more, omitted_lines, total_lines) =
                        prepare_terminal_history_chunk(&cap.output, redact_secrets, *before_line);
                    (
                        vec![RemoteEvent::TerminalHistory {
                            request_id: request_id.clone(),
                            session_id: *session_id,
                            output,
                            has_more,
                            omitted_lines,
                            total_lines,
                        }],
                        None,
                    )
                }
                Err(err) => (
                    vec![RemoteEvent::CommandResult {
                        request_id: request_id.clone(),
                        ok: false,
                        code: Some("EXECUTION_FAILED".to_owned()),
                        message: Some(err.to_string()),
                        created_id: None,
                    }],
                    None,
                ),
            }
        }
        RemoteCommand::UnsubscribeTerminal {
            request_id,
            session_id,
        } => {
            subscribed_sessions.remove(session_id);
            last_terminal_fingerprints.remove(session_id);
            (
                vec![RemoteEvent::CommandResult {
                    request_id: request_id.clone(),
                    ok: true,
                    code: None,
                    message: None,
                    created_id: None,
                }],
                None,
            )
        }
        RemoteCommand::SendPrompt {
            request_id,
            session_id,
            text,
        } => {
            let trimmed = text.trim();
            if trimmed.is_empty() || text.len() > REMOTE_MAX_PROMPT_BYTES {
                return (
                    vec![RemoteEvent::CommandResult {
                        request_id: request_id.clone(),
                        ok: false,
                        code: Some("INVALID_INPUT".to_owned()),
                        message: Some("Prompt must be 1..=16384 bytes".to_owned()),
                        created_id: None,
                    }],
                    Some(AuditEntry {
                        timestamp: crate::now(),
                        client_id: client_id.to_owned(),
                        device_name: device_name.to_owned(),
                        action: "send_prompt".to_owned(),
                        target_session: Some(session_id.to_string()),
                        allowed: false,
                        detail: "Rejected empty or oversized prompt".to_owned(),
                    }),
                );
            }
            let Some(entry) = resolve_session_tmux(snapshot, *session_id) else {
                return session_not_found_with_audit(
                    request_id,
                    *session_id,
                    "send_prompt",
                    client_id,
                    device_name,
                );
            };
            if !mode.allows_full_control() {
                if is_plain_terminal(&entry.agent) {
                    return (
                        vec![RemoteEvent::CommandResult {
                            request_id: request_id.clone(),
                            ok: false,
                            code: Some("PERMISSION_DENIED".to_owned()),
                            message: Some(
                                tr("フル操作が有効でないため、ターミナルには送信できません。")
                                    .to_owned(),
                            ),
                            created_id: None,
                        }],
                        Some(AuditEntry {
                            timestamp: crate::now(),
                            client_id: client_id.to_owned(),
                            device_name: device_name.to_owned(),
                            action: "send_prompt".to_owned(),
                            target_session: Some(session_id.to_string()),
                            allowed: false,
                            detail: "Denied send_prompt on plain terminal without full_control"
                                .to_owned(),
                        }),
                    );
                }
                let has_forbidden_control = trimmed
                    .bytes()
                    .any(|b| matches!(b, 0x00..=0x08 | 0x0b..=0x0c | 0x0d..=0x1f | 0x7f));
                if has_forbidden_control {
                    return (
                        vec![RemoteEvent::CommandResult {
                            request_id: request_id.clone(),
                            ok: false,
                            code: Some("INVALID_INPUT".to_owned()),
                            message: Some(
                                "Control characters are not allowed in chat_and_approve mode"
                                    .to_owned(),
                            ),
                            created_id: None,
                        }],
                        Some(AuditEntry {
                            timestamp: crate::now(),
                            client_id: client_id.to_owned(),
                            device_name: device_name.to_owned(),
                            action: "send_prompt".to_owned(),
                            target_session: Some(session_id.to_string()),
                            allowed: false,
                            detail: "Rejected control characters in chat_and_approve send_prompt"
                                .to_owned(),
                        }),
                    );
                }
            }
            let result = target_host
                .capture_with_cursor(&entry.target())
                .and_then(|screen| {
                    reply_inputs(&entry.agent, &screen.output, &entry.state, trimmed)
                        .map_err(|reason| anyhow!(reason))
                })
                .map(|mut inputs| {
                    if !mode.allows_full_control() && trimmed.contains('\n') {
                        for input in &mut inputs {
                            if let TerminalInput::Text(t) = input {
                                *input = TerminalInput::Paste(strip_paste_end(t));
                            }
                        }
                    }
                    inputs
                })
                .and_then(|inputs| target_host.send_input(&entry.target(), &inputs));
            command_outcome_with_audit(
                request_id,
                *session_id,
                "send_prompt",
                client_id,
                device_name,
                format!("Sent prompt ({} bytes)", trimmed.len()),
                result,
            )
        }
        RemoteCommand::SendApproval {
            request_id,
            session_id,
            action,
        } => {
            let Some(entry) = resolve_session_tmux(snapshot, *session_id) else {
                return session_not_found_with_audit(
                    request_id,
                    *session_id,
                    "send_approval",
                    client_id,
                    device_name,
                );
            };
            // Read again now: the screen the client chose from may be gone.
            let result = target_host
                .capture_with_cursor(&entry.target())
                .and_then(|screen| {
                    approval_inputs(&entry.agent, &screen.output, &entry.state, *action)
                        .map_err(|reason| anyhow!(reason))
                })
                .and_then(|inputs| target_host.send_input(&entry.target(), &inputs));
            command_outcome_with_audit(
                request_id,
                *session_id,
                "send_approval",
                client_id,
                device_name,
                format!("Sent approval action {}", action.label()),
                result,
            )
        }
        RemoteCommand::SendRawInput {
            request_id,
            session_id,
            data,
            paste,
        } => {
            if data.is_empty() || data.len() > REMOTE_MAX_RAW_BYTES {
                return (
                    vec![RemoteEvent::CommandResult {
                        request_id: request_id.clone(),
                        ok: false,
                        code: Some("INVALID_INPUT".to_owned()),
                        message: Some("Raw input must be 1..=4096 bytes".to_owned()),
                        created_id: None,
                    }],
                    Some(AuditEntry {
                        timestamp: crate::now(),
                        client_id: client_id.to_owned(),
                        device_name: device_name.to_owned(),
                        action: "send_raw_input".to_owned(),
                        target_session: Some(session_id.to_string()),
                        allowed: false,
                        detail: "Rejected empty or oversized raw input".to_owned(),
                    }),
                );
            }
            let Some(entry) = resolve_session_tmux(snapshot, *session_id) else {
                return session_not_found_with_audit(
                    request_id,
                    *session_id,
                    "send_raw_input",
                    client_id,
                    device_name,
                );
            };
            if *paste {
                let cleaned = crate::terminal::engine::strip_paste_end(data);
                if cleaned.is_empty() {
                    return (
                        vec![RemoteEvent::CommandResult {
                            request_id: request_id.clone(),
                            ok: true,
                            code: None,
                            message: None,
                            created_id: None,
                        }],
                        Some(AuditEntry {
                            timestamp: crate::now(),
                            client_id: client_id.to_owned(),
                            device_name: device_name.to_owned(),
                            action: "send_raw_input".to_owned(),
                            target_session: Some(session_id.to_string()),
                            allowed: true,
                            detail: "Ignored empty paste after stripping paste-end".to_owned(),
                        }),
                    );
                }
                let result =
                    target_host.send_input(&entry.target(), &[TerminalInput::Paste(cleaned)]);
                return command_outcome_with_audit(
                    request_id,
                    *session_id,
                    "send_raw_input",
                    client_id,
                    device_name,
                    format!("Sent pasted input ({} bytes)", data.len()),
                    result,
                );
            }
            let inputs = raw_input_to_terminal_inputs(data);
            let result = target_host.send_input(&entry.target(), &inputs);
            command_outcome_with_audit(
                request_id,
                *session_id,
                "send_raw_input",
                client_id,
                device_name,
                format!("Sent raw input ({} bytes)", data.len()),
                result,
            )
        }
        RemoteCommand::CreateSession { request_id, .. }
        | RemoteCommand::CreateGroup { request_id, .. }
        | RemoteCommand::AddProject { request_id, .. }
        | RemoteCommand::SetSessionArchived { request_id, .. }
        | RemoteCommand::StopSession { request_id, .. }
        | RemoteCommand::RestartSession { request_id, .. }
        | RemoteCommand::RenameSession { request_id, .. }
        | RemoteCommand::RefreshUsage { request_id }
        | RemoteCommand::RefreshModels { request_id } => (
            vec![RemoteEvent::CommandResult {
                request_id: request_id.clone(),
                ok: false,
                code: Some("UNSUPPORTED".to_owned()),
                message: Some("Workspace actions are carried out by the window".to_owned()),
                created_id: None,
            }],
            None,
        ),
        RemoteCommand::ResizeTerminal {
            request_id,
            session_id,
            cols,
            rows,
        } => {
            let Some(entry) = resolve_session_tmux(snapshot, *session_id) else {
                return session_not_found_with_audit(
                    request_id,
                    *session_id,
                    "resize_terminal",
                    client_id,
                    device_name,
                );
            };
            let clamped = ((*cols).clamp(40, 300), (*rows).clamp(10, 120));
            let result = target_host.resize(&entry.tmux_name, clamped);
            command_outcome_with_audit(
                request_id,
                *session_id,
                "resize_terminal",
                client_id,
                device_name,
                format!("Resized terminal to {}x{}", clamped.0, clamped.1),
                result,
            )
        }
        RemoteCommand::ScrollTerminal {
            request_id,
            session_id,
            lines,
        } => {
            let Some(entry) = resolve_session_tmux(snapshot, *session_id) else {
                return (
                    vec![RemoteEvent::CommandResult {
                        request_id: request_id.clone(),
                        ok: false,
                        code: Some("SESSION_NOT_FOUND".to_owned()),
                        message: Some("Session not found in managed workspace".to_owned()),
                        created_id: None,
                    }],
                    None,
                );
            };
            let event = match target_host.capture_with_cursor(&entry.target()) {
                Ok(cap) => {
                    let inputs = cap
                        .cursor
                        .map(|c| remote_scroll_inputs(c.mouse, *lines, c.pane_rows))
                        .unwrap_or_default();
                    if inputs.is_empty() {
                        RemoteEvent::CommandResult {
                            request_id: request_id.clone(),
                            ok: true,
                            code: None,
                            message: None,
                            created_id: None,
                        }
                    } else {
                        match target_host.send_input(&entry.target(), &inputs) {
                            Ok(()) => RemoteEvent::CommandResult {
                                request_id: request_id.clone(),
                                ok: true,
                                code: None,
                                message: None,
                                created_id: None,
                            },
                            Err(err) => RemoteEvent::CommandResult {
                                request_id: request_id.clone(),
                                ok: false,
                                code: Some("EXECUTION_FAILED".to_owned()),
                                message: Some(err.to_string()),
                                created_id: None,
                            },
                        }
                    }
                }
                Err(err) => RemoteEvent::CommandResult {
                    request_id: request_id.clone(),
                    ok: false,
                    code: Some("EXECUTION_FAILED".to_owned()),
                    message: Some(err.to_string()),
                    created_id: None,
                },
            };
            (vec![event], None)
        }
        RemoteCommand::ReadRemoteFile {
            request_id,
            session_id,
            path,
            offset,
            max_bytes,
        } => {
            let Some(entry) = resolve_session_tmux(snapshot, *session_id) else {
                return session_not_found_with_audit(
                    request_id,
                    *session_id,
                    "read_remote_file",
                    client_id,
                    device_name,
                );
            };
            if entry.project_id == UNSORTED_PROJECT_ID {
                let (code, message) = forbidden_remote_path_err();
                return (
                    vec![RemoteEvent::CommandResult {
                        request_id: request_id.clone(),
                        ok: false,
                        code: Some(code.to_owned()),
                        message: Some(message),
                        created_id: None,
                    }],
                    Some(AuditEntry {
                        timestamp: crate::now(),
                        client_id: client_id.to_owned(),
                        device_name: device_name.to_owned(),
                        action: "read_remote_file".to_owned(),
                        target_session: Some(session_id.to_string()),
                        allowed: false,
                        detail: "Denied remote file read for unsorted session".to_owned(),
                    }),
                );
            }
            let req = RemoteFileReadRequest {
                request_id,
                session_id: *session_id,
                session_folder: &entry.folder,
                path,
                offset: *offset,
                max_bytes: *max_bytes,
                redact_secrets,
            };
            match target_host.read_remote_file(req) {
                Ok(event) => {
                    let audit = (*offset == 0).then(|| AuditEntry {
                        timestamp: crate::now(),
                        client_id: client_id.to_owned(),
                        device_name: device_name.to_owned(),
                        action: "read_remote_file".to_owned(),
                        target_session: Some(session_id.to_string()),
                        allowed: true,
                        detail: format!("Read remote file {}", sanitize_audit_path(path)),
                    });
                    (vec![event], audit)
                }
                Err((code, message)) => {
                    let safe_path = sanitize_audit_path(path);
                    (
                        vec![RemoteEvent::CommandResult {
                            request_id: request_id.clone(),
                            ok: false,
                            code: Some(code.to_owned()),
                            message: Some(message),
                            created_id: None,
                        }],
                        Some(AuditEntry {
                            timestamp: crate::now(),
                            client_id: client_id.to_owned(),
                            device_name: device_name.to_owned(),
                            action: "read_remote_file".to_owned(),
                            target_session: Some(session_id.to_string()),
                            allowed: false,
                            detail: format!("Denied remote file {safe_path} ({code})"),
                        }),
                    )
                }
            }
        }
        RemoteCommand::ListSessionFiles {
            request_id,
            session_id,
            query,
        } => {
            let Some(entry) = resolve_session_tmux(snapshot, *session_id) else {
                return session_not_found_with_audit(
                    request_id,
                    *session_id,
                    "list_session_files",
                    client_id,
                    device_name,
                );
            };
            if entry.project_id == UNSORTED_PROJECT_ID {
                let (code, message) = forbidden_remote_path_err();
                return (
                    vec![RemoteEvent::CommandResult {
                        request_id: request_id.clone(),
                        ok: false,
                        code: Some(code.to_owned()),
                        message: Some(message),
                        created_id: None,
                    }],
                    Some(AuditEntry {
                        timestamp: crate::now(),
                        client_id: client_id.to_owned(),
                        device_name: device_name.to_owned(),
                        action: "list_session_files".to_owned(),
                        target_session: Some(session_id.to_string()),
                        allowed: false,
                        detail: "Denied session file listing for unsorted session".to_owned(),
                    }),
                );
            }
            match target_host.list_session_files(
                request_id,
                *session_id,
                &entry.folder,
                query.as_deref(),
            ) {
                Ok(event) => (vec![event], None),
                Err((code, message)) => (
                    vec![RemoteEvent::CommandResult {
                        request_id: request_id.clone(),
                        ok: false,
                        code: Some(code.to_owned()),
                        message: Some(message),
                        created_id: None,
                    }],
                    Some(AuditEntry {
                        timestamp: crate::now(),
                        client_id: client_id.to_owned(),
                        device_name: device_name.to_owned(),
                        action: "list_session_files".to_owned(),
                        target_session: Some(session_id.to_string()),
                        allowed: false,
                        detail: format!("Denied session file listing ({code})"),
                    }),
                ),
            }
        }
    }
}

fn session_not_found_with_audit(
    request_id: &str,
    session_id: Uuid,
    action: &str,
    client_id: &str,
    device_name: &str,
) -> (Vec<RemoteEvent>, Option<AuditEntry>) {
    (
        vec![RemoteEvent::CommandResult {
            request_id: request_id.to_owned(),
            ok: false,
            code: Some("SESSION_NOT_FOUND".to_owned()),
            message: Some("Session not found in managed workspace".to_owned()),
            created_id: None,
        }],
        Some(AuditEntry {
            timestamp: crate::now(),
            client_id: client_id.to_owned(),
            device_name: device_name.to_owned(),
            action: action.to_owned(),
            target_session: Some(session_id.to_string()),
            allowed: false,
            detail: "Rejected unknown session_id".to_owned(),
        }),
    )
}

fn command_outcome_with_audit(
    request_id: &str,
    session_id: Uuid,
    action: &str,
    client_id: &str,
    device_name: &str,
    detail: String,
    result: Result<()>,
) -> (Vec<RemoteEvent>, Option<AuditEntry>) {
    match result {
        Ok(()) => (
            vec![RemoteEvent::CommandResult {
                request_id: request_id.to_owned(),
                ok: true,
                code: None,
                message: None,
                created_id: None,
            }],
            Some(AuditEntry {
                timestamp: crate::now(),
                client_id: client_id.to_owned(),
                device_name: device_name.to_owned(),
                action: action.to_owned(),
                target_session: Some(session_id.to_string()),
                allowed: true,
                detail,
            }),
        ),
        Err(err) => (
            vec![RemoteEvent::CommandResult {
                request_id: request_id.to_owned(),
                ok: false,
                code: Some("EXECUTION_FAILED".to_owned()),
                message: Some(err.to_string()),
                created_id: None,
            }],
            Some(AuditEntry {
                timestamp: crate::now(),
                client_id: client_id.to_owned(),
                device_name: device_name.to_owned(),
                action: action.to_owned(),
                target_session: Some(session_id.to_string()),
                allowed: false,
                detail: format!("{detail} (failed: {err})"),
            }),
        ),
    }
}

pub(crate) fn raw_capture_cache_hash(
    output: &str,
    state: &str,
    agent: &str,
    alternate_screen: bool,
    cursor: Option<(u16, u16)>,
    redact_secrets: bool,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    output.hash(&mut hasher);
    state.hash(&mut hasher);
    agent.hash(&mut hasher);
    alternate_screen.hash(&mut hasher);
    cursor.hash(&mut hasher);
    redact_secrets.hash(&mut hasher);
    hasher.finish()
}

fn poll_subscribed_terminals(
    rt: &mut BridgeRuntime,
    ws: &mut RelaySocket,
    target_host: &mut dyn RemoteTargetHost,
) {
    let mut subscriptions: HashSet<Uuid> = HashSet::new();
    for peer in rt.peers.values() {
        if let PeerState::Established(est) = peer {
            subscriptions.extend(est.subscribed_sessions.iter().copied());
        }
    }
    if subscriptions.is_empty() {
        rt.last_raw_captures
            .retain(|_, v| v.captured_at.elapsed() < Duration::from_secs(5));
        return;
    }
    rt.last_raw_captures.retain(|id, v| {
        subscriptions.contains(id) || v.captured_at.elapsed() < Duration::from_secs(5)
    });
    let mut changed_sessions: Vec<Uuid> = Vec::new();
    for session_id in &subscriptions {
        let Some(entry) = resolve_session_tmux(&rt.snapshot, *session_id) else {
            continue;
        };
        let Ok(cap) = target_host.capture_with_cursor_shallow(&entry.target()) else {
            continue;
        };
        let alternate_screen = cap.cursor.is_some_and(|c| c.mouse.alternate);
        let cursor = cap.cursor.map(|c| (c.x, c.y));
        let raw_hash = raw_capture_cache_hash(
            &cap.output,
            &entry.state,
            &entry.agent,
            alternate_screen,
            cursor,
            rt.settings.redact_secrets,
        );
        if let Some(existing) = rt.last_raw_captures.get_mut(session_id) {
            if existing.raw_hash == raw_hash {
                existing.captured_at = Instant::now();
                changed_sessions.push(*session_id);
                continue;
            }
        }
        let sanitized = maybe_redact(&cap.output, rt.settings.redact_secrets);
        let prepared = prepare_sanitized_terminal_output_with_meta(&sanitized);
        let fp = terminal_frame_fingerprint(&prepared.output, alternate_screen, &entry.state);
        let digest =
            extract_agent_digest(&entry.agent, &entry.state, digest_input_slice(&sanitized));
        rt.last_raw_captures.insert(
            *session_id,
            RawCaptureCacheEntry {
                raw_hash,
                fp,
                prepared,
                cursor,
                alternate_screen,
                state: entry.state.clone(),
                digest,
                captured_at: Instant::now(),
            },
        );
        changed_sessions.push(*session_id);
    }
    for (peer_id, peer) in &mut rt.peers {
        let PeerState::Established(est) = peer else {
            continue;
        };
        for &session_id in &changed_sessions {
            if !est.subscribed_sessions.contains(&session_id) {
                continue;
            }
            let Some(cached) = rt.last_raw_captures.get(&session_id) else {
                continue;
            };
            if est.last_terminal_fingerprints.get(&session_id) == Some(&cached.fp) {
                continue;
            }
            est.last_terminal_fingerprints.insert(session_id, cached.fp);
            let ev = build_terminal_frame_event(
                session_id,
                cached.fp,
                cached.prepared.clone(),
                cached.cursor,
                cached.digest.clone(),
                cached.alternate_screen,
            );
            send_encrypted_event(ws, &mut rt.last_error, peer_id, &mut est.session, &ev);
        }
    }
}

fn maybe_redact(text: &str, redact_secrets: bool) -> String {
    if redact_secrets {
        redact_remote_secrets(text)
    } else {
        text.to_owned()
    }
}

pub(crate) fn build_waiting_inbox(
    snapshot: &AgentSnapshot,
    layout: &RemoteLayout,
    redact_secrets: bool,
    target_host: &mut dyn RemoteTargetHost,
) -> Vec<WaitingInboxItemDto> {
    build_waiting_inbox_with_cache(snapshot, layout, redact_secrets, target_host, None)
}

fn build_waiting_inbox_with_cache(
    snapshot: &AgentSnapshot,
    layout: &RemoteLayout,
    redact_secrets: bool,
    target_host: &mut dyn RemoteTargetHost,
    cache: Option<&HashMap<Uuid, RawCaptureCacheEntry>>,
) -> Vec<WaitingInboxItemDto> {
    let mut items = Vec::new();
    for entry in &snapshot.sessions {
        if layout.archived_sessions.contains(&entry.id) {
            continue;
        }
        if !entry.state.eq_ignore_ascii_case("waiting")
            && !entry.state.eq_ignore_ascii_case("blocked")
        {
            continue;
        }
        let project_name = snapshot
            .projects
            .iter()
            .find(|p| p.id == entry.project_id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Workspace".to_owned());
        let digest = cache
            .and_then(|map| map.get(&entry.id))
            .filter(|c| c.captured_at.elapsed() < Duration::from_secs(2) && c.state == entry.state)
            .map(|c| c.digest.clone())
            .unwrap_or_else(|| {
                target_host
                    .capture_with_cursor_shallow(&entry.target())
                    .ok()
                    .and_then(|cap| {
                        let sanitized = maybe_redact(&cap.output, redact_secrets);
                        extract_agent_digest(
                            &entry.agent,
                            &entry.state,
                            digest_input_slice(&sanitized),
                        )
                    })
            });
        let (summary, pending_prompt) = match digest {
            Some(d) => (d.waiting_summary, d.pending_prompt),
            None => (None, None),
        };
        items.push(WaitingInboxItemDto {
            session_id: entry.id,
            project_id: entry.project_id,
            project_name,
            session_name: entry.name.clone(),
            agent: entry.agent.clone(),
            state: entry.state.clone(),
            summary,
            pending_prompt,
        });
    }
    items
}

fn broadcast_waiting_inbox(
    rt: &mut BridgeRuntime,
    ws: &mut RelaySocket,
    target_host: &mut dyn RemoteTargetHost,
) {
    let has_established = rt
        .peers
        .values()
        .any(|peer| matches!(peer, PeerState::Established(_)));
    if !has_established {
        return;
    }
    let items = build_waiting_inbox_with_cache(
        &rt.snapshot,
        &rt.layout,
        rt.settings.redact_secrets,
        target_host,
        Some(&rt.last_raw_captures),
    );
    let ev = RemoteEvent::WaitingInbox {
        request_id: None,
        items,
    };
    for (peer_id, peer) in &mut rt.peers {
        if let PeerState::Established(est) = peer {
            send_encrypted_event(ws, &mut rt.last_error, peer_id, &mut est.session, &ev);
        }
    }
}

/// Answers the client that asked for a workspace action with the window's
/// reply, and records it in the audit log.
fn answer_workspace_request(
    rt: &mut BridgeRuntime,
    ws: &mut RelaySocket,
    event_tx: &Sender<BridgeEvent>,
    request: &RemoteWorkspaceRequest,
    result: std::result::Result<Option<Uuid>, String>,
) {
    let (action, target) = match &request.action {
        RemoteWorkspaceAction::CreateSession {
            project_id, agent, ..
        } => ("create_session", format!("{agent} in {project_id}")),
        RemoteWorkspaceAction::CreateGroup { name } => ("create_group", name.clone()),
        RemoteWorkspaceAction::AddProject { path, .. } => ("add_project", path.clone()),
        RemoteWorkspaceAction::SetSessionArchived {
            session_id,
            archived,
        } => (
            "set_session_archived",
            format!("{session_id} archived={archived}"),
        ),
        RemoteWorkspaceAction::StopSession { session_id } => {
            ("stop_session", session_id.to_string())
        }
        RemoteWorkspaceAction::RestartSession { session_id } => {
            ("restart_session", session_id.to_string())
        }
        RemoteWorkspaceAction::RenameSession { session_id, .. } => {
            ("rename_session", session_id.to_string())
        }
        RemoteWorkspaceAction::RefreshUsage => ("refresh_usage", "usage".to_owned()),
        RemoteWorkspaceAction::RefreshModels => ("refresh_models", "models".to_owned()),
    };
    let event = match &result {
        Ok(created_id) => RemoteEvent::CommandResult {
            request_id: request.request_id.clone(),
            ok: true,
            code: None,
            message: None,
            created_id: *created_id,
        },
        Err(message) => RemoteEvent::CommandResult {
            request_id: request.request_id.clone(),
            ok: false,
            code: Some("EXECUTION_FAILED".to_owned()),
            message: Some(message.clone()),
            created_id: None,
        },
    };
    if let Some(PeerState::Established(peer)) = rt.peers.get_mut(&request.peer_id) {
        if peer.client_id == request.client_id {
            send_encrypted_event(
                ws,
                &mut rt.last_error,
                &request.peer_id,
                &mut peer.session,
                &event,
            );
        }
    }
    rt.record_audit(
        event_tx,
        AuditEntry {
            timestamp: crate::now(),
            client_id: request.client_id.to_string(),
            device_name: request.device_name.clone(),
            action: action.to_owned(),
            target_session: None,
            allowed: result.is_ok(),
            detail: match &result {
                Ok(_) => target,
                Err(message) => format!("{target} (failed: {message})"),
            },
        },
    );
}

fn broadcast_snapshot(rt: &mut BridgeRuntime, ws: &mut RelaySocket) {
    let ev = snapshot_event(None, rt.settings.permission_mode, &rt.snapshot, &rt.layout);
    for (peer_id, peer) in &mut rt.peers {
        if let PeerState::Established(est) = peer {
            send_encrypted_event(ws, &mut rt.last_error, peer_id, &mut est.session, &ev);
        }
    }
}

/// The snapshot a client draws (change 358): projects in the column's order —
/// any the layout does not list yet keep the store's order after it — with
/// the column's groups and what can be started. A workspace too big for one
/// frame leaves out sessions, never projects (`fit_snapshot_sessions`).
pub(crate) fn snapshot_event(
    request_id: Option<String>,
    permission_mode: RemotePermissionMode,
    snapshot: &AgentSnapshot,
    layout: &RemoteLayout,
) -> RemoteEvent {
    let mut projects: Vec<&AgentProject> = snapshot.projects.iter().collect();
    projects.sort_by_key(|project| {
        layout
            .project_order
            .iter()
            .position(|id| *id == project.id)
            .unwrap_or(usize::MAX)
    });
    let sessions = snapshot
        .sessions
        .iter()
        .map(|entry| {
            let mut dto = RemoteSessionEntry::from(entry);
            dto.archived = layout.archived_sessions.contains(&entry.id);
            dto
        })
        .collect();
    let mut event = RemoteEvent::Snapshot {
        request_id,
        permission_mode,
        projects: projects.into_iter().map(Into::into).collect(),
        sessions: Vec::new(),
        groups: layout
            .groups
            .iter()
            .map(|group| RemoteGroupEntry {
                position: None,
                appearance: None,
                ..group.clone()
            })
            .collect(),
        launch_choices: layout.launch_choices.clone(),
        launch_models: layout.launch_models.clone(),
        account_usage: Vec::new(),
    };
    let mut room = REMOTE_MAX_SNAPSHOT_BYTES.saturating_sub(json_len(&event));
    if let RemoteEvent::Snapshot {
        projects,
        groups,
        sessions: kept,
        account_usage,
        ..
    } = &mut event
    {
        // Fit in store order (newest first for retention), then display in
        // the Mac's tab order. A decoration must never displace a session.
        *kept = fit_snapshot_sessions(sessions, &mut room);
        kept.sort_by_key(|session| {
            layout
                .session_order
                .get(&session.id)
                .copied()
                .unwrap_or(usize::MAX)
        });
        for session in kept {
            session.pinned = layout.pinned.contains(&session.id)
                && reserve_bytes(&mut room, r#","pinned":true"#.len());
            session.unread = layout.unread.contains(&session.id)
                && reserve_bytes(&mut room, r#","unread":true"#.len());
        }
        // Send positions as a set. A partial order would move groups past
        // their neighbours on a phone using the legacy fallback.
        let positions = layout
            .groups
            .iter()
            .filter_map(|group| group.position)
            .map(|index| r#","position":"#.len() + json_len(&index))
            .sum();
        if reserve_bytes(&mut room, positions) {
            for (group, source) in groups.iter_mut().zip(&layout.groups) {
                group.position = source.position;
            }
        }
        // Lightweight marks and colors go before account usage so large usage
        // payloads cannot strip project or group icons from the snapshot.
        let items = groups.iter_mut().map(|g| (g.id, &mut g.appearance)).chain(
            projects
                .iter_mut()
                .filter(|p| !p.unsorted)
                .map(|p| (p.id, &mut p.appearance)),
        );
        let mut previews = Vec::new();
        for (id, slot) in items {
            let Some(source) = layout.appearances.get(&id) else {
                continue;
            };
            if source.thumbnail.is_none() {
                fit_appearance(slot, source, &mut room);
                continue;
            }
            if source.rgb.is_some() {
                let accent = RemoteAppearance {
                    rgb: source.rgb,
                    ..Default::default()
                };
                fit_appearance(slot, &accent, &mut room);
            }
            previews.push((slot, source));
        }
        // Account usage goes after sessions, flags, positions, and lightweight
        // marks so telemetry can never displace them from the snapshot frame.
        for entry in &layout.account_usage {
            let overhead = if account_usage.is_empty() {
                r#","account_usage":[]"#.len()
            } else {
                1
            };
            let size = json_len(entry).saturating_add(overhead);
            if reserve_bytes(&mut room, size) {
                account_usage.push(entry.clone());
            } else {
                break;
            }
        }
        // The larger previews go last. Keep the accent even when the image
        // would push the encrypted snapshot over the relay's frame limit.
        for (slot, style) in previews {
            fit_appearance(slot, style, &mut room);
        }
    }
    event
}

fn reserve_bytes(room: &mut usize, size: usize) -> bool {
    let Some(remaining) = room.checked_sub(size) else {
        return false;
    };
    *room = remaining;
    true
}

fn fit_appearance(slot: &mut Option<RemoteAppearance>, style: &RemoteAppearance, room: &mut usize) {
    let size = match slot {
        Some(old) => json_len(style).saturating_sub(json_len(old)),
        None => json_len(style).saturating_add(r#","appearance":"#.len()),
    };
    if reserve_bytes(room, size) {
        *slot = Some(style.clone());
    }
}

/// The sessions that fit in `room` bytes of JSON, in the order given. Running
/// ones go first, then those that ended (`lost`, `failed`); within each, open
/// tabs before archived ones and the newest, which the store keeps last, before
/// older ones.
fn fit_snapshot_sessions(
    sessions: Vec<RemoteSessionEntry>,
    room: &mut usize,
) -> Vec<RemoteSessionEntry> {
    let mut by_need: Vec<usize> = (0..sessions.len()).rev().collect();
    by_need.sort_by_key(|&index| {
        let session = &sessions[index];
        let ended = matches!(session.state.as_str(), "lost" | "failed");
        (ended, session.archived)
    });
    let kept: HashSet<usize> = by_need
        .into_iter()
        .take_while(|&index| {
            // One more for the comma between entries.
            let size = json_len(&sessions[index]).saturating_add(1);
            reserve_bytes(room, size)
        })
        .collect();
    sessions
        .into_iter()
        .enumerate()
        .filter_map(|(index, session)| kept.contains(&index).then_some(session))
        .collect()
}

struct ByteCounter(usize);

impl std::io::Write for ByteCounter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.saturating_add(buf.len());
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn json_len<T: Serialize>(value: &T) -> usize {
    let mut counter = ByteCounter(0);
    if serde_json::to_writer(&mut counter, value).is_ok() {
        counter.0
    } else {
        usize::MAX
    }
}

/// Sends `event` to one client. What could not be sent is left in `last_error`
/// for Settings to show: the client has no way to tell that it missed it.
pub(crate) fn send_encrypted_event(
    ws: &mut RelaySocket,
    last_error: &mut Option<String>,
    peer_id: &str,
    session: &mut E2eeSession,
    event: &RemoteEvent,
) {
    let sent = session
        .encrypt_json(event)
        .and_then(|env| Ok(serde_json::to_value(env)?))
        .and_then(|frame| {
            send_relay_frame(
                ws,
                &RelayFrame::PeerFrame {
                    peer_id: peer_id.to_owned(),
                    frame,
                },
            )
        });
    if let Err(err) = sent {
        *last_error = Some(err.to_string());
    }
}

fn disconnect_all_peers(rt: &mut BridgeRuntime, ws: &mut RelaySocket, reason: &str) {
    let peer_ids: Vec<String> = rt.peers.keys().cloned().collect();
    for peer_id in peer_ids {
        if let Some(PeerState::Established(mut est)) = rt.peers.remove(&peer_id) {
            send_encrypted_event(
                ws,
                &mut rt.last_error,
                &peer_id,
                &mut est.session,
                &RemoteEvent::Revoked {
                    reason: reason.to_owned(),
                },
            );
        }
        let _ = send_relay_frame(ws, &RelayFrame::DisconnectPeer { peer_id });
    }
}

fn disconnect_client_by_id(
    rt: &mut BridgeRuntime,
    ws: &mut RelaySocket,
    client_id: Uuid,
    reason: &str,
) {
    let matching: Vec<String> = rt
        .peers
        .iter()
        .filter_map(|(pid, state)| match state {
            PeerState::Established(est) if est.client_id == client_id => Some(pid.clone()),
            PeerState::Pending {
                handshake: pending, ..
            } if pending.client_id == client_id => Some(pid.clone()),
            _ => None,
        })
        .collect();
    for peer_id in matching {
        if let Some(PeerState::Established(mut est)) = rt.peers.remove(&peer_id) {
            send_encrypted_event(
                ws,
                &mut rt.last_error,
                &peer_id,
                &mut est.session,
                &RemoteEvent::Revoked {
                    reason: reason.to_owned(),
                },
            );
        }
        let _ = send_relay_frame(ws, &RelayFrame::DisconnectPeer { peer_id });
    }
}

fn revoke_device_in_settings(settings: &mut RemoteSettings, client_id: Uuid) {
    for device in &mut settings.paired_devices {
        if device.client_id == client_id {
            device.revoked = true;
        }
    }
}

fn upsert_paired_device(devices: &mut Vec<PairedDevice>, device: PairedDevice) {
    if let Some(existing) = devices.iter_mut().find(|d| d.client_id == device.client_id) {
        *existing = device;
    } else {
        devices.push(device);
    }
}

/// What a remote client's keystrokes mean to tmux (change 358). A phone
/// sends what a terminal would write to the pane — text, control characters
/// and escape sequences — and each becomes a tmux key name, so a cursor key is
/// one key rather than Escape followed by the text `[A`. Printable text stays
/// literal, which keeps Japanese and punctuation intact; a sequence no key
/// name spells goes on as its bytes.
pub(crate) fn raw_input_to_terminal_inputs(data: &str) -> Vec<TerminalInput> {
    let mut out = Vec::new();
    let mut text_buf = String::new();
    let flush = |buf: &mut String, out: &mut Vec<TerminalInput>| {
        if !buf.is_empty() {
            out.push(TerminalInput::Text(std::mem::take(buf)));
        }
    };
    let key = |name: String, buf: &mut String, out: &mut Vec<TerminalInput>| {
        flush(buf, out);
        out.push(TerminalInput::Key(name));
    };
    let chars: Vec<char> = data.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        i += 1;
        match ch {
            '\r' => {
                if chars.get(i) == Some(&'\n') {
                    i += 1;
                }
                key("Enter".to_owned(), &mut text_buf, &mut out);
            }
            '\n' => key("Enter".to_owned(), &mut text_buf, &mut out),
            '\t' => key("Tab".to_owned(), &mut text_buf, &mut out),
            '\x7f' | '\x08' => key("BSpace".to_owned(), &mut text_buf, &mut out),
            '\0' => key("C-Space".to_owned(), &mut text_buf, &mut out),
            '\x1b' => {
                let (consumed, input) = escape_sequence_input(&chars[i..]);
                i += consumed;
                flush(&mut text_buf, &mut out);
                out.push(input);
            }
            c if ('\x01'..='\x1a').contains(&c) => {
                let letter = char::from(b'a' + (c as u8) - 1);
                key(format!("C-{letter}"), &mut text_buf, &mut out);
            }
            c if c.is_control() => {
                let mut bytes = [0u8; 4];
                flush(&mut text_buf, &mut out);
                out.push(TerminalInput::Bytes(
                    c.encode_utf8(&mut bytes).as_bytes().to_vec(),
                ));
            }
            c => text_buf.push(c),
        }
    }
    flush(&mut text_buf, &mut out);
    out
}

/// The key an escape sequence spells, and how many characters after the ESC
/// it took. A lone ESC is Escape; ESC and a printable character is that
/// character with Meta; a CSI or SS3 sequence is its cursor, editing or
/// function key, with its modifiers; anything else goes on as raw bytes.
fn escape_sequence_input(rest: &[char]) -> (usize, TerminalInput) {
    let named = |name: &str| TerminalInput::Key(name.to_owned());
    match rest.first() {
        Some('[') => {
            let end = rest
                .iter()
                .skip(1)
                .position(|c| ('\x40'..='\x7e').contains(c))
                .map(|offset| offset + 1);
            let Some(end) = end else {
                return (0, named("Escape"));
            };
            let params: String = rest[1..end].iter().collect();
            let last = rest[end];
            let mut parts = params.split(';');
            let first = parts.next().unwrap_or("");
            let modifier = parts.next().and_then(|m| m.parse::<u8>().ok());
            // CSI-u Shift+Enter: send C-j directly (change 264) without passing
            // through `with_modifier`, which would turn it into `S-C-j`.
            if last == 'u' && first == "13" && modifier == Some(2) {
                return (end + 1, TerminalInput::Key("C-j".to_owned()));
            }
            let base = match (last, first) {
                ('A', _) => Some("Up"),
                ('B', _) => Some("Down"),
                ('C', _) => Some("Right"),
                ('D', _) => Some("Left"),
                ('H', _) => Some("Home"),
                ('F', _) => Some("End"),
                ('Z', _) => Some("BTab"),
                ('~', "1" | "7") => Some("Home"),
                ('~', "2") => Some("IC"),
                ('~', "3") => Some("DC"),
                ('~', "4" | "8") => Some("End"),
                ('~', "5") => Some("PPage"),
                ('~', "6") => Some("NPage"),
                ('~', "15") => Some("F5"),
                ('~', "17") => Some("F6"),
                ('~', "18") => Some("F7"),
                ('~', "19") => Some("F8"),
                ('~', "20") => Some("F9"),
                ('~', "21") => Some("F10"),
                ('~', "23") => Some("F11"),
                ('~', "24") => Some("F12"),
                _ => None,
            };
            let consumed = end + 1;
            match base {
                Some(base) => (consumed, TerminalInput::Key(with_modifier(base, modifier))),
                None => {
                    let mut bytes = vec![0x1b];
                    bytes.extend(rest[..consumed].iter().collect::<String>().bytes());
                    (consumed, TerminalInput::Bytes(bytes))
                }
            }
        }
        Some('O') => match rest.get(1) {
            Some(c @ ('A' | 'B' | 'C' | 'D' | 'H' | 'F' | 'P' | 'Q' | 'R' | 'S')) => {
                let name = match c {
                    'A' => "Up",
                    'B' => "Down",
                    'C' => "Right",
                    'D' => "Left",
                    'H' => "Home",
                    'F' => "End",
                    'P' => "F1",
                    'Q' => "F2",
                    'R' => "F3",
                    _ => "F4",
                };
                (2, named(name))
            }
            _ => (1, TerminalInput::Key("M-O".to_owned())),
        },
        Some(c) if !c.is_control() => (1, TerminalInput::Key(format!("M-{c}"))),
        _ => (0, named("Escape")),
    }
}

/// `base` with the xterm modifier parameter's keys: 2 Shift, 3 Meta, 5 Ctrl
/// and their sums, less one.
fn with_modifier(base: &str, modifier: Option<u8>) -> String {
    let Some(bits) = modifier.and_then(|m| m.checked_sub(1)) else {
        return base.to_owned();
    };
    let mut name = String::new();
    if bits & 4 != 0 {
        name.push_str("C-");
    }
    if bits & 2 != 0 {
        name.push_str("M-");
    }
    if bits & 1 != 0 {
        name.push_str("S-");
    }
    name.push_str(base);
    name
}

fn truncate_head_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

pub(crate) fn trim_trailing_blank_lines(text: &str) -> &str {
    let mut end = text.len();
    loop {
        if end == 0 {
            return "";
        }
        let without_nl = text[..end].strip_suffix('\n').unwrap_or(&text[..end]);
        let line_start = without_nl.rfind('\n').map_or(0, |pos| pos + 1);
        let line = &without_nl[line_start..];
        if crate::strip_ansi_codes(line).trim().is_empty() {
            end = if line_start == 0 { 0 } else { line_start - 1 };
        } else {
            return without_nl;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreparedTerminalOutput {
    pub(crate) output: String,
    pub(crate) has_more_history: bool,
    pub(crate) omitted_lines: u32,
    pub(crate) total_lines: u32,
}

fn digest_input_slice(sanitized: &str) -> &str {
    if sanitized.len() <= MAX_DIGEST_INPUT_BYTES {
        return sanitized;
    }
    let mut start = sanitized.len() - MAX_DIGEST_INPUT_BYTES;
    while start < sanitized.len() && !sanitized.is_char_boundary(start) {
        start += 1;
    }
    let tail = &sanitized[start..];
    match tail.find('\n') {
        Some(pos) if pos + 1 < tail.len() => &tail[pos + 1..],
        _ => tail,
    }
}

fn fit_tail_within_budget(text: &str, max_bytes: usize, max_json_bytes: usize) -> &str {
    let mut slice = if text.len() <= max_bytes {
        text
    } else {
        let mut start = text.len() - max_bytes;
        while start < text.len() && !text.is_char_boundary(start) {
            start += 1;
        }
        let tail = &text[start..];
        // Snap past the first newline so line 0 never starts mid-line or
        // mid-ANSI escape sequence.
        match tail.find('\n') {
            Some(pos) if pos + 1 < tail.len() => &tail[pos + 1..],
            _ => tail,
        }
    };
    while serde_json::to_string(slice).map_or(usize::MAX, |j| j.len()) > max_json_bytes {
        if let Some(pos) = slice.find('\n') {
            if pos + 1 < slice.len() {
                slice = &slice[pos + 1..];
                continue;
            }
        }
        let drop_bytes = (slice.len() / 8).max(1);
        let mut next = drop_bytes.min(slice.len());
        while next < slice.len() && !slice.is_char_boundary(next) {
            next += 1;
        }
        slice = &slice[next..];
        if slice.is_empty() {
            break;
        }
    }
    slice
}

fn prepare_sanitized_terminal_output_with_meta(sanitized: &str) -> PreparedTerminalOutput {
    let trimmed = trim_trailing_blank_lines(sanitized);
    if trimmed.is_empty() {
        return PreparedTerminalOutput {
            output: String::new(),
            has_more_history: false,
            omitted_lines: 0,
            total_lines: 0,
        };
    }
    let total_lines = trimmed.lines().count();
    let slice = fit_tail_within_budget(
        trimmed,
        MAX_TERMINAL_OUTPUT_BYTES,
        MAX_TERMINAL_OUTPUT_JSON_BYTES,
    );
    let kept_lines = if slice.is_empty() {
        0
    } else {
        slice.lines().count()
    };
    let omitted = total_lines.saturating_sub(kept_lines);
    PreparedTerminalOutput {
        output: slice.to_owned(),
        has_more_history: omitted > 0,
        omitted_lines: omitted.min(u32::MAX as usize) as u32,
        total_lines: total_lines.min(u32::MAX as usize) as u32,
    }
}

pub(crate) fn prepare_terminal_output_with_meta(
    raw: &str,
    redact_secrets: bool,
) -> PreparedTerminalOutput {
    let sanitized = maybe_redact(raw, redact_secrets);
    prepare_sanitized_terminal_output_with_meta(&sanitized)
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn prepare_terminal_output(raw: &str, redact_secrets: bool) -> String {
    prepare_terminal_output_with_meta(raw, redact_secrets).output
}

pub(crate) fn prepare_terminal_history_chunk(
    raw: &str,
    redact_secrets: bool,
    skip_from_bottom: usize,
) -> (String, bool, u32, u32) {
    let sanitized = maybe_redact(raw, redact_secrets);
    let trimmed = trim_trailing_blank_lines(&sanitized);
    if trimmed.is_empty() {
        return (String::new(), false, 0, 0);
    }
    let total_lines = trimmed.lines().count();
    let end_line = total_lines.saturating_sub(skip_from_bottom);
    if end_line == 0 {
        return (
            String::new(),
            false,
            0,
            total_lines.min(u32::MAX as usize) as u32,
        );
    }
    let prefix = if end_line == total_lines {
        trimmed
    } else {
        let mut lines_seen = 0usize;
        let mut end_byte = trimmed.len();
        for (idx, ch) in trimmed.char_indices() {
            if ch == '\n' {
                lines_seen += 1;
                if lines_seen == end_line {
                    end_byte = idx;
                    break;
                }
            }
        }
        &trimmed[..end_byte]
    };
    let slice = fit_tail_within_budget(
        prefix,
        MAX_TERMINAL_OUTPUT_BYTES,
        MAX_TERMINAL_OUTPUT_JSON_BYTES,
    );
    let kept_lines = if slice.is_empty() {
        0
    } else {
        slice.lines().count()
    };
    let omitted = end_line.saturating_sub(kept_lines);
    (
        slice.to_owned(),
        omitted > 0,
        omitted.min(u32::MAX as usize) as u32,
        total_lines.min(u32::MAX as usize) as u32,
    )
}

fn build_terminal_frame_event(
    session_id: Uuid,
    fingerprint: u64,
    prepared: PreparedTerminalOutput,
    cursor: Option<(u16, u16)>,
    digest: Option<crate::remote::agent_view::AgentDigestDto>,
    alternate_screen: bool,
) -> RemoteEvent {
    let mut ev = RemoteEvent::TerminalFrame {
        session_id,
        fingerprint,
        output: prepared.output,
        cursor,
        digest,
        alternate_screen,
        has_more_history: prepared.has_more_history,
        omitted_lines: (prepared.omitted_lines > 0).then_some(prepared.omitted_lines),
        total_lines: (prepared.total_lines > 0).then_some(prepared.total_lines),
    };
    while json_len(&ev) > REMOTE_MAX_SNAPSHOT_BYTES {
        let RemoteEvent::TerminalFrame {
            output,
            digest,
            has_more_history,
            omitted_lines,
            ..
        } = &mut ev
        else {
            break;
        };
        if let Some(d) = digest.as_mut() {
            if !d.messages.is_empty() {
                d.messages.remove(0);
                continue;
            }
            *digest = None;
            continue;
        }
        if let Some(pos) = output.find('\n') {
            if pos + 1 < output.len() {
                *output = output[pos + 1..].to_owned();
                *has_more_history = true;
                *omitted_lines = Some(omitted_lines.unwrap_or(0).saturating_add(1));
                continue;
            }
        }
        if !output.is_empty() {
            let drop_bytes = (output.len() / 8).max(1);
            let mut next = drop_bytes.min(output.len());
            while next < output.len() && !output.is_char_boundary(next) {
                next += 1;
            }
            *output = output[next..].to_owned();
            continue;
        }
        break;
    }
    ev
}

fn terminal_frame_fingerprint(output: &str, alternate_screen: bool, state: &str) -> u64 {
    let output_fp = terminal_output_fingerprint(output);
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let feed = |h: &mut u64, bytes: &[u8]| {
        for &byte in bytes {
            *h ^= u64::from(byte);
            *h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(&mut hash, &output_fp.to_le_bytes());
    feed(&mut hash, &[u8::from(alternate_screen)]);
    feed(&mut hash, state.as_bytes());
    hash
}

pub(crate) fn remote_scroll_inputs(
    mouse: TerminalMouse,
    lines: i16,
    pane_rows: u16,
) -> Vec<TerminalInput> {
    if !mouse.alternate || lines == 0 {
        return Vec::new();
    }
    let clamped = i32::from(lines).clamp(-50, 50);
    let sign = clamped.signum();
    let mut remaining = clamped.unsigned_abs();
    let row = (pane_rows / 3).max(1);
    let max_step = TERMINAL_WHEEL_MAX_NOTCHES;
    let mut inputs = Vec::new();
    while remaining > 0 {
        let step = remaining.min(max_step);
        inputs.extend(terminal_wheel_input(mouse, sign * step as i32, 10, row));
        remaining -= step;
    }
    inputs
}

fn truncate_tail_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut start = s.len() - max_bytes;
    while start < s.len() && !s.is_char_boundary(start) {
        start += 1;
    }
    s[start..].to_owned()
}

fn tail_last_lines_utf8(s: &str, max_lines: usize, max_bytes: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    let start = lines.len().saturating_sub(max_lines);
    let joined = lines[start..].join("\n");
    truncate_tail_utf8(&joined, max_bytes)
}

fn sanitize_audit_path(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_control()).take(200).collect()
}

fn forbidden_remote_path_err() -> (&'static str, String) {
    (
        "FORBIDDEN_PATH",
        tr("このファイルはセッションの作業フォルダ外にあるため、リモートから閲覧できません。")
            .to_owned(),
    )
}

fn lexically_normal_path(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normal.pop();
            }
            other => normal.push(other),
        }
    }
    normal
}

fn is_sensitive_component(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        ".git"
            | ".ssh"
            | ".aws"
            | ".gnupg"
            | ".kube"
            | ".docker"
            | ".env"
            | ".envrc"
            | ".npmrc"
            | ".pypirc"
            | ".netrc"
            | ".git-credentials"
            | ".htpasswd"
            | ".pgpass"
            | ".my.cnf"
            | ".credentials"
            | ".zsh_history"
            | ".bash_history"
            | "secrets.yaml"
            | "secrets.yml"
            | "secrets.json"
            | "application_default_credentials.json"
            | "auth.json"
            | "oauth_creds.json"
            | "identity.json"
    ) || lower.starts_with(".env.")
        || lower.starts_with(".credentials.")
        || lower.starts_with("id_rsa")
        || lower.starts_with("id_ed25519")
        || lower.starts_with("id_ecdsa")
        || lower.starts_with("id_dsa")
        || lower.starts_with("credentials")
        || lower.contains(".tfstate.")
        || lower.ends_with(".tfstate")
        || lower.ends_with(".tfvars")
        || lower.ends_with(".kdbx")
        || lower.ends_with(".jks")
        || lower.ends_with(".keystore")
        || lower.ends_with(".keychain")
        || lower.ends_with(".keychain-db")
        || lower.ends_with(".sqlite")
        || lower.ends_with(".sqlite3")
        || lower.ends_with(".db")
        || lower.ends_with(".pem")
        || lower.ends_with(".key")
        || lower.ends_with(".p12")
        || lower.ends_with(".pfx")
}

pub(crate) fn is_sensitive_remote_path(path: &Path) -> bool {
    path.components().any(|component| match component {
        std::path::Component::Normal(part) => is_sensitive_component(&part.to_string_lossy()),
        _ => false,
    })
}

fn classify_remote_file(path: &Path) -> (&'static str, &'static str, bool) {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if is_well_known_text_filename(&name) {
        return ("code", "text/plain; charset=utf-8", true);
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "html" | "htm" | "mhtml" => ("html", "text/html; charset=utf-8", true),
        "xhtml" => ("html", "application/xhtml+xml; charset=utf-8", true),
        "md" | "markdown" | "mdx" => ("markdown", "text/markdown; charset=utf-8", true),
        "png" => ("image", "image/png", false),
        "jpg" | "jpeg" => ("image", "image/jpeg", false),
        "gif" => ("image", "image/gif", false),
        "webp" => ("image", "image/webp", false),
        "bmp" => ("image", "image/bmp", false),
        "ico" => ("image", "image/x-icon", false),
        "tiff" | "tif" => ("image", "image/tiff", false),
        "heic" => ("image", "image/heic", false),
        "svg" => ("image", "image/svg+xml", false),
        "mp4" => ("video", "video/mp4", false),
        "mov" => ("video", "video/quicktime", false),
        "m4v" => ("video", "video/x-m4v", false),
        "webm" => ("video", "video/webm", false),
        "mkv" => ("video", "video/x-matroska", false),
        "avi" => ("video", "video/x-msvideo", false),
        "flv" => ("video", "video/x-flv", false),
        "wmv" => ("video", "video/x-ms-wmv", false),
        "mp3" => ("audio", "audio/mpeg", false),
        "wav" => ("audio", "audio/wav", false),
        "m4a" => ("audio", "audio/mp4", false),
        "aac" => ("audio", "audio/aac", false),
        "flac" => ("audio", "audio/flac", false),
        "ogg" => ("audio", "audio/ogg", false),
        "opus" => ("audio", "audio/opus", false),
        "aiff" => ("audio", "audio/aiff", false),
        "pdf" => ("pdf", "application/pdf", false),
        "json" => ("code", "application/json; charset=utf-8", true),
        "css" => ("code", "text/css; charset=utf-8", true),
        "xml" | "xsd" | "xsl" | "xslt" => ("code", "application/xml; charset=utf-8", true),
        "csv" => ("code", "text/csv; charset=utf-8", true),
        "tsv" => ("code", "text/tab-separated-values; charset=utf-8", true),
        "txt" | "log" | "env" | "gitignore" | "lock" | "diff" | "patch" | "graphql" | "proto"
        | "prisma" | "rtf" => ("code", "text/plain; charset=utf-8", true),
        _ if editor_language(path) != EditorLanguage::Plain
            || terminal_file_kind(path) == TerminalFileKind::CodeOrText =>
        {
            ("code", "text/plain; charset=utf-8", true)
        }
        _ => ("other", "application/octet-stream", false),
    }
}

fn is_known_binary_extension(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "zip"
            | "tar"
            | "gz"
            | "tgz"
            | "bz2"
            | "xz"
            | "7z"
            | "rar"
            | "wasm"
            | "exe"
            | "dll"
            | "so"
            | "dylib"
            | "a"
            | "o"
            | "class"
            | "jar"
            | "pyc"
            | "sqlite"
            | "db"
            | "docx"
            | "doc"
            | "xlsx"
            | "xls"
            | "pptx"
            | "ppt"
            | "pages"
            | "numbers"
            | "key"
    )
}

fn canonicalize_session_root(
    session_folder: &Path,
) -> std::result::Result<PathBuf, (&'static str, String)> {
    if is_blocked_remote_project_path(session_folder) {
        return Err(forbidden_remote_path_err());
    }
    let canonical_root = fs::canonicalize(session_folder)
        .map_err(|_| ("NOT_FOUND", "Session workspace folder not found".to_owned()))?;
    if !canonical_root.is_dir() {
        return Err(("NOT_FOUND", "Session workspace folder not found".to_owned()));
    }
    if is_blocked_remote_project_path(&canonical_root) {
        return Err(forbidden_remote_path_err());
    }
    Ok(canonical_root)
}

fn resolve_session_remote_file(
    session_folder: &Path,
    canonical_root: &Path,
    raw_path: &str,
) -> std::result::Result<(PathBuf, PathBuf), (&'static str, String)> {
    let clean_path = raw_path.strip_prefix("file://").unwrap_or(raw_path);
    if clean_path.trim().is_empty() {
        return Err(("INVALID_INPUT", "File path must not be empty".to_owned()));
    }
    use std::path::Component;
    if clean_path.contains('\0')
        || clean_path.split(['/', '\\']).any(|seg| seg == "..")
        || Path::new(clean_path)
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(forbidden_remote_path_err());
    }

    let req_path = Path::new(clean_path);
    let norm_session = lexically_normal_path(session_folder);
    let req_check_rel = req_path
        .strip_prefix(canonical_root)
        .or_else(|_| req_path.strip_prefix(session_folder))
        .or_else(|_| req_path.strip_prefix(&norm_session))
        .unwrap_or(req_path);
    if is_sensitive_remote_path(req_check_rel) {
        return Err((
            "FORBIDDEN_PATH",
            "Access to sensitive or credential files is blocked".to_owned(),
        ));
    }

    let home = home_directory();
    let candidate = if clean_path == "~" || clean_path.starts_with("~/") {
        let Some(home_dir) = home.as_deref() else {
            return Err(forbidden_remote_path_err());
        };
        if clean_path == "~" {
            home_dir.to_path_buf()
        } else {
            home_dir.join(&clean_path[2..])
        }
    } else if clean_path.starts_with('/') {
        PathBuf::from(clean_path)
    } else if !clean_path.contains('/') {
        let direct = canonical_root.join(clean_path);
        if fs::symlink_metadata(&direct).is_ok() {
            direct
        } else {
            let scan = list_files(canonical_root, FILE_TREE_LIMIT);
            let Some(rel) = unique_scanned_file(&scan, clean_path) else {
                return Err((
                    "NOT_FOUND",
                    "File not found in session workspace".to_owned(),
                ));
            };
            canonical_root.join(rel)
        }
    } else {
        canonical_root.join(clean_path)
    };

    let normalized = lexically_normal_path(&candidate);
    let inside_root_lex =
        normalized.starts_with(canonical_root) || normalized.starts_with(&norm_session);
    if is_in_protected_folder(&normalized, home.as_deref()) && !inside_root_lex {
        return Err(forbidden_remote_path_err());
    }
    if !inside_root_lex {
        return Err(forbidden_remote_path_err());
    }

    let resolved = fs::canonicalize(&candidate).map_err(|_| {
        (
            "NOT_FOUND",
            "File not found in session workspace".to_owned(),
        )
    })?;
    if !resolved.starts_with(canonical_root) || is_blocked_remote_project_path(&resolved) {
        return Err(forbidden_remote_path_err());
    }
    let root_in_protected = is_in_protected_folder(canonical_root, home.as_deref());
    if is_in_protected_folder(&resolved, home.as_deref()) && !root_in_protected {
        return Err(forbidden_remote_path_err());
    }

    let rel_path = resolved
        .strip_prefix(canonical_root)
        .map_err(|_| forbidden_remote_path_err())?
        .to_path_buf();
    if is_sensitive_remote_path(&rel_path)
        || resolved
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(is_sensitive_component)
    {
        return Err((
            "FORBIDDEN_PATH",
            "Access to sensitive or credential files is blocked".to_owned(),
        ));
    }

    let meta = fs::metadata(&resolved).map_err(|_| {
        (
            "NOT_FOUND",
            "File not found in session workspace".to_owned(),
        )
    })?;
    if !meta.is_file() {
        return Err(("INVALID_INPUT", "Target is not a regular file".to_owned()));
    }

    Ok((resolved, rel_path))
}

pub(crate) fn open_regular_file_nofollow(
    resolved: &Path,
    canonical_root: &Path,
) -> std::result::Result<(fs::File, u64), (&'static str, String)> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK);
    }
    let file = options
        .open(resolved)
        .map_err(|err| ("EXECUTION_FAILED", format!("Failed to open file: {err}")))?;
    let meta = file.metadata().map_err(|_| {
        (
            "NOT_FOUND",
            "File not found in session workspace".to_owned(),
        )
    })?;
    if !meta.is_file() {
        return Err(("INVALID_INPUT", "Target is not a regular file".to_owned()));
    }
    let rechecked = fs::canonicalize(resolved).map_err(|_| {
        (
            "NOT_FOUND",
            "File not found in session workspace".to_owned(),
        )
    })?;
    if !rechecked.starts_with(canonical_root) || rechecked != resolved {
        return Err(forbidden_remote_path_err());
    }
    Ok((file, meta.len()))
}

fn read_session_remote_file(
    req: &RemoteFileReadRequest<'_>,
) -> std::result::Result<RemoteEvent, (&'static str, String)> {
    let canonical_root = canonicalize_session_root(req.session_folder)?;
    let (resolved, rel_path) =
        resolve_session_remote_file(req.session_folder, &canonical_root, req.path)?;

    let rel_display = rel_path.to_string_lossy().into_owned();
    let name = resolved
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&rel_display)
        .to_owned();
    let (mut file_kind, mut mime_type, is_text_kind) = classify_remote_file(&resolved);

    let (mut file, file_len) = open_regular_file_nofollow(&resolved, &canonical_root)?;

    let chunk_limit = req.max_bytes.map_or(REMOTE_FILE_CHUNK_BYTES, |m| {
        (m as usize).clamp(1, REMOTE_FILE_CHUNK_BYTES)
    });

    if is_text_kind {
        if file_len > REMOTE_FILE_TEXT_MAX_BYTES {
            return Err((
                "FILE_TOO_LARGE",
                format!("Text file exceeds {REMOTE_FILE_TEXT_MAX_BYTES} byte limit"),
            ));
        }
        let mut bytes = Vec::with_capacity(file_len as usize);
        file.take(REMOTE_FILE_TEXT_MAX_BYTES.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|err| ("EXECUTION_FAILED", format!("Failed to read file: {err}")))?;
        if bytes.len() as u64 > REMOTE_FILE_TEXT_MAX_BYTES {
            return Err((
                "FILE_TOO_LARGE",
                format!("Text file exceeds {REMOTE_FILE_TEXT_MAX_BYTES} byte limit"),
            ));
        }
        let raw_text = String::from_utf8_lossy(&bytes);
        return build_text_file_chunk(
            req,
            &rel_display,
            &name,
            (file_kind, mime_type),
            &raw_text,
            chunk_limit,
        );
    } else if file_kind == "other"
        && !is_known_binary_extension(&resolved)
        && file_len <= REMOTE_FILE_TEXT_MAX_BYTES
    {
        let mut bytes = Vec::with_capacity(file_len as usize);
        if std::io::Read::by_ref(&mut file)
            .take(REMOTE_FILE_TEXT_MAX_BYTES.saturating_add(1))
            .read_to_end(&mut bytes)
            .is_ok()
            && bytes.len() as u64 <= REMOTE_FILE_TEXT_MAX_BYTES
            && !bytes.contains(&0)
        {
            if let Ok(raw_str) = std::str::from_utf8(&bytes) {
                file_kind = "code";
                mime_type = "text/plain; charset=utf-8";
                return build_text_file_chunk(
                    req,
                    &rel_display,
                    &name,
                    (file_kind, mime_type),
                    raw_str,
                    chunk_limit,
                );
            }
        }
        file.seek(SeekFrom::Start(0)).ok();
    }

    if file_len > REMOTE_FILE_BINARY_MAX_BYTES {
        return Err((
            "FILE_TOO_LARGE",
            format!("File exceeds {REMOTE_FILE_BINARY_MAX_BYTES} byte limit"),
        ));
    }
    if req.offset > file_len {
        return Err(("INVALID_INPUT", "Offset exceeds file size".to_owned()));
    }

    file.seek(SeekFrom::Start(req.offset))
        .map_err(|err| ("EXECUTION_FAILED", format!("Failed to seek file: {err}")))?;
    let mut buf = Vec::with_capacity(chunk_limit.min((file_len - req.offset) as usize));
    file.take(chunk_limit as u64)
        .read_to_end(&mut buf)
        .map_err(|err| ("EXECUTION_FAILED", format!("Failed to read file: {err}")))?;

    loop {
        let end_offset = req.offset + buf.len() as u64;
        let next_offset = (end_offset < file_len).then_some(end_offset);
        let event = RemoteEvent::RemoteFileChunk {
            request_id: req.request_id.to_owned(),
            session_id: req.session_id,
            path: rel_display.clone(),
            name: name.clone(),
            file_kind: file_kind.to_owned(),
            mime_type: mime_type.to_owned(),
            total_bytes: file_len,
            offset: req.offset,
            next_offset,
            is_text: false,
            text: None,
            data_b64: Some(STANDARD.encode(&buf)),
            truncated: false,
        };
        if json_len(&event) <= REMOTE_MAX_SNAPSHOT_BYTES {
            return Ok(event);
        }
        if buf.len() <= 1 {
            return Err((
                "FILE_TOO_LARGE",
                "Chunk exceeds remote frame limit".to_owned(),
            ));
        }
        let next_len = (buf.len() * 3 / 4).max(1);
        buf.truncate(next_len);
    }
}

fn build_text_file_chunk(
    req: &RemoteFileReadRequest<'_>,
    rel_display: &str,
    name: &str,
    (file_kind, mime_type): (&str, &str),
    raw_str: &str,
    chunk_limit: usize,
) -> std::result::Result<RemoteEvent, (&'static str, String)> {
    let full_text: Cow<'_, str> = if req.redact_secrets {
        Cow::Owned(redact_remote_secrets(raw_str))
    } else {
        Cow::Borrowed(raw_str)
    };
    let total_bytes = full_text.len() as u64;
    let start = usize::try_from(req.offset).unwrap_or(usize::MAX);
    if start > full_text.len() {
        return Err(("INVALID_INPUT", "Offset exceeds file size".to_owned()));
    }
    if !full_text.is_char_boundary(start) {
        return Err((
            "INVALID_INPUT",
            "Offset is not on a UTF-8 character boundary".to_owned(),
        ));
    }

    let mut end = start.saturating_add(chunk_limit).min(full_text.len());
    while end > start && !full_text.is_char_boundary(end) {
        end -= 1;
    }
    if end == start && start < full_text.len() {
        if let Some(ch) = full_text[start..].chars().next() {
            end = start + ch.len_utf8();
        }
    }

    loop {
        let next_offset = (end < full_text.len()).then_some(end as u64);
        let event = RemoteEvent::RemoteFileChunk {
            request_id: req.request_id.to_owned(),
            session_id: req.session_id,
            path: rel_display.to_owned(),
            name: name.to_owned(),
            file_kind: file_kind.to_owned(),
            mime_type: mime_type.to_owned(),
            total_bytes,
            offset: req.offset,
            next_offset,
            is_text: true,
            text: Some(full_text[start..end].to_owned()),
            data_b64: None,
            truncated: false,
        };
        if json_len(&event) <= REMOTE_MAX_SNAPSHOT_BYTES {
            return Ok(event);
        }
        let span = end.saturating_sub(start);
        if span == 0 {
            return Err((
                "FILE_TOO_LARGE",
                "Chunk exceeds remote frame limit".to_owned(),
            ));
        }
        let step_back = (span / 4).max(1);
        let mut next_end = end.saturating_sub(step_back);
        while next_end > start && !full_text.is_char_boundary(next_end) {
            next_end -= 1;
        }
        if next_end == start {
            return Err((
                "FILE_TOO_LARGE",
                "Chunk exceeds remote frame limit".to_owned(),
            ));
        }
        end = next_end;
    }
}

fn list_session_remote_files(
    request_id: &str,
    session_id: Uuid,
    session_folder: &Path,
    query: Option<&str>,
) -> std::result::Result<RemoteEvent, (&'static str, String)> {
    let canonical_root = canonicalize_session_root(session_folder)?;
    let scan = list_files(&canonical_root, FILE_TREE_LIMIT);
    let mut truncated = scan.truncated;
    let needle = query
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(str::to_ascii_lowercase);

    let mut files = Vec::new();
    let base_event = RemoteEvent::SessionFiles {
        request_id: request_id.to_owned(),
        session_id,
        files: Vec::new(),
        truncated: true,
    };
    let mut used_bytes = json_len(&base_event);

    for rel_path in scan.paths {
        if is_sensitive_remote_path(&rel_path) {
            continue;
        }
        let rel_str = rel_path.to_string_lossy().into_owned();
        if let Some(q) = needle.as_deref() {
            if !rel_str.to_ascii_lowercase().contains(q) {
                continue;
            }
        }
        if files.len() >= REMOTE_SESSION_FILES_LIMIT {
            truncated = true;
            break;
        }
        let abs = canonical_root.join(&rel_path);
        let size_bytes = fs::metadata(&abs)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len());
        let (file_kind, _, _) = classify_remote_file(&rel_path);
        let entry = RemoteFileEntry {
            path: rel_str,
            file_kind: file_kind.to_owned(),
            size_bytes,
        };
        let entry_bytes = json_len(&entry).saturating_add(1);
        if used_bytes.saturating_add(entry_bytes) > REMOTE_SESSION_FILES_MAX_BYTES {
            truncated = true;
            break;
        }
        used_bytes = used_bytes.saturating_add(entry_bytes);
        files.push(entry);
    }

    Ok(RemoteEvent::SessionFiles {
        request_id: request_id.to_owned(),
        session_id,
        files,
        truncated,
    })
}
