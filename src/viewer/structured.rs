//! Structured data (JSON/JSONL/YAML/TOML/XML), CSV/TSV, and standalone diff parsers.

use crate::*;

const MAX_STRUCTURED_NODES: usize = 100_000;
const MAX_STRUCTURED_DEPTH: usize = 64;
const MAX_XML_DEPTH: usize = 128;
const MAX_XML_ATTRS_PER_ELEM: usize = 256;
const MAX_CELL_BYTES: usize = 64 * 1024;
const MAX_PREVIEW_STRING_CHARS: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub(crate) enum StructuredFormat {
    Json,
    Jsonl,
    Yaml,
    Toml,
    Xml,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum StructuredNodeKind {
    Object,
    Array,
    String,
    Number,
    Bool,
    Null,
    Element,
    Attribute,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct StructuredNode {
    pub(crate) key: String,
    pub(crate) value_preview: String,
    pub(crate) kind: StructuredNodeKind,
    pub(crate) children: Vec<StructuredNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct StructuredError {
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct StructuredDocument {
    pub(crate) format: StructuredFormat,
    pub(crate) roots: Vec<StructuredNode>,
    pub(crate) pretty: Option<String>,
    pub(crate) error: Option<StructuredError>,
    pub(crate) truncated: bool,
    pub(crate) node_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct TabularDocument {
    pub(crate) delimiter: char,
    pub(crate) headers: Vec<String>,
    pub(crate) rows: Vec<Vec<String>>,
    pub(crate) total_rows_seen: usize,
    pub(crate) truncated: bool,
}

struct BuildBudget {
    node_count: usize,
    truncated: bool,
}

impl BuildBudget {
    fn new() -> Self {
        Self {
            node_count: 0,
            truncated: false,
        }
    }

    fn try_consume(&mut self) -> bool {
        if self.node_count >= MAX_STRUCTURED_NODES {
            self.truncated = true;
            return false;
        }
        self.node_count += 1;
        true
    }
}

fn preview_scalar(text: &str) -> String {
    truncate_chars(text, MAX_PREVIEW_STRING_CHARS)
}

fn byte_offset_to_line_col(text: &str, offset: usize) -> (usize, usize) {
    let clamped = offset.min(text.len());
    let mut safe_end = clamped;
    while safe_end > 0 && !text.is_char_boundary(safe_end) {
        safe_end -= 1;
    }
    let prefix = &text[..safe_end];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let last_nl = prefix.rfind('\n').map_or(0, |pos| pos + 1);
    let col = prefix[last_nl..].chars().count() + 1;
    (line, col)
}

fn json_to_node(
    key: String,
    val: &serde_json::Value,
    depth: usize,
    budget: &mut BuildBudget,
) -> Option<StructuredNode> {
    if !budget.try_consume() {
        return None;
    }
    if depth >= MAX_STRUCTURED_DEPTH
        && matches!(
            val,
            serde_json::Value::Object(_) | serde_json::Value::Array(_)
        )
    {
        budget.truncated = true;
        return Some(StructuredNode {
            key,
            value_preview: String::from("… (max depth)"),
            kind: match val {
                serde_json::Value::Object(_) => StructuredNodeKind::Object,
                _ => StructuredNodeKind::Array,
            },
            children: Vec::new(),
        });
    }

    let node = match val {
        serde_json::Value::Null => StructuredNode {
            key,
            value_preview: String::from("null"),
            kind: StructuredNodeKind::Null,
            children: Vec::new(),
        },
        serde_json::Value::Bool(b) => StructuredNode {
            key,
            value_preview: b.to_string(),
            kind: StructuredNodeKind::Bool,
            children: Vec::new(),
        },
        serde_json::Value::Number(n) => StructuredNode {
            key,
            value_preview: n.to_string(),
            kind: StructuredNodeKind::Number,
            children: Vec::new(),
        },
        serde_json::Value::String(s) => StructuredNode {
            key,
            value_preview: format!("\"{}\"", preview_scalar(s)),
            kind: StructuredNodeKind::String,
            children: Vec::new(),
        },
        serde_json::Value::Array(items) => {
            let mut children = Vec::with_capacity(items.len().min(256));
            for (idx, item) in items.iter().enumerate() {
                if let Some(child) = json_to_node(format!("[{idx}]"), item, depth + 1, budget) {
                    children.push(child);
                } else {
                    break;
                }
            }
            StructuredNode {
                key,
                value_preview: format!("[{}]", items.len()),
                kind: StructuredNodeKind::Array,
                children,
            }
        }
        serde_json::Value::Object(map) => {
            let mut children = Vec::with_capacity(map.len().min(256));
            for (k, v) in map {
                if let Some(child) = json_to_node(k.clone(), v, depth + 1, budget) {
                    children.push(child);
                } else {
                    break;
                }
            }
            StructuredNode {
                key,
                value_preview: format!("{{{}}}", map.len()),
                kind: StructuredNodeKind::Object,
                children,
            }
        }
    };
    Some(node)
}

enum YamlFrame {
    Seq(StructuredNode),
    Map {
        node: StructuredNode,
        pending_key: Option<String>,
    },
}

struct BoundedYamlReceiver {
    roots: Vec<StructuredNode>,
    stack: Vec<YamlFrame>,
    budget: BuildBudget,
    overflow_depth: usize,
    doc_count: usize,
    in_doc: bool,
    current_doc_root: Option<StructuredNode>,
}

impl BoundedYamlReceiver {
    fn new() -> Self {
        Self {
            roots: Vec::new(),
            stack: Vec::new(),
            budget: BuildBudget::new(),
            overflow_depth: 0,
            doc_count: 0,
            in_doc: false,
            current_doc_root: None,
        }
    }

    fn next_key(&mut self) -> String {
        match self.stack.last_mut() {
            Some(YamlFrame::Seq(seq)) => format!("[{}]", seq.children.len()),
            Some(YamlFrame::Map { pending_key, .. }) => pending_key
                .take()
                .unwrap_or_else(|| String::from("(complex key)")),
            None => format!("document[{}]", self.doc_count),
        }
    }

    fn attach_node(&mut self, node: StructuredNode) {
        if let Some(frame) = self.stack.last_mut() {
            match frame {
                YamlFrame::Seq(seq) => seq.children.push(node),
                YamlFrame::Map {
                    node: map,
                    pending_key,
                } => {
                    if pending_key.is_none() {
                        let key_text = if node.kind == StructuredNodeKind::String {
                            node.value_preview.trim_matches('"').to_owned()
                        } else {
                            node.value_preview.clone()
                        };
                        *pending_key = Some(key_text);
                    } else {
                        let mut valued = node;
                        valued.key = pending_key.take().unwrap_or_default();
                        map.children.push(valued);
                    }
                }
            }
        } else {
            self.current_doc_root = Some(node);
        }
    }

    fn push_container(&mut self, kind: StructuredNodeKind) {
        if self.overflow_depth > 0 || self.budget.truncated {
            self.overflow_depth += 1;
            return;
        }
        if self.stack.len() >= MAX_STRUCTURED_DEPTH {
            self.budget.truncated = true;
            let key = self.next_key();
            self.attach_node(StructuredNode {
                key,
                value_preview: String::from("… (max depth)"),
                kind,
                children: Vec::new(),
            });
            self.overflow_depth = 1;
            return;
        }
        if !self.budget.try_consume() {
            self.overflow_depth = 1;
            return;
        }
        let key = self.next_key();
        let node = StructuredNode {
            key,
            value_preview: String::new(),
            kind,
            children: Vec::new(),
        };
        let frame = match kind {
            StructuredNodeKind::Array => YamlFrame::Seq(node),
            _ => YamlFrame::Map {
                node,
                pending_key: None,
            },
        };
        self.stack.push(frame);
    }

    fn pop_container(&mut self) {
        if self.overflow_depth > 0 {
            self.overflow_depth -= 1;
            return;
        }
        let Some(frame) = self.stack.pop() else {
            return;
        };
        let mut node = match frame {
            YamlFrame::Seq(mut seq) => {
                seq.value_preview = format!("[{}]", seq.children.len());
                seq
            }
            YamlFrame::Map { mut node, .. } => {
                node.value_preview = format!("{{{}}}", node.children.len());
                node
            }
        };
        if let Some(YamlFrame::Map {
            pending_key: None, ..
        }) = self.stack.last()
        {
            node.value_preview = String::from("(complex key)");
        }
        self.attach_node(node);
    }
}

fn classify_yaml_scalar(
    raw: String,
    style: yaml_rust::scanner::TScalarStyle,
) -> (StructuredNodeKind, String) {
    if style != yaml_rust::scanner::TScalarStyle::Plain {
        return (
            StructuredNodeKind::String,
            format!("\"{}\"", preview_scalar(&raw)),
        );
    }
    match raw.as_str() {
        "null" | "Null" | "NULL" | "~" | "" => (StructuredNodeKind::Null, String::from("null")),
        "true" | "True" | "TRUE" | "false" | "False" | "FALSE" => {
            (StructuredNodeKind::Bool, raw.to_ascii_lowercase())
        }
        _ => {
            if raw.parse::<i64>().is_ok() || raw.parse::<f64>().is_ok() {
                (StructuredNodeKind::Number, raw)
            } else {
                (
                    StructuredNodeKind::String,
                    format!("\"{}\"", preview_scalar(&raw)),
                )
            }
        }
    }
}

impl yaml_rust::parser::MarkedEventReceiver for BoundedYamlReceiver {
    fn on_event(&mut self, ev: yaml_rust::parser::Event, _mark: yaml_rust::scanner::Marker) {
        use yaml_rust::parser::Event;
        match ev {
            Event::DocumentStart => {
                self.in_doc = true;
                self.stack.clear();
                self.overflow_depth = 0;
                self.current_doc_root = None;
            }
            Event::DocumentEnd => {
                if let Some(mut root) = self.current_doc_root.take() {
                    root.key = format!("document[{}]", self.doc_count);
                    self.roots.push(root);
                }
                self.doc_count += 1;
                self.in_doc = false;
            }
            Event::SequenceStart(_) => self.push_container(StructuredNodeKind::Array),
            Event::SequenceEnd | Event::MappingEnd => self.pop_container(),
            Event::MappingStart(_) => self.push_container(StructuredNodeKind::Object),
            Event::Scalar(val, style, _, _) => {
                if self.overflow_depth > 0 || self.budget.truncated {
                    return;
                }
                if !self.budget.try_consume() {
                    return;
                }
                let is_map_key = matches!(
                    self.stack.last(),
                    Some(YamlFrame::Map {
                        pending_key: None,
                        ..
                    })
                );
                let (kind, preview) = classify_yaml_scalar(val, style);
                if is_map_key {
                    if let Some(YamlFrame::Map { pending_key, .. }) = self.stack.last_mut() {
                        let key_str = if kind == StructuredNodeKind::String {
                            preview.trim_matches('"').to_owned()
                        } else {
                            preview
                        };
                        *pending_key = Some(key_str);
                    }
                } else {
                    let key = self.next_key();
                    self.attach_node(StructuredNode {
                        key,
                        value_preview: preview,
                        kind,
                        children: Vec::new(),
                    });
                }
            }
            Event::Alias(id) => {
                if self.overflow_depth > 0 || self.budget.truncated {
                    return;
                }
                if !self.budget.try_consume() {
                    return;
                }
                let is_map_key = matches!(
                    self.stack.last(),
                    Some(YamlFrame::Map {
                        pending_key: None,
                        ..
                    })
                );
                let preview = format!("*alias_{id}");
                if is_map_key {
                    if let Some(YamlFrame::Map { pending_key, .. }) = self.stack.last_mut() {
                        *pending_key = Some(preview);
                    }
                } else {
                    let key = self.next_key();
                    self.attach_node(StructuredNode {
                        key,
                        value_preview: preview,
                        kind: StructuredNodeKind::String,
                        children: Vec::new(),
                    });
                }
            }
            Event::StreamStart | Event::StreamEnd | Event::Nothing => {}
        }
    }
}

fn parse_yaml_streaming(
    input: &str,
) -> (Vec<StructuredNode>, Option<StructuredError>, usize, bool) {
    let mut receiver = BoundedYamlReceiver::new();
    let mut parser = yaml_rust::parser::Parser::new(input.chars());
    match parser.load(&mut receiver, true) {
        Ok(()) => {
            if receiver.roots.len() == 1 {
                receiver.roots[0].key = String::from("root");
            }
            (
                receiver.roots,
                None,
                receiver.budget.node_count,
                receiver.budget.truncated,
            )
        }
        Err(err) => {
            let marker = err.marker();
            (
                Vec::new(),
                Some(StructuredError {
                    line: marker.line(),
                    column: marker.col() + 1,
                    message: err.to_string(),
                }),
                0,
                false,
            )
        }
    }
}

fn write_yaml_node_pretty(
    node: &StructuredNode,
    indent: usize,
    out: &mut String,
    limit: usize,
) -> bool {
    if out.len() >= limit {
        return false;
    }
    match node.kind {
        StructuredNodeKind::Object => {
            for (idx, child) in node.children.iter().enumerate() {
                if idx > 0 || indent > 0 {
                    out.push('\n');
                }
                for _ in 0..indent {
                    out.push(' ');
                }
                out.push_str(&child.key);
                out.push(':');
                if matches!(
                    child.kind,
                    StructuredNodeKind::Object | StructuredNodeKind::Array
                ) && !child.children.is_empty()
                {
                    if !write_yaml_node_pretty(child, indent + 2, out, limit) {
                        return false;
                    }
                } else {
                    out.push(' ');
                    out.push_str(&child.value_preview);
                }
                if out.len() >= limit {
                    return false;
                }
            }
            true
        }
        StructuredNodeKind::Array => {
            for (idx, child) in node.children.iter().enumerate() {
                if idx > 0 || indent > 0 {
                    out.push('\n');
                }
                for _ in 0..indent {
                    out.push(' ');
                }
                out.push('-');
                if matches!(
                    child.kind,
                    StructuredNodeKind::Object | StructuredNodeKind::Array
                ) && !child.children.is_empty()
                {
                    if !write_yaml_node_pretty(child, indent + 2, out, limit) {
                        return false;
                    }
                } else {
                    out.push(' ');
                    out.push_str(&child.value_preview);
                }
                if out.len() >= limit {
                    return false;
                }
            }
            true
        }
        _ => {
            out.push_str(&node.value_preview);
            out.len() < limit
        }
    }
}

fn toml_to_node(
    key: String,
    val: &toml::Value,
    depth: usize,
    budget: &mut BuildBudget,
) -> Option<StructuredNode> {
    if !budget.try_consume() {
        return None;
    }
    if depth >= MAX_STRUCTURED_DEPTH && matches!(val, toml::Value::Table(_) | toml::Value::Array(_))
    {
        budget.truncated = true;
        return Some(StructuredNode {
            key,
            value_preview: String::from("… (max depth)"),
            kind: match val {
                toml::Value::Table(_) => StructuredNodeKind::Object,
                _ => StructuredNodeKind::Array,
            },
            children: Vec::new(),
        });
    }

    let node = match val {
        toml::Value::String(s) => StructuredNode {
            key,
            value_preview: format!("\"{}\"", preview_scalar(s)),
            kind: StructuredNodeKind::String,
            children: Vec::new(),
        },
        toml::Value::Integer(i) => StructuredNode {
            key,
            value_preview: i.to_string(),
            kind: StructuredNodeKind::Number,
            children: Vec::new(),
        },
        toml::Value::Float(f) => StructuredNode {
            key,
            value_preview: f.to_string(),
            kind: StructuredNodeKind::Number,
            children: Vec::new(),
        },
        toml::Value::Boolean(b) => StructuredNode {
            key,
            value_preview: b.to_string(),
            kind: StructuredNodeKind::Bool,
            children: Vec::new(),
        },
        toml::Value::Datetime(dt) => StructuredNode {
            key,
            value_preview: dt.to_string(),
            kind: StructuredNodeKind::String,
            children: Vec::new(),
        },
        toml::Value::Array(items) => {
            let mut children = Vec::with_capacity(items.len().min(256));
            for (idx, item) in items.iter().enumerate() {
                if let Some(child) = toml_to_node(format!("[{idx}]"), item, depth + 1, budget) {
                    children.push(child);
                } else {
                    break;
                }
            }
            StructuredNode {
                key,
                value_preview: format!("[{}]", items.len()),
                kind: StructuredNodeKind::Array,
                children,
            }
        }
        toml::Value::Table(map) => {
            let mut children = Vec::with_capacity(map.len().min(256));
            for (k, v) in map {
                if let Some(child) = toml_to_node(k.clone(), v, depth + 1, budget) {
                    children.push(child);
                } else {
                    break;
                }
            }
            StructuredNode {
                key,
                value_preview: format!("{{{}}}", map.len()),
                kind: StructuredNodeKind::Object,
                children,
            }
        }
    };
    Some(node)
}

fn xml_to_node(
    node: roxmltree::Node<'_, '_>,
    depth: usize,
    budget: &mut BuildBudget,
) -> Option<StructuredNode> {
    if !budget.try_consume() {
        return None;
    }
    if depth >= MAX_XML_DEPTH {
        budget.truncated = true;
        return Some(StructuredNode {
            key: node.tag_name().name().to_owned(),
            value_preview: String::from("… (max depth)"),
            kind: StructuredNodeKind::Element,
            children: Vec::new(),
        });
    }

    let mut children = Vec::new();
    for (idx, attr) in node.attributes().enumerate() {
        if idx >= MAX_XML_ATTRS_PER_ELEM {
            budget.truncated = true;
            break;
        }
        if !budget.try_consume() {
            return Some(StructuredNode {
                key: node.tag_name().name().to_owned(),
                value_preview: String::new(),
                kind: StructuredNodeKind::Element,
                children,
            });
        }
        children.push(StructuredNode {
            key: format!("@{}", attr.name()),
            value_preview: preview_scalar(attr.value()),
            kind: StructuredNodeKind::Attribute,
            children: Vec::new(),
        });
    }

    let mut direct_text = String::new();
    for child in node.children() {
        if child.is_element() {
            if let Some(child_node) = xml_to_node(child, depth + 1, budget) {
                children.push(child_node);
            } else {
                break;
            }
        } else if child.is_text() {
            if let Some(t) = child.text() {
                let trimmed = t.trim();
                if !trimmed.is_empty() {
                    if !direct_text.is_empty() {
                        direct_text.push(' ');
                    }
                    direct_text.push_str(trimmed);
                }
            }
        }
    }

    Some(StructuredNode {
        key: node.tag_name().name().to_owned(),
        value_preview: preview_scalar(&direct_text),
        kind: StructuredNodeKind::Element,
        children,
    })
}

fn push_xml_escaped(out: &mut String, text: &str, escape_quotes: bool) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if escape_quotes => out.push_str("&quot;"),
            '\'' if escape_quotes => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
}

fn format_xml_pretty(root: roxmltree::Node<'_, '_>) -> String {
    fn write_elem(
        node: roxmltree::Node<'_, '_>,
        indent: usize,
        out: &mut String,
        budget: usize,
    ) -> bool {
        if out.len() >= budget || indent / 2 >= MAX_XML_DEPTH {
            return false;
        }
        for _ in 0..indent {
            out.push(' ');
        }
        out.push('<');
        out.push_str(node.tag_name().name());
        for (idx, attr) in node.attributes().enumerate() {
            if idx >= MAX_XML_ATTRS_PER_ELEM {
                break;
            }
            out.push(' ');
            out.push_str(attr.name());
            out.push_str("=\"");
            push_xml_escaped(out, attr.value(), true);
            out.push('"');
        }
        let element_children: Vec<_> = node.children().filter(|c| c.is_element()).collect();
        let text_content: String = node
            .children()
            .filter(|c| c.is_text())
            .filter_map(|c| c.text())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");

        if element_children.is_empty() && text_content.is_empty() {
            out.push_str(" />\n");
            return true;
        }
        out.push('>');
        if element_children.is_empty() {
            push_xml_escaped(out, &text_content, false);
            out.push_str("</");
            out.push_str(node.tag_name().name());
            out.push_str(">\n");
            return true;
        }
        out.push('\n');
        if !text_content.is_empty() {
            for _ in 0..(indent + 2) {
                out.push(' ');
            }
            push_xml_escaped(out, &text_content, false);
            out.push('\n');
        }
        for child in element_children {
            if !write_elem(child, indent + 2, out, budget) {
                return false;
            }
        }
        for _ in 0..indent {
            out.push(' ');
        }
        out.push_str("</");
        out.push_str(node.tag_name().name());
        out.push_str(">\n");
        true
    }

    let mut out = String::new();
    let _ = write_elem(root, 0, &mut out, STRUCTURED_MAX_BYTES);
    out
}

#[allow(dead_code)]
pub(crate) fn parse_structured(format: StructuredFormat, text: &str) -> StructuredDocument {
    let trimmed_bom = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut budget = BuildBudget::new();

    match format {
        StructuredFormat::Json => match serde_json::from_str::<serde_json::Value>(trimmed_bom) {
            Ok(val) => {
                let roots = json_to_node(String::from("root"), &val, 0, &mut budget)
                    .into_iter()
                    .collect();
                let pretty = (!budget.truncated)
                    .then(|| serde_json::to_string_pretty(&val).ok())
                    .flatten();
                StructuredDocument {
                    format,
                    roots,
                    pretty,
                    error: None,
                    truncated: budget.truncated,
                    node_count: budget.node_count,
                }
            }
            Err(err) => StructuredDocument {
                format,
                roots: Vec::new(),
                pretty: None,
                error: Some(StructuredError {
                    line: err.line(),
                    column: err.column(),
                    message: err.to_string(),
                }),
                truncated: false,
                node_count: 0,
            },
        },
        StructuredFormat::Jsonl => {
            let mut roots = Vec::new();
            let mut pretty_lines = Vec::new();
            let mut first_error = None;
            for (line_idx, raw_line) in trimmed_bom.lines().enumerate() {
                let line = raw_line.trim();
                if line.is_empty() {
                    continue;
                }
                match serde_json::from_str::<serde_json::Value>(line) {
                    Ok(val) => {
                        if let Some(node) =
                            json_to_node(format!("[{}]", line_idx + 1), &val, 0, &mut budget)
                        {
                            roots.push(node);
                            if !budget.truncated && pretty_lines.len() < 5_000 {
                                if let Ok(p) = serde_json::to_string_pretty(&val) {
                                    pretty_lines.push(p);
                                }
                            }
                        } else {
                            break;
                        }
                    }
                    Err(err) => {
                        if first_error.is_none() {
                            first_error = Some(StructuredError {
                                line: line_idx + err.line(),
                                column: err.column(),
                                message: err.to_string(),
                            });
                        }
                    }
                }
            }
            let pretty = (!pretty_lines.is_empty() && first_error.is_none() && !budget.truncated)
                .then(|| pretty_lines.join("\n"));
            StructuredDocument {
                format,
                roots,
                pretty,
                error: first_error,
                truncated: budget.truncated,
                node_count: budget.node_count,
            }
        }
        StructuredFormat::Yaml => {
            let (roots, error, node_count, truncated) = parse_yaml_streaming(trimmed_bom);
            let pretty =
                if error.is_none() && !truncated && node_count <= 20_000 && roots.len() <= 8 {
                    let mut out = String::new();
                    let mut ok = true;
                    for (idx, root) in roots.iter().enumerate() {
                        if idx > 0 {
                            out.push_str("\n---\n");
                        }
                        if !write_yaml_node_pretty(root, 0, &mut out, STRUCTURED_MAX_BYTES) {
                            ok = false;
                            break;
                        }
                    }
                    ok.then_some(out)
                } else {
                    None
                };
            StructuredDocument {
                format,
                roots,
                pretty,
                error,
                truncated,
                node_count,
            }
        }
        StructuredFormat::Toml => match toml::from_str::<toml::Value>(trimmed_bom) {
            Ok(val) => {
                let roots = toml_to_node(String::from("root"), &val, 0, &mut budget)
                    .into_iter()
                    .collect();
                let pretty = (!budget.truncated)
                    .then(|| toml::to_string_pretty(&val).ok())
                    .flatten();
                StructuredDocument {
                    format,
                    roots,
                    pretty,
                    error: None,
                    truncated: budget.truncated,
                    node_count: budget.node_count,
                }
            }
            Err(err) => {
                let (line, column) = err.span().map_or((1, 1), |span| {
                    byte_offset_to_line_col(trimmed_bom, span.start)
                });
                StructuredDocument {
                    format,
                    roots: Vec::new(),
                    pretty: None,
                    error: Some(StructuredError {
                        line,
                        column,
                        message: err.message().to_owned(),
                    }),
                    truncated: false,
                    node_count: 0,
                }
            }
        },
        StructuredFormat::Xml => {
            let options = roxmltree::ParsingOptions {
                allow_dtd: false,
                ..Default::default()
            };
            match roxmltree::Document::parse_with_options(trimmed_bom, options) {
                Ok(doc) => {
                    let root = doc.root_element();
                    let roots = xml_to_node(root, 0, &mut budget).into_iter().collect();
                    let pretty = (!budget.truncated).then(|| format_xml_pretty(root));
                    StructuredDocument {
                        format,
                        roots,
                        pretty,
                        error: None,
                        truncated: budget.truncated,
                        node_count: budget.node_count,
                    }
                }
                Err(err) => StructuredDocument {
                    format,
                    roots: Vec::new(),
                    pretty: None,
                    error: Some(StructuredError {
                        line: err.pos().row as usize,
                        column: err.pos().col as usize,
                        message: err.to_string(),
                    }),
                    truncated: false,
                    node_count: 0,
                },
            }
        }
    }
}

/// Streaming/bounded RFC 4180 CSV/TSV parser.
/// Strips UTF-8 BOM, handles quoted fields, `""` escapes, embedded newlines,
/// normalizes jagged rows, and enforces `CSV_PREVIEW_MAX_ROWS`,
/// `CSV_PREVIEW_MAX_COLS`, and `64 KiB/cell` caps.
#[allow(dead_code)]
pub(crate) fn parse_tabular(text: &str, delimiter: char) -> TabularDocument {
    let input = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    if input.is_empty() {
        return TabularDocument {
            delimiter,
            headers: Vec::new(),
            rows: Vec::new(),
            total_rows_seen: 0,
            truncated: false,
        };
    }

    let mut headers: Option<Vec<String>> = None;
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut total_rows_seen = 0usize;
    let mut truncated = false;

    let mut current_row: Vec<String> = Vec::new();
    let mut current_cell = String::new();
    let mut cell_capped = false;
    let mut in_quotes = false;
    let mut at_cell_start = true;
    let mut chars = input.chars().peekable();

    let push_cell = |current_row: &mut Vec<String>,
                     current_cell: &mut String,
                     cell_capped: &mut bool,
                     at_cell_start: &mut bool,
                     truncated: &mut bool| {
        if current_row.len() < CSV_PREVIEW_MAX_COLS {
            current_row.push(std::mem::take(current_cell));
        } else {
            current_cell.clear();
            *truncated = true;
        }
        *cell_capped = false;
        *at_cell_start = true;
    };

    let finish_row = |current_row: Vec<String>,
                      headers: &mut Option<Vec<String>>,
                      rows: &mut Vec<Vec<String>>,
                      total_rows_seen: &mut usize,
                      truncated: &mut bool| {
        if headers.is_none() {
            *headers = Some(current_row);
        } else {
            *total_rows_seen += 1;
            if rows.len() < CSV_PREVIEW_MAX_ROWS {
                rows.push(current_row);
            } else {
                *truncated = true;
            }
        }
    };

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    if current_cell.len() < MAX_CELL_BYTES {
                        current_cell.push('"');
                    } else {
                        cell_capped = true;
                        truncated = true;
                    }
                } else {
                    in_quotes = false;
                }
            } else if current_cell.len() + ch.len_utf8() <= MAX_CELL_BYTES {
                current_cell.push(ch);
            } else if !cell_capped {
                cell_capped = true;
                truncated = true;
            }
            continue;
        }

        if at_cell_start && ch == '"' {
            in_quotes = true;
            at_cell_start = false;
            continue;
        }

        if ch == delimiter {
            push_cell(
                &mut current_row,
                &mut current_cell,
                &mut cell_capped,
                &mut at_cell_start,
                &mut truncated,
            );
            continue;
        }

        if ch == '\r' || ch == '\n' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            push_cell(
                &mut current_row,
                &mut current_cell,
                &mut cell_capped,
                &mut at_cell_start,
                &mut truncated,
            );
            let completed = std::mem::take(&mut current_row);
            finish_row(
                completed,
                &mut headers,
                &mut rows,
                &mut total_rows_seen,
                &mut truncated,
            );
            continue;
        }

        at_cell_start = false;
        if current_cell.len() + ch.len_utf8() <= MAX_CELL_BYTES {
            current_cell.push(ch);
        } else if !cell_capped {
            cell_capped = true;
            truncated = true;
        }
    }

    if !current_row.is_empty() || !current_cell.is_empty() || !at_cell_start || in_quotes {
        push_cell(
            &mut current_row,
            &mut current_cell,
            &mut cell_capped,
            &mut at_cell_start,
            &mut truncated,
        );
        finish_row(
            current_row,
            &mut headers,
            &mut rows,
            &mut total_rows_seen,
            &mut truncated,
        );
    }

    let mut headers = headers.unwrap_or_default();
    let max_cols = headers
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
        .min(CSV_PREVIEW_MAX_COLS);

    if headers.len() < max_cols {
        headers.resize(max_cols, String::new());
    }
    for row in &mut rows {
        if row.len() < max_cols {
            row.resize(max_cols, String::new());
        }
    }

    TabularDocument {
        delimiter,
        headers,
        rows,
        total_rows_seen,
        truncated,
    }
}

/// Parse standalone `.diff` / `.patch` files (including `git format-patch`
/// output with commit preamble or plain unified diffs) into `Vec<DiffFile>`.
#[allow(dead_code)]
pub(crate) fn parse_standalone_diff(text: &str) -> Vec<DiffFile> {
    let mut offset = 0usize;
    let mut first_diff_start = None;
    for line in text.split_inclusive('\n') {
        let stripped = line.strip_suffix('\n').unwrap_or(line);
        let stripped = stripped.strip_suffix('\r').unwrap_or(stripped);
        if stripped.starts_with("diff --git ")
            || stripped.starts_with("--- ")
            || stripped.starts_with("@@ ")
        {
            first_diff_start = Some(offset);
            break;
        }
        offset += line.len();
    }
    let slice = match first_diff_start {
        Some(start) => &text[start..],
        None => text,
    };
    parse_unified_diff(slice)
}
