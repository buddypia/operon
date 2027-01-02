//! Phase 2 Visual UI Inspector: target discovery, protocol adapters,
//! pure parsers, hit-testing, and cropped PNG export for Flutter VM Service,
//! iOS Simulator (`simctl` / `AXUIElement` / `idb`), and Android (`adb` / `roxmltree`).

use crate::viewer::browser_inspector::{
    cleanup_stale_visual_temp_files, visual_temp_dir, VisualAnnotationItem, VisualBoundingBox,
    VisualFrameworkSource, VisualSelectionMode, VisualTargetPayload,
};
use crate::*;
use base64::Engine as _;
use std::io::Cursor;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::AtomicU64;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::Message;

const TOOL_TIMEOUT: Duration = Duration::from_secs(12);
const TOOL_MAX_STDOUT: usize = 32 * 1024 * 1024;
const FLUTTER_WS_TIMEOUT: Duration = Duration::from_secs(3);
const FLUTTER_WS_MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_WS_SKIP_FRAMES: usize = 64;
const MAX_UI_TREE_DEPTH: usize = 48;
const MAX_UI_TREE_NODES: usize = 2048;

static CROP_NONCE: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum VisualTargetKind {
    FlutterVm {
        uri: String,
        label: String,
    },
    IosSimulator {
        udid: String,
        name: String,
        runtime: String,
    },
    AndroidDevice {
        serial: String,
        model: String,
    },
}

#[allow(dead_code)]
impl VisualTargetKind {
    pub(crate) fn display_label(&self) -> String {
        match self {
            Self::FlutterVm { label, uri } => {
                if label.is_empty() {
                    format!("Flutter ({uri})")
                } else {
                    format!("Flutter · {label}")
                }
            }
            Self::IosSimulator { name, runtime, .. } => {
                if runtime.is_empty() {
                    format!("iOS · {name}")
                } else {
                    format!("iOS · {name} ({runtime})")
                }
            }
            Self::AndroidDevice { serial, model } => {
                if model.is_empty() {
                    format!("Android · {serial}")
                } else {
                    format!("Android · {model} ({serial})")
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct VisualNode {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) secondary: Option<String>,
    /// Normalized `[x, y, w, h]` in `0.0..=1.0` relative to frame.
    pub(crate) bounds: [f32; 4],
    /// Raw coordinate bounds (`[x, y, w, h]` in device/window space).
    pub(crate) raw_bounds: [f32; 4],
    pub(crate) source: Option<VisualFrameworkSource>,
    pub(crate) attributes: Vec<(String, String)>,
    pub(crate) children: Vec<VisualNode>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) struct VisualFrameCapture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
    pub(crate) png_bytes: Vec<u8>,
    pub(crate) root_nodes: Vec<VisualNode>,
    pub(crate) warning: Option<String>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) struct VisualInspectorTab {
    pub(crate) id: Uuid,
    pub(crate) project: Uuid,
    pub(crate) title: String,
    pub(crate) selected_target: Option<VisualTargetKind>,
    pub(crate) manual_flutter_uri: String,
    pub(crate) mode: VisualSelectionMode,
    pub(crate) capture: Option<VisualFrameCapture>,
    pub(crate) capture_nonce: u64,
    pub(crate) capturing: bool,
    pub(crate) error: Option<String>,
    pub(crate) selected_node_id: Option<String>,
    pub(crate) hovered_node_id: Option<String>,
    pub(crate) drag_start_norm: Option<[f32; 2]>,
    pub(crate) drag_current_norm: Option<[f32; 2]>,
    pub(crate) next_item_id: u64,
    pub(crate) queue: Vec<VisualAnnotationItem>,
    pub(crate) instruction: String,
    pub(crate) attach_screenshot: bool,
    pub(crate) target_session: Option<Uuid>,
    pub(crate) pending_crop_items: HashSet<u64>,
    pub(crate) layout_explorer_summary: Option<String>,
}

#[allow(dead_code)]
impl VisualInspectorTab {
    pub(crate) fn new(project: Uuid) -> Self {
        Self {
            id: Uuid::new_v4(),
            project,
            title: String::from("UI Inspector"),
            selected_target: None,
            manual_flutter_uri: String::new(),
            mode: VisualSelectionMode::Element,
            capture: None,
            capture_nonce: 0,
            capturing: false,
            error: None,
            selected_node_id: None,
            hovered_node_id: None,
            drag_start_norm: None,
            drag_current_norm: None,
            next_item_id: 1,
            queue: Vec::new(),
            instruction: String::new(),
            attach_screenshot: true,
            target_session: None,
            pending_crop_items: HashSet::new(),
            layout_explorer_summary: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub(crate) struct VisualInspectorState {
    pub(crate) tabs: Vec<VisualInspectorTab>,
    pub(crate) discovered_targets: Vec<VisualTargetKind>,
    pub(crate) scan_warnings: Vec<String>,
    pub(crate) scanning: bool,
    pub(crate) closed: Vec<VisualInspectorTab>,
}

#[allow(dead_code)]
impl VisualInspectorState {
    pub(crate) fn new_tab(&mut self, project: Uuid) -> Uuid {
        let mut tab = VisualInspectorTab::new(project);
        if let Some(first) = self.discovered_targets.first() {
            tab.selected_target = Some(first.clone());
            tab.title = first.display_label();
        }
        let id = tab.id;
        self.tabs.push(tab);
        id
    }

    pub(crate) fn tab(&self, id: Uuid) -> Option<&VisualInspectorTab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub(crate) fn tab_mut(&mut self, id: Uuid) -> Option<&mut VisualInspectorTab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub(crate) fn close_tab(&mut self, id: Uuid) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let mut tab = self.tabs.remove(idx);
        tab.capturing = false;
        tab.drag_start_norm = None;
        tab.drag_current_norm = None;
        tab.pending_crop_items.clear();
        self.closed.push(tab);
        let excess = self.closed.len().saturating_sub(CLOSED_TAB_LIMIT);
        self.closed.drain(..excess);
    }

    pub(crate) fn reopen_tab(&mut self, id: Uuid) -> bool {
        let Some(idx) = self.closed.iter().position(|t| t.id == id) else {
            return false;
        };
        let tab = self.closed.remove(idx);
        self.tabs.push(tab);
        true
    }

    pub(crate) fn remove_project(&mut self, project: Uuid) -> Vec<Uuid> {
        let removed: Vec<Uuid> = self
            .tabs
            .iter()
            .filter(|t| t.project == project)
            .map(|t| t.id)
            .collect();
        self.tabs.retain(|t| t.project != project);
        self.closed.retain(|t| t.project != project);
        removed
    }
}

/// Single `Command::new` subprocess gateway for Phase 2 visual inspection tools.
/// All calls pass through `crate::exec::on_command_path` and
/// `crate::exec::run_command_with_output_limit`.
fn run_visual_tool_command(
    program: &str,
    args: &[&str],
    timeout: Duration,
    max_stdout: usize,
) -> UiResult<Output> {
    let mut cmd = crate::exec::on_command_path(Command::new(program));
    cmd.args(args);
    let limited =
        crate::exec::run_command_with_output_limit(&mut cmd, timeout, max_stdout, 64 * 1024)
            .map_err(|e| e.to_string())?;
    if limited.stdout_truncated {
        return Err(format!(
            "{program} output exceeded limit ({max_stdout} bytes)"
        ));
    }
    Ok(limited.output)
}

fn command_exists_on_path(program: &str) -> bool {
    let Some(path_var) = crate::current_command_path() else {
        return false;
    };
    std::env::split_paths(&path_var)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(program))
        .any(is_executable_file)
}

fn is_executable_file(path: PathBuf) -> bool {
    fs::metadata(&path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

fn decode_png_rgba(png_bytes: &[u8]) -> UiResult<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(png_bytes)
        .map_err(|_| tr("スクリーンショットのデコードに失敗しました。").to_owned())?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return Err(tr("スクリーンショットのデコードに失敗しました。").to_owned());
    }
    Ok((w, h, rgba.into_raw()))
}

// --- Flutter (Dart VM Service over WebSocket) -------------------------------

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn trim_uri_punctuation(raw: &str) -> &str {
    // Preserve trailing `=` (valid base64 auth token padding) and `/` path endings.
    let trimmed = raw.trim().trim_start_matches(['<', '"', '\'', '(', '[']);
    trimmed.trim_end_matches(['.', ',', ';', ')', '>', ']', '\'', '"'])
}

fn is_strict_loopback_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    lower == "127.0.0.1" || lower == "localhost" || lower == "[::1]"
}

fn split_authority_host_port(authority: &str) -> Option<(&str, u16)> {
    let (host, port_str) = if authority.starts_with('[') {
        let end = authority.find(']')?;
        let host = &authority[..=end];
        let rest = authority.get(end + 1..)?;
        let port_str = rest.strip_prefix(':')?;
        (host, port_str)
    } else {
        authority.rsplit_once(':')?
    };
    let port: u16 = port_str.parse().ok()?;
    if port == 0 {
        return None;
    }
    Some((host, port))
}

fn extract_devtools_uri_param(query: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k.eq_ignore_ascii_case("uri") && !v.is_empty() {
                return Some(percent_decode(v));
            }
        }
    }
    None
}

/// Normalizes a Flutter Dart VM Service URI or DevTools `?uri=` wrapper into a
/// loopback-only `ws://` / `wss://` URI ending with `/ws`.
/// Preserves valid trailing `=` base64 token padding while trimming punctuation.
#[allow(dead_code)]
pub(crate) fn normalize_dart_vm_ws_uri(raw: &str) -> Option<String> {
    let mut current = trim_uri_punctuation(raw).to_owned();
    for _ in 0..2 {
        let trimmed = trim_uri_punctuation(&current);
        if trimmed.is_empty() {
            return None;
        }
        let lower = trimmed.to_ascii_lowercase();
        let (ws_scheme, rest) = if lower.starts_with("http://") {
            ("ws", &trimmed[7..])
        } else if lower.starts_with("https://") {
            ("wss", &trimmed[8..])
        } else if lower.starts_with("ws://") {
            ("ws", &trimmed[5..])
        } else if lower.starts_with("wss://") {
            ("wss", &trimmed[6..])
        } else {
            return None;
        };

        let (before_frag, _) = rest.split_once('#').unwrap_or((rest, ""));
        let (before_query, query_opt) = match before_frag.split_once('?') {
            Some((b, q)) => (b, Some(q)),
            None => (before_frag, None),
        };
        if let Some(query) = query_opt {
            if let Some(inner) = extract_devtools_uri_param(query) {
                current = inner;
                continue;
            }
        }

        let (authority, raw_path) = match before_query.split_once('/') {
            Some((auth, path)) => (auth, path),
            None => (before_query, ""),
        };
        let (host, port) = split_authority_host_port(authority)?;
        if !is_strict_loopback_host(host) {
            return None;
        }

        let clean_path = raw_path.trim_matches('/');
        let final_path = if clean_path.is_empty() {
            String::from("/ws")
        } else if clean_path == "ws" || clean_path.ends_with("/ws") {
            format!("/{clean_path}")
        } else {
            format!("/{clean_path}/ws")
        };
        return Some(format!("{ws_scheme}://{host}:{port}{final_path}"));
    }
    None
}

#[allow(dead_code)]
pub(crate) fn extract_flutter_vm_uris_from_text(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for token in text.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        if !(lower.contains("http://")
            || lower.contains("https://")
            || lower.contains("ws://")
            || lower.contains("wss://"))
        {
            continue;
        }
        let candidate = if let Some(idx) = ["http://", "https://", "ws://", "wss://"]
            .iter()
            .filter_map(|scheme| lower.find(scheme))
            .min()
        {
            &token[idx..]
        } else {
            token
        };
        if let Some(uri) = normalize_dart_vm_ws_uri(candidate) {
            if seen.insert(uri.clone()) {
                found.push(uri);
            }
        }
    }
    found
}

fn unwrap_jsonrpc_result(val: &serde_json::Value) -> UiResult<&serde_json::Value> {
    if let Some(err) = val.get("error") {
        let msg = err
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("JSON-RPC error");
        return Err(msg.to_owned());
    }
    Ok(val.get("result").unwrap_or(val))
}

#[allow(dead_code)]
pub(crate) fn parse_flutter_vm_main_isolate(json: &str) -> UiResult<String> {
    let val: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("Invalid Dart VM response: {e}"))?;
    let result = unwrap_jsonrpc_result(&val)?;
    let isolates = result
        .get("isolates")
        .and_then(|v| v.as_array())
        .ok_or_else(|| String::from("No isolates in Dart VM response"))?;
    for iso in isolates {
        if let Some(id) = iso.get("id").and_then(|v| v.as_str()) {
            if !id.is_empty() {
                return Ok(id.to_owned());
            }
        }
    }
    Err(String::from("No active Dart isolate found"))
}

fn parse_flutter_widget_node(
    node: &serde_json::Value,
    idx_path: &str,
    depth: usize,
    remaining: &mut usize,
) -> Option<VisualNode> {
    if depth >= MAX_UI_TREE_DEPTH || *remaining == 0 {
        return None;
    }
    let obj = node.as_object()?;
    *remaining -= 1;
    let value_id = obj
        .get("valueId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("flutter-{idx_path}"));
    let widget_type = obj
        .get("widgetRuntimeType")
        .and_then(|v| v.as_str())
        .or_else(|| obj.get("description").and_then(|v| v.as_str()))
        .unwrap_or("Widget")
        .to_owned();
    let description = obj
        .get("description")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != widget_type)
        .map(str::to_owned);

    let source = obj.get("creationLocation").and_then(|loc| {
        let file_path = loc
            .get("file")
            .and_then(|v| v.as_str())
            .map(|s| s.strip_prefix("file://").unwrap_or(s).to_owned());
        let line = loc
            .get("line")
            .and_then(|v| v.as_u64())
            .and_then(|n| u32::try_from(n).ok());
        let column = loc
            .get("column")
            .and_then(|v| v.as_u64())
            .and_then(|n| u32::try_from(n).ok());
        if file_path.is_some() || line.is_some() {
            Some(VisualFrameworkSource {
                framework: String::from("flutter"),
                component_name: Some(widget_type.clone()),
                component_stack: Vec::new(),
                file_path,
                line,
                column,
            })
        } else {
            None
        }
    });

    let mut attributes = Vec::new();
    attributes.push((String::from("valueId"), value_id.clone()));
    if let Some(desc) = description.as_deref() {
        attributes.push((String::from("description"), desc.to_owned()));
    }

    let mut children = Vec::new();
    if depth + 1 < MAX_UI_TREE_DEPTH && *remaining > 0 {
        if let Some(arr) = obj.get("children").and_then(|v| v.as_array()) {
            for (i, child) in arr.iter().enumerate() {
                if *remaining == 0 {
                    break;
                }
                if let Some(parsed) = parse_flutter_widget_node(
                    child,
                    &format!("{idx_path}.{i}"),
                    depth + 1,
                    remaining,
                ) {
                    children.push(parsed);
                }
            }
        }
    }

    Some(VisualNode {
        id: value_id,
        label: widget_type,
        secondary: description,
        // `getRootWidgetSummaryTreeWithPreviews` does not provide global canvas coordinates.
        bounds: [0.0, 0.0, 0.0, 0.0],
        raw_bounds: [0.0, 0.0, 0.0, 0.0],
        source,
        attributes,
        children,
    })
}

#[allow(dead_code)]
pub(crate) fn parse_flutter_widget_tree(json: &str) -> UiResult<Vec<VisualNode>> {
    let val: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("Invalid Flutter widget tree JSON: {e}"))?;
    let result = unwrap_jsonrpc_result(&val)?;
    let root = result.get("result").unwrap_or(result);
    if root.is_null() {
        return Ok(Vec::new());
    }
    let mut remaining = MAX_UI_TREE_NODES;
    Ok(parse_flutter_widget_node(root, "0", 0, &mut remaining)
        .into_iter()
        .collect())
}

#[allow(dead_code)]
pub(crate) fn parse_flutter_screenshot_png(json: &str) -> UiResult<Vec<u8>> {
    let val: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("Invalid Flutter screenshot JSON: {e}"))?;
    let result = unwrap_jsonrpc_result(&val)?;
    let b64 = result
        .get("screenshot")
        .and_then(|v| v.as_str())
        .ok_or_else(|| String::from("Missing screenshot field in Flutter response"))?;
    base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("Invalid Flutter base64 PNG: {e}"))
}

fn connect_flutter_ws(raw_uri: &str) -> UiResult<tungstenite::WebSocket<TcpStream>> {
    let ws_uri = normalize_dart_vm_ws_uri(raw_uri).ok_or_else(|| {
        tr("Flutter VM URI はローカルループバック（127.0.0.1 / localhost / [::1]）のみ接続できます。")
            .to_owned()
    })?;
    let after_scheme = ws_uri
        .split_once("://")
        .map(|(_, rest)| rest)
        .ok_or_else(|| String::from("Invalid WebSocket URI"))?;
    let authority = after_scheme.split('/').next().unwrap_or("");
    let (host, port) =
        split_authority_host_port(authority).ok_or_else(|| String::from("Missing port in URI"))?;
    let bare_host = host.trim_start_matches('[').trim_end_matches(']');
    let addrs: Vec<SocketAddr> = (bare_host, port)
        .to_socket_addrs()
        .map_err(|e| format!("Address resolution failed: {e}"))?
        .filter(|addr| addr.ip().is_loopback())
        .collect();
    let addr = addrs
        .first()
        .copied()
        .ok_or_else(|| String::from("No loopback address resolved"))?;
    let tcp = TcpStream::connect_timeout(&addr, FLUTTER_WS_TIMEOUT)
        .map_err(|e| format!("Flutter VM connection failed: {e}"))?;
    let _ = tcp.set_read_timeout(Some(FLUTTER_WS_TIMEOUT));
    let _ = tcp.set_write_timeout(Some(FLUTTER_WS_TIMEOUT));
    let _ = tcp.set_nodelay(true);
    let config = WebSocketConfig::default()
        .max_message_size(Some(FLUTTER_WS_MAX_BYTES))
        .max_frame_size(Some(FLUTTER_WS_MAX_BYTES));
    let (socket, _) = tungstenite::client::client_with_config(ws_uri, tcp, Some(config))
        .map_err(|e| format!("Flutter WebSocket handshake failed: {e}"))?;
    Ok(socket)
}

fn flutter_rpc_call(
    socket: &mut tungstenite::WebSocket<TcpStream>,
    req_id: u64,
    method: &str,
    params: serde_json::Value,
) -> UiResult<String> {
    let payload = serde_json::json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "method": method,
        "params": params,
    });
    socket
        .send(Message::Text(payload.to_string().into()))
        .map_err(|e| format!("WebSocket write failed ({method}): {e}"))?;

    for _ in 0..MAX_WS_SKIP_FRAMES {
        let msg = socket
            .read()
            .map_err(|e| format!("WebSocket read failed ({method}): {e}"))?;
        match msg {
            Message::Text(text) => {
                let raw = text.as_str();
                let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
                    continue;
                };
                if val.get("method").and_then(|m| m.as_str()) == Some("streamNotify") {
                    continue;
                }
                let matches_id = val.get("id").and_then(|id| {
                    id.as_u64()
                        .or_else(|| id.as_str().and_then(|s| s.parse::<u64>().ok()))
                }) == Some(req_id);
                if matches_id {
                    return Ok(raw.to_owned());
                }
            }
            Message::Ping(data) => {
                let _ = socket.send(Message::Pong(data));
            }
            Message::Close(_) => {
                return Err(format!("Flutter VM WebSocket closed during {method}"));
            }
            _ => {}
        }
    }
    Err(format!(
        "Timed out skipping non-matching frames for {method}"
    ))
}

#[allow(dead_code)]
pub(crate) fn flutter_capture_frame(ws_uri: &str) -> UiResult<VisualFrameCapture> {
    let mut socket = connect_flutter_ws(ws_uri)?;
    let vm_json = flutter_rpc_call(&mut socket, 1, "getVM", serde_json::json!({}))?;
    let isolate_id = parse_flutter_vm_main_isolate(&vm_json)?;
    let tree_json = flutter_rpc_call(
        &mut socket,
        2,
        "ext.flutter.inspector.getRootWidgetSummaryTreeWithPreviews",
        serde_json::json!({
            "isolateId": isolate_id,
            "objectGroup": "operon_visual",
        }),
    );
    let mut warning = None;
    let root_nodes = match tree_json {
        Ok(raw) => parse_flutter_widget_tree(&raw).unwrap_or_else(|e| {
            warning = Some(e);
            Vec::new()
        }),
        Err(e) => {
            warning = Some(e);
            Vec::new()
        }
    };
    let shot_json = flutter_rpc_call(&mut socket, 3, "_flutter.screenshot", serde_json::json!({}))?;
    let _ = socket.close(None);
    let png_bytes = parse_flutter_screenshot_png(&shot_json)?;
    let (width, height, rgba) = decode_png_rgba(&png_bytes)?;
    Ok(VisualFrameCapture {
        width,
        height,
        rgba,
        png_bytes,
        root_nodes,
        warning,
    })
}

#[allow(dead_code)]
pub(crate) fn flutter_select_widget(ws_uri: &str, value_id: &str) -> UiResult<Option<String>> {
    let mut socket = connect_flutter_ws(ws_uri)?;
    let vm_json = flutter_rpc_call(&mut socket, 1, "getVM", serde_json::json!({}))?;
    let isolate_id = parse_flutter_vm_main_isolate(&vm_json)?;
    let _ = flutter_rpc_call(
        &mut socket,
        2,
        "ext.flutter.inspector.setSelectionById",
        serde_json::json!({
            "isolateId": isolate_id,
            "objectGroup": "operon_visual",
            "arg": value_id,
        }),
    );
    let layout_json = flutter_rpc_call(
        &mut socket,
        3,
        "ext.flutter.inspector.getLayoutExplorerNode",
        serde_json::json!({
            "isolateId": isolate_id,
            "id": value_id,
            "groupName": "operon_visual",
            "subtreeDepth": 1,
        }),
    );
    let _ = socket.close(None);
    let Ok(raw) = layout_json else {
        return Ok(None);
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Ok(None);
    };
    let Ok(res) = unwrap_jsonrpc_result(&val) else {
        return Ok(None);
    };
    let node = res.get("result").unwrap_or(res);
    let mut parts = Vec::new();
    if let Some(size) = node.get("size") {
        if let (Some(w), Some(h)) = (
            size.get("width").and_then(|v| v.as_f64()),
            size.get("height").and_then(|v| v.as_f64()),
        ) {
            parts.push(format!("size={w:.1}x{h:.1}"));
        }
    }
    if let Some(constraints) = node.get("constraints").and_then(|c| c.get("type")) {
        if let Some(t) = constraints.as_str() {
            parts.push(format!("constraints={t}"));
        }
    }
    if parts.is_empty() {
        Ok(None)
    } else {
        Ok(Some(parts.join(", ")))
    }
}

// --- iOS Simulator (simctl + AXUIElement + optional MIT idb) ---------------

fn clean_simctl_runtime(raw: &str) -> String {
    let tail = raw.rsplit('.').next().unwrap_or(raw);
    if let Some(rest) = tail.strip_prefix("iOS-") {
        format!("iOS {}", rest.replace('-', "."))
    } else if let Some(rest) = tail.strip_prefix("watchOS-") {
        format!("watchOS {}", rest.replace('-', "."))
    } else if let Some(rest) = tail.strip_prefix("tvOS-") {
        format!("tvOS {}", rest.replace('-', "."))
    } else if let Some(rest) = tail.strip_prefix("xrOS-") {
        format!("visionOS {}", rest.replace('-', "."))
    } else {
        tail.replace('-', " ")
    }
}

#[allow(dead_code)]
pub(crate) fn parse_simctl_booted_devices(json: &str) -> Vec<VisualTargetKind> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(devices_obj) = val.get("devices").and_then(|d| d.as_object()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (runtime_key, list) in devices_obj {
        let Some(arr) = list.as_array() else {
            continue;
        };
        let runtime = clean_simctl_runtime(runtime_key);
        for dev in arr {
            let state = dev.get("state").and_then(|s| s.as_str()).unwrap_or("");
            if !state.eq_ignore_ascii_case("Booted") {
                continue;
            }
            let Some(udid) = dev.get("udid").and_then(|s| s.as_str()) else {
                continue;
            };
            let name = dev
                .get("name")
                .and_then(|s| s.as_str())
                .unwrap_or("iOS Simulator");
            out.push(VisualTargetKind::IosSimulator {
                udid: udid.to_owned(),
                name: name.to_owned(),
                runtime: runtime.clone(),
            });
        }
    }
    out
}

fn normalize_rect_to_frame(raw: [f32; 4], frame: [f32; 4]) -> [f32; 4] {
    if !raw.iter().all(|v| v.is_finite()) || !frame.iter().all(|v| v.is_finite()) {
        return [0.0; 4];
    }
    if frame[2] <= 0.0 || frame[3] <= 0.0 || raw[2] < 0.0 || raw[3] < 0.0 {
        return [0.0; 4];
    }
    let fw = frame[2].max(1.0);
    let fh = frame[3].max(1.0);
    let nx = ((raw[0] - frame[0]) / fw).clamp(0.0, 1.0);
    let ny = ((raw[1] - frame[1]) / fh).clamp(0.0, 1.0);
    let nw = (raw[2] / fw).clamp(0.0, 1.0 - nx);
    let nh = (raw[3] / fh).clamp(0.0, 1.0 - ny);
    [nx, ny, nw, nh]
}

fn parse_idb_node_value(
    val: &serde_json::Value,
    idx_path: &str,
    screen_w: f32,
    screen_h: f32,
    depth: usize,
    remaining: &mut usize,
) -> Option<VisualNode> {
    if depth >= MAX_UI_TREE_DEPTH || *remaining == 0 {
        return None;
    }
    let obj = val.as_object()?;
    let frame = obj.get("frame").and_then(|f| {
        let x = f.get("x").and_then(|v| v.as_f64())? as f32;
        let y = f.get("y").and_then(|v| v.as_f64())? as f32;
        let w = f.get("width").and_then(|v| v.as_f64())? as f32;
        let h = f.get("height").and_then(|v| v.as_f64())? as f32;
        if !(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite()) {
            return None;
        }
        Some([x, y, w, h])
    })?;
    *remaining -= 1;
    let role = obj
        .get("type")
        .or_else(|| obj.get("role"))
        .and_then(|v| v.as_str())
        .unwrap_or("AXElement");
    let ax_label = obj
        .get("AXLabel")
        .or_else(|| obj.get("title"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let ax_id = obj
        .get("AXUniqueId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let ax_val = obj
        .get("AXValue")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let label = match ax_label {
        Some(l) => format!("{role} \"{l}\""),
        None => role.to_owned(),
    };
    let secondary = ax_id.or(ax_val).map(str::to_owned);
    let mut attributes = Vec::new();
    if let Some(id) = ax_id {
        attributes.push((String::from("AXIdentifier"), id.to_owned()));
    }
    if let Some(l) = ax_label {
        attributes.push((String::from("AXLabel"), l.to_owned()));
    }
    if let Some(v) = ax_val {
        attributes.push((String::from("AXValue"), v.to_owned()));
    }
    let mut children = Vec::new();
    if depth + 1 < MAX_UI_TREE_DEPTH && *remaining > 0 {
        if let Some(arr) = obj.get("children").and_then(|v| v.as_array()) {
            for (i, ch) in arr.iter().enumerate() {
                if *remaining == 0 {
                    break;
                }
                if let Some(node) = parse_idb_node_value(
                    ch,
                    &format!("{idx_path}.{i}"),
                    screen_w,
                    screen_h,
                    depth + 1,
                    remaining,
                ) {
                    children.push(node);
                }
            }
        }
    }
    let norm = normalize_rect_to_frame(frame, [0.0, 0.0, screen_w, screen_h]);
    Some(VisualNode {
        id: format!("ios-idb-{idx_path}"),
        label,
        secondary,
        bounds: norm,
        raw_bounds: frame,
        source: Some(VisualFrameworkSource {
            framework: String::from("ios-ax"),
            component_name: Some(role.to_owned()),
            ..Default::default()
        }),
        attributes,
        children,
    })
}

fn extract_idb_point_frame(json: &str) -> Option<(u32, u32)> {
    fn from_value(val: &serde_json::Value) -> Option<(u32, u32)> {
        if let Some(arr) = val.as_array() {
            for item in arr {
                if let Some(sz) = from_value(item) {
                    return Some(sz);
                }
            }
            return None;
        }
        let obj = val.as_object()?;
        if let Some(f) = obj.get("frame") {
            let w = f.get("width").and_then(|v| v.as_f64())?;
            let h = f.get("height").and_then(|v| v.as_f64())?;
            if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
                return Some((w.round().max(1.0) as u32, h.round().max(1.0) as u32));
            }
        }
        if let Some(arr) = obj.get("children").and_then(|v| v.as_array()) {
            for ch in arr {
                if let Some(sz) = from_value(ch) {
                    return Some(sz);
                }
            }
        }
        None
    }
    let trimmed = json.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        return from_value(&val);
    }
    for line in trimmed.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(l) {
            if let Some(sz) = from_value(&val) {
                return Some(sz);
            }
        }
    }
    None
}

#[allow(dead_code)]
pub(crate) fn parse_idb_ui_tree(
    json: &str,
    screen_w: u32,
    screen_h: u32,
) -> UiResult<Vec<VisualNode>> {
    let trimmed = json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let sw = (screen_w.max(1)) as f32;
    let sh = (screen_h.max(1)) as f32;
    let mut remaining = MAX_UI_TREE_NODES;
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(arr) = val.as_array() {
            let mut out = Vec::new();
            for (i, v) in arr.iter().enumerate() {
                if remaining == 0 {
                    break;
                }
                if let Some(node) =
                    parse_idb_node_value(v, &i.to_string(), sw, sh, 0, &mut remaining)
                {
                    out.push(node);
                }
            }
            return Ok(out);
        }
        if let Some(node) = parse_idb_node_value(&val, "0", sw, sh, 0, &mut remaining) {
            return Ok(vec![node]);
        }
    }
    let mut nodes = Vec::new();
    for (i, line) in trimmed.lines().enumerate() {
        if remaining == 0 {
            break;
        }
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let val: serde_json::Value =
            serde_json::from_str(l).map_err(|e| format!("Invalid idb JSON: {e}"))?;
        if let Some(node) = parse_idb_node_value(&val, &i.to_string(), sw, sh, 0, &mut remaining) {
            nodes.push(node);
        }
    }
    Ok(nodes)
}

#[allow(dead_code)]
pub(crate) fn normalize_ax_nodes_to_frame(
    nodes: &[crate::sys::AxNodeRaw],
    content_bounds: [f32; 4],
) -> Vec<VisualNode> {
    fn convert_one(
        raw: &crate::sys::AxNodeRaw,
        content_bounds: [f32; 4],
        path: &str,
    ) -> VisualNode {
        let norm = normalize_rect_to_frame(raw.frame, content_bounds);
        let label = match raw
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(t) => format!("{} \"{t}\"", raw.role),
            None => raw.role.clone(),
        };
        let secondary = raw
            .identifier
            .as_deref()
            .or(raw.value.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let mut attributes = Vec::new();
        if let Some(id) = raw.identifier.as_deref().filter(|s| !s.is_empty()) {
            attributes.push((String::from("AXIdentifier"), id.to_owned()));
        }
        if let Some(t) = raw.title.as_deref().filter(|s| !s.is_empty()) {
            attributes.push((String::from("AXTitle"), t.to_owned()));
        }
        if let Some(v) = raw.value.as_deref().filter(|s| !s.is_empty()) {
            attributes.push((String::from("AXValue"), v.to_owned()));
        }
        let children = raw
            .children
            .iter()
            .enumerate()
            .map(|(i, c)| convert_one(c, content_bounds, &format!("{path}.{i}")))
            .collect();
        VisualNode {
            id: format!("ios-ax-{path}"),
            label,
            secondary,
            bounds: norm,
            raw_bounds: raw.frame,
            source: Some(VisualFrameworkSource {
                framework: String::from("ios-ax"),
                component_name: Some(raw.role.clone()),
                ..Default::default()
            }),
            attributes,
            children,
        }
    }

    nodes
        .iter()
        .enumerate()
        .map(|(i, n)| convert_one(n, content_bounds, &i.to_string()))
        .collect()
}

#[allow(dead_code)]
pub(crate) fn discover_ios_simulators() -> (Vec<VisualTargetKind>, Vec<String>) {
    let mut warnings = Vec::new();
    match run_visual_tool_command(
        "xcrun",
        &["simctl", "list", "devices", "booted", "--json"],
        Duration::from_secs(6),
        2 * 1024 * 1024,
    ) {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            (parse_simctl_booted_devices(&stdout), warnings)
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            if !err.is_empty() {
                warnings.push(err);
            }
            (Vec::new(), warnings)
        }
        Err(err) => {
            warnings.push(err);
            (Vec::new(), warnings)
        }
    }
}

#[allow(dead_code)]
pub(crate) fn ios_simulator_capture_frame(
    udid: &str,
    device_name: &str,
) -> UiResult<VisualFrameCapture> {
    let shot = run_visual_tool_command(
        "xcrun",
        &["simctl", "io", udid, "screenshot", "--type=png", "-"],
        TOOL_TIMEOUT,
        TOOL_MAX_STDOUT,
    )?;
    if !shot.status.success() {
        let stderr = String::from_utf8_lossy(&shot.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            String::from("xcrun simctl screenshot failed")
        } else {
            stderr
        });
    }
    let png_bytes = shot.stdout;
    let (width, height, rgba) = decode_png_rgba(&png_bytes)?;

    let mut warning = None;
    let mut root_nodes = Vec::new();
    if command_exists_on_path("idb") {
        if let Ok(out) = run_visual_tool_command(
            "idb",
            &["ui", "describe-all", "--udid", udid, "--json"],
            Duration::from_secs(6),
            4 * 1024 * 1024,
        ) {
            if out.status.success() {
                let raw = String::from_utf8_lossy(&out.stdout);
                let (norm_w, norm_h) = extract_idb_point_frame(&raw).unwrap_or((width, height));
                if let Ok(parsed) = parse_idb_ui_tree(&raw, norm_w, norm_h) {
                    root_nodes = parsed;
                }
            }
        }
    }
    if root_nodes.is_empty() {
        match crate::sys::ios_simulator_ax_tree(device_name) {
            Ok(ax) => {
                if !ax.trusted {
                    warning = Some(
                        tr("アクセシビリティ権限がないため、範囲選択モードで動作しています（システム設定 > プライバシーとセキュリティ > アクセシビリティ）。")
                            .to_owned(),
                    );
                } else if let Some(content_bounds) = ax.content_bounds {
                    root_nodes = normalize_ax_nodes_to_frame(&ax.nodes, content_bounds);
                }
            }
            Err(err) => {
                warning = Some(err.to_string());
            }
        }
    }

    Ok(VisualFrameCapture {
        width,
        height,
        rgba,
        png_bytes,
        root_nodes,
        warning,
    })
}

// --- Android (adb + roxmltree) ----------------------------------------------

#[allow(dead_code)]
pub(crate) fn resolve_adb_binary() -> Option<PathBuf> {
    if let Some(path_var) = crate::current_command_path() {
        if let Some(found) = std::env::split_paths(&path_var)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join("adb"))
            .find(|p| is_executable_file(p.clone()))
        {
            return Some(found);
        }
    }
    for env_key in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(sdk) = std::env::var_os(env_key) {
            let candidate = PathBuf::from(sdk).join("platform-tools").join("adb");
            if is_executable_file(candidate.clone()) {
                return Some(candidate);
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let candidate = PathBuf::from(home)
            .join("Library")
            .join("Android")
            .join("sdk")
            .join("platform-tools")
            .join("adb");
        if is_executable_file(candidate.clone()) {
            return Some(candidate);
        }
    }
    None
}

#[allow(dead_code)]
pub(crate) fn parse_adb_devices(stdout: &str) -> (Vec<VisualTargetKind>, Vec<String>) {
    let mut devices = Vec::new();
    let mut warnings = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("List of devices") || trimmed.starts_with('*')
        {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        let Some(state) = parts.next() else {
            continue;
        };
        match state {
            "device" => {
                let model = parts
                    .find_map(|tok| tok.strip_prefix("model:"))
                    .map(|m| m.replace('_', " "))
                    .unwrap_or_default();
                devices.push(VisualTargetKind::AndroidDevice {
                    serial: serial.to_owned(),
                    model,
                });
            }
            "unauthorized" => {
                warnings.push(tf!(
                    "Android 端末 {serial} が未承認です。端末側の USB デバッグ許可ダイアログを確認してください。",
                    serial = serial
                ));
            }
            "offline" => {
                warnings.push(tf!(
                    "Android 端末 {serial} がオフラインです。",
                    serial = serial
                ));
            }
            _ => {}
        }
    }
    (devices, warnings)
}

#[allow(dead_code)]
pub(crate) fn extract_uiautomator_xml(raw: &str) -> Option<&str> {
    let start = raw.find("<?xml").or_else(|| raw.find("<hierarchy"))?;
    let end_tag = "</hierarchy>";
    let end_rel = raw[start..].find(end_tag)?;
    Some(&raw[start..start + end_rel + end_tag.len()])
}

fn parse_android_bounds(raw: &str) -> Option<[f32; 4]> {
    // Format: "[x1,y1][x2,y2]"
    let inner = raw.trim().strip_prefix('[')?.strip_suffix(']')?;
    let (p1, p2) = inner.split_once("][")?;
    let (x1, y1) = p1.split_once(',')?;
    let (x2, y2) = p2.split_once(',')?;
    let x1: f32 = x1.trim().parse().ok()?;
    let y1: f32 = y1.trim().parse().ok()?;
    let x2: f32 = x2.trim().parse().ok()?;
    let y2: f32 = y2.trim().parse().ok()?;
    if !(x1.is_finite() && y1.is_finite() && x2.is_finite() && y2.is_finite()) {
        return None;
    }
    Some([x1, y1, (x2 - x1).max(0.0), (y2 - y1).max(0.0)])
}

fn convert_android_xml_node(
    node: roxmltree::Node<'_, '_>,
    idx_path: &str,
    screen_w: f32,
    screen_h: f32,
    depth: usize,
    remaining: &mut usize,
) -> Option<VisualNode> {
    if depth >= MAX_UI_TREE_DEPTH || *remaining == 0 || !node.is_element() {
        return None;
    }
    let tag = node.tag_name().name();
    if tag != "node" {
        return None;
    }
    *remaining -= 1;
    let class_name = node.attribute("class").unwrap_or("View");
    let short_class = class_name.rsplit('.').next().unwrap_or(class_name);
    let resource_id = node
        .attribute("resource-id")
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let text = node
        .attribute("text")
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let content_desc = node
        .attribute("content-desc")
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let package = node
        .attribute("package")
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let raw_bounds = node
        .attribute("bounds")
        .and_then(parse_android_bounds)
        .unwrap_or([0.0, 0.0, 0.0, 0.0]);
    let norm = normalize_rect_to_frame(raw_bounds, [0.0, 0.0, screen_w, screen_h]);

    let label = match text.or(content_desc) {
        Some(t) => format!("{short_class} \"{t}\""),
        None => short_class.to_owned(),
    };
    let secondary = resource_id.or(content_desc).or(text).map(str::to_owned);

    let mut attributes = Vec::new();
    attributes.push((String::from("class"), class_name.to_owned()));
    if let Some(rid) = resource_id {
        attributes.push((String::from("resource-id"), rid.to_owned()));
    }
    if let Some(cd) = content_desc {
        attributes.push((String::from("content-desc"), cd.to_owned()));
    }
    if let Some(txt) = text {
        attributes.push((String::from("text"), txt.to_owned()));
    }
    if let Some(pkg) = package {
        attributes.push((String::from("package"), pkg.to_owned()));
    }

    let mut children = Vec::new();
    if depth + 1 < MAX_UI_TREE_DEPTH && *remaining > 0 {
        for (i, ch) in node.children().filter(|c| c.is_element()).enumerate() {
            if *remaining == 0 {
                break;
            }
            if let Some(parsed) = convert_android_xml_node(
                ch,
                &format!("{idx_path}.{i}"),
                screen_w,
                screen_h,
                depth + 1,
                remaining,
            ) {
                children.push(parsed);
            }
        }
    }

    Some(VisualNode {
        id: format!("android-{idx_path}"),
        label,
        secondary,
        bounds: norm,
        raw_bounds,
        source: Some(VisualFrameworkSource {
            framework: String::from("android-ui"),
            component_name: Some(short_class.to_owned()),
            ..Default::default()
        }),
        attributes,
        children,
    })
}

#[allow(dead_code)]
pub(crate) fn parse_android_uiautomator_xml(
    xml: &str,
    screen_w: u32,
    screen_h: u32,
) -> UiResult<Vec<VisualNode>> {
    let extracted = extract_uiautomator_xml(xml)
        .ok_or_else(|| String::from("No <hierarchy> XML found in uiautomator output"))?;
    let doc = roxmltree::Document::parse(extracted)
        .map_err(|e| format!("Invalid uiautomator XML: {e}"))?;
    let root = doc.root_element();
    let sw = (screen_w.max(1)) as f32;
    let sh = (screen_h.max(1)) as f32;
    let mut nodes = Vec::new();
    let mut remaining = MAX_UI_TREE_NODES;
    for (i, ch) in root.children().filter(|c| c.is_element()).enumerate() {
        if remaining == 0 {
            break;
        }
        if let Some(parsed) =
            convert_android_xml_node(ch, &i.to_string(), sw, sh, 0, &mut remaining)
        {
            nodes.push(parsed);
        }
    }
    Ok(nodes)
}

#[allow(dead_code)]
pub(crate) fn discover_android_devices() -> (Vec<VisualTargetKind>, Vec<String>) {
    let Some(adb) = resolve_adb_binary() else {
        return (Vec::new(), Vec::new());
    };
    let adb_str = adb.to_string_lossy();
    match run_visual_tool_command(
        &adb_str,
        &["devices", "-l"],
        Duration::from_secs(5),
        512 * 1024,
    ) {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            parse_adb_devices(&stdout)
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            let warnings = if err.is_empty() { vec![] } else { vec![err] };
            (Vec::new(), warnings)
        }
        Err(err) => (Vec::new(), vec![err]),
    }
}

#[allow(dead_code)]
pub(crate) fn android_capture_frame(serial: &str) -> UiResult<VisualFrameCapture> {
    let adb = resolve_adb_binary().ok_or_else(|| {
        tr("adb が見つかりませんでした。PATH または ANDROID_HOME を確認してください。").to_owned()
    })?;
    let adb_str = adb.to_string_lossy().into_owned();
    let shot = run_visual_tool_command(
        &adb_str,
        &["-s", serial, "exec-out", "screencap", "-p"],
        TOOL_TIMEOUT,
        TOOL_MAX_STDOUT,
    )?;
    if !shot.status.success() {
        let err = String::from_utf8_lossy(&shot.stderr).trim().to_owned();
        return Err(if err.is_empty() {
            String::from("adb screencap failed")
        } else {
            err
        });
    }
    let png_bytes = shot.stdout;
    let (width, height, rgba) = decode_png_rgba(&png_bytes)?;

    let mut root_nodes = Vec::new();
    let mut warning = None;
    let tty_dump = run_visual_tool_command(
        &adb_str,
        &["-s", serial, "exec-out", "uiautomator", "dump", "/dev/tty"],
        Duration::from_secs(8),
        4 * 1024 * 1024,
    );
    let mut parsed_ok = false;
    if let Ok(out) = tty_dump {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Ok(nodes) = parse_android_uiautomator_xml(&text, width, height) {
                root_nodes = nodes;
                parsed_ok = true;
            }
        }
    }
    if !parsed_ok {
        let fallback_dump = run_visual_tool_command(
            &adb_str,
            &[
                "-s",
                serial,
                "shell",
                "uiautomator",
                "dump",
                "/sdcard/operon_ui.xml",
            ],
            Duration::from_secs(8),
            512 * 1024,
        );
        if fallback_dump.is_ok_and(|o| o.status.success()) {
            if let Ok(cat) = run_visual_tool_command(
                &adb_str,
                &["-s", serial, "exec-out", "cat", "/sdcard/operon_ui.xml"],
                Duration::from_secs(6),
                4 * 1024 * 1024,
            ) {
                if cat.status.success() {
                    let text = String::from_utf8_lossy(&cat.stdout);
                    if let Ok(nodes) = parse_android_uiautomator_xml(&text, width, height) {
                        root_nodes = nodes;
                        parsed_ok = true;
                    }
                }
            }
            let _ = run_visual_tool_command(
                &adb_str,
                &["-s", serial, "shell", "rm", "/sdcard/operon_ui.xml"],
                Duration::from_secs(3),
                64 * 1024,
            );
        }
    }
    if !parsed_ok {
        warning = Some(
            tr("UI ツリーを取得できなかったため、範囲選択モードで動作しています。").to_owned(),
        );
    }

    Ok(VisualFrameCapture {
        width,
        height,
        rgba,
        png_bytes,
        root_nodes,
        warning,
    })
}

// --- Unified Discovery & Capture --------------------------------------------

#[allow(dead_code)]
pub(crate) fn discover_visual_targets(
    terminal_scrollback_hints: &[String],
) -> (Vec<VisualTargetKind>, Vec<String>) {
    let mut targets = Vec::new();
    let mut warnings = Vec::new();

    let mut seen_uris = HashSet::new();
    for hint in terminal_scrollback_hints {
        for uri in extract_flutter_vm_uris_from_text(hint) {
            if seen_uris.insert(uri.clone()) {
                targets.push(VisualTargetKind::FlutterVm {
                    label: uri.clone(),
                    uri,
                });
            }
        }
    }

    let (ios_targets, ios_warnings) = discover_ios_simulators();
    targets.extend(ios_targets);
    warnings.extend(ios_warnings);

    let (android_targets, android_warnings) = discover_android_devices();
    targets.extend(android_targets);
    warnings.extend(android_warnings);

    (targets, warnings)
}

#[allow(dead_code)]
pub(crate) fn capture_visual_target_frame(
    target: &VisualTargetKind,
) -> UiResult<VisualFrameCapture> {
    match target {
        VisualTargetKind::FlutterVm { uri, .. } => flutter_capture_frame(uri),
        VisualTargetKind::IosSimulator { udid, name, .. } => {
            ios_simulator_capture_frame(udid, name)
        }
        VisualTargetKind::AndroidDevice { serial, .. } => android_capture_frame(serial),
    }
}

// --- Canvas Hit Testing & Cropped PNG Export --------------------------------

#[allow(dead_code)]
pub(crate) fn hit_test_visual_node(
    nodes: &[VisualNode],
    norm_x: f32,
    norm_y: f32,
) -> Option<&VisualNode> {
    fn visit<'a>(node: &'a VisualNode, nx: f32, ny: f32, best: &mut Option<(f32, &'a VisualNode)>) {
        let [x, y, w, h] = node.bounds;
        let inside = w > 0.0 && h > 0.0 && nx >= x && nx <= x + w && ny >= y && ny <= y + h;
        if inside {
            let area = w * h;
            let replace = match *best {
                None => true,
                Some((best_area, _)) => area <= best_area,
            };
            if replace {
                *best = Some((area, node));
            }
        }
        for child in &node.children {
            visit(child, nx, ny, best);
        }
    }
    let mut best = None;
    for node in nodes {
        visit(node, norm_x, norm_y, &mut best);
    }
    best.map(|(_, n)| n)
}

#[allow(dead_code)]
pub(crate) fn nodes_in_region(nodes: &[VisualNode], norm_rect: [f32; 4]) -> Vec<&VisualNode> {
    fn visit<'a>(node: &'a VisualNode, r: [f32; 4], out: &mut Vec<&'a VisualNode>) {
        if out.len() >= 16 {
            return;
        }
        let [x, y, w, h] = node.bounds;
        if w > 0.0 && h > 0.0 {
            let intersects = !(x + w < r[0] || x > r[0] + r[2] || y + h < r[1] || y > r[1] + r[3]);
            if intersects && (node.children.is_empty() || node.secondary.is_some()) {
                out.push(node);
            }
        }
        for child in &node.children {
            visit(child, r, out);
        }
    }
    let mut out = Vec::new();
    for node in nodes {
        visit(node, norm_rect, &mut out);
    }
    out
}

#[allow(dead_code)]
pub(crate) fn visual_node_to_payload(
    node: &VisualNode,
    frame_w: u32,
    frame_h: u32,
) -> VisualTargetPayload {
    let rect = if node.raw_bounds[2] > 0.0 && node.raw_bounds[3] > 0.0 {
        VisualBoundingBox {
            x: node.raw_bounds[0],
            y: node.raw_bounds[1],
            width: node.raw_bounds[2],
            height: node.raw_bounds[3],
        }
    } else {
        VisualBoundingBox {
            x: node.bounds[0] * frame_w as f32,
            y: node.bounds[1] * frame_h as f32,
            width: node.bounds[2] * frame_w as f32,
            height: node.bounds[3] * frame_h as f32,
        }
    };
    VisualTargetPayload {
        kind: String::from("element"),
        tag: Some(node.label.clone()),
        id_attr: None,
        classes: Vec::new(),
        test_id: None,
        text_preview: node.secondary.clone(),
        selector: Some(node.id.clone()),
        rect,
        viewport_size: Some([frame_w as f32, frame_h as f32]),
        source: node.source.clone(),
        styles: None,
        intersecting_summary: Vec::new(),
        extra_attrs: node.attributes.clone(),
    }
}

#[allow(dead_code)]
pub(crate) fn save_cropped_rgba_png(
    tab_id: Uuid,
    rgba: &[u8],
    img_w: u32,
    img_h: u32,
    norm_rect: [f32; 4],
) -> UiResult<PathBuf> {
    if img_w == 0
        || img_h == 0
        || rgba.len() < (img_w as usize) * (img_h as usize) * 4
        || !norm_rect.iter().all(|v| v.is_finite())
        || norm_rect[2] <= 0.0
        || norm_rect[3] <= 0.0
    {
        return Err(tr("トリミング範囲が空です。").to_owned());
    }
    let rx0 = norm_rect[0];
    let ry0 = norm_rect[1];
    let rx1 = rx0 + norm_rect[2];
    let ry1 = ry0 + norm_rect[3];
    if !rx1.is_finite() || !ry1.is_finite() || rx1 <= 0.0 || ry1 <= 0.0 || rx0 >= 1.0 || ry0 >= 1.0
    {
        return Err(tr("トリミング範囲が空です。").to_owned());
    }
    let ix0 = rx0.clamp(0.0, 1.0);
    let iy0 = ry0.clamp(0.0, 1.0);
    let ix1 = rx1.clamp(0.0, 1.0);
    let iy1 = ry1.clamp(0.0, 1.0);
    if ix1 - ix0 <= 0.0 || iy1 - iy0 <= 0.0 {
        return Err(tr("トリミング範囲が空です。").to_owned());
    }
    let img = image::RgbaImage::from_raw(img_w, img_h, rgba.to_vec())
        .ok_or_else(|| tr("スクリーンショットのデコードに失敗しました。").to_owned())?;
    let x0 = (ix0 * img_w as f32).floor() as u32;
    let y0 = (iy0 * img_h as f32).floor() as u32;
    let x0 = x0.min(img_w.saturating_sub(1));
    let y0 = y0.min(img_h.saturating_sub(1));
    let x1 = (ix1 * img_w as f32).ceil() as u32;
    let y1 = (iy1 * img_h as f32).ceil() as u32;
    let w = x1.saturating_sub(x0).max(1).min(img_w - x0);
    let h = y1.saturating_sub(y0).max(1).min(img_h - y0);

    let cropped = image::imageops::crop_imm(&img, x0, y0, w, h).to_image();
    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(cropped)
        .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {e}"))?;

    let dir = visual_temp_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    cleanup_stale_visual_temp_files();
    let nonce = CROP_NONCE.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!("visual-{tab_id}-{nonce}.png"));
    fs::write(&path, &png_bytes).map_err(|e| e.to_string())?;
    Ok(path)
}
