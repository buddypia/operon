//! Built-in browser state machine, URL normalization, scheme allowlist,
//! and bounded local HTML fallback extraction.

use crate::*;
use std::fmt::Write as _;

#[allow(dead_code)]
pub(crate) type BrowserTabId = Uuid;

const MAX_HTML_SCAN_BYTES: usize = 512 * 1024;
const MAX_HTML_SUMMARY_BYTES: usize = 16 * 1024;
const MAX_HTML_LINKS: usize = 64;
const MAX_LOCAL_HTML_HISTORY: usize = 16;
const MIN_BROWSER_ZOOM: f32 = 0.5;
const MAX_BROWSER_ZOOM: f32 = 3.0;
const ZOOM_STEP: f32 = 0.1;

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
    /// The project whose tab row holds it.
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
    pub(crate) local_html_preview: Option<String>,
    pub(crate) local_html_title: Option<String>,
    pub(crate) local_html_links: Vec<(String, String)>,
    pub(crate) local_html_path: Option<PathBuf>,
    pub(crate) local_html_cache: HashMap<String, LocalHtmlSnapshot>,
    pub(crate) reload_nonce: u64,
    pub(crate) stop_nonce: u64,
    pub(crate) find_nonce: u64,
    pub(crate) find_forward: bool,
    pub(crate) native_attached: bool,
    pub(crate) native_can_go_back: bool,
    pub(crate) native_can_go_forward: bool,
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
            local_html_preview: None,
            local_html_title: None,
            local_html_links: Vec::new(),
            local_html_path: None,
            local_html_cache: HashMap::new(),
            reload_nonce: 0,
            stop_nonce: 0,
            find_nonce: 0,
            find_forward: true,
            native_attached: false,
            native_can_go_back: false,
            native_can_go_forward: false,
        }
    }

    pub(crate) fn can_go_back(&self) -> bool {
        if self.native_attached {
            self.native_can_go_back
        } else {
            !self.back_stack.is_empty()
        }
    }

    pub(crate) fn can_go_forward(&self) -> bool {
        if self.native_attached {
            self.native_can_go_forward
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
        }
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
        let open = self
            .tabs
            .iter()
            .filter(|tab| tab.project == project)
            .map(|tab| tab.id)
            .collect();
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
        let normalized = normalize_browser_url(raw)?;
        if let Some(tab) = self.active_mut() {
            if !tab.current_url.is_empty()
                && tab.current_url != "about:blank"
                && tab.current_url != normalized
            {
                tab.save_current_local_html();
                tab.back_stack.push(tab.current_url.clone());
                tab.forward_stack.clear();
            }
            if tab.current_url != normalized {
                tab.apply_local_html_for_url(&normalized);
            }
            tab.current_url = normalized.clone();
            tab.url_input = normalized.clone();
            tab.is_loading = normalized != "about:blank";
            tab.progress = 0.0;
            tab.find_status = None;
            tab.error = None;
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
        Some(next)
    }

    pub(crate) fn reload(&mut self) -> Option<BrowserTabId> {
        let tab = self.active_mut()?;
        tab.reload_nonce = tab.reload_nonce.wrapping_add(1);
        tab.is_loading = tab.current_url != "about:blank";
        tab.progress = 0.0;
        tab.error = None;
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
