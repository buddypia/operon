//! Built-in browser state machine, URL normalization, scheme allowlist,
//! and bounded local HTML fallback extraction.

use crate::viewer::browser_inspector::{
    clear_snapshot_writes, concise_visual_item_label, VisualAnnotationItem, VisualSelectionMode,
    VisualTargetPayload, MAX_VISUAL_QUEUE_ITEMS,
};
use crate::*;
use std::fmt::Write as _;

#[allow(dead_code)]
pub(crate) type BrowserTabId = Uuid;

#[allow(dead_code)]
pub(crate) const VISUAL_SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(10);

const MAX_HTML_SCAN_BYTES: usize = 512 * 1024;
const MAX_HTML_SUMMARY_BYTES: usize = 16 * 1024;
const MAX_HTML_LINKS: usize = 64;
const MAX_LOCAL_HTML_HISTORY: usize = 16;
const MIN_BROWSER_ZOOM: f32 = 0.5;
const MAX_BROWSER_ZOOM: f32 = 3.0;
const ZOOM_STEP: f32 = 0.1;

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct BrowserVisualState {
    pub(crate) mode: VisualSelectionMode,
    pub(crate) motion_frozen: bool,
    pub(crate) hovered: Option<VisualTargetPayload>,
    pub(crate) next_item_id: u64,
    pub(crate) queue: Vec<VisualAnnotationItem>,
    pub(crate) instruction: String,
    pub(crate) attach_screenshot: bool,
    pub(crate) target_session: Option<Uuid>,
    pub(crate) pending_snapshots: HashMap<u64, Instant>,
    pub(crate) pending_send_after_snapshot: bool,
    pub(crate) last_injected_url: Option<String>,
    pub(crate) was_loading: bool,
}

impl Default for BrowserVisualState {
    fn default() -> Self {
        Self {
            mode: VisualSelectionMode::Off,
            motion_frozen: false,
            hovered: None,
            next_item_id: 1,
            queue: Vec::new(),
            instruction: String::new(),
            attach_screenshot: true,
            target_session: None,
            pending_snapshots: HashMap::new(),
            pending_send_after_snapshot: false,
            last_injected_url: None,
            was_loading: false,
        }
    }
}

#[allow(dead_code)]
impl BrowserVisualState {
    pub(crate) fn push_payload(&mut self, payload: VisualTargetPayload) -> Option<u64> {
        if self.queue.len() >= MAX_VISUAL_QUEUE_ITEMS {
            return None;
        }
        let item_id = self.next_item_id;
        self.next_item_id = self.next_item_id.saturating_add(1);
        let label = concise_visual_item_label(&payload);
        self.queue.push(VisualAnnotationItem {
            item_id,
            label,
            payload,
            note: None,
            snapshot_path: None,
        });
        Some(item_id)
    }

    pub(crate) fn attach_snapshot_path(&mut self, item_id: u64, path: Option<PathBuf>) {
        self.pending_snapshots.remove(&item_id);
        if let Some(path) = path {
            if let Some(item) = self.queue.iter_mut().find(|item| item.item_id == item_id) {
                item.snapshot_path = Some(path);
            }
        }
    }

    pub(crate) fn prune_timed_out_snapshots(&mut self, now: Instant) -> bool {
        let before = self.pending_snapshots.len();
        self.pending_snapshots
            .retain(|_, started| now.saturating_duration_since(*started) < VISUAL_SNAPSHOT_TIMEOUT);
        self.pending_snapshots.len() < before
    }

    pub(crate) fn clear_pending_on_navigation(&mut self) {
        self.hovered = None;
        self.pending_snapshots.clear();
        self.pending_send_after_snapshot = false;
        self.last_injected_url = None;
    }

    pub(crate) fn clear_queue(&mut self) {
        self.queue.clear();
        self.pending_snapshots.clear();
        self.pending_send_after_snapshot = false;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocalHtmlSnapshot {
    pub(crate) path: PathBuf,
    pub(crate) title: Option<String>,
    pub(crate) preview: Option<String>,
    pub(crate) links: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct BrowserTab {
    pub(crate) id: BrowserTabId,
    /// The project whose tab row holds it (`Uuid::nil()` for hub tabs not tied
    /// to a specific project).
    pub(crate) project: Uuid,
    pub(crate) title: String,
    pub(crate) url_input: String,
    pub(crate) current_url: String,
    pub(crate) back_stack: Vec<String>,
    pub(crate) forward_stack: Vec<String>,
    pub(crate) is_loading: bool,
    pub(crate) progress: f32,
    pub(crate) find_open: bool,
    pub(crate) find_query: String,
    pub(crate) find_status: Option<(usize, usize)>,
    pub(crate) error: Option<String>,
    pub(crate) zoom: f32,
    pub(crate) pinned: bool,
    pub(crate) source_session: Option<Uuid>,
    pub(crate) local_html_preview: Option<String>,
    pub(crate) local_html_title: Option<String>,
    pub(crate) local_html_links: Vec<(String, String)>,
    pub(crate) local_html_path: Option<PathBuf>,
    pub(crate) local_markdown_source: Option<String>,
    pub(crate) local_html_cache: HashMap<String, LocalHtmlSnapshot>,
    pub(crate) reload_nonce: u64,
    pub(crate) stop_nonce: u64,
    pub(crate) find_nonce: u64,
    pub(crate) find_forward: bool,
    pub(crate) native_attached: bool,
    pub(crate) native_can_go_back: bool,
    pub(crate) native_can_go_forward: bool,
    pub(crate) visual: BrowserVisualState,
}

#[allow(dead_code)]
impl BrowserTab {
    pub(crate) fn new(project: Uuid, initial_url: &str) -> Self {
        Self {
            id: Uuid::new_v4(),
            project,
            title: String::new(),
            // An empty page has no address to edit, only one to type.
            url_input: if initial_url == "about:blank" {
                String::new()
            } else {
                initial_url.to_owned()
            },
            current_url: initial_url.to_owned(),
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            is_loading: false,
            progress: 0.0,
            find_open: false,
            find_query: String::new(),
            find_status: None,
            error: None,
            zoom: 1.0,
            pinned: false,
            source_session: None,
            local_html_preview: None,
            local_html_title: None,
            local_html_links: Vec::new(),
            local_html_path: None,
            local_markdown_source: None,
            local_html_cache: HashMap::new(),
            reload_nonce: 0,
            stop_nonce: 0,
            find_nonce: 0,
            find_forward: true,
            native_attached: false,
            native_can_go_back: false,
            native_can_go_forward: false,
            visual: BrowserVisualState::default(),
        }
    }

    pub(crate) fn is_blank(&self) -> bool {
        self.current_url == "about:blank"
    }

    pub(crate) fn is_local_markdown(&self) -> bool {
        self.local_html_path
            .as_deref()
            .is_some_and(is_markdown_output_path)
    }

    pub(crate) fn display_title(&self) -> String {
        if !self.title.trim().is_empty() {
            return self.title.trim().to_owned();
        }
        if let Some(name) = self
            .local_html_path
            .as_deref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
        {
            return name.to_owned();
        }
        if !self.current_url.is_empty() && self.current_url != "about:blank" {
            let stripped = self
                .current_url
                .strip_prefix("https://")
                .or_else(|| self.current_url.strip_prefix("http://"))
                .unwrap_or(&self.current_url);
            let short = stripped.trim_end_matches('/');
            if !short.is_empty() {
                return short.to_owned();
            }
        }
        tr("新しいタブ").to_owned()
    }

    pub(crate) fn can_go_back(&self) -> bool {
        if self.is_local_markdown() {
            !self.back_stack.is_empty()
        } else if self.native_attached {
            self.native_can_go_back
                || self
                    .back_stack
                    .last()
                    .is_some_and(|url| is_markdown_file_url(url))
        } else {
            !self.back_stack.is_empty()
        }
    }

    pub(crate) fn can_go_forward(&self) -> bool {
        if self.is_local_markdown() {
            !self.forward_stack.is_empty()
        } else if self.native_attached {
            self.native_can_go_forward
                || self
                    .forward_stack
                    .last()
                    .is_some_and(|url| is_markdown_file_url(url))
        } else {
            !self.forward_stack.is_empty()
        }
    }

    fn save_current_local_html(&mut self) {
        let Some(path) = self.local_html_path.clone() else {
            return;
        };
        if self.local_html_cache.len() >= MAX_LOCAL_HTML_HISTORY
            && !self.local_html_cache.contains_key(&self.current_url)
        {
            if let Some(first_key) = self.local_html_cache.keys().next().cloned() {
                self.local_html_cache.remove(&first_key);
            }
        }
        self.local_html_cache.insert(
            self.current_url.clone(),
            LocalHtmlSnapshot {
                path,
                title: self.local_html_title.clone(),
                preview: self.local_html_preview.clone(),
                links: self.local_html_links.clone(),
            },
        );
    }

    fn apply_local_html_for_url(&mut self, url: &str) {
        if let Some(snap) = self.local_html_cache.get(url).cloned() {
            if self.local_html_path.as_deref() != Some(snap.path.as_path()) {
                self.local_markdown_source = None;
            }
            self.local_html_path = Some(snap.path);
            self.local_html_title = snap.title;
            self.local_html_preview = snap.preview;
            self.local_html_links = snap.links;
        } else if !url.starts_with("file://")
            || self
                .local_html_path
                .as_deref()
                .is_some_and(|p| file_url_from_path(p) != url)
        {
            self.local_html_path = None;
            self.local_html_title = None;
            self.local_html_preview = None;
            self.local_html_links.clear();
            self.local_markdown_source = None;
        }
    }

    pub(crate) fn navigate_to_normalized(&mut self, normalized: String) {
        let changed = self.current_url != normalized;
        if !self.current_url.is_empty() && self.current_url != "about:blank" && changed {
            self.save_current_local_html();
            self.back_stack.push(self.current_url.clone());
            self.forward_stack.clear();
        }
        if changed {
            self.apply_local_html_for_url(&normalized);
            self.visual.clear_pending_on_navigation();
            self.title = if normalized == "about:blank"
                || normalized.starts_with("file://")
                || self.local_html_path.is_some()
            {
                String::new()
            } else {
                normalized.clone()
            };
        } else if normalized != "about:blank" && self.title.is_empty() {
            self.title = normalized.clone();
        }
        self.current_url = normalized.clone();
        self.url_input = if normalized == "about:blank" {
            String::new()
        } else {
            normalized.clone()
        };
        self.is_loading = normalized != "about:blank" && !self.is_local_markdown();
        self.progress = 0.0;
        self.find_status = None;
        self.error = None;
    }

    fn update_local_find_status(&mut self, advance: isize) {
        let Some(preview) = self.local_html_preview.as_deref() else {
            return;
        };
        let query = self.find_query.trim();
        if query.is_empty() {
            self.find_status = None;
            return;
        }
        let haystack = preview.to_lowercase();
        let needle = query.to_lowercase();
        let count = haystack.match_indices(&needle).count();
        if count == 0 {
            self.find_status = Some((0, 0));
            return;
        }
        let current = match self.find_status {
            Some((cur, total)) if total == count && cur >= 1 && cur <= count => cur,
            _ => 1,
        };
        let next = if advance == 0 {
            1
        } else {
            let zero_based = (current - 1) as isize + advance;
            let wrapped = zero_based.rem_euclid(count as isize) as usize;
            wrapped + 1
        };
        self.find_status = Some((next, count));
    }
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub(crate) struct BrowserState {
    /// Every open page, of every project. Which row shows one, and where, is
    /// the workspace's (`WorkspaceTab::Browser`).
    pub(crate) tabs: Vec<BrowserTab>,
    /// The page the controls act on: the one being drawn, or the one in front
    /// when a key is pressed (`focus`).
    pub(crate) active_tab: usize,
    /// Closed pages ⇧⌘T can bring back, newest last.
    pub(crate) closed: Vec<BrowserTab>,
}

#[allow(dead_code)]
pub(crate) fn file_url_from_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut out = String::with_capacity(7 + raw.len());
    out.push_str("file://");
    if !raw.starts_with('/') {
        out.push('/');
    }
    for byte in raw.as_bytes() {
        let b = *byte;
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn is_loopback_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    lower == "localhost"
        || lower.ends_with(".localhost")
        || lower == "127.0.0.1"
        || lower == "0.0.0.0"
        || lower == "[::1]"
}

fn authority_and_host(rest: &str) -> &str {
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    if authority.starts_with('[') {
        if let Some(end) = authority.find(']') {
            return &authority[..=end];
        }
    }
    authority.split(':').next().unwrap_or(authority)
}

fn percent_encode_url_tail(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        let b = *byte;
        let allowed = (0x21..=0x7e).contains(&b)
            && !matches!(
                b,
                b'<' | b'>' | b'"' | b'{' | b'}' | b'|' | b'\\' | b'^' | b'`'
            );
        if allowed {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

#[allow(dead_code)]
pub(crate) fn normalize_browser_url(raw: &str) -> std::result::Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::from("about:blank"));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(tr("この URL スキームは開けません。").to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "about:blank" {
        return Ok(String::from("about:blank"));
    }
    if lower.starts_with("about:blank#") {
        let frag = &trimmed["about:blank#".len()..];
        return Ok(format!("about:blank#{}", percent_encode_url_tail(frag)));
    }
    if let Some(rest) = trimmed
        .strip_prefix("http://")
        .or_else(|| lower.starts_with("http://").then(|| &trimmed[7..]))
    {
        if rest.trim().is_empty() {
            return Err(tr("この URL スキームは開けません。").to_owned());
        }
        return Ok(format!("http://{}", percent_encode_url_tail(rest)));
    }
    if let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| lower.starts_with("https://").then(|| &trimmed[8..]))
    {
        if rest.trim().is_empty() {
            return Err(tr("この URL スキームは開けません。").to_owned());
        }
        return Ok(format!("https://{}", percent_encode_url_tail(rest)));
    }
    if let Some(rest) = trimmed
        .strip_prefix("file://")
        .or_else(|| lower.starts_with("file://").then(|| &trimmed[7..]))
    {
        if rest.trim().is_empty() {
            return Err(tr("この URL スキームは開けません。").to_owned());
        }
        return Ok(format!("file://{}", percent_encode_url_tail(rest)));
    }
    if let Some((scheme, _)) = trimmed.split_once("://") {
        if !scheme.eq_ignore_ascii_case("http")
            && !scheme.eq_ignore_ascii_case("https")
            && !scheme.eq_ignore_ascii_case("file")
        {
            return Err(tr("この URL スキームは開けません。").to_owned());
        }
    }

    if trimmed.starts_with('/') {
        return Ok(file_url_from_path(Path::new(trimmed)));
    }

    // Distinguish `host:port` (e.g. `localhost:3000`, `127.0.0.1:8080`, `[::1]:5173`)
    // from dangerous or unknown schemes (`javascript:`, `data:`, `vbscript:`, etc.).
    let head = trimmed.split(['/', '?', '#']).next().unwrap_or(trimmed);
    let colon_pos = if head.starts_with('[') {
        head.find(']')
            .and_then(|end| head[end + 1..].find(':').map(|rel| end + 1 + rel))
    } else {
        head.find(':')
    };
    if let Some(pos) = colon_pos {
        let after_colon = &head[pos + 1..];
        let is_port = !after_colon.is_empty()
            && after_colon.len() <= 5
            && after_colon.bytes().all(|b| b.is_ascii_digit());
        if !is_port {
            return Err(tr("この URL スキームは開けません。").to_owned());
        }
    }

    let host = authority_and_host(trimmed);
    let encoded = percent_encode_url_tail(trimmed);
    if is_loopback_host(host) {
        return Ok(format!("http://{encoded}"));
    }
    Ok(format!("https://{encoded}"))
}

fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            if semi <= 12 {
                let entity = &after[..semi];
                let decoded = match entity {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                        u32::from_str_radix(&entity[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                    }
                    _ if entity.starts_with('#') => {
                        entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                    }
                    _ => None,
                };
                if let Some(ch) = decoded {
                    out.push(ch);
                    rest = &after[semi + 1..];
                    continue;
                }
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn extract_href_attr(attrs: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut idx = 0usize;
    while let Some(rel) = lower[idx..].find("href") {
        let pos = idx + rel;
        let boundary_before = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric();
        let after_key = pos + 4;
        if boundary_before {
            let mut cursor = after_key;
            while cursor < attrs.len() && attrs.as_bytes()[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor < attrs.len() && attrs.as_bytes()[cursor] == b'=' {
                cursor += 1;
                while cursor < attrs.len() && attrs.as_bytes()[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                if cursor < attrs.len() {
                    let quote = attrs.as_bytes()[cursor];
                    if quote == b'"' || quote == b'\'' {
                        let start = cursor + 1;
                        if let Some(end_rel) = attrs[start..].find(quote as char) {
                            return Some(decode_html_entities(
                                attrs[start..start + end_rel].trim(),
                            ));
                        }
                    } else {
                        let start = cursor;
                        let end = attrs[start..]
                            .find(|c: char| c.is_ascii_whitespace() || c == '>')
                            .map_or(attrs.len(), |r| start + r);
                        return Some(decode_html_entities(attrs[start..end].trim()));
                    }
                }
            }
        }
        idx = after_key;
    }
    None
}

fn is_safe_extracted_href(href: &str) -> bool {
    let trimmed = href.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    !(lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
        || lower.starts_with("data:"))
}

fn push_collapsed_text(buf: &mut String, text: &str, max_bytes: usize) {
    if buf.len() >= max_bytes {
        return;
    }
    let decoded = decode_html_entities(text);
    for ch in decoded.chars() {
        if ch.is_whitespace() {
            if !buf.is_empty() && !buf.ends_with([' ', '\n']) && buf.len() < max_bytes {
                buf.push(' ');
            }
        } else if buf.len() + ch.len_utf8() <= max_bytes {
            buf.push(ch);
        } else {
            break;
        }
    }
}

fn push_block_break(buf: &mut String, max_bytes: usize) {
    while buf.ends_with(' ') {
        buf.pop();
    }
    if !buf.is_empty() && !buf.ends_with('\n') && buf.len() < max_bytes {
        buf.push('\n');
    }
}

fn is_block_tag(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "p" | "div"
            | "section"
            | "article"
            | "header"
            | "footer"
            | "main"
            | "nav"
            | "aside"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "li"
            | "ul"
            | "ol"
            | "tr"
            | "table"
            | "blockquote"
            | "pre"
            | "br"
            | "hr"
    )
}

fn is_ignored_element(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "script" | "style" | "noscript" | "svg" | "template"
    )
}

/// Extract a bounded `(title, readable_text, links)` summary from HTML source
/// for headless/fallback preview when native `WKWebView` is unavailable.
#[allow(dead_code)]
pub(crate) fn extract_html_text_summary(
    html: &str,
) -> (Option<String>, String, Vec<(String, String)>) {
    let mut scan_end = html.len().min(MAX_HTML_SCAN_BYTES);
    while scan_end > 0 && !html.is_char_boundary(scan_end) {
        scan_end -= 1;
    }
    let src = &html[..scan_end];

    let mut title: Option<String> = None;
    let mut summary = String::new();
    let mut links: Vec<(String, String)> = Vec::new();

    let mut in_title = false;
    let mut title_buf = String::new();
    let mut active_link_href: Option<String> = None;
    let mut active_link_text = String::new();
    let mut ignored_tag: Option<String> = None;

    let mut cursor = 0usize;
    while cursor < src.len() {
        let rest = &src[cursor..];
        let Some(lt_rel) = rest.find('<') else {
            if ignored_tag.is_none() {
                if in_title {
                    title_buf.push_str(rest);
                } else {
                    push_collapsed_text(&mut summary, rest, MAX_HTML_SUMMARY_BYTES);
                    if active_link_href.is_some() {
                        push_collapsed_text(&mut active_link_text, rest, 256);
                    }
                }
            }
            break;
        };

        let text_chunk = &rest[..lt_rel];
        if !text_chunk.is_empty() && ignored_tag.is_none() {
            if in_title {
                title_buf.push_str(text_chunk);
            } else {
                push_collapsed_text(&mut summary, text_chunk, MAX_HTML_SUMMARY_BYTES);
                if active_link_href.is_some() {
                    push_collapsed_text(&mut active_link_text, text_chunk, 256);
                }
            }
        }

        let tag_start = cursor + lt_rel;
        let after_lt = &src[tag_start..];
        if after_lt.starts_with("<!--") {
            if let Some(comment_end) = after_lt.find("-->") {
                cursor = tag_start + comment_end + 3;
                continue;
            }
            break;
        }
        let Some(gt_rel) = after_lt.find('>') else {
            break;
        };
        let raw_tag = after_lt[1..gt_rel].trim();
        cursor = tag_start + gt_rel + 1;

        if raw_tag.is_empty() || raw_tag.starts_with('!') || raw_tag.starts_with('?') {
            continue;
        }

        let closing = raw_tag.starts_with('/');
        let tag_body = if closing {
            raw_tag[1..].trim()
        } else {
            raw_tag.trim_end_matches('/').trim()
        };
        let mut parts = tag_body.splitn(2, char::is_whitespace);
        let tag_name = parts.next().unwrap_or("").to_ascii_lowercase();
        let attrs = parts.next().unwrap_or("");

        if let Some(ref current_ignored) = ignored_tag {
            if closing && tag_name == *current_ignored {
                ignored_tag = None;
            }
            continue;
        }

        if !closing && is_ignored_element(&tag_name) && !raw_tag.ends_with('/') {
            ignored_tag = Some(tag_name);
            continue;
        }

        if tag_name == "title" {
            if closing {
                in_title = false;
                let cleaned = decode_html_entities(title_buf.trim())
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if !cleaned.is_empty() && title.is_none() {
                    title = Some(cleaned);
                }
                title_buf.clear();
            } else if !raw_tag.ends_with('/') {
                in_title = true;
                title_buf.clear();
            }
            continue;
        }

        if tag_name == "a" {
            if closing {
                if let Some(href) = active_link_href.take() {
                    let label = active_link_text.trim().to_owned();
                    let label = if label.is_empty() {
                        href.clone()
                    } else {
                        label
                    };
                    if links.len() < MAX_HTML_LINKS && is_safe_extracted_href(&href) {
                        links.push((label, href));
                    }
                }
                active_link_text.clear();
            } else if let Some(href) = extract_href_attr(attrs) {
                if is_safe_extracted_href(&href) {
                    active_link_href = Some(href);
                    active_link_text.clear();
                }
            }
        }

        if is_block_tag(&tag_name) {
            push_block_break(&mut summary, MAX_HTML_SUMMARY_BYTES);
        }
    }

    let cleaned_summary = summary
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    (title, cleaned_summary, links)
}

#[allow(dead_code)]
impl BrowserState {
    pub(crate) fn active(&self) -> Option<&BrowserTab> {
        self.tabs.get(self.active_tab)
    }

    pub(crate) fn active_mut(&mut self) -> Option<&mut BrowserTab> {
        self.tabs.get_mut(self.active_tab)
    }

    /// Makes `id` the page the controls act on. `false` when it is not open.
    pub(crate) fn focus(&mut self, id: BrowserTabId) -> bool {
        let index = self.tabs.iter().position(|tab| tab.id == id);
        if let Some(index) = index {
            self.active_tab = index;
        }
        index.is_some()
    }

    fn push_tab(&mut self, tab: BrowserTab) -> BrowserTabId {
        let id = tab.id;
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        id
    }

    /// A page with no address yet, the project's open one if it has one.
    pub(crate) fn blank_tab(&mut self, project: Uuid) -> BrowserTabId {
        let open = self
            .tabs
            .iter()
            .position(|tab| tab.project == project && tab.current_url == "about:blank");
        match open {
            Some(index) => {
                self.active_tab = index;
                self.tabs[index].id
            }
            None => self.push_tab(BrowserTab::new(project, "about:blank")),
        }
    }

    /// Closes a page, and keeps where it was for `reopen_tab`. What belongs to
    /// its native view goes, as the view does.
    pub(crate) fn close_tab(&mut self, id: BrowserTabId) {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        let mut tab = self.tabs.remove(index);
        if self.active_tab > index || self.active_tab >= self.tabs.len() {
            self.active_tab = self.active_tab.saturating_sub(1);
        }
        tab.find_open = false;
        tab.is_loading = false;
        tab.native_attached = false;
        tab.native_can_go_back = false;
        tab.native_can_go_forward = false;
        tab.visual.mode = VisualSelectionMode::Off;
        tab.visual.clear_pending_on_navigation();
        clear_snapshot_writes(id);
        self.closed.push(tab);
        let excess = self.closed.len().saturating_sub(CLOSED_TAB_LIMIT);
        self.closed.drain(..excess);
    }

    pub(crate) fn reopen_tab(&mut self, id: BrowserTabId) -> bool {
        let Some(index) = self.closed.iter().position(|tab| tab.id == id) else {
            return false;
        };
        let tab = self.closed.remove(index);
        self.push_tab(tab);
        true
    }

    /// Forgets a removed project's pages, and returns the ones that were open.
    pub(crate) fn remove_project(&mut self, project: Uuid) -> Vec<BrowserTabId> {
        let open: Vec<BrowserTabId> = self
            .tabs
            .iter()
            .filter(|tab| tab.project == project)
            .map(|tab| tab.id)
            .collect();
        for &id in &open {
            clear_snapshot_writes(id);
        }
        self.tabs.retain(|tab| tab.project != project);
        self.closed.retain(|tab| tab.project != project);
        self.active_tab = self.active_tab.min(self.tabs.len().saturating_sub(1));
        open
    }

    /// The project's tab for the local file `path`, opened when it has none.
    pub(crate) fn open_local_html_path(&mut self, project: Uuid, path: &Path) -> BrowserTabId {
        let file_url = file_url_from_path(path);
        let open = self.tabs.iter().position(|tab| {
            tab.project == project
                && (tab.current_url == file_url || tab.local_html_path.as_deref() == Some(path))
        });
        if let Some(index) = open {
            self.active_tab = index;
            let tab = &mut self.tabs[index];
            tab.current_url = file_url.clone();
            tab.url_input = file_url;
            tab.local_html_path = Some(path.to_path_buf());
            tab.save_current_local_html();
            tab.error = None;
            return tab.id;
        }
        let mut tab = BrowserTab::new(project, &file_url);
        tab.title = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("HTML")
            .to_owned();
        tab.local_html_path = Some(path.to_path_buf());
        tab.is_loading = true;
        tab.save_current_local_html();
        self.push_tab(tab)
    }

    /// `open_local_html_path`, with the text, title and links of `source` for
    /// where no native view draws the page.
    pub(crate) fn open_local_html(
        &mut self,
        project: Uuid,
        path: &Path,
        source: &str,
    ) -> BrowserTabId {
        let (title, summary, links) = extract_html_text_summary(source);
        let id = self.open_local_html_path(project, path);
        if let Some(tab) = self.active_mut() {
            if let Some(title) = &title {
                tab.title = title.clone();
            }
            tab.local_html_title = title;
            tab.local_html_preview = Some(summary);
            tab.local_html_links = links;
            tab.is_loading = false;
            tab.save_current_local_html();
        }
        id
    }

    pub(crate) fn open_url_tab(
        &mut self,
        project: Uuid,
        raw: &str,
    ) -> std::result::Result<BrowserTabId, String> {
        let normalized = normalize_browser_url(raw)?;
        let mut tab = BrowserTab::new(project, &normalized);
        tab.title = normalized.clone();
        tab.is_loading = normalized != "about:blank";
        Ok(self.push_tab(tab))
    }

    pub(crate) fn navigate_to(&mut self, raw: &str) -> std::result::Result<String, String> {
        let normalized = resolve_browser_address_input(raw)?;
        if let Some(tab) = self.active_mut() {
            tab.navigate_to_normalized(normalized.clone());
        }
        Ok(normalized)
    }

    pub(crate) fn can_go_back(&self) -> bool {
        self.active().is_some_and(BrowserTab::can_go_back)
    }

    pub(crate) fn can_go_forward(&self) -> bool {
        self.active().is_some_and(BrowserTab::can_go_forward)
    }

    pub(crate) fn go_back(&mut self) -> Option<String> {
        let tab = self.active_mut()?;
        let prev = tab.back_stack.pop()?;
        tab.save_current_local_html();
        tab.forward_stack.push(tab.current_url.clone());
        tab.current_url = prev.clone();
        tab.url_input = prev.clone();
        tab.apply_local_html_for_url(&prev);
        tab.error = None;
        tab.find_status = None;
        tab.visual.clear_pending_on_navigation();
        Some(prev)
    }

    pub(crate) fn go_forward(&mut self) -> Option<String> {
        let tab = self.active_mut()?;
        let next = tab.forward_stack.pop()?;
        tab.save_current_local_html();
        tab.back_stack.push(tab.current_url.clone());
        tab.current_url = next.clone();
        tab.url_input = next.clone();
        tab.apply_local_html_for_url(&next);
        tab.error = None;
        tab.find_status = None;
        tab.visual.clear_pending_on_navigation();
        Some(next)
    }

    pub(crate) fn reload(&mut self) -> Option<BrowserTabId> {
        let tab = self.active_mut()?;
        tab.reload_nonce = tab.reload_nonce.wrapping_add(1);
        tab.is_loading = tab.current_url != "about:blank";
        tab.progress = 0.0;
        tab.error = None;
        tab.visual.clear_pending_on_navigation();
        Some(tab.id)
    }

    pub(crate) fn stop(&mut self) -> Option<BrowserTabId> {
        let tab = self.active_mut()?;
        tab.stop_nonce = tab.stop_nonce.wrapping_add(1);
        tab.is_loading = false;
        Some(tab.id)
    }

    pub(crate) fn open_find(&mut self) {
        if let Some(tab) = self.active_mut() {
            tab.find_open = true;
        }
    }

    pub(crate) fn close_find(&mut self) {
        if let Some(tab) = self.active_mut() {
            tab.find_open = false;
            tab.find_status = None;
            tab.find_nonce = tab.find_nonce.wrapping_add(1);
        }
    }

    pub(crate) fn set_find_query(&mut self, query: &str) {
        if let Some(tab) = self.active_mut() {
            if tab.find_query != query {
                tab.find_query = query.to_owned();
                tab.find_forward = true;
                tab.find_status = None;
                tab.find_nonce = tab.find_nonce.wrapping_add(1);
                tab.update_local_find_status(0);
            }
        }
    }

    pub(crate) fn find_next(&mut self) {
        if let Some(tab) = self.active_mut() {
            tab.find_open = true;
            tab.find_forward = true;
            tab.find_nonce = tab.find_nonce.wrapping_add(1);
            tab.update_local_find_status(1);
        }
    }

    pub(crate) fn find_prev(&mut self) {
        if let Some(tab) = self.active_mut() {
            tab.find_open = true;
            tab.find_forward = false;
            tab.find_nonce = tab.find_nonce.wrapping_add(1);
            tab.update_local_find_status(-1);
        }
    }

    pub(crate) fn zoom_in(&mut self) {
        if let Some(tab) = self.active_mut() {
            tab.zoom = ((tab.zoom + ZOOM_STEP).clamp(MIN_BROWSER_ZOOM, MAX_BROWSER_ZOOM) * 100.0)
                .round()
                / 100.0;
        }
    }

    pub(crate) fn zoom_out(&mut self) {
        if let Some(tab) = self.active_mut() {
            tab.zoom = ((tab.zoom - ZOOM_STEP).clamp(MIN_BROWSER_ZOOM, MAX_BROWSER_ZOOM) * 100.0)
                .round()
                / 100.0;
        }
    }

    pub(crate) fn zoom_reset(&mut self) {
        if let Some(tab) = self.active_mut() {
            tab.zoom = 1.0;
        }
    }

    pub(crate) fn sync_from_native(
        &mut self,
        id: BrowserTabId,
        snap: &crate::sys::WebViewSnapshot,
    ) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.native_attached = true;
            if !snap.current_url.is_empty() && snap.current_url != tab.current_url {
                tab.save_current_local_html();
                tab.current_url = snap.current_url.clone();
                tab.url_input = snap.current_url.clone();
                tab.apply_local_html_for_url(&snap.current_url);
                tab.visual.clear_pending_on_navigation();
            }
            if !snap.title.is_empty() {
                tab.title = snap.title.clone();
            }
            tab.native_can_go_back = snap.can_go_back;
            tab.native_can_go_forward = snap.can_go_forward;
            tab.is_loading = snap.is_loading;
            tab.progress = snap.estimated_progress as f32;
            if snap.find_matches.is_some() {
                tab.find_status = snap.find_matches;
            }
            tab.error = snap.error.clone();
        }
    }
}

fn percent_encode_query_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        let b = *byte;
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Interactive address-bar resolution: accepts URLs, `:port` localhost
/// shorthand, absolute file paths, and falls back to web search for plain
/// search queries while continuing to reject dangerous schemes (`javascript:`,
/// `data:`, `vbscript:`, etc.).
pub(crate) fn resolve_browser_address_input(raw: &str) -> std::result::Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::from("about:blank"));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(tr("この URL スキームは開けません。").to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "about:blank" || lower.starts_with("about:blank#") {
        return normalize_browser_url(trimmed);
    }
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
        || trimmed.starts_with('/')
    {
        return normalize_browser_url(trimmed);
    }
    // Localhost port shorthand: `:3000`, `:5173/dashboard`
    if let Some(after_colon) = trimmed.strip_prefix(':') {
        let digits = after_colon
            .split(['/', '?', '#'])
            .next()
            .unwrap_or(after_colon);
        if !digits.is_empty() && digits.len() <= 5 && digits.bytes().all(|b| b.is_ascii_digit()) {
            return normalize_browser_url(&format!("http://localhost{trimmed}"));
        }
    }
    // Explicit dangerous/unknown schemes must still be rejected rather than searched.
    let has_whitespace = trimmed.chars().any(char::is_whitespace);
    if !has_whitespace {
        if trimmed.contains("://") {
            return normalize_browser_url(trimmed);
        }
        let head = trimmed.split(['/', '?', '#']).next().unwrap_or(trimmed);
        if let Some(colon) = head.find(':') {
            let before = &head[..colon];
            let after = &head[colon + 1..];
            let is_port =
                !after.is_empty() && after.len() <= 5 && after.bytes().all(|b| b.is_ascii_digit());
            if !is_port
                && !before.is_empty()
                && before.as_bytes()[0].is_ascii_alphabetic()
                && before
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
            {
                return normalize_browser_url(trimmed);
            }
            if is_port {
                return normalize_browser_url(trimmed);
            }
        }
        let host = authority_and_host(trimmed);
        let looks_like_ipv4 = !host.is_empty()
            && host.split('.').count() == 4
            && host.split('.').all(|part| part.parse::<u8>().is_ok());
        let looks_like_domain = host.contains('.')
            && !host.starts_with('.')
            && !host.ends_with('.')
            && host
                .rsplit('.')
                .next()
                .is_some_and(|tld| tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphabetic()));
        if is_loopback_host(host) || looks_like_ipv4 || looks_like_domain {
            return normalize_browser_url(trimmed);
        }
    }
    Ok(format!(
        "https://www.google.com/search?q={}",
        percent_encode_query_component(trimmed)
    ))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BrowserBookmark {
    pub(crate) url: String,
    pub(crate) title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SessionOutputKind {
    LocalServer,
    Html,
    Url,
    Markdown,
    Image,
    Svg,
    Pdf,
}

impl SessionOutputKind {
    pub(crate) fn is_document_or_visual(self) -> bool {
        matches!(self, Self::Markdown | Self::Image | Self::Svg | Self::Pdf)
    }

    pub(crate) fn sort_rank(self) -> u8 {
        match self {
            Self::LocalServer => 0,
            Self::Html => 1,
            Self::Url => 2,
            Self::Markdown => 3,
            Self::Svg => 4,
            Self::Image => 5,
            Self::Pdf => 6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SessionOutputKindFilter {
    #[default]
    All,
    Html,
    LocalServer,
    Url,
    MediaAndDocs,
}

impl SessionOutputKindFilter {
    pub(crate) fn matches(self, kind: SessionOutputKind) -> bool {
        match self {
            Self::All => true,
            Self::Html => kind == SessionOutputKind::Html,
            Self::LocalServer => kind == SessionOutputKind::LocalServer,
            Self::Url => kind == SessionOutputKind::Url,
            Self::MediaAndDocs => kind.is_document_or_visual(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionOutputItem {
    pub(crate) id: String,
    pub(crate) kind: SessionOutputKind,
    pub(crate) title: String,
    pub(crate) subtitle: String,
    pub(crate) url: String,
    pub(crate) path: Option<PathBuf>,
    pub(crate) project_id: Option<Uuid>,
    pub(crate) session_id: Option<Uuid>,
    pub(crate) modified_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScannedOutputFile {
    pub(crate) path: PathBuf,
    pub(crate) kind: SessionOutputKind,
    pub(crate) modified_epoch: u64,
}

pub(crate) fn is_markdown_output_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown"))
}

fn is_markdown_file_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("file://") else {
        return false;
    };
    let path_part = rest.split(['#', '?']).next().unwrap_or(rest);
    is_markdown_output_path(Path::new(path_part))
}

pub(crate) fn classify_previewable_output_path(path: &Path) -> Option<SessionOutputKind> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())?
        .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" | "xhtml" => Some(SessionOutputKind::Html),
        "md" | "markdown" => Some(SessionOutputKind::Markdown),
        "svg" => Some(SessionOutputKind::Svg),
        "png" | "jpg" | "jpeg" | "webp" | "gif" => Some(SessionOutputKind::Image),
        "pdf" => Some(SessionOutputKind::Pdf),
        _ => None,
    }
}

fn should_skip_output_scan_dir(name: &str) -> bool {
    if name == ".tmp" {
        return false;
    }
    if name.starts_with('.') {
        return true;
    }
    matches!(
        name,
        "node_modules"
            | "target"
            | "dist"
            | "build"
            | "out"
            | "vendor"
            | "venv"
            | "__pycache__"
            | "Pods"
            | "DerivedData"
    )
}

/// Bounded background scan of a project or session worktree directory for
/// previewable artifacts (HTML reports, `.tmp` previews, Markdown, images,
/// SVG, and PDF), ordered newest-first.
pub(crate) fn scan_previewable_output_files(root: &Path) -> Vec<ScannedOutputFile> {
    let mut found = Vec::new();
    let mut visited = 0usize;
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if visited >= BROWSER_OUTPUT_SCAN_MAX_VISITED {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut subdirs = Vec::new();
        for entry in entries.flatten() {
            visited += 1;
            if visited > BROWSER_OUTPUT_SCAN_MAX_VISITED {
                break;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if ft.is_dir() {
                if depth < BROWSER_OUTPUT_SCAN_MAX_DEPTH && !should_skip_output_scan_dir(&name_str)
                {
                    subdirs.push((path, depth + 1));
                }
            } else if ft.is_file() {
                if let Some(kind) = classify_previewable_output_path(&path) {
                    let modified_epoch = entry
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_secs());
                    found.push(ScannedOutputFile {
                        path,
                        kind,
                        modified_epoch,
                    });
                }
            }
        }
        for sub in subdirs {
            stack.push(sub);
        }
    }
    found.sort_by(|a, b| {
        b.modified_epoch
            .cmp(&a.modified_epoch)
            .then_with(|| a.kind.sort_rank().cmp(&b.kind.sort_rank()))
            .then_with(|| a.path.cmp(&b.path))
    });
    found.truncate(BROWSER_OUTPUT_SCAN_MAX_FILES_PER_ROOT);
    found
}

/// Read a local Markdown file for inline preview inside Browser Hub (off the
/// draw path), bounded by `BROWSER_HUB_MARKDOWN_MAX_BYTES`.
pub(crate) fn read_markdown_for_browser_hub(path: &Path) -> std::result::Result<String, String> {
    let meta = fs::metadata(path).map_err(|err| err.to_string())?;
    if meta.len() as usize > BROWSER_HUB_MARKDOWN_MAX_BYTES {
        return Err(tf!(
            "Markdown ファイルが大きすぎます（上限 {p0} KiB）。エディタで開いてください。",
            p0 = BROWSER_HUB_MARKDOWN_MAX_BYTES / 1024
        ));
    }
    fs::read_to_string(path).map_err(|err| err.to_string())
}

/// Extract deduplicated `http://` and `https://` URLs from a session's captured
/// terminal text, newest lines first, up to `max_urls`.
pub(crate) fn extract_urls_from_terminal_output(text: &str, max_urls: usize) -> Vec<String> {
    let mut urls = Vec::new();
    let mut seen = HashSet::new();
    for line in text.lines().rev() {
        let mut rest = line;
        while let Some(pos) = [rest.find("http://"), rest.find("https://")]
            .into_iter()
            .flatten()
            .min()
        {
            let candidate_tail = &rest[pos..];
            let end = candidate_tail
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`' | '\u{1b}')
                })
                .unwrap_or(candidate_tail.len());
            let raw = &candidate_tail[..end];
            let cleaned = raw.trim_end_matches(['.', ',', ';', ':', ')', ']', '}']);
            if let Ok(normalized) = normalize_browser_url(cleaned) {
                if seen.insert(normalized.clone()) {
                    urls.push(normalized);
                    if urls.len() >= max_urls {
                        return urls;
                    }
                }
            }
            rest = &candidate_tail[end.max(1)..];
        }
    }
    urls
}

#[derive(Debug, Clone)]
pub(crate) struct BrowserHubState {
    pub(crate) tabs: Vec<BrowserTab>,
    pub(crate) active_tab: usize,
    pub(crate) closed: Vec<BrowserTab>,
    pub(crate) split_tab: Option<BrowserTabId>,
    pub(crate) split_focused: bool,
    pub(crate) split_ratio: f32,
    pub(crate) bookmarks: Vec<BrowserBookmark>,
    pub(crate) sidebar_open: bool,
    pub(crate) outputs_filter: String,
    pub(crate) outputs_kind_filter: SessionOutputKindFilter,
    pub(crate) outputs_project_filter: Option<Uuid>,
}

impl Default for BrowserHubState {
    fn default() -> Self {
        Self {
            tabs: vec![BrowserTab::new(Uuid::nil(), "about:blank")],
            active_tab: 0,
            closed: Vec::new(),
            split_tab: None,
            split_focused: false,
            split_ratio: 0.5,
            bookmarks: Vec::new(),
            sidebar_open: true,
            outputs_filter: String::new(),
            outputs_kind_filter: SessionOutputKindFilter::All,
            outputs_project_filter: None,
        }
    }
}

impl BrowserHubState {
    pub(crate) fn ensure_non_empty(&mut self) {
        if self.tabs.is_empty() {
            self.tabs.push(BrowserTab::new(Uuid::nil(), "about:blank"));
            self.active_tab = 0;
            self.split_tab = None;
            self.split_focused = false;
        } else {
            self.active_tab = self.active_tab.min(self.tabs.len() - 1);
            if let Some(split_id) = self.split_tab {
                let active_id = self.tabs[self.active_tab].id;
                if split_id == active_id || !self.tabs.iter().any(|t| t.id == split_id) {
                    self.split_tab = None;
                    self.split_focused = false;
                }
            }
        }
    }

    pub(crate) fn active(&self) -> Option<&BrowserTab> {
        self.tabs.get(self.active_tab)
    }

    pub(crate) fn active_id(&self) -> Option<BrowserTabId> {
        self.active().map(|t| t.id)
    }

    pub(crate) fn tab(&self, id: BrowserTabId) -> Option<&BrowserTab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub(crate) fn tab_mut(&mut self, id: BrowserTabId) -> Option<&mut BrowserTab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub(crate) fn focused_tab_id(&self) -> Option<BrowserTabId> {
        if self.split_focused {
            if let Some(id) = self.split_tab.filter(|id| self.tab(*id).is_some()) {
                return Some(id);
            }
        }
        self.active_id()
    }

    pub(crate) fn focused_tab(&self) -> Option<&BrowserTab> {
        self.focused_tab_id().and_then(|id| self.tab(id))
    }

    pub(crate) fn select_tab(&mut self, id: BrowserTabId) -> bool {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return false;
        };
        if self.split_tab == Some(id) {
            self.split_focused = true;
            return true;
        }
        self.active_tab = index;
        self.split_focused = false;
        true
    }

    pub(crate) fn select_tab_by_one_based(&mut self, one_based: usize) -> Option<BrowserTabId> {
        if self.tabs.is_empty() || one_based == 0 {
            return None;
        }
        let idx = if one_based >= 9 {
            self.tabs.len() - 1
        } else {
            (one_based - 1).min(self.tabs.len() - 1)
        };
        let id = self.tabs[idx].id;
        self.select_tab(id);
        Some(id)
    }

    pub(crate) fn step_tab(&mut self, forward: bool) -> Option<BrowserTabId> {
        let len = self.tabs.len();
        if len <= 1 {
            return self.active_id();
        }
        let current_id = self.focused_tab_id();
        let current_idx = current_id
            .and_then(|id| self.tabs.iter().position(|t| t.id == id))
            .unwrap_or(self.active_tab);
        let next_idx = if forward {
            (current_idx + 1) % len
        } else {
            (current_idx + len - 1) % len
        };
        let id = self.tabs[next_idx].id;
        self.select_tab(id);
        Some(id)
    }

    pub(crate) fn new_blank_tab(&mut self) -> BrowserTabId {
        let tab = BrowserTab::new(Uuid::nil(), "about:blank");
        let id = tab.id;
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        self.split_focused = false;
        id
    }

    fn place_tab_for_open(&mut self, id: BrowserTabId, in_split: bool) {
        if in_split {
            self.ensure_non_empty();
            if self.active_id() == Some(id) {
                // Keep another tab on the left if possible; otherwise insert a
                // blank unpinned tab after any pinned tabs.
                if let Some(other_idx) = self.tabs.iter().position(|t| t.id != id) {
                    self.active_tab = other_idx;
                } else {
                    let insert_at = self
                        .tabs
                        .iter()
                        .position(|t| !t.pinned)
                        .unwrap_or(self.tabs.len());
                    let blank = BrowserTab::new(Uuid::nil(), "about:blank");
                    self.tabs.insert(insert_at, blank);
                    self.active_tab = insert_at;
                }
            }
            self.split_tab = Some(id);
            self.split_focused = true;
        } else if let Some(idx) = self.tabs.iter().position(|t| t.id == id) {
            if self.split_tab == Some(id) {
                self.split_focused = true;
            } else {
                self.active_tab = idx;
                self.split_focused = false;
            }
        }
    }

    pub(crate) fn open_url(
        &mut self,
        raw: &str,
        title: Option<&str>,
        project: Option<Uuid>,
        source_session: Option<Uuid>,
        in_split: bool,
        force_new_tab: bool,
    ) -> std::result::Result<BrowserTabId, String> {
        let normalized = normalize_browser_url(raw)?;
        if !force_new_tab {
            if let Some(existing) = self
                .tabs
                .iter()
                .find(|t| t.current_url == normalized)
                .map(|t| t.id)
            {
                if let Some(tab) = self.tab_mut(existing) {
                    if tab.source_session.is_none() {
                        tab.source_session = source_session;
                    }
                    if tab.project.is_nil() {
                        tab.project = project.unwrap_or(Uuid::nil());
                    }
                }
                self.place_tab_for_open(existing, in_split);
                return Ok(existing);
            }
        }
        // Reuse an untouched blank active tab when opening in the primary pane.
        if !in_split && !force_new_tab {
            if let Some(active) = self.tabs.get_mut(self.active_tab) {
                if active.is_blank() && !active.pinned && active.back_stack.is_empty() {
                    let id = active.id;
                    active.project = project.unwrap_or(Uuid::nil());
                    active.source_session = source_session;
                    active.navigate_to_normalized(normalized);
                    if let Some(t) = title.filter(|s| !s.trim().is_empty()) {
                        active.title = t.trim().to_owned();
                    }
                    self.split_focused = false;
                    return Ok(id);
                }
            }
        }
        let mut tab = BrowserTab::new(project.unwrap_or(Uuid::nil()), &normalized);
        tab.title = title
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_owned())
            .unwrap_or_else(|| normalized.clone());
        tab.source_session = source_session;
        tab.is_loading = normalized != "about:blank";
        let id = tab.id;
        self.tabs.push(tab);
        self.place_tab_for_open(id, in_split);
        Ok(id)
    }

    pub(crate) fn open_local_file(
        &mut self,
        path: &Path,
        title: Option<&str>,
        project: Option<Uuid>,
        source_session: Option<Uuid>,
        in_split: bool,
        force_new_tab: bool,
    ) -> BrowserTabId {
        let file_url = file_url_from_path(path);
        let fallback_title = title
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_owned())
            .or_else(|| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .filter(|n| !n.is_empty())
                    .map(ToOwned::to_owned)
            })
            .unwrap_or_else(|| String::from("HTML"));
        if !force_new_tab {
            if let Some(existing) = self
                .tabs
                .iter()
                .find(|t| t.local_html_path.as_deref() == Some(path) || t.current_url == file_url)
                .map(|t| t.id)
            {
                if let Some(tab) = self.tab_mut(existing) {
                    tab.local_html_path = Some(path.to_path_buf());
                    tab.current_url = file_url.clone();
                    tab.url_input = file_url;
                    if tab.source_session.is_none() {
                        tab.source_session = source_session;
                    }
                    if tab.project.is_nil() {
                        tab.project = project.unwrap_or(Uuid::nil());
                    }
                    tab.error = None;
                }
                self.place_tab_for_open(existing, in_split);
                return existing;
            }
        }
        if !in_split && !force_new_tab {
            if let Some(active) = self.tabs.get_mut(self.active_tab) {
                if active.is_blank() && !active.pinned && active.back_stack.is_empty() {
                    let id = active.id;
                    active.project = project.unwrap_or(Uuid::nil());
                    active.source_session = source_session;
                    active.local_html_path = Some(path.to_path_buf());
                    active.local_markdown_source = None;
                    active.title = fallback_title;
                    active.current_url = file_url.clone();
                    active.url_input = file_url;
                    active.is_loading = !is_markdown_output_path(path);
                    active.error = None;
                    active.save_current_local_html();
                    self.split_focused = false;
                    return id;
                }
            }
        }
        let mut tab = BrowserTab::new(project.unwrap_or(Uuid::nil()), &file_url);
        tab.title = fallback_title;
        tab.source_session = source_session;
        tab.local_html_path = Some(path.to_path_buf());
        tab.is_loading = !is_markdown_output_path(path);
        tab.save_current_local_html();
        let id = tab.id;
        self.tabs.push(tab);
        self.place_tab_for_open(id, in_split);
        id
    }

    /// Close `id` (even if it is the last tab). Returns every closed tab id so
    /// the caller can destroy its native `WKWebView`.
    pub(crate) fn close_tab(&mut self, id: BrowserTabId) -> Vec<BrowserTabId> {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return Vec::new();
        };
        let mut tab = self.tabs.remove(index);
        if self.split_tab == Some(id) {
            self.split_tab = None;
            self.split_focused = false;
        }
        if !tab.is_blank() {
            tab.pinned = false;
            tab.find_open = false;
            tab.is_loading = false;
            tab.native_attached = false;
            tab.native_can_go_back = false;
            tab.native_can_go_forward = false;
            self.closed.push(tab);
            let excess = self.closed.len().saturating_sub(CLOSED_TAB_LIMIT);
            self.closed.drain(..excess);
        }
        if self.tabs.is_empty() {
            self.tabs.push(BrowserTab::new(Uuid::nil(), "about:blank"));
            self.active_tab = 0;
            self.split_tab = None;
            self.split_focused = false;
        } else {
            if self.active_tab > index {
                self.active_tab -= 1;
            } else if self.active_tab >= self.tabs.len() {
                self.active_tab = self.tabs.len() - 1;
            }
            self.ensure_non_empty();
        }
        vec![id]
    }

    pub(crate) fn close_other_tabs(&mut self, keep_id: BrowserTabId) -> Vec<BrowserTabId> {
        let to_close: Vec<BrowserTabId> = self
            .tabs
            .iter()
            .filter(|t| t.id != keep_id && !t.pinned)
            .map(|t| t.id)
            .collect();
        let mut closed = Vec::new();
        for id in to_close {
            closed.extend(self.close_tab(id));
        }
        self.select_tab(keep_id);
        closed
    }

    pub(crate) fn close_tabs_to_right(&mut self, anchor_id: BrowserTabId) -> Vec<BrowserTabId> {
        let Some(pos) = self.tabs.iter().position(|t| t.id == anchor_id) else {
            return Vec::new();
        };
        let to_close: Vec<BrowserTabId> = self.tabs[pos + 1..]
            .iter()
            .filter(|t| !t.pinned)
            .map(|t| t.id)
            .collect();
        let mut closed = Vec::new();
        for id in to_close {
            closed.extend(self.close_tab(id));
        }
        closed
    }

    pub(crate) fn duplicate_tab(&mut self, id: BrowserTabId) -> Option<BrowserTabId> {
        let pos = self.tabs.iter().position(|t| t.id == id)?;
        let mut copy = self.tabs[pos].clone();
        copy.id = Uuid::new_v4();
        copy.pinned = false;
        copy.find_open = false;
        copy.find_status = None;
        copy.native_attached = false;
        copy.native_can_go_back = false;
        copy.native_can_go_forward = false;
        let new_id = copy.id;
        let first_unpinned = self
            .tabs
            .iter()
            .position(|t| !t.pinned)
            .unwrap_or(self.tabs.len());
        let insert_at = (pos + 1).max(first_unpinned).min(self.tabs.len());
        self.tabs.insert(insert_at, copy);
        self.active_tab = insert_at;
        self.split_focused = false;
        Some(new_id)
    }

    pub(crate) fn toggle_pin(&mut self, id: BrowserTabId) {
        let active_id = self.active_id();
        if let Some(tab) = self.tab_mut(id) {
            tab.pinned = !tab.pinned;
        } else {
            return;
        }
        // Keep pinned tabs stably ordered on the left.
        let mut pinned = Vec::new();
        let mut regular = Vec::new();
        for tab in self.tabs.drain(..) {
            if tab.pinned {
                pinned.push(tab);
            } else {
                regular.push(tab);
            }
        }
        self.tabs.extend(pinned);
        self.tabs.extend(regular);
        if let Some(aid) = active_id {
            if let Some(idx) = self.tabs.iter().position(|t| t.id == aid) {
                self.active_tab = idx;
            }
        }
        self.ensure_non_empty();
    }

    pub(crate) fn reopen_last_closed(&mut self) -> Option<(BrowserTabId, Option<BrowserTabId>)> {
        let mut tab = self.closed.pop()?;
        tab.id = Uuid::new_v4();
        tab.native_attached = false;
        tab.is_loading = !tab.is_blank() && !tab.is_local_markdown();
        let id = tab.id;
        let replaced = if self.tabs.len() == 1
            && self.tabs[0].is_blank()
            && !self.tabs[0].pinned
            && self.tabs[0].back_stack.is_empty()
        {
            let old_id = self.tabs[0].id;
            self.tabs[0] = tab;
            self.active_tab = 0;
            Some(old_id)
        } else {
            self.tabs.push(tab);
            self.active_tab = self.tabs.len() - 1;
            None
        };
        self.split_focused = false;
        Some((id, replaced))
    }

    pub(crate) fn toggle_split(&mut self) -> Option<BrowserTabId> {
        if self.split_tab.is_some() {
            self.split_tab = None;
            self.split_focused = false;
            return None;
        }
        self.ensure_non_empty();
        let active_id = self.active_id()?;
        let right_id = if let Some(other) = self.tabs.iter().find(|t| t.id != active_id) {
            other.id
        } else {
            let blank = BrowserTab::new(Uuid::nil(), "about:blank");
            let id = blank.id;
            self.tabs.push(blank);
            id
        };
        self.split_tab = Some(right_id);
        self.split_focused = true;
        Some(right_id)
    }

    pub(crate) fn open_tab_in_split(&mut self, id: BrowserTabId) {
        if self.tab(id).is_none() {
            return;
        }
        self.place_tab_for_open(id, true);
    }

    pub(crate) fn close_split(&mut self) {
        self.split_tab = None;
        self.split_focused = false;
    }

    pub(crate) fn is_bookmarked(&self, url: &str) -> bool {
        !url.is_empty() && url != "about:blank" && self.bookmarks.iter().any(|b| b.url == url)
    }

    pub(crate) fn toggle_bookmark(&mut self, url: &str, title: &str) -> bool {
        let trimmed = url.trim();
        if trimmed.is_empty() || trimmed == "about:blank" {
            return false;
        }
        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == trimmed) {
            self.bookmarks.remove(pos);
            return false;
        }
        let label = if title.trim().is_empty() {
            trimmed.to_owned()
        } else {
            title.trim().to_owned()
        };
        self.bookmarks.push(BrowserBookmark {
            url: trimmed.to_owned(),
            title: label,
        });
        if self.bookmarks.len() > BROWSER_PERSIST_MAX_BOOKMARKS {
            self.bookmarks.remove(0);
        }
        true
    }

    pub(crate) fn remove_bookmark(&mut self, url: &str) {
        self.bookmarks.retain(|b| b.url != url);
    }

    pub(crate) fn navigate_tab(
        &mut self,
        id: BrowserTabId,
        raw_input: &str,
    ) -> std::result::Result<String, String> {
        let normalized = resolve_browser_address_input(raw_input)?;
        if let Some(tab) = self.tab_mut(id) {
            tab.navigate_to_normalized(normalized.clone());
        }
        Ok(normalized)
    }

    pub(crate) fn go_back_tab(&mut self, id: BrowserTabId) -> Option<String> {
        let tab = self.tab_mut(id)?;
        let prev = tab.back_stack.pop()?;
        tab.save_current_local_html();
        tab.forward_stack.push(tab.current_url.clone());
        tab.current_url = prev.clone();
        tab.url_input = prev.clone();
        tab.apply_local_html_for_url(&prev);
        tab.error = None;
        tab.find_status = None;
        Some(prev)
    }

    pub(crate) fn go_forward_tab(&mut self, id: BrowserTabId) -> Option<String> {
        let tab = self.tab_mut(id)?;
        let next = tab.forward_stack.pop()?;
        tab.save_current_local_html();
        tab.back_stack.push(tab.current_url.clone());
        tab.current_url = next.clone();
        tab.url_input = next.clone();
        tab.apply_local_html_for_url(&next);
        tab.error = None;
        tab.find_status = None;
        Some(next)
    }

    pub(crate) fn reload_tab(&mut self, id: BrowserTabId) -> Option<BrowserTabId> {
        let tab = self.tab_mut(id)?;
        tab.reload_nonce = tab.reload_nonce.wrapping_add(1);
        tab.is_loading = !tab.is_blank() && !tab.is_local_markdown();
        tab.progress = 0.0;
        tab.error = None;
        Some(tab.id)
    }

    pub(crate) fn stop_tab(&mut self, id: BrowserTabId) -> Option<BrowserTabId> {
        let tab = self.tab_mut(id)?;
        tab.stop_nonce = tab.stop_nonce.wrapping_add(1);
        tab.is_loading = false;
        Some(tab.id)
    }

    pub(crate) fn open_find_tab(&mut self, id: BrowserTabId) {
        if let Some(tab) = self.tab_mut(id) {
            tab.find_open = true;
        }
    }

    pub(crate) fn close_find_tab(&mut self, id: BrowserTabId) {
        if let Some(tab) = self.tab_mut(id) {
            tab.find_open = false;
            tab.find_status = None;
            tab.find_nonce = tab.find_nonce.wrapping_add(1);
        }
    }

    pub(crate) fn set_find_query_tab(&mut self, id: BrowserTabId, query: &str) {
        if let Some(tab) = self.tab_mut(id) {
            if tab.find_query != query {
                tab.find_query = query.to_owned();
                tab.find_forward = true;
                tab.find_status = None;
                tab.find_nonce = tab.find_nonce.wrapping_add(1);
                tab.update_local_find_status(0);
            }
        }
    }

    pub(crate) fn find_next_tab(&mut self, id: BrowserTabId) {
        if let Some(tab) = self.tab_mut(id) {
            tab.find_open = true;
            tab.find_forward = true;
            tab.find_nonce = tab.find_nonce.wrapping_add(1);
            tab.update_local_find_status(1);
        }
    }

    pub(crate) fn find_prev_tab(&mut self, id: BrowserTabId) {
        if let Some(tab) = self.tab_mut(id) {
            tab.find_open = true;
            tab.find_forward = false;
            tab.find_nonce = tab.find_nonce.wrapping_add(1);
            tab.update_local_find_status(-1);
        }
    }

    pub(crate) fn zoom_in_tab(&mut self, id: BrowserTabId) {
        if let Some(tab) = self.tab_mut(id) {
            tab.zoom = ((tab.zoom + ZOOM_STEP).clamp(MIN_BROWSER_ZOOM, MAX_BROWSER_ZOOM) * 100.0)
                .round()
                / 100.0;
        }
    }

    pub(crate) fn zoom_out_tab(&mut self, id: BrowserTabId) {
        if let Some(tab) = self.tab_mut(id) {
            tab.zoom = ((tab.zoom - ZOOM_STEP).clamp(MIN_BROWSER_ZOOM, MAX_BROWSER_ZOOM) * 100.0)
                .round()
                / 100.0;
        }
    }

    pub(crate) fn zoom_reset_tab(&mut self, id: BrowserTabId) {
        if let Some(tab) = self.tab_mut(id) {
            tab.zoom = 1.0;
        }
    }

    pub(crate) fn sync_from_native(
        &mut self,
        id: BrowserTabId,
        snap: &crate::sys::WebViewSnapshot,
    ) {
        if let Some(tab) = self.tab_mut(id) {
            tab.native_attached = true;
            if !snap.current_url.is_empty() && snap.current_url != tab.current_url {
                tab.save_current_local_html();
                tab.current_url = snap.current_url.clone();
                tab.url_input = snap.current_url.clone();
                tab.apply_local_html_for_url(&snap.current_url);
            }
            if !snap.title.is_empty() {
                tab.title = snap.title.clone();
            }
            tab.native_can_go_back = snap.can_go_back;
            tab.native_can_go_forward = snap.can_go_forward;
            tab.is_loading = snap.is_loading;
            tab.progress = snap.estimated_progress as f32;
            if snap.find_matches.is_some() {
                tab.find_status = snap.find_matches;
            }
            tab.error = snap.error.clone();
        }
    }

    pub(crate) fn to_saved(&self) -> SavedBrowserState {
        let tabs: Vec<SavedBrowserTab> = self
            .tabs
            .iter()
            .take(BROWSER_PERSIST_MAX_TABS)
            .map(|t| SavedBrowserTab {
                url: t.current_url.clone(),
                title: t.title.clone(),
                pinned: t.pinned,
                zoom: t.zoom,
                local_path: t.local_html_path.clone(),
                project_id: (!t.project.is_nil()).then_some(t.project),
                source_session: t.source_session,
            })
            .collect();
        let split_tab_index = self.split_tab.and_then(|sid| {
            self.tabs
                .iter()
                .take(BROWSER_PERSIST_MAX_TABS)
                .position(|t| t.id == sid)
        });
        SavedBrowserState {
            version: 1,
            tabs,
            active_tab: self.active_tab.min(self.tabs.len().saturating_sub(1)),
            split_tab_index,
            split_ratio: self.split_ratio.clamp(0.25, 0.75),
            sidebar_open: self.sidebar_open,
            bookmarks: self
                .bookmarks
                .iter()
                .take(BROWSER_PERSIST_MAX_BOOKMARKS)
                .cloned()
                .collect(),
        }
    }

    pub(crate) fn from_saved(saved: SavedBrowserState) -> Self {
        if saved.version != 1 {
            return Self::default();
        }
        let mut tabs = Vec::new();
        let mut index_map: Vec<Option<usize>> = Vec::with_capacity(saved.tabs.len());
        for entry in saved.tabs.into_iter().take(BROWSER_PERSIST_MAX_TABS) {
            let Ok(normalized) = normalize_browser_url(&entry.url) else {
                index_map.push(None);
                continue;
            };
            let mut tab = BrowserTab::new(entry.project_id.unwrap_or(Uuid::nil()), &normalized);
            tab.title = entry.title;
            tab.pinned = entry.pinned;
            tab.zoom = entry.zoom.clamp(MIN_BROWSER_ZOOM, MAX_BROWSER_ZOOM);
            tab.source_session = entry.source_session;
            if let Some(path) = entry.local_path {
                if normalized == file_url_from_path(&path) {
                    tab.local_html_path = Some(path);
                }
            }
            let new_idx = tabs.len();
            tabs.push(tab);
            index_map.push(Some(new_idx));
        }
        if tabs.is_empty() {
            tabs.push(BrowserTab::new(Uuid::nil(), "about:blank"));
        }
        let active_id = index_map
            .get(saved.active_tab)
            .and_then(|v| *v)
            .and_then(|idx| tabs.get(idx))
            .map(|t| t.id);
        let split_tab = saved
            .split_tab_index
            .and_then(|old_idx| index_map.get(old_idx).and_then(|v| *v))
            .and_then(|idx| tabs.get(idx))
            .map(|t| t.id)
            .filter(|id| Some(*id) != active_id);
        let mut pinned = Vec::new();
        let mut regular = Vec::new();
        for tab in tabs {
            if tab.pinned {
                pinned.push(tab);
            } else {
                regular.push(tab);
            }
        }
        pinned.extend(regular);
        let tabs = pinned;
        let active_tab = active_id
            .and_then(|aid| tabs.iter().position(|t| t.id == aid))
            .unwrap_or(0)
            .min(tabs.len() - 1);

        let mut bookmarks = Vec::new();
        for bm in saved
            .bookmarks
            .into_iter()
            .take(BROWSER_PERSIST_MAX_BOOKMARKS)
        {
            if let Ok(normalized) = normalize_browser_url(&bm.url) {
                if normalized != "about:blank"
                    && !bookmarks
                        .iter()
                        .any(|b: &BrowserBookmark| b.url == normalized)
                {
                    bookmarks.push(BrowserBookmark {
                        url: normalized,
                        title: bm.title,
                    });
                }
            }
        }

        let mut state = Self {
            tabs,
            active_tab,
            closed: Vec::new(),
            split_tab,
            split_focused: false,
            split_ratio: saved.split_ratio.clamp(0.25, 0.75),
            bookmarks,
            sidebar_open: saved.sidebar_open,
            outputs_filter: String::new(),
            outputs_kind_filter: SessionOutputKindFilter::All,
            outputs_project_filter: None,
        };
        state.ensure_non_empty();
        state
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedBrowserTab {
    pub(crate) url: String,
    #[serde(default)]
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) pinned: bool,
    #[serde(default = "default_saved_browser_zoom")]
    pub(crate) zoom: f32,
    #[serde(default)]
    pub(crate) local_path: Option<PathBuf>,
    #[serde(default)]
    pub(crate) project_id: Option<Uuid>,
    #[serde(default)]
    pub(crate) source_session: Option<Uuid>,
}

fn default_saved_browser_zoom() -> f32 {
    1.0
}

fn default_saved_split_ratio() -> f32 {
    0.5
}

fn default_saved_sidebar_open() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedBrowserState {
    pub(crate) version: u32,
    #[serde(default)]
    pub(crate) tabs: Vec<SavedBrowserTab>,
    #[serde(default)]
    pub(crate) active_tab: usize,
    #[serde(default)]
    pub(crate) split_tab_index: Option<usize>,
    #[serde(default = "default_saved_split_ratio")]
    pub(crate) split_ratio: f32,
    #[serde(default = "default_saved_sidebar_open")]
    pub(crate) sidebar_open: bool,
    #[serde(default)]
    pub(crate) bookmarks: Vec<BrowserBookmark>,
}

pub(crate) fn browser_state_path(data_file: &Path) -> PathBuf {
    data_file
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(BROWSER_STATE_FILE_NAME)
}

pub(crate) fn load_browser_state(data_file: &Path) -> BrowserHubState {
    let path = browser_state_path(data_file);
    let Ok(meta) = fs::metadata(&path) else {
        return BrowserHubState::default();
    };
    if meta.len() > BROWSER_STATE_FILE_MAX_BYTES {
        return BrowserHubState::default();
    }
    let Ok(contents) = fs::read_to_string(&path) else {
        return BrowserHubState::default();
    };
    let Ok(saved) = serde_json::from_str::<SavedBrowserState>(&contents) else {
        return BrowserHubState::default();
    };
    BrowserHubState::from_saved(saved)
}

pub(crate) fn save_browser_state(
    data_file: &Path,
    saved: &SavedBrowserState,
) -> std::result::Result<(), String> {
    let path = browser_state_path(data_file);
    let body = serde_json::to_string_pretty(saved).map_err(|err| err.to_string())? + "\n";
    write_file_atomically(&path, body.as_bytes())
        .map_err(|err| err.to_string())?
        .accept_best_effort_dir_sync();
    Ok(())
}
