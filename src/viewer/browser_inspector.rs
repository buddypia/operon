//! Built-in browser visual element/region inspector, JS overlay bridge,
//! unified visual context prompt formatter, and off-frame PNG temp writer.

use crate::*;
use std::fmt::Write as _;
use std::sync::{mpsc, Mutex, OnceLock};

pub(crate) const MAX_VISUAL_CONTEXT_BYTES: usize = 12 * 1024;
#[allow(dead_code)]
pub(crate) const MAX_VISUAL_QUEUE_ITEMS: usize = 16;
const MAX_TEMP_PNG_FILES: usize = 32;
const TEMP_PNG_MAX_AGE: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(dead_code)]
pub(crate) enum VisualSelectionMode {
    #[default]
    Off,
    Element,
    Region,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisualBoundingBox {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisualFrameworkSource {
    pub(crate) framework: String,
    #[serde(default)]
    pub(crate) component_name: Option<String>,
    #[serde(default)]
    pub(crate) component_stack: Vec<String>,
    #[serde(default)]
    pub(crate) file_path: Option<String>,
    #[serde(default)]
    pub(crate) line: Option<u32>,
    #[serde(default)]
    pub(crate) column: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisualComputedStyles {
    #[serde(default)]
    pub(crate) display: Option<String>,
    #[serde(default)]
    pub(crate) flex_direction: Option<String>,
    #[serde(default)]
    pub(crate) gap: Option<String>,
    #[serde(default)]
    pub(crate) padding: Option<String>,
    #[serde(default)]
    pub(crate) margin: Option<String>,
    #[serde(default)]
    pub(crate) font_size: Option<String>,
    #[serde(default)]
    pub(crate) color: Option<String>,
    #[serde(default)]
    pub(crate) background_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisualTargetPayload {
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) tag: Option<String>,
    #[serde(default)]
    pub(crate) id_attr: Option<String>,
    #[serde(default)]
    pub(crate) classes: Vec<String>,
    #[serde(default)]
    pub(crate) test_id: Option<String>,
    #[serde(default)]
    pub(crate) text_preview: Option<String>,
    #[serde(default)]
    pub(crate) selector: Option<String>,
    pub(crate) rect: VisualBoundingBox,
    #[serde(default)]
    pub(crate) viewport_size: Option<[f32; 2]>,
    #[serde(default)]
    pub(crate) source: Option<VisualFrameworkSource>,
    #[serde(default)]
    pub(crate) styles: Option<VisualComputedStyles>,
    #[serde(default)]
    pub(crate) intersecting_summary: Vec<String>,
    #[serde(default)]
    pub(crate) extra_attrs: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct VisualAnnotationItem {
    pub(crate) item_id: u64,
    pub(crate) label: String,
    pub(crate) payload: VisualTargetPayload,
    pub(crate) note: Option<String>,
    pub(crate) snapshot_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) enum BrowserInspectorEvent {
    Ready,
    Hover(VisualTargetPayload),
    Select(VisualTargetPayload),
    Region(VisualTargetPayload),
    Escape,
}

#[derive(Debug, Deserialize)]
struct RawBrowserInspectorEnvelope {
    event: String,
    #[serde(default)]
    payload: Option<VisualTargetPayload>,
}

#[allow(dead_code)]
pub(crate) fn parse_browser_inspector_event(raw_json: &str) -> Option<BrowserInspectorEvent> {
    let envelope: RawBrowserInspectorEnvelope = serde_json::from_str(raw_json.trim()).ok()?;
    match envelope.event.as_str() {
        "ready" => Some(BrowserInspectorEvent::Ready),
        "escape" => Some(BrowserInspectorEvent::Escape),
        "hover" => Some(BrowserInspectorEvent::Hover(envelope.payload?)),
        "select" => Some(BrowserInspectorEvent::Select(envelope.payload?)),
        "region" => Some(BrowserInspectorEvent::Region(envelope.payload?)),
        _ => None,
    }
}

#[allow(dead_code)]
pub(crate) fn concise_visual_item_label(payload: &VisualTargetPayload) -> String {
    let primary = payload
        .source
        .as_ref()
        .and_then(|s| s.component_name.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            let tag = payload.tag.as_deref().map(str::trim).unwrap_or("");
            if let Some(id_attr) = payload.id_attr.as_deref().filter(|s| !s.is_empty()) {
                Some(if tag.is_empty() {
                    format!("#{id_attr}")
                } else {
                    format!("{tag}#{id_attr}")
                })
            } else if !tag.is_empty() {
                if let Some(cls) = payload.classes.first().filter(|s| !s.is_empty()) {
                    Some(format!("{tag}.{cls}"))
                } else {
                    Some(tag.to_owned())
                }
            } else {
                None
            }
        })
        .unwrap_or_else(|| {
            if payload.kind == "region" {
                String::from("Region")
            } else {
                String::from("Element")
            }
        });

    if let Some(src) = payload.source.as_ref() {
        if let Some(file_path) = src.file_path.as_deref().filter(|s| !s.is_empty()) {
            let short_file = file_path.rsplit('/').next().unwrap_or(file_path);
            return match src.line {
                Some(line) => format!("{primary} · {short_file}:{line}"),
                None => format!("{primary} · {short_file}"),
            };
        }
    }
    primary
}

fn truncate_utf8_prefix(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn sanitize_untrusted_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_space = false;
    for ch in text.chars() {
        if ch == '\r' || ch == '\n' || ch.is_control() || ch.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

fn format_single_visual_item(index: usize, item: &VisualAnnotationItem) -> String {
    let mut out = String::new();
    let clean_label = sanitize_untrusted_line(&item.label);
    let _ = writeln!(out, "### {index}. {clean_label}");
    let p = &item.payload;
    if let Some(src) = p.source.as_ref() {
        if let Some(file) = src
            .file_path
            .as_deref()
            .map(sanitize_untrusted_line)
            .filter(|s| !s.is_empty())
        {
            match (src.line, src.column) {
                (Some(line), Some(col)) => {
                    let _ = writeln!(out, "- Source: `{file}:{line}:{col}`");
                }
                (Some(line), None) => {
                    let _ = writeln!(out, "- Source: `{file}:{line}`");
                }
                _ => {
                    let _ = writeln!(out, "- Source: `{file}`");
                }
            }
        }
        if src.component_name.is_some() || !src.component_stack.is_empty() {
            let name = src
                .component_name
                .as_deref()
                .map(sanitize_untrusted_line)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| String::from("-"));
            let framework = sanitize_untrusted_line(&src.framework);
            if src.component_stack.is_empty() {
                let _ = writeln!(out, "- Component: `{name}` ({framework})");
            } else {
                let stack: Vec<String> = src
                    .component_stack
                    .iter()
                    .map(|s| sanitize_untrusted_line(s))
                    .filter(|s| !s.is_empty())
                    .collect();
                if stack.is_empty() {
                    let _ = writeln!(out, "- Component: `{name}` ({framework})");
                } else {
                    let _ = writeln!(
                        out,
                        "- Component: `{name}` ({framework}, Stack: `{}`)",
                        stack.join(" > ")
                    );
                }
            }
        }
    }
    let mut el_parts = Vec::new();
    if let Some(tag) = p
        .tag
        .as_deref()
        .map(sanitize_untrusted_line)
        .filter(|s| !s.is_empty())
    {
        el_parts.push(format!("`<{tag}>`"));
    }
    if let Some(sel) = p
        .selector
        .as_deref()
        .map(sanitize_untrusted_line)
        .filter(|s| !s.is_empty())
    {
        el_parts.push(format!("selector: `{sel}`"));
    }
    if let Some(tid) = p
        .test_id
        .as_deref()
        .map(sanitize_untrusted_line)
        .filter(|s| !s.is_empty())
    {
        el_parts.push(format!("testId: `{tid}`"));
    }
    if let Some(txt) = p
        .text_preview
        .as_deref()
        .map(sanitize_untrusted_line)
        .filter(|s| !s.is_empty())
    {
        let clipped = truncate_utf8_prefix(&txt, 120);
        el_parts.push(format!("text: \"{clipped}\""));
    }
    if !el_parts.is_empty() {
        let _ = writeln!(out, "- Element: {}", el_parts.join(" / "));
    }
    if !p.extra_attrs.is_empty() {
        let attrs: Vec<String> = p
            .extra_attrs
            .iter()
            .take(6)
            .map(|(k, v)| {
                let ck = sanitize_untrusted_line(k);
                let cv = sanitize_untrusted_line(v);
                format!("{ck}=`{}`", truncate_utf8_prefix(&cv, 80))
            })
            .collect();
        let _ = writeln!(out, "- Attributes: {}", attrs.join(", "));
    }
    let _ = writeln!(
        out,
        "- Bounds: x={:.1}, y={:.1}, w={:.1}, h={:.1}",
        p.rect.x, p.rect.y, p.rect.width, p.rect.height
    );
    if let Some(st) = p.styles.as_ref() {
        let mut style_parts = Vec::new();
        for (name, val) in [
            ("display", st.display.as_deref()),
            ("flexDirection", st.flex_direction.as_deref()),
            ("gap", st.gap.as_deref()),
            ("padding", st.padding.as_deref()),
            ("margin", st.margin.as_deref()),
            ("fontSize", st.font_size.as_deref()),
            ("color", st.color.as_deref()),
            ("backgroundColor", st.background_color.as_deref()),
        ] {
            if let Some(v) = val.map(sanitize_untrusted_line).filter(|s| !s.is_empty()) {
                style_parts.push(format!("{name}: {v}"));
            }
        }
        if !style_parts.is_empty() {
            let _ = writeln!(out, "- Styles: {}", style_parts.join("; "));
        }
    }
    if !p.intersecting_summary.is_empty() {
        let joined: Vec<String> = p
            .intersecting_summary
            .iter()
            .take(8)
            .map(|s| sanitize_untrusted_line(s))
            .filter(|s| !s.is_empty())
            .collect();
        if !joined.is_empty() {
            let _ = writeln!(out, "- Intersecting: {}", joined.join(" | "));
        }
    }
    if let Some(path) = item.snapshot_path.as_ref() {
        let clean_path = sanitize_untrusted_line(&path.to_string_lossy());
        let _ = writeln!(out, "- Screenshot: `{clean_path}`");
    }
    if let Some(note) = item
        .note
        .as_deref()
        .map(sanitize_untrusted_line)
        .filter(|s| !s.is_empty())
    {
        let _ = writeln!(out, "- Note: {note}");
    }
    out
}

/// Formats selected UI items and the modification instruction into a bounded
/// Markdown prompt, reserving budget for `## Modification Request` FIRST so
/// verbose item stacks/styles never truncate the user's instruction.
#[allow(dead_code)]
pub(crate) fn format_visual_context_for_agent(
    target_title: &str,
    items: &[VisualAnnotationItem],
    instruction: &str,
) -> String {
    let trimmed_instruction = instruction.trim();
    let footer_heading = "\n## Modification Request\n";
    let mut footer = String::from(footer_heading);
    if trimmed_instruction.is_empty() {
        footer.push_str("(no additional instruction)\n");
    } else {
        let max_instr_bytes = MAX_VISUAL_CONTEXT_BYTES.saturating_sub(footer_heading.len() + 64);
        if trimmed_instruction.len() > max_instr_bytes {
            footer.push_str(truncate_utf8_prefix(
                trimmed_instruction,
                max_instr_bytes.saturating_sub(16),
            ));
            footer.push_str("\n[...truncated]\n");
        } else {
            footer.push_str(trimmed_instruction);
            footer.push('\n');
        }
    }

    let clean_target = sanitize_untrusted_line(target_title);
    let mut header = format!("## UI Visual Context\nTarget: {clean_target}\n\n");
    let min_reserved = footer.len();
    if header.len() + min_reserved > MAX_VISUAL_CONTEXT_BYTES {
        let allowed_header = MAX_VISUAL_CONTEXT_BYTES.saturating_sub(min_reserved + 16);
        header = format!(
            "{}\n[...truncated]\n",
            truncate_utf8_prefix(&header, allowed_header)
        );
    }

    let item_budget = MAX_VISUAL_CONTEXT_BYTES.saturating_sub(header.len() + min_reserved);
    let mut items_section = String::new();
    let trunc_marker = "\n[...truncated]\n";
    let mut was_truncated = false;

    for (idx, item) in items.iter().enumerate() {
        let block = format_single_visual_item(idx + 1, item);
        if items_section.len() + block.len() <= item_budget {
            items_section.push_str(&block);
        } else {
            let remaining = item_budget.saturating_sub(items_section.len() + trunc_marker.len());
            if remaining > 32 {
                items_section.push_str(truncate_utf8_prefix(&block, remaining));
            }
            was_truncated = true;
            break;
        }
    }
    if was_truncated && items_section.len() + trunc_marker.len() <= item_budget {
        items_section.push_str(trunc_marker);
    }

    let mut result = String::with_capacity(header.len() + items_section.len() + footer.len());
    result.push_str(&header);
    result.push_str(&items_section);
    result.push_str(&footer);
    result
}

// --- Off-frame PNG temp file writer (modeled on PdfRenderCache) --------------

#[derive(Debug)]
struct SnapshotWriteJob {
    tab_id: Uuid,
    item_id: u64,
    png_bytes: Vec<u8>,
    ctx: Option<egui::Context>,
}

static SNAPSHOT_WRITER_TX: OnceLock<Option<mpsc::Sender<SnapshotWriteJob>>> = OnceLock::new();
type SnapshotWriteOutcome = (u64, std::result::Result<PathBuf, String>);
static SNAPSHOT_WRITE_RESULTS: OnceLock<Mutex<HashMap<Uuid, Vec<SnapshotWriteOutcome>>>> =
    OnceLock::new();

fn snapshot_results_map() -> &'static Mutex<HashMap<Uuid, Vec<SnapshotWriteOutcome>>> {
    SNAPSHOT_WRITE_RESULTS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn visual_temp_dir() -> PathBuf {
    std::env::temp_dir().join("operon_visual")
}

#[allow(dead_code)]
pub(crate) fn cleanup_stale_visual_temp_files() {
    let dir = visual_temp_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let now = SystemTime::now();
    let mut kept: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("png") {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(UNIX_EPOCH);
        let expired = now
            .duration_since(modified)
            .is_ok_and(|age| age > TEMP_PNG_MAX_AGE);
        if expired {
            let _ = fs::remove_file(&path);
        } else {
            kept.push((modified, path));
        }
    }
    if kept.len() > MAX_TEMP_PNG_FILES {
        kept.sort_by_key(|(t, _)| *t);
        let excess = kept.len() - MAX_TEMP_PNG_FILES;
        for (_, path) in kept.into_iter().take(excess) {
            let _ = fs::remove_file(path);
        }
    }
}

#[allow(dead_code)]
pub(crate) fn queue_snapshot_write(
    tab_id: Uuid,
    item_id: u64,
    png_bytes: Vec<u8>,
    ctx: Option<&egui::Context>,
) {
    let tx = SNAPSHOT_WRITER_TX.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<SnapshotWriteJob>();
        thread::spawn(move || {
            while let Ok(job) = receiver.recv() {
                let res = write_snapshot_png_sync(job.tab_id, job.item_id, &job.png_bytes);
                if let Ok(mut guard) = snapshot_results_map().lock() {
                    guard
                        .entry(job.tab_id)
                        .or_default()
                        .push((job.item_id, res));
                }
                if let Some(c) = job.ctx {
                    c.request_repaint();
                }
            }
        });
        Some(sender)
    });
    if let Some(sender) = tx {
        let _ = sender.send(SnapshotWriteJob {
            tab_id,
            item_id,
            png_bytes,
            ctx: ctx.cloned(),
        });
    }
}

fn write_snapshot_png_sync(
    tab_id: Uuid,
    item_id: u64,
    png_bytes: &[u8],
) -> std::result::Result<PathBuf, String> {
    let dir = visual_temp_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    cleanup_stale_visual_temp_files();
    let path = dir.join(format!("web-{tab_id}-{item_id}.png"));
    fs::write(&path, png_bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

#[allow(dead_code)]
pub(crate) fn poll_snapshot_writes(
    tab_id: Uuid,
) -> Vec<(u64, std::result::Result<PathBuf, String>)> {
    snapshot_results_map()
        .lock()
        .ok()
        .and_then(|mut guard| guard.remove(&tab_id))
        .unwrap_or_default()
}

#[allow(dead_code)]
pub(crate) fn clear_snapshot_writes(tab_id: Uuid) {
    if let Ok(mut guard) = snapshot_results_map().lock() {
        guard.remove(&tab_id);
    }
}

/// Injected overlay script for `WKWebView` visual element/region inspection.
/// Uses an isolated Shadow DOM host, capture-phase event interception while active,
/// React 18/19 + Next.js + Vue 3 + Svelte + DOM source resolution, and hover dedup.
#[allow(dead_code)]
pub(crate) const BROWSER_INSPECTOR_JS: &str = r##"(function(){
  if (window.__operonVisualInspector) { return; }
  var state = {
    mode: "off",
    frozen: false,
    lastHoverKey: "",
    rafPending: false,
    lastMouseX: 0,
    lastMouseY: 0,
    dragStart: null,
    dragRect: null,
    sourceMapCache: new Map(),
    sourceMapInFlight: new Set()
  };

  function postToNative(event, payload) {
    try {
      var handler = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.operonVisual;
      if (handler && typeof handler.postMessage === "function") {
        handler.postMessage(JSON.stringify({ event: event, payload: payload || null }));
      }
    } catch (_) {}
  }

  var host = document.createElement("div");
  host.setAttribute("data-operon-visual-host", "1");
  host.style.cssText = "all:initial;position:fixed;inset:0;pointer-events:none;z-index:2147483647;";
  var shadow = host.attachShadow({ mode: "closed" });
  var style = document.createElement("style");
  style.textContent = [
    ":host{all:initial;position:fixed;inset:0;pointer-events:none;z-index:2147483647;}",
    ".ov-box{position:fixed;border:2px solid #ea580c;background:rgba(234,88,12,0.12);border-radius:3px;box-sizing:border-box;display:none;pointer-events:none;}",
    ".ov-badge{position:fixed;background:#18181b;color:#fafafa;font:11px/1.35 ui-monospace,SFMono-Regular,Menlo,monospace;padding:2px 6px;border-radius:4px;border:1px solid rgba(255,255,255,0.16);white-space:nowrap;max-width:420px;overflow:hidden;text-overflow:ellipsis;display:none;pointer-events:none;box-shadow:0 2px 8px rgba(0,0,0,0.35);}",
    ".ov-region{position:fixed;border:2px dashed #2563eb;background:rgba(37,99,235,0.12);border-radius:3px;box-sizing:border-box;display:none;pointer-events:none;}"
  ].join("");
  var boxEl = document.createElement("div");
  boxEl.className = "ov-box";
  var badgeEl = document.createElement("div");
  badgeEl.className = "ov-badge";
  var regionEl = document.createElement("div");
  regionEl.className = "ov-region";
  shadow.appendChild(style);
  shadow.appendChild(boxEl);
  shadow.appendChild(badgeEl);
  shadow.appendChild(regionEl);

  function ensureHostAttached() {
    var root = document.documentElement || document.body;
    if (root && !host.parentNode) {
      root.appendChild(host);
    }
  }
  ensureHostAttached();

  function hideOverlays() {
    boxEl.style.display = "none";
    badgeEl.style.display = "none";
    regionEl.style.display = "none";
  }

  function isInspectorNode(el) {
    if (!el) return false;
    if (el === host) return true;
    return !!(el.closest && el.closest("[data-operon-visual-host='1']"));
  }

  function pickElementAt(x, y) {
    if (!document.elementsFromPoint) return null;
    var list = document.elementsFromPoint(x, y);
    for (var i = 0; i < list.length; i++) {
      var el = list[i];
      if (!isInspectorNode(el) && el !== document.documentElement && el !== document.body) {
        return el;
      }
    }
    for (var j = 0; j < list.length; j++) {
      if (!isInspectorNode(list[j])) return list[j];
    }
    return null;
  }

  function fiberName(fiber) {
    if (!fiber) return null;
    var t = fiber.type || fiber.elementType;
    if (!t) return null;
    if (typeof t === "string") return null;
    var name = t.displayName || t.name || (t.render && (t.render.displayName || t.render.name)) || null;
    if (!name) return null;
    if (/^(Fragment|Suspense|StrictMode|Profiler|Provider|Consumer|Context)$/i.test(name)) return null;
    return String(name);
  }

  function parseStackLine(stack) {
    if (typeof stack !== "string") return null;
    var lines = stack.split("\n");
    for (var i = 0; i < lines.length; i++) {
      var line = lines[i];
      if (/react-dom|react\.development|scheduler|node_modules/i.test(line)) continue;
      var m = line.match(/((?:https?|file|webpack-internal|rsc|turbopack):\/\/[^\s)]+?|\.?\.?\/[^\s:)]+|\/[^\s:)]+):(\d+):(\d+)(?=[\s)]|$)/);
      if (m) {
        return {
          filePath: cleanSourcePath(m[1]),
          rawUrl: m[1],
          line: parseInt(m[2], 10) || null,
          column: parseInt(m[3], 10) || null
        };
      }
    }
    return null;
  }

  function cleanSourcePath(raw) {
    if (!raw) return null;
    var s = String(raw).split("?")[0].split("#")[0];
    var wpIdx = s.indexOf("webpack-internal://");
    if (wpIdx !== -1) {
      s = s.slice(wpIdx + "webpack-internal://".length);
    } else if (s.indexOf("rsc://") === 0) {
      s = s.replace(/^rsc:\/\/[^/]*\/[^/]*\/?/, "");
    } else if (s.indexOf("turbopack://") === 0) {
      s = s.slice("turbopack://".length);
      s = s.replace(/^\[project\]\/?/, "");
    }
    s = s.replace(/^\/+\((?:app-pages-browser|rsc|ssr|client)\)\//, "");
    s = s.replace(/^\/+\.\//, "");
    if (s.indexOf("./") === 0) s = s.slice(2);
    return s;
  }

  function parseLocAttr(val) {
    if (!val || typeof val !== "string") return null;
    var parts = val.split(":");
    if (parts.length >= 2) {
      var col = parts.length >= 3 ? parseInt(parts[parts.length - 1], 10) : null;
      var line = parseInt(parts[parts.length >= 3 ? parts.length - 2 : parts.length - 1], 10);
      var file = parts.slice(0, parts.length >= 3 ? parts.length - 2 : parts.length - 1).join(":");
      if (file && !isNaN(line)) {
        return { filePath: cleanSourcePath(file), line: line, column: isNaN(col) ? null : col };
      }
    }
    return { filePath: cleanSourcePath(val), line: null, column: null };
  }

  function maybeWarmSourceMap(rawUrl) {
    if (!rawUrl || !/^https?:\/\//i.test(rawUrl)) return;
    try {
      var u = new URL(rawUrl, window.location.href);
      if (u.origin !== window.location.origin) return;
      var mapUrl = u.href + ".map";
      if (state.sourceMapCache.has(u.href) || state.sourceMapInFlight.has(u.href)) return;
      if (state.sourceMapCache.size > 24) {
        var firstKey = state.sourceMapCache.keys().next().value;
        state.sourceMapCache.delete(firstKey);
      }
      state.sourceMapInFlight.add(u.href);
      fetch(mapUrl, { credentials: "same-origin" })
        .then(function(r) { return r.ok ? r.json() : null; })
        .then(function(json) {
          if (json && Array.isArray(json.sources)) {
            state.sourceMapCache.set(u.href, json);
          }
        })
        .catch(function() {})
        .finally(function() { state.sourceMapInFlight.delete(u.href); });
    } catch (_) {}
  }

  function resolveFrameworkSource(el) {
    if (!el) return null;
    try {
      var keys = Object.keys(el);
      var reactKey = null;
      for (var i = 0; i < keys.length; i++) {
        if (keys[i].indexOf("__reactFiber$") === 0 || keys[i].indexOf("__reactInternalInstance$") === 0) {
          reactKey = keys[i];
          break;
        }
      }
      if (reactKey) {
        var fiber = el[reactKey];
        var stack = [];
        var primaryName = null;
        var loc = null;
        var cur = fiber;
        for (var depth = 0; cur && depth < 32; depth++, cur = cur.return) {
          var name = fiberName(cur);
          if (name) {
            if (!primaryName) primaryName = name;
            if (stack.length < 8) stack.unshift(name);
          }
          if (!loc) {
            if (cur._debugSource && cur._debugSource.fileName) {
              loc = {
                filePath: cleanSourcePath(cur._debugSource.fileName),
                line: cur._debugSource.lineNumber || null,
                column: cur._debugSource.columnNumber || null
              };
            } else if (cur._debugStack && cur._debugStack.stack) {
              var parsed = parseStackLine(cur._debugStack.stack);
              if (parsed) {
                maybeWarmSourceMap(parsed.rawUrl);
                loc = { filePath: parsed.filePath, line: parsed.line, column: parsed.column };
              }
            } else if (cur._debugOwner && cur._debugOwner._debugSource && cur._debugOwner._debugSource.fileName) {
              var own = cur._debugOwner._debugSource;
              loc = {
                filePath: cleanSourcePath(own.fileName),
                line: own.lineNumber || null,
                column: own.columnNumber || null
              };
            }
          }
        }
        var isNext = !!document.querySelector("[data-nextjs-scroll-focus-boundary]") || !!window.__NEXT_DATA__;
        return {
          framework: isNext ? "nextjs" : "react",
          componentName: primaryName,
          componentStack: stack,
          filePath: loc ? loc.filePath : null,
          line: loc ? loc.line : null,
          column: loc ? loc.column : null
        };
      }
      if (el.__vueParentComponent) {
        var vcomp = el.__vueParentComponent;
        var vstack = [];
        var vprimary = null;
        var vfile = null;
        var vcur = vcomp;
        for (var vd = 0; vcur && vd < 24; vd++, vcur = vcur.parent) {
          var vt = vcur.type || {};
          var vname = vt.name || vt.__name || null;
          if (vname) {
            if (!vprimary) vprimary = String(vname);
            if (vstack.length < 8) vstack.unshift(String(vname));
          }
          if (!vfile && vt.__file) vfile = cleanSourcePath(vt.__file);
        }
        return {
          framework: "vue",
          componentName: vprimary,
          componentStack: vstack,
          filePath: vfile,
          line: null,
          column: null
        };
      }
      if (el.__svelte_meta && el.__svelte_meta.loc) {
        var sloc = el.__svelte_meta.loc;
        return {
          framework: "svelte",
          componentName: null,
          componentStack: [],
          filePath: cleanSourcePath(sloc.file),
          line: sloc.line || null,
          column: sloc.char || null
        };
      }
      var dataSource = el.getAttribute && (el.getAttribute("data-source") || el.getAttribute("data-loc"));
      if (dataSource) {
        var dl = parseLocAttr(dataSource);
        return {
          framework: "dom",
          componentName: null,
          componentStack: [],
          filePath: dl ? dl.filePath : null,
          line: dl ? dl.line : null,
          column: dl ? dl.column : null
        };
      }
    } catch (_) {}
    return null;
  }

  function escapeCssIdent(ident) {
    if (typeof CSS !== "undefined" && typeof CSS.escape === "function") {
      return CSS.escape(ident);
    }
    return String(ident)
      .replace(/^(\d)/, "\\3$1 ")
      .replace(/([!"#$%&'()*+,.\/:;<=>?@[\\\]^`{|}~])/g, "\\$1");
  }

  function buildSelector(el) {
    if (!el || !el.tagName) return null;
    var parts = [];
    var cur = el;
    for (var depth = 0; cur && cur.nodeType === 1 && depth < 5; depth++, cur = cur.parentElement) {
      var tag = cur.tagName.toLowerCase();
      if (cur.id) {
        parts.unshift(tag + "#" + escapeCssIdent(cur.id));
        break;
      }
      var seg = tag;
      if (cur.classList && cur.classList.length > 0) {
        var cls = Array.prototype.slice.call(cur.classList, 0, 2).map(escapeCssIdent).join(".");
        if (cls) seg += "." + cls;
      }
      parts.unshift(seg);
    }
    return parts.join(" > ");
  }

  function extractStyles(el) {
    try {
      var cs = window.getComputedStyle(el);
      if (!cs) return null;
      return {
        display: cs.display || null,
        flexDirection: cs.flexDirection || null,
        gap: cs.gap || null,
        padding: cs.padding || null,
        margin: cs.margin || null,
        fontSize: cs.fontSize || null,
        color: cs.color || null,
        backgroundColor: cs.backgroundColor || null
      };
    } catch (_) {
      return null;
    }
  }

  function buildElementPayload(el, kind) {
    var r = el.getBoundingClientRect();
    var classes = [];
    if (el.classList) {
      for (var i = 0; i < Math.min(el.classList.length, 6); i++) {
        classes.push(el.classList[i]);
      }
    }
    var testId = (el.getAttribute && (el.getAttribute("data-testid") || el.getAttribute("data-test-id"))) || null;
    var text = (el.textContent || "").replace(/\s+/g, " ").trim().slice(0, 120) || null;
    return {
      kind: kind || "element",
      tag: el.tagName ? el.tagName.toLowerCase() : null,
      idAttr: el.id || null,
      classes: classes,
      testId: testId,
      textPreview: text,
      selector: buildSelector(el),
      rect: { x: r.left, y: r.top, width: r.width, height: r.height },
      viewportSize: [window.innerWidth || 0, window.innerHeight || 0],
      source: resolveFrameworkSource(el),
      styles: extractStyles(el),
      intersectingSummary: [],
      extraAttrs: []
    };
  }

  function renderHighlight(payload) {
    if (!payload || !payload.rect) return;
    ensureHostAttached();
    var r = payload.rect;
    boxEl.style.display = "block";
    boxEl.style.left = r.x + "px";
    boxEl.style.top = r.y + "px";
    boxEl.style.width = Math.max(1, r.width) + "px";
    boxEl.style.height = Math.max(1, r.height) + "px";
    var label = (payload.source && payload.source.componentName) ? payload.source.componentName : (payload.tag || "element");
    if (payload.source && payload.source.filePath) {
      var shortFile = payload.source.filePath.split("/").pop();
      label += " · " + shortFile + (payload.source.line ? ":" + payload.source.line : "");
    }
    badgeEl.textContent = label;
    badgeEl.style.display = "block";
    var bx = Math.max(4, Math.min(r.x, (window.innerWidth || 800) - 240));
    var by = r.y >= 26 ? (r.y - 24) : (r.y + r.height + 4);
    badgeEl.style.left = bx + "px";
    badgeEl.style.top = by + "px";
  }

  function collectIntersectingSummaries(rx, ry, rw, rh) {
    var summaries = [];
    var seen = new Set();
    var all = document.querySelectorAll("button,a,input,select,textarea,img,h1,h2,h3,h4,p,span,li,div,section");
    for (var i = 0; i < all.length && summaries.length < 12; i++) {
      var el = all[i];
      if (isInspectorNode(el)) continue;
      var r = el.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) continue;
      if (r.right < rx || r.left > rx + rw || r.bottom < ry || r.top > ry + rh) continue;
      var src = resolveFrameworkSource(el);
      var tag = el.tagName.toLowerCase();
      var cname = (src && src.componentName) ? src.componentName : tag;
      var fileLoc = (src && src.filePath) ? (" (" + src.filePath.split("/").pop() + (src.line ? ":" + src.line : "") + ")") : "";
      var txt = (el.textContent || "").replace(/\s+/g, " ").trim().slice(0, 40);
      var item = cname + fileLoc + (txt ? " \"" + txt + "\"" : "");
      if (!seen.has(item)) {
        seen.add(item);
        summaries.push(item);
      }
    }
    return summaries;
  }

  function interceptEvent(ev) {
    if (state.mode === "off") return;
    ev.preventDefault();
    ev.stopPropagation();
    ev.stopImmediatePropagation();
  }

  window.addEventListener("pointerdown", function(ev) {
    if (state.mode === "off") return;
    interceptEvent(ev);
  }, true);

  window.addEventListener("mousedown", function(ev) {
    if (state.mode === "off") return;
    interceptEvent(ev);
    if (state.mode === "region") {
      ensureHostAttached();
      state.dragStart = { x: ev.clientX, y: ev.clientY };
      state.dragRect = { x: ev.clientX, y: ev.clientY, width: 0, height: 0 };
      regionEl.style.display = "block";
      regionEl.style.left = ev.clientX + "px";
      regionEl.style.top = ev.clientY + "px";
      regionEl.style.width = "0px";
      regionEl.style.height = "0px";
    }
  }, true);

  window.addEventListener("mousemove", function(ev) {
    if (state.mode === "off") return;
    state.lastMouseX = ev.clientX;
    state.lastMouseY = ev.clientY;
    if (state.mode === "region" && state.dragStart) {
      var x = Math.min(state.dragStart.x, ev.clientX);
      var y = Math.min(state.dragStart.y, ev.clientY);
      var w = Math.abs(ev.clientX - state.dragStart.x);
      var h = Math.abs(ev.clientY - state.dragStart.y);
      state.dragRect = { x: x, y: y, width: w, height: h };
      regionEl.style.left = x + "px";
      regionEl.style.top = y + "px";
      regionEl.style.width = w + "px";
      regionEl.style.height = h + "px";
      return;
    }
    if (state.mode === "element" && !state.rafPending) {
      state.rafPending = true;
      window.requestAnimationFrame(function() {
        state.rafPending = false;
        if (state.mode !== "element") return;
        var el = pickElementAt(state.lastMouseX, state.lastMouseY);
        if (!el) return;
        var payload = buildElementPayload(el, "element");
        renderHighlight(payload);
        var srcKey = payload.source ? ((payload.source.componentName || "") + "|" + (payload.source.filePath || "") + ":" + (payload.source.line || "")) : "";
        var key = (payload.selector || "") + "|" + Math.round(payload.rect.x) + "," + Math.round(payload.rect.y) + "," + Math.round(payload.rect.width) + "," + Math.round(payload.rect.height) + "|" + srcKey;
        if (key !== state.lastHoverKey) {
          state.lastHoverKey = key;
          postToNative("hover", payload);
        }
      });
    }
  }, true);

  window.addEventListener("mouseup", function(ev) {
    if (state.mode === "off") return;
    interceptEvent(ev);
    if (state.mode === "region" && state.dragStart) {
      var r = state.dragRect || { x: ev.clientX, y: ev.clientY, width: 0, height: 0 };
      state.dragStart = null;
      state.dragRect = null;
      regionEl.style.display = "none";
      if (r.width >= 4 && r.height >= 4) {
        var payload = {
          kind: "region",
          tag: null,
          idAttr: null,
          classes: [],
          testId: null,
          textPreview: null,
          selector: null,
          rect: r,
          viewportSize: [window.innerWidth || 0, window.innerHeight || 0],
          source: null,
          styles: null,
          intersectingSummary: collectIntersectingSummaries(r.x, r.y, r.width, r.height),
          extraAttrs: []
        };
        postToNative("region", payload);
      }
    }
  }, true);

  window.addEventListener("click", function(ev) {
    if (state.mode === "off") return;
    interceptEvent(ev);
    if (state.mode === "element") {
      var el = pickElementAt(ev.clientX, ev.clientY);
      if (el) {
        var payload = buildElementPayload(el, "element");
        renderHighlight(payload);
        postToNative("select", payload);
      }
    }
  }, true);

  window.addEventListener("submit", interceptEvent, true);

  window.addEventListener("keydown", function(ev) {
    if (state.mode === "off") return;
    if (ev.key === "Escape") {
      interceptEvent(ev);
      postToNative("escape", null);
    }
  }, true);

  window.__operonVisualSetMode = function(mode) {
    state.mode = (mode === "element" || mode === "region") ? mode : "off";
    state.lastHoverKey = "";
    state.dragStart = null;
    state.dragRect = null;
    if (state.mode === "off") {
      hideOverlays();
    } else {
      ensureHostAttached();
    }
  };

  window.__operonVisualSetFreeze = function(frozen) {
    state.frozen = !!frozen;
    var existing = document.getElementById("__operon-motion-freeze");
    if (state.frozen) {
      if (!existing) {
        var st = document.createElement("style");
        st.id = "__operon-motion-freeze";
        st.textContent = "*,*::before,*::after{animation-play-state:paused !important;transition-duration:0s !important;transition-delay:0s !important;}";
        (document.head || document.documentElement).appendChild(st);
      }
    } else if (existing && existing.parentNode) {
      existing.parentNode.removeChild(existing);
    }
  };

  window.__operonVisualInspector = {
    setMode: window.__operonVisualSetMode,
    setFreeze: window.__operonVisualSetFreeze
  };
  postToNative("ready", null);
})();"##;
