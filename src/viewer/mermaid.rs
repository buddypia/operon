//! Pure-Rust bounded Mermaid diagram parser & Palette-aware egui painter.

use crate::*;
use std::collections::BTreeMap;

pub(crate) const MERMAID_MAX_NODES: usize = 500;
pub(crate) const MERMAID_MAX_EDGES: usize = 1_000;
const MERMAID_MAX_SEQUENCE_MESSAGES: usize = 1_000;
const MERMAID_MAX_PIE_SLICES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum MermaidDirection {
    TopDown,
    BottomTop,
    LeftRight,
    RightLeft,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum MermaidNodeShape {
    Rect,
    RoundRect,
    Stadium,
    Diamond,
    Circle,
    Database,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum MermaidEdgeStyle {
    Solid,
    Dotted,
    Thick,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct MermaidNode {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) shape: MermaidNodeShape,
    pub(crate) subgraph: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct MermaidEdge {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) label: Option<String>,
    pub(crate) style: MermaidEdgeStyle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct MermaidSubgraph {
    pub(crate) id: String,
    pub(crate) title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct MermaidSequenceMessage {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) text: String,
    pub(crate) dashed: bool,
    pub(crate) async_arrow: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct MermaidSequenceNote {
    pub(crate) over: Vec<String>,
    pub(crate) text: String,
    pub(crate) after_message: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct MermaidClassDef {
    pub(crate) name: String,
    pub(crate) members: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct MermaidPieSlice {
    pub(crate) label: String,
    pub(crate) value: f64,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) enum MermaidDiagramKind {
    Flowchart {
        direction: MermaidDirection,
        nodes: Vec<MermaidNode>,
        edges: Vec<MermaidEdge>,
        subgraphs: Vec<MermaidSubgraph>,
    },
    Sequence {
        participants: Vec<String>,
        messages: Vec<MermaidSequenceMessage>,
        notes: Vec<MermaidSequenceNote>,
    },
    State {
        nodes: Vec<MermaidNode>,
        edges: Vec<MermaidEdge>,
    },
    Class {
        classes: Vec<MermaidClassDef>,
        relations: Vec<MermaidEdge>,
    },
    Pie {
        title: String,
        slices: Vec<MermaidPieSlice>,
    },
    Unsupported {
        header: String,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct MermaidDocument {
    pub(crate) kind: MermaidDiagramKind,
    pub(crate) truncated: bool,
    pub(crate) raw: String,
}

fn preprocess_mermaid_lines(source: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = source
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("%%"))
        .collect();

    if lines.first().copied() == Some("---") {
        if let Some(end_idx) = lines.iter().skip(1).position(|l| *l == "---") {
            lines.drain(..=end_idx + 1);
        }
    }
    lines
}

fn clean_mermaid_label(raw: &str) -> String {
    let trimmed = raw.trim();
    let unquoted = if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
        || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    };
    unquoted
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<br>", "\n")
}

fn parse_direction_token(tok: &str) -> MermaidDirection {
    match tok.to_ascii_uppercase().as_str() {
        "LR" => MermaidDirection::LeftRight,
        "RL" => MermaidDirection::RightLeft,
        "BT" => MermaidDirection::BottomTop,
        _ => MermaidDirection::TopDown,
    }
}

fn upsert_node(
    nodes: &mut Vec<MermaidNode>,
    index_map: &mut HashMap<String, usize>,
    id: String,
    label: Option<String>,
    shape: Option<MermaidNodeShape>,
    subgraph: Option<&str>,
    truncated: &mut bool,
) {
    if id.is_empty() {
        return;
    }
    if let Some(&idx) = index_map.get(&id) {
        if let Some(lbl) = label {
            if !lbl.is_empty() {
                nodes[idx].label = lbl;
            }
        }
        if let Some(sh) = shape {
            nodes[idx].shape = sh;
        }
        if nodes[idx].subgraph.is_none() {
            if let Some(sg) = subgraph {
                nodes[idx].subgraph = Some(sg.to_owned());
            }
        }
        return;
    }
    if nodes.len() >= MERMAID_MAX_NODES {
        *truncated = true;
        return;
    }
    let idx = nodes.len();
    let final_label = label
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| id.clone());
    nodes.push(MermaidNode {
        id: id.clone(),
        label: final_label,
        shape: shape.unwrap_or(MermaidNodeShape::Rect),
        subgraph: subgraph.map(str::to_owned),
    });
    index_map.insert(id, idx);
}

fn parse_node_expr(raw: &str) -> (String, Option<String>, Option<MermaidNodeShape>) {
    let s = raw.trim();
    // Strip trailing `:::className` if present.
    let s = s.split(":::").next().unwrap_or(s).trim();

    let patterns: &[(&str, &str, MermaidNodeShape)] = &[
        ("([", "])", MermaidNodeShape::Stadium),
        ("((", "))", MermaidNodeShape::Circle),
        ("[(", ")]", MermaidNodeShape::Database),
        ("[[", "]]", MermaidNodeShape::Rect),
        ("{{", "}}", MermaidNodeShape::Diamond),
        ("[", "]", MermaidNodeShape::Rect),
        ("(", ")", MermaidNodeShape::RoundRect),
        ("{", "}", MermaidNodeShape::Diamond),
    ];

    let mut best: Option<(usize, &str, &str, MermaidNodeShape)> = None;
    for &(open, close, shape) in patterns {
        if let Some(pos) = s.find(open) {
            if pos > 0 {
                let replace = match best {
                    None => true,
                    Some((best_pos, best_open, _, _)) => {
                        pos < best_pos || (pos == best_pos && open.len() > best_open.len())
                    }
                };
                if replace {
                    best = Some((pos, open, close, shape));
                }
            }
        }
    }

    if let Some((pos, open, close, shape)) = best {
        let id = s[..pos].trim().to_owned();
        let after = &s[pos + open.len()..];
        if let Some(end) = after.rfind(close) {
            let label = clean_mermaid_label(&after[..end]);
            return (id, Some(label), Some(shape));
        }
    }

    let id = s
        .split(|c: char| c.is_whitespace() || c == ';')
        .next()
        .unwrap_or("")
        .to_owned();
    (id, None, None)
}

#[derive(Debug)]
struct FlowEdgeToken {
    pos: usize,
    len: usize,
    style: MermaidEdgeStyle,
    label: Option<String>,
}

fn find_next_flow_edge(s: &str, start: usize) -> Option<FlowEdgeToken> {
    let bytes = s.as_bytes();
    let mut i = start;
    let mut bracket_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut in_quotes = false;

    while i < bytes.len() {
        let step = s[i..].chars().next().map_or(1, char::len_utf8);
        let ch = bytes[i];
        if ch == b'"' {
            in_quotes = !in_quotes;
            i += step;
            continue;
        }
        if in_quotes {
            i += step;
            continue;
        }
        match ch {
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            _ => {}
        }
        if bracket_depth == 0 && paren_depth == 0 && brace_depth == 0 {
            let rest = &s[i..];
            // Pipe-labelled operators or bare operators.
            for (op, style) in [
                ("<-->", MermaidEdgeStyle::Solid),
                ("<==>", MermaidEdgeStyle::Thick),
                ("<-.->", MermaidEdgeStyle::Dotted),
                ("-.->", MermaidEdgeStyle::Dotted),
                ("-.-", MermaidEdgeStyle::Dotted),
                ("==>", MermaidEdgeStyle::Thick),
                ("===", MermaidEdgeStyle::Thick),
                ("-->", MermaidEdgeStyle::Solid),
                ("---", MermaidEdgeStyle::Solid),
                ("->", MermaidEdgeStyle::Solid),
                ("o--o", MermaidEdgeStyle::Solid),
                ("x--x", MermaidEdgeStyle::Solid),
            ] {
                if let Some(after) = rest.strip_prefix(op) {
                    let mut len = op.len();
                    let mut label = None;
                    let after_ws = after.trim_start();
                    let ws_len = after.len() - after_ws.len();
                    if let Some(after_pipe) = after_ws.strip_prefix('|') {
                        if let Some(close_pipe) = after_pipe.find('|') {
                            label = Some(clean_mermaid_label(&after_pipe[..close_pipe]));
                            len += ws_len + 1 + close_pipe + 1;
                        }
                    }
                    return Some(FlowEdgeToken {
                        pos: i,
                        len,
                        style,
                        label,
                    });
                }
            }
            // Inline label syntax: `-- text -->`, `-. text .->`, `== text ==>`
            if rest.starts_with("-- ") {
                if let Some(end_arrow) = rest.find("-->") {
                    let mid = &rest[3..end_arrow];
                    if !mid.contains('\n') {
                        return Some(FlowEdgeToken {
                            pos: i,
                            len: end_arrow + 3,
                            style: MermaidEdgeStyle::Solid,
                            label: Some(clean_mermaid_label(mid)),
                        });
                    }
                }
            }
            if rest.starts_with("-. ") {
                if let Some(end_arrow) = rest.find(".->") {
                    let mid = &rest[3..end_arrow];
                    if !mid.contains('\n') {
                        return Some(FlowEdgeToken {
                            pos: i,
                            len: end_arrow + 3,
                            style: MermaidEdgeStyle::Dotted,
                            label: Some(clean_mermaid_label(mid)),
                        });
                    }
                }
            }
            if rest.starts_with("== ") {
                if let Some(end_arrow) = rest.find("==>") {
                    let mid = &rest[3..end_arrow];
                    if !mid.contains('\n') {
                        return Some(FlowEdgeToken {
                            pos: i,
                            len: end_arrow + 3,
                            style: MermaidEdgeStyle::Thick,
                            label: Some(clean_mermaid_label(mid)),
                        });
                    }
                }
            }
        }
        i += step;
    }
    None
}

fn parse_flowchart(lines: &[&str], header: &str, raw: &str) -> MermaidDocument {
    let dir_tok = header.split_whitespace().nth(1).unwrap_or("TD");
    let mut direction = parse_direction_token(dir_tok);
    let mut nodes = Vec::new();
    let mut node_index = HashMap::new();
    let mut edges = Vec::new();
    let mut subgraphs = Vec::new();
    let mut subgraph_stack: Vec<String> = Vec::new();
    let mut truncated = false;

    for &line in lines.iter().skip(1) {
        let stmt = line.trim_end_matches(';').trim();
        if stmt.is_empty() {
            continue;
        }
        let lower = stmt.to_ascii_lowercase();
        if lower.starts_with("classdef ")
            || lower.starts_with("style ")
            || lower.starts_with("linkstyle ")
            || lower.starts_with("click ")
            || lower.starts_with("class ")
        {
            continue;
        }
        if let Some(rest_dir) = lower.strip_prefix("direction ") {
            if subgraph_stack.is_empty() {
                direction = parse_direction_token(rest_dir.trim());
            }
            continue;
        }
        if lower == "end" {
            subgraph_stack.pop();
            continue;
        }
        if let Some(after) = stmt
            .strip_prefix("subgraph ")
            .or_else(|| stmt.strip_prefix("subgraph\t"))
        {
            let sg_raw = after.trim();
            let (sg_id, sg_title) = if let Some(b_start) = sg_raw.find('[') {
                if let Some(b_end) = sg_raw.rfind(']') {
                    (
                        sg_raw[..b_start].trim().to_owned(),
                        clean_mermaid_label(&sg_raw[b_start + 1..b_end]),
                    )
                } else {
                    (sg_raw.to_owned(), sg_raw.to_owned())
                }
            } else {
                let id = sg_raw.split_whitespace().next().unwrap_or("sg").to_owned();
                (id, clean_mermaid_label(sg_raw))
            };
            if subgraphs.len() < MERMAID_MAX_NODES {
                subgraphs.push(MermaidSubgraph {
                    id: sg_id.clone(),
                    title: sg_title,
                });
            }
            subgraph_stack.push(sg_id);
            continue;
        }

        let current_sg = subgraph_stack.last().map(String::as_str);
        // Split chained edge expressions (`A --> B --> C`).
        let mut segments = Vec::new();
        let mut operators = Vec::new();
        let mut cursor = 0usize;
        while let Some(tok) = find_next_flow_edge(stmt, cursor) {
            segments.push(stmt[cursor..tok.pos].trim());
            cursor = tok.pos + tok.len;
            operators.push(tok);
        }
        segments.push(stmt[cursor..].trim());

        if operators.is_empty() {
            for part in stmt.split('&') {
                let (id, label, shape) = parse_node_expr(part);
                upsert_node(
                    &mut nodes,
                    &mut node_index,
                    id,
                    label,
                    shape,
                    current_sg,
                    &mut truncated,
                );
            }
            continue;
        }

        let mut parsed_groups: Vec<Vec<String>> = Vec::with_capacity(segments.len());
        for seg in segments {
            let mut group_ids = Vec::new();
            for part in seg.split('&') {
                let (id, label, shape) = parse_node_expr(part);
                if !id.is_empty() {
                    upsert_node(
                        &mut nodes,
                        &mut node_index,
                        id.clone(),
                        label,
                        shape,
                        current_sg,
                        &mut truncated,
                    );
                    group_ids.push(id);
                }
            }
            parsed_groups.push(group_ids);
        }

        for (idx, op) in operators.into_iter().enumerate() {
            let Some(from_group) = parsed_groups.get(idx) else {
                continue;
            };
            let Some(to_group) = parsed_groups.get(idx + 1) else {
                continue;
            };
            for from in from_group {
                for to in to_group {
                    if edges.len() >= MERMAID_MAX_EDGES {
                        truncated = true;
                        break;
                    }
                    edges.push(MermaidEdge {
                        from: from.clone(),
                        to: to.clone(),
                        label: op.label.clone(),
                        style: op.style,
                    });
                }
            }
        }
    }

    if nodes.is_empty() && edges.is_empty() {
        return MermaidDocument {
            kind: MermaidDiagramKind::Unsupported {
                header: header.to_owned(),
                reason: "No nodes or edges found in flowchart.".to_owned(),
            },
            truncated,
            raw: raw.to_owned(),
        };
    }

    MermaidDocument {
        kind: MermaidDiagramKind::Flowchart {
            direction,
            nodes,
            edges,
            subgraphs,
        },
        truncated,
        raw: raw.to_owned(),
    }
}

fn push_participant(
    participants: &mut Vec<String>,
    aliases: &mut HashMap<String, String>,
    raw_name: &str,
    truncated: &mut bool,
) -> String {
    let trimmed = raw_name.trim().trim_start_matches(['+', '-']);
    let key = trimmed.to_owned();
    if let Some(existing) = aliases.get(&key) {
        return existing.clone();
    }
    if participants.len() >= MERMAID_MAX_NODES {
        *truncated = true;
        return key;
    }
    participants.push(key.clone());
    aliases.insert(key.clone(), key.clone());
    key
}

fn parse_sequence(lines: &[&str], raw: &str) -> MermaidDocument {
    let mut participants = Vec::new();
    let mut aliases: HashMap<String, String> = HashMap::new();
    let mut display_names: HashMap<String, String> = HashMap::new();
    let mut messages = Vec::new();
    let mut notes = Vec::new();
    let mut truncated = false;

    for &line in lines.iter().skip(1) {
        let lower = line.to_ascii_lowercase();
        if lower == "autonumber"
            || lower == "end"
            || lower.starts_with("loop ")
            || lower.starts_with("alt ")
            || lower.starts_with("else")
            || lower.starts_with("opt ")
            || lower.starts_with("par ")
            || lower.starts_with("and ")
            || lower.starts_with("critical ")
            || lower.starts_with("break ")
            || lower.starts_with("rect ")
            || lower.starts_with("activate ")
            || lower.starts_with("deactivate ")
        {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("participant ")
            .or_else(|| line.strip_prefix("actor "))
        {
            let (id, display) = if let Some((left, right)) = rest.split_once(" as ") {
                (left.trim(), clean_mermaid_label(right))
            } else {
                (rest.trim(), rest.trim().to_owned())
            };
            if !id.is_empty() && participants.len() < MERMAID_MAX_NODES {
                if !participants.iter().any(|p| p == id) {
                    participants.push(id.to_owned());
                }
                aliases.insert(id.to_owned(), id.to_owned());
                display_names.insert(id.to_owned(), display);
            }
            continue;
        }
        if lower.starts_with("note ") {
            if let Some((head, body)) = line.split_once(':') {
                let after_note = head[5..].trim();
                let after_lower = after_note.to_ascii_lowercase();
                let target_part = if let Some(rest) = after_lower
                    .strip_prefix("over ")
                    .or_else(|| after_lower.strip_prefix("left of "))
                    .or_else(|| after_lower.strip_prefix("right of "))
                {
                    let offset = after_note.len() - rest.len();
                    after_note[offset..].trim()
                } else {
                    after_note
                };
                let mut over = Vec::new();
                for p in target_part.split(',') {
                    let pid = push_participant(&mut participants, &mut aliases, p, &mut truncated);
                    if !pid.is_empty() {
                        over.push(pid);
                    }
                }
                if !over.is_empty() {
                    notes.push(MermaidSequenceNote {
                        over,
                        text: clean_mermaid_label(body),
                        after_message: messages.len(),
                    });
                }
            }
            continue;
        }

        // Sequence arrows.
        let arrows = [
            ("-->>", true, false),
            ("->>", false, false),
            ("--x", true, true),
            ("-x", false, true),
            ("--)", true, true),
            ("-)", false, true),
            ("-->", true, true),
            ("->", false, true),
        ];
        for (arrow, dashed, async_arrow) in arrows {
            if let Some((from_raw, right)) = line.split_once(arrow) {
                let (to_raw, msg_text) = right.split_once(':').unwrap_or((right, ""));
                let from =
                    push_participant(&mut participants, &mut aliases, from_raw, &mut truncated);
                let to = push_participant(&mut participants, &mut aliases, to_raw, &mut truncated);
                if messages.len() >= MERMAID_MAX_SEQUENCE_MESSAGES {
                    truncated = true;
                    break;
                }
                messages.push(MermaidSequenceMessage {
                    from,
                    to,
                    text: clean_mermaid_label(msg_text),
                    dashed,
                    async_arrow,
                });
                break;
            }
        }
    }

    // Apply `as Alias` display names into participants / messages / notes when distinct.
    if !display_names.is_empty() {
        for p in &mut participants {
            if let Some(disp) = display_names.get(p) {
                *p = disp.clone();
            }
        }
        for m in &mut messages {
            if let Some(disp) = display_names.get(&m.from) {
                m.from = disp.clone();
            }
            if let Some(disp) = display_names.get(&m.to) {
                m.to = disp.clone();
            }
        }
        for n in &mut notes {
            for target in &mut n.over {
                if let Some(disp) = display_names.get(target) {
                    *target = disp.clone();
                }
            }
        }
    }

    if participants.is_empty() && messages.is_empty() {
        return MermaidDocument {
            kind: MermaidDiagramKind::Unsupported {
                header: "sequenceDiagram".to_owned(),
                reason: "No participants or messages found.".to_owned(),
            },
            truncated,
            raw: raw.to_owned(),
        };
    }

    MermaidDocument {
        kind: MermaidDiagramKind::Sequence {
            participants,
            messages,
            notes,
        },
        truncated,
        raw: raw.to_owned(),
    }
}

fn parse_state_diagram(lines: &[&str], header: &str, raw: &str) -> MermaidDocument {
    let mut nodes = Vec::new();
    let mut node_index = HashMap::new();
    let mut edges = Vec::new();
    let mut truncated = false;
    let mut start_seen = false;

    for &line in lines.iter().skip(1) {
        let lower = line.to_ascii_lowercase();
        if line == "}"
            || line == "{"
            || lower.starts_with("direction ")
            || lower.starts_with("note ")
        {
            continue;
        }
        if let Some(rest) = line.strip_prefix("state ") {
            let trimmed = rest.trim_end_matches('{').trim();
            if let Some((left, right)) = trimmed.split_once(" as ") {
                let id = right.trim().to_owned();
                let label = clean_mermaid_label(left);
                upsert_node(
                    &mut nodes,
                    &mut node_index,
                    id,
                    Some(label),
                    Some(MermaidNodeShape::RoundRect),
                    None,
                    &mut truncated,
                );
            } else if !trimmed.is_empty() {
                upsert_node(
                    &mut nodes,
                    &mut node_index,
                    trimmed.to_owned(),
                    None,
                    Some(MermaidNodeShape::RoundRect),
                    None,
                    &mut truncated,
                );
            }
            continue;
        }
        if let Some((from_raw, right)) = line.split_once("-->") {
            let (to_raw, label_raw) = right
                .split_once(':')
                .map(|(t, l)| (t, Some(clean_mermaid_label(l))))
                .unwrap_or((right, None));
            let mut map_state = |s: &str, is_from: bool| -> String {
                let s = s.trim();
                if s == "[*]" {
                    let id = if is_from && !start_seen {
                        start_seen = true;
                        "[*] Start".to_owned()
                    } else if !is_from {
                        "[*] End".to_owned()
                    } else {
                        "[*] Start".to_owned()
                    };
                    upsert_node(
                        &mut nodes,
                        &mut node_index,
                        id.clone(),
                        Some("●".to_owned()),
                        Some(MermaidNodeShape::Circle),
                        None,
                        &mut truncated,
                    );
                    id
                } else {
                    upsert_node(
                        &mut nodes,
                        &mut node_index,
                        s.to_owned(),
                        None,
                        Some(MermaidNodeShape::RoundRect),
                        None,
                        &mut truncated,
                    );
                    s.to_owned()
                }
            };
            let from = map_state(from_raw, true);
            let to = map_state(to_raw, false);
            if edges.len() < MERMAID_MAX_EDGES {
                edges.push(MermaidEdge {
                    from,
                    to,
                    label: label_raw.filter(|l| !l.is_empty()),
                    style: MermaidEdgeStyle::Solid,
                });
            } else {
                truncated = true;
            }
            continue;
        }
        if let Some((id_raw, desc)) = line.split_once(':') {
            let id = id_raw.trim().to_owned();
            if !id.is_empty() {
                let label = format!("{id}\n{}", clean_mermaid_label(desc));
                upsert_node(
                    &mut nodes,
                    &mut node_index,
                    id,
                    Some(label),
                    Some(MermaidNodeShape::RoundRect),
                    None,
                    &mut truncated,
                );
            }
        }
    }

    if nodes.is_empty() && edges.is_empty() {
        return MermaidDocument {
            kind: MermaidDiagramKind::Unsupported {
                header: header.to_owned(),
                reason: "No states or transitions found.".to_owned(),
            },
            truncated,
            raw: raw.to_owned(),
        };
    }

    MermaidDocument {
        kind: MermaidDiagramKind::State { nodes, edges },
        truncated,
        raw: raw.to_owned(),
    }
}

fn parse_class_diagram(lines: &[&str], raw: &str) -> MermaidDocument {
    let mut classes: Vec<MermaidClassDef> = Vec::new();
    let mut class_idx: HashMap<String, usize> = HashMap::new();
    let mut relations: Vec<MermaidEdge> = Vec::new();
    let mut active_class: Option<usize> = None;
    let mut truncated = false;

    let ensure_class = |name: &str,
                        classes: &mut Vec<MermaidClassDef>,
                        class_idx: &mut HashMap<String, usize>,
                        truncated: &mut bool|
     -> Option<usize> {
        let clean = name.trim().trim_matches('"').trim_matches('`');
        if clean.is_empty() {
            return None;
        }
        if let Some(&idx) = class_idx.get(clean) {
            return Some(idx);
        }
        if classes.len() >= MERMAID_MAX_NODES {
            *truncated = true;
            return None;
        }
        let idx = classes.len();
        classes.push(MermaidClassDef {
            name: clean.to_owned(),
            members: Vec::new(),
        });
        class_idx.insert(clean.to_owned(), idx);
        Some(idx)
    };

    for &line in lines.iter().skip(1) {
        if let Some(idx) = active_class {
            if line == "}" {
                active_class = None;
                continue;
            }
            if !line.starts_with("<<") {
                classes[idx].members.push(line.to_owned());
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("class ") {
            let opens_block = rest.trim_end().ends_with('{');
            let name = rest
                .trim_end_matches('{')
                .split([' ', '~', '['])
                .next()
                .unwrap_or("")
                .trim();
            if let Some(idx) = ensure_class(name, &mut classes, &mut class_idx, &mut truncated) {
                if opens_block {
                    active_class = Some(idx);
                }
            }
            continue;
        }

        let rel_ops = [
            ("<|--", MermaidEdgeStyle::Solid, true),
            ("--|>", MermaidEdgeStyle::Solid, false),
            ("*--", MermaidEdgeStyle::Thick, false),
            ("--*", MermaidEdgeStyle::Thick, true),
            ("o--", MermaidEdgeStyle::Solid, false),
            ("--o", MermaidEdgeStyle::Solid, true),
            ("<..", MermaidEdgeStyle::Dotted, true),
            ("..>", MermaidEdgeStyle::Dotted, false),
            ("..|>", MermaidEdgeStyle::Dotted, false),
            ("<|..", MermaidEdgeStyle::Dotted, true),
            ("-->", MermaidEdgeStyle::Solid, false),
            ("<--", MermaidEdgeStyle::Solid, true),
            ("--", MermaidEdgeStyle::Solid, false),
            ("..", MermaidEdgeStyle::Dotted, false),
        ];

        let mut matched_rel = false;
        for (op, style, reverse) in rel_ops {
            if let Some((left, right)) = line.split_once(op) {
                let (rhs, label) = right
                    .split_once(':')
                    .map(|(r, l)| (r, Some(clean_mermaid_label(l))))
                    .unwrap_or((right, None));
                let lhs_name = left.split_whitespace().next().unwrap_or("");
                let rhs_name = rhs.split_whitespace().next().unwrap_or("");
                if !lhs_name.is_empty() && !rhs_name.is_empty() {
                    ensure_class(lhs_name, &mut classes, &mut class_idx, &mut truncated);
                    ensure_class(rhs_name, &mut classes, &mut class_idx, &mut truncated);
                    if relations.len() < MERMAID_MAX_EDGES {
                        let (from, to) = if reverse {
                            (rhs_name.to_owned(), lhs_name.to_owned())
                        } else {
                            (lhs_name.to_owned(), rhs_name.to_owned())
                        };
                        relations.push(MermaidEdge {
                            from,
                            to,
                            label: label.filter(|l| !l.is_empty()),
                            style,
                        });
                    } else {
                        truncated = true;
                    }
                    matched_rel = true;
                    break;
                }
            }
        }
        if matched_rel {
            continue;
        }
        if let Some((name, member)) = line.split_once(':') {
            if let Some(idx) = ensure_class(name, &mut classes, &mut class_idx, &mut truncated) {
                let m = member.trim();
                if !m.is_empty() {
                    classes[idx].members.push(m.to_owned());
                }
            }
        }
    }

    if classes.is_empty() {
        return MermaidDocument {
            kind: MermaidDiagramKind::Unsupported {
                header: "classDiagram".to_owned(),
                reason: "No classes found.".to_owned(),
            },
            truncated,
            raw: raw.to_owned(),
        };
    }

    MermaidDocument {
        kind: MermaidDiagramKind::Class { classes, relations },
        truncated,
        raw: raw.to_owned(),
    }
}

fn parse_pie(lines: &[&str], header: &str, raw: &str) -> MermaidDocument {
    let mut title = header
        .strip_prefix("pie")
        .unwrap_or("")
        .replace("showData", "")
        .trim()
        .to_owned();
    let mut slices = Vec::new();
    let mut truncated = false;

    for &line in lines.iter().skip(1) {
        if let Some(t) = line.strip_prefix("title ") {
            title = clean_mermaid_label(t);
            continue;
        }
        if let Some((lbl_raw, val_raw)) = line.split_once(':') {
            if let Ok(val) = val_raw.trim().parse::<f64>() {
                if val.is_finite() && val > 0.0 {
                    if slices.len() >= MERMAID_MAX_PIE_SLICES {
                        truncated = true;
                        break;
                    }
                    slices.push(MermaidPieSlice {
                        label: clean_mermaid_label(lbl_raw),
                        value: val,
                    });
                }
            }
        }
    }

    if slices.is_empty() {
        return MermaidDocument {
            kind: MermaidDiagramKind::Unsupported {
                header: header.to_owned(),
                reason: "No positive pie slices found.".to_owned(),
            },
            truncated,
            raw: raw.to_owned(),
        };
    }

    MermaidDocument {
        kind: MermaidDiagramKind::Pie { title, slices },
        truncated,
        raw: raw.to_owned(),
    }
}

#[allow(dead_code)]
pub(crate) fn parse_mermaid(source: &str) -> MermaidDocument {
    let lines = preprocess_mermaid_lines(source);
    let Some(&header) = lines.first() else {
        return MermaidDocument {
            kind: MermaidDiagramKind::Unsupported {
                header: String::new(),
                reason: "Empty Mermaid block.".to_owned(),
            },
            truncated: false,
            raw: source.to_owned(),
        };
    };
    let lower = header.to_ascii_lowercase();
    if lower.starts_with("flowchart") || lower.starts_with("graph") {
        parse_flowchart(&lines, header, source)
    } else if lower.starts_with("sequencediagram") {
        parse_sequence(&lines, source)
    } else if lower.starts_with("statediagram") {
        parse_state_diagram(&lines, header, source)
    } else if lower.starts_with("classdiagram") {
        parse_class_diagram(&lines, source)
    } else if lower.starts_with("pie") {
        parse_pie(&lines, header, source)
    } else {
        MermaidDocument {
            kind: MermaidDiagramKind::Unsupported {
                header: header.to_owned(),
                reason: "Unsupported Mermaid diagram type.".to_owned(),
            },
            truncated: false,
            raw: source.to_owned(),
        }
    }
}

// --- Layered Graph Layout & Vector Painting ---

struct PositionedNode {
    rect: egui::Rect,
    galley: Arc<egui::Galley>,
    rank: usize,
}

fn assign_ranks_and_order(
    nodes: &[MermaidNode],
    edges: &[MermaidEdge],
) -> (Vec<usize>, Vec<Vec<usize>>) {
    let n = nodes.len();
    if n == 0 {
        return (Vec::new(), Vec::new());
    }
    let id_to_idx: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut in_deg = vec![0usize; n];
    for edge in edges {
        if let (Some(&u), Some(&v)) = (
            id_to_idx.get(edge.from.as_str()),
            id_to_idx.get(edge.to.as_str()),
        ) {
            if u != v && !adj[u].contains(&v) {
                adj[u].push(v);
                in_deg[v] += 1;
            }
        }
    }

    // DFS back-edge removal so cyclic graphs still yield a clean DAG for ranking.
    let mut state = vec![0u8; n]; // 0=unvisited, 1=visiting, 2=done
    let mut dag_adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut roots: Vec<usize> = (0..n).filter(|&i| in_deg[i] == 0).collect();
    if roots.is_empty() {
        roots.push(0);
    }
    for start in roots.into_iter().chain(0..n) {
        if state[start] != 0 {
            continue;
        }
        let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
        state[start] = 1;
        while let Some((u, child_pos)) = stack.last_mut() {
            let u_val = *u;
            if *child_pos < adj[u_val].len() {
                let v = adj[u_val][*child_pos];
                *child_pos += 1;
                if state[v] == 0 {
                    dag_adj[u_val].push(v);
                    state[v] = 1;
                    stack.push((v, 0));
                } else if state[v] == 2 {
                    dag_adj[u_val].push(v);
                }
            } else {
                state[u_val] = 2;
                stack.pop();
            }
        }
    }

    // Longest-path rank over DAG edges.
    let mut dag_in = vec![0usize; n];
    for outs in &dag_adj {
        for &v in outs {
            dag_in[v] += 1;
        }
    }
    let mut rank = vec![0usize; n];
    let mut queue: std::collections::VecDeque<usize> = (0..n).filter(|&i| dag_in[i] == 0).collect();
    while let Some(u) = queue.pop_front() {
        for &v in &dag_adj[u] {
            rank[v] = rank[v].max(rank[u] + 1);
            dag_in[v] = dag_in[v].saturating_sub(1);
            if dag_in[v] == 0 {
                queue.push_back(v);
            }
        }
    }

    let max_rank = rank.iter().copied().max().unwrap_or(0);
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); max_rank + 1];
    for (idx, &r) in rank.iter().enumerate() {
        layers[r].push(idx);
    }

    // Barycenter crossing reduction (4 forward/backward sweeps).
    let mut rev_adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (u, outs) in dag_adj.iter().enumerate() {
        for &v in outs {
            rev_adj[v].push(u);
        }
    }
    for _ in 0..4 {
        let mut pos = vec![0usize; n];
        for layer in &layers {
            for (p, &node) in layer.iter().enumerate() {
                pos[node] = p;
            }
        }
        for layer in layers.iter_mut().skip(1) {
            layer.sort_by(|&a, &b| {
                let ba = barycenter(&rev_adj[a], &pos);
                let bb = barycenter(&rev_adj[b], &pos);
                ba.partial_cmp(&bb)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.cmp(&b))
            });
            for (p, &node) in layer.iter().enumerate() {
                pos[node] = p;
            }
        }
        for layer in layers.iter_mut().rev().skip(1) {
            layer.sort_by(|&a, &b| {
                let ba = barycenter(&dag_adj[a], &pos);
                let bb = barycenter(&dag_adj[b], &pos);
                ba.partial_cmp(&bb)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.cmp(&b))
            });
            for (p, &node) in layer.iter().enumerate() {
                pos[node] = p;
            }
        }
    }

    (rank, layers)
}

fn barycenter(neighbors: &[usize], pos: &[usize]) -> f32 {
    if neighbors.is_empty() {
        return f32::MAX / 2.0;
    }
    let sum: usize = neighbors.iter().map(|&n| pos[n]).sum();
    sum as f32 / neighbors.len() as f32
}

fn draw_dashed_line(
    painter: &egui::Painter,
    from: egui::Pos2,
    to: egui::Pos2,
    stroke: egui::Stroke,
) {
    let delta = to - from;
    let len = delta.length();
    if len <= 1.0 {
        return;
    }
    let dir = delta / len;
    let dash = 6.0;
    let gap = 4.0;
    let mut t = 0.0;
    while t < len {
        let end = (t + dash).min(len);
        painter.line_segment([from + dir * t, from + dir * end], stroke);
        t += dash + gap;
    }
}

fn draw_arrowhead(painter: &egui::Painter, tip: egui::Pos2, dir: egui::Vec2, color: Color32) {
    let norm = dir.normalized();
    if norm.length_sq() < 0.01 {
        return;
    }
    let perp = egui::vec2(-norm.y, norm.x);
    let len = 8.0;
    let half_w = 4.2;
    let base = tip - norm * len;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, base + perp * half_w, base - perp * half_w],
        color,
        egui::Stroke::NONE,
    ));
}

fn rect_boundary_point(rect: egui::Rect, towards: egui::Pos2) -> egui::Pos2 {
    let center = rect.center();
    let delta = towards - center;
    if delta.length_sq() < 0.01 {
        return center;
    }
    let hw = (rect.width() * 0.5).max(1.0);
    let hh = (rect.height() * 0.5).max(1.0);
    let scale = (delta.x.abs() / hw).max(delta.y.abs() / hh).max(0.001);
    center + delta / scale
}

fn paint_node_shape(
    painter: &egui::Painter,
    rect: egui::Rect,
    shape: MermaidNodeShape,
    fill: Color32,
    stroke: egui::Stroke,
) {
    match shape {
        MermaidNodeShape::Rect => {
            painter.rect(
                rect,
                egui::CornerRadius::same(3),
                fill,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        MermaidNodeShape::RoundRect => {
            painter.rect(
                rect,
                egui::CornerRadius::same(10),
                fill,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        MermaidNodeShape::Stadium => {
            let r = (rect.height() * 0.5).round().clamp(4.0, 255.0) as u8;
            painter.rect(
                rect,
                egui::CornerRadius::same(r),
                fill,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        MermaidNodeShape::Diamond => {
            let c = rect.center();
            let pts = vec![
                egui::pos2(c.x, rect.top()),
                egui::pos2(rect.right(), c.y),
                egui::pos2(c.x, rect.bottom()),
                egui::pos2(rect.left(), c.y),
            ];
            painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
        }
        MermaidNodeShape::Circle => {
            let radius = (rect.width().min(rect.height()) * 0.5).max(8.0);
            painter.circle(rect.center(), radius, fill, stroke);
        }
        MermaidNodeShape::Database => {
            let cap_h = 6.0;
            let body = egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.top() + cap_h),
                egui::pos2(rect.right(), rect.bottom() - cap_h),
            );
            painter.rect(
                rect,
                egui::CornerRadius::same(8),
                fill,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.hline(
                body.left() + 3.0..=body.right() - 3.0,
                body.top() + 2.0,
                stroke,
            );
        }
    }
}

fn paint_layered_graph(
    ui: &mut egui::Ui,
    direction: MermaidDirection,
    nodes: &[MermaidNode],
    edges: &[MermaidEdge],
    subgraphs: &[MermaidSubgraph],
    palette: &Palette,
) {
    let (ranks, layers) = assign_ranks_and_order(nodes, edges);
    if layers.is_empty() {
        return;
    }

    let node_galleys: Vec<Arc<egui::Galley>> = nodes
        .iter()
        .map(|node| {
            let mut job = LayoutJob::default();
            RichText::new(&node.label)
                .size(12.5)
                .color(palette.text_strong)
                .append_to(
                    &mut job,
                    ui.style(),
                    egui::FontSelection::Default,
                    egui::Align::Center,
                );
            job.wrap.max_width = 180.0;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        })
        .collect();

    let node_sizes: Vec<egui::Vec2> = nodes
        .iter()
        .enumerate()
        .map(|(idx, node)| {
            let gsize = node_galleys[idx].size();
            let mut w = (gsize.x + 26.0).max(56.0);
            let mut h = (gsize.y + 16.0).max(32.0);
            match node.shape {
                MermaidNodeShape::Diamond => {
                    w += 22.0;
                    h += 16.0;
                }
                MermaidNodeShape::Circle => {
                    let side = w.max(h).max(34.0);
                    w = side;
                    h = side;
                }
                _ => {}
            }
            egui::vec2(w, h)
        })
        .collect();

    let horizontal = matches!(
        direction,
        MermaidDirection::LeftRight | MermaidDirection::RightLeft
    );
    let reversed = matches!(
        direction,
        MermaidDirection::BottomTop | MermaidDirection::RightLeft
    );

    let layer_gap = 48.0;
    let sibling_gap = 24.0;
    let pad = 20.0;

    let layer_spans: Vec<(f32, f32)> = layers
        .iter()
        .map(|layer| {
            let mut cross_sum = 0.0f32;
            let mut main_max = 0.0f32;
            for (pos, &idx) in layer.iter().enumerate() {
                if pos > 0 {
                    cross_sum += sibling_gap;
                }
                let sz = node_sizes[idx];
                if horizontal {
                    cross_sum += sz.y;
                    main_max = main_max.max(sz.x);
                } else {
                    cross_sum += sz.x;
                    main_max = main_max.max(sz.y);
                }
            }
            (main_max, cross_sum)
        })
        .collect();

    let max_cross = layer_spans
        .iter()
        .map(|&(_, cross)| cross)
        .fold(120.0f32, f32::max);
    let total_main: f32 = layer_spans.iter().map(|&(m, _)| m).sum::<f32>()
        + layer_gap * (layers.len().saturating_sub(1) as f32);

    let canvas_w = if horizontal {
        total_main + pad * 2.0
    } else {
        max_cross + pad * 2.0
    };
    let canvas_h = if horizontal {
        max_cross + pad * 2.0
    } else {
        total_main + pad * 2.0
    };

    egui::ScrollArea::horizontal()
        .id_salt(ui.scope_id().with("mermaid-graph-scroll"))
        .show(ui, |ui| {
            let (canvas, _) =
                ui.allocate_exact_size(egui::vec2(canvas_w, canvas_h), egui::Sense::hover());
            let painter = ui.painter_at(canvas);

            let mut positioned: Vec<Option<PositionedNode>> =
                (0..nodes.len()).map(|_| None).collect();
            let mut main_cursor = pad;
            let layer_order: Vec<usize> = if reversed {
                (0..layers.len()).rev().collect()
            } else {
                (0..layers.len()).collect()
            };

            for layer_idx in layer_order {
                let (main_max, cross_sum) = layer_spans[layer_idx];
                let mut cross_cursor = pad + (max_cross - cross_sum) * 0.5;
                for &node_idx in &layers[layer_idx] {
                    let sz = node_sizes[node_idx];
                    let min = if horizontal {
                        canvas.min + egui::vec2(main_cursor + (main_max - sz.x) * 0.5, cross_cursor)
                    } else {
                        canvas.min + egui::vec2(cross_cursor, main_cursor + (main_max - sz.y) * 0.5)
                    };
                    cross_cursor += if horizontal { sz.y } else { sz.x } + sibling_gap;
                    positioned[node_idx] = Some(PositionedNode {
                        rect: egui::Rect::from_min_size(min, sz),
                        galley: Arc::clone(&node_galleys[node_idx]),
                        rank: ranks[node_idx],
                    });
                }
                main_cursor += main_max + layer_gap;
            }

            // Subgraphs behind nodes.
            for sg in subgraphs {
                let mut bounds: Option<egui::Rect> = None;
                for (idx, node) in nodes.iter().enumerate() {
                    if node.subgraph.as_deref() == Some(sg.id.as_str()) {
                        if let Some(pos) = &positioned[idx] {
                            bounds = Some(match bounds {
                                Some(b) => b.union(pos.rect),
                                None => pos.rect,
                            });
                        }
                    }
                }
                if let Some(b) = bounds {
                    let sg_rect = b.expand2(egui::vec2(12.0, 18.0));
                    painter.rect(
                        sg_rect,
                        egui::CornerRadius::same(8),
                        palette.card,
                        egui::Stroke::new(1.0, palette.border_subtle),
                        egui::StrokeKind::Inside,
                    );
                    let mut title_job = LayoutJob::default();
                    RichText::new(&sg.title)
                        .size(11.5)
                        .strong()
                        .color(palette.text_muted)
                        .append_to(
                            &mut title_job,
                            ui.style(),
                            egui::FontSelection::Default,
                            egui::Align::LEFT,
                        );
                    let title_galley = ui.fonts_mut(|f| f.layout_job(title_job));
                    painter.galley(
                        sg_rect.min + egui::vec2(8.0, 3.0),
                        title_galley,
                        palette.text_muted,
                    );
                }
            }

            let id_to_idx: HashMap<&str, usize> = nodes
                .iter()
                .enumerate()
                .map(|(i, n)| (n.id.as_str(), i))
                .collect();

            // Edges.
            for (edge_idx, edge) in edges.iter().enumerate() {
                let (Some(&u), Some(&v)) = (
                    id_to_idx.get(edge.from.as_str()),
                    id_to_idx.get(edge.to.as_str()),
                ) else {
                    continue;
                };
                let (Some(from_node), Some(to_node)) = (&positioned[u], &positioned[v]) else {
                    continue;
                };
                let width = match edge.style {
                    MermaidEdgeStyle::Thick => 2.5,
                    MermaidEdgeStyle::Solid | MermaidEdgeStyle::Dotted => 1.5,
                };
                let stroke = egui::Stroke::new(width, palette.border_strong);

                let (start_pt, end_pt, mid_pt) = if u == v {
                    let r = from_node.rect;
                    let p0 = egui::pos2(r.right(), r.center().y - 6.0);
                    let p1 = egui::pos2(r.right() + 26.0, r.center().y);
                    let p2 = egui::pos2(r.right(), r.center().y + 6.0);
                    painter.line_segment([p0, p1], stroke);
                    painter.line_segment([p1, p2], stroke);
                    draw_arrowhead(&painter, p2, p2 - p1, palette.border_strong);
                    (p0, p2, p1)
                } else {
                    let is_back = to_node.rank <= from_node.rank;
                    let p0 = rect_boundary_point(from_node.rect, to_node.rect.center());
                    let p2 = rect_boundary_point(to_node.rect, from_node.rect.center());
                    let mid = if is_back {
                        let offset = 24.0 + ((edge_idx % 3) as f32) * 10.0;
                        let perp = if horizontal {
                            egui::vec2(0.0, -offset)
                        } else {
                            egui::vec2(offset, 0.0)
                        };
                        p0.lerp(p2, 0.5) + perp
                    } else {
                        p0.lerp(p2, 0.5)
                    };
                    match edge.style {
                        MermaidEdgeStyle::Dotted => {
                            draw_dashed_line(&painter, p0, mid, stroke);
                            draw_dashed_line(&painter, mid, p2, stroke);
                        }
                        MermaidEdgeStyle::Solid | MermaidEdgeStyle::Thick => {
                            painter.line_segment([p0, mid], stroke);
                            painter.line_segment([mid, p2], stroke);
                        }
                    }
                    draw_arrowhead(&painter, p2, p2 - mid, palette.border_strong);
                    (p0, p2, mid)
                };
                let _ = (start_pt, end_pt);

                if let Some(lbl) = &edge.label {
                    if !lbl.is_empty() {
                        let mut job = LayoutJob::default();
                        RichText::new(lbl).size(11.5).color(palette.text).append_to(
                            &mut job,
                            ui.style(),
                            egui::FontSelection::Default,
                            egui::Align::Center,
                        );
                        let g = ui.fonts_mut(|f| f.layout_job(job));
                        let pill_rect =
                            egui::Rect::from_center_size(mid_pt, g.size() + egui::vec2(10.0, 4.0));
                        painter.rect(
                            pill_rect,
                            egui::CornerRadius::same(4),
                            palette.panel,
                            egui::Stroke::new(1.0, palette.border_subtle),
                            egui::StrokeKind::Inside,
                        );
                        painter.galley(pill_rect.center() - g.size() * 0.5, g, palette.text);
                    }
                }
            }

            // Nodes on top.
            for (idx, node) in nodes.iter().enumerate() {
                let Some(pos) = &positioned[idx] else {
                    continue;
                };
                let fill = match node.shape {
                    MermaidNodeShape::Diamond => palette.card,
                    MermaidNodeShape::Circle => palette.selection,
                    _ => palette.raised,
                };
                let stroke = egui::Stroke::new(1.5, palette.accent_soft);
                paint_node_shape(&painter, pos.rect, node.shape, fill, stroke);
                let text_pos = pos.rect.center() - pos.galley.size() * 0.5;
                painter.galley(text_pos, Arc::clone(&pos.galley), palette.text_strong);
            }
        });
}

#[derive(Debug)]
struct SeqControlBlock {
    label: String,
    start_msg: usize,
    end_msg: usize,
    dividers: Vec<(usize, String)>,
}

fn parse_sequence_blocks(raw: &str) -> Vec<SeqControlBlock> {
    let lines = preprocess_mermaid_lines(raw);
    let mut stack: Vec<SeqControlBlock> = Vec::new();
    let mut finished = Vec::new();
    let mut msg_idx = 0usize;

    for &line in lines.iter().skip(1) {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("loop ")
            || lower.starts_with("alt ")
            || lower.starts_with("opt ")
            || lower.starts_with("par ")
        {
            stack.push(SeqControlBlock {
                label: line.to_owned(),
                start_msg: msg_idx,
                end_msg: msg_idx,
                dividers: Vec::new(),
            });
        } else if lower.starts_with("else") || lower.starts_with("and ") {
            if let Some(top) = stack.last_mut() {
                top.dividers.push((msg_idx, line.to_owned()));
            }
        } else if lower == "end" {
            if let Some(mut top) = stack.pop() {
                top.end_msg = msg_idx;
                finished.push(top);
            }
        } else if ["-->>", "->>", "--x", "-x", "--)", "-)", "-->", "->"]
            .iter()
            .any(|op| line.contains(op))
        {
            msg_idx += 1;
        }
    }
    while let Some(mut top) = stack.pop() {
        top.end_msg = msg_idx;
        finished.push(top);
    }
    finished
}

fn paint_sequence(
    ui: &mut egui::Ui,
    participants: &[String],
    messages: &[MermaidSequenceMessage],
    notes: &[MermaidSequenceNote],
    raw: &str,
    palette: &Palette,
) {
    if participants.is_empty() {
        return;
    }
    let blocks = parse_sequence_blocks(raw);
    let col_w = 150.0;
    let header_h = 34.0;
    let row_h = 40.0;
    let pad = 20.0;

    let mut notes_by_msg: BTreeMap<usize, Vec<&MermaidSequenceNote>> = BTreeMap::new();
    for n in notes {
        notes_by_msg.entry(n.after_message).or_default().push(n);
    }
    let extra_note_rows: usize = notes.len();
    let total_rows = messages.len().max(1) + extra_note_rows;
    let canvas_w = (participants.len() as f32 * col_w) + pad * 2.0;
    let canvas_h = pad * 2.0 + header_h * 2.0 + (total_rows as f32 * row_h) + 36.0;

    let p_index: HashMap<&str, usize> = participants
        .iter()
        .enumerate()
        .map(|(i, p)| (p.as_str(), i))
        .collect();

    egui::ScrollArea::horizontal()
        .id_salt(ui.scope_id().with("mermaid-seq-scroll"))
        .show(ui, |ui| {
            let (canvas, _) =
                ui.allocate_exact_size(egui::vec2(canvas_w, canvas_h), egui::Sense::hover());
            let painter = ui.painter_at(canvas);

            let col_x = |idx: usize| canvas.min.x + pad + (idx as f32 + 0.5) * col_w;
            let top_box_y = canvas.min.y + pad;
            let bottom_box_y = canvas.max.y - pad - header_h;

            // Lifelines.
            for idx in 0..participants.len() {
                let x = col_x(idx);
                draw_dashed_line(
                    &painter,
                    egui::pos2(x, top_box_y + header_h),
                    egui::pos2(x, bottom_box_y),
                    egui::Stroke::new(1.0, palette.border),
                );
            }

            // Compute Y for each message index taking interleaved notes into account.
            let mut msg_y = Vec::with_capacity(messages.len() + 1);
            let mut y_cursor = top_box_y + header_h + 24.0;
            for i in 0..=messages.len() {
                if let Some(note_list) = notes_by_msg.get(&i) {
                    for note in note_list {
                        let min_i = note
                            .over
                            .iter()
                            .filter_map(|p| p_index.get(p.as_str()).copied())
                            .min()
                            .unwrap_or(0);
                        let max_i = note
                            .over
                            .iter()
                            .filter_map(|p| p_index.get(p.as_str()).copied())
                            .max()
                            .unwrap_or(min_i);
                        let x0 = col_x(min_i) - 56.0;
                        let x1 = col_x(max_i) + 56.0;
                        let note_rect = egui::Rect::from_min_max(
                            egui::pos2(x0, y_cursor),
                            egui::pos2(x1, y_cursor + 28.0),
                        );
                        painter.rect(
                            note_rect,
                            egui::CornerRadius::same(4),
                            palette.card,
                            egui::Stroke::new(1.0, palette.warning),
                            egui::StrokeKind::Inside,
                        );
                        let mut job = LayoutJob::default();
                        RichText::new(&note.text)
                            .size(11.5)
                            .color(palette.text)
                            .append_to(
                                &mut job,
                                ui.style(),
                                egui::FontSelection::Default,
                                egui::Align::Center,
                            );
                        let g = ui.fonts_mut(|f| f.layout_job(job));
                        painter.galley(note_rect.center() - g.size() * 0.5, g, palette.text);
                        y_cursor += row_h;
                    }
                }
                msg_y.push(y_cursor);
                if i < messages.len() {
                    y_cursor += row_h;
                }
            }

            // Control blocks (loop/alt/opt).
            for blk in blocks {
                let y0 = msg_y
                    .get(blk.start_msg)
                    .copied()
                    .unwrap_or(top_box_y + header_h + 18.0)
                    - 18.0;
                let y1 = msg_y.get(blk.end_msg).copied().unwrap_or(y0 + 36.0) - 6.0;
                if y1 > y0 {
                    let blk_rect = egui::Rect::from_min_max(
                        egui::pos2(canvas.min.x + 8.0, y0),
                        egui::pos2(canvas.max.x - 8.0, y1),
                    );
                    painter.rect_stroke(
                        blk_rect,
                        egui::CornerRadius::same(6),
                        egui::Stroke::new(1.0, palette.info),
                        egui::StrokeKind::Inside,
                    );
                    let mut job = LayoutJob::default();
                    RichText::new(&blk.label)
                        .size(11.5)
                        .strong()
                        .color(palette.info)
                        .append_to(
                            &mut job,
                            ui.style(),
                            egui::FontSelection::Default,
                            egui::Align::LEFT,
                        );
                    let g = ui.fonts_mut(|f| f.layout_job(job));
                    painter.galley(blk_rect.min + egui::vec2(6.0, 2.0), g, palette.info);
                    for (div_msg, div_lbl) in blk.dividers {
                        if let Some(&dy) = msg_y.get(div_msg) {
                            let div_y = dy - 14.0;
                            draw_dashed_line(
                                &painter,
                                egui::pos2(blk_rect.left(), div_y),
                                egui::pos2(blk_rect.right(), div_y),
                                egui::Stroke::new(1.0, palette.info),
                            );
                            let mut djob = LayoutJob::default();
                            RichText::new(div_lbl)
                                .size(11.5)
                                .color(palette.info)
                                .append_to(
                                    &mut djob,
                                    ui.style(),
                                    egui::FontSelection::Default,
                                    egui::Align::LEFT,
                                );
                            let dg = ui.fonts_mut(|f| f.layout_job(djob));
                            painter.galley(
                                egui::pos2(blk_rect.left() + 6.0, div_y + 2.0),
                                dg,
                                palette.info,
                            );
                        }
                    }
                }
            }

            // Messages.
            for (idx, msg) in messages.iter().enumerate() {
                let y = msg_y[idx] + 10.0;
                let from_i = p_index.get(msg.from.as_str()).copied().unwrap_or(0);
                let to_i = p_index.get(msg.to.as_str()).copied().unwrap_or(from_i);
                let x0 = col_x(from_i);
                let x1 = col_x(to_i);
                let stroke = egui::Stroke::new(1.5, palette.accent_soft);

                if from_i == to_i {
                    let p0 = egui::pos2(x0, y - 6.0);
                    let p1 = egui::pos2(x0 + 34.0, y - 6.0);
                    let p2 = egui::pos2(x0 + 34.0, y + 10.0);
                    let p3 = egui::pos2(x0, y + 10.0);
                    painter.line_segment([p0, p1], stroke);
                    painter.line_segment([p1, p2], stroke);
                    painter.line_segment([p2, p3], stroke);
                    draw_arrowhead(&painter, p3, egui::vec2(-1.0, 0.0), palette.accent_soft);
                } else {
                    let p0 = egui::pos2(x0, y);
                    let p1 = egui::pos2(x1, y);
                    if msg.dashed {
                        draw_dashed_line(&painter, p0, p1, stroke);
                    } else {
                        painter.line_segment([p0, p1], stroke);
                    }
                    let dir = if x1 > x0 {
                        egui::vec2(1.0, 0.0)
                    } else {
                        egui::vec2(-1.0, 0.0)
                    };
                    if msg.async_arrow {
                        let back = p1 - dir * 8.0;
                        let perp = egui::vec2(-dir.y, dir.x) * 4.0;
                        painter.line_segment([p1, back + perp], stroke);
                        painter.line_segment([p1, back - perp], stroke);
                    } else {
                        draw_arrowhead(&painter, p1, dir, palette.accent_soft);
                    }
                }

                if !msg.text.is_empty() {
                    let mut job = LayoutJob::default();
                    RichText::new(&msg.text)
                        .size(11.5)
                        .color(palette.text)
                        .append_to(
                            &mut job,
                            ui.style(),
                            egui::FontSelection::Default,
                            egui::Align::Center,
                        );
                    let g = ui.fonts_mut(|f| f.layout_job(job));
                    let mid_x = if from_i == to_i {
                        x0 + 18.0
                    } else {
                        (x0 + x1) * 0.5
                    };
                    painter.galley(
                        egui::pos2(mid_x - g.size().x * 0.5, y - g.size().y - 4.0),
                        g,
                        palette.text,
                    );
                }
            }

            // Participant boxes (top and bottom).
            for (idx, name) in participants.iter().enumerate() {
                let cx = col_x(idx);
                for box_y in [top_box_y, bottom_box_y] {
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(cx - 58.0, box_y),
                        egui::vec2(116.0, header_h),
                    );
                    painter.rect(
                        rect,
                        egui::CornerRadius::same(6),
                        palette.raised,
                        egui::Stroke::new(1.5, palette.accent_soft),
                        egui::StrokeKind::Inside,
                    );
                    let mut job = LayoutJob::default();
                    RichText::new(name)
                        .size(12.0)
                        .strong()
                        .color(palette.text_strong)
                        .append_to(
                            &mut job,
                            ui.style(),
                            egui::FontSelection::Default,
                            egui::Align::Center,
                        );
                    job.wrap.max_width = 104.0;
                    let g = ui.fonts_mut(|f| f.layout_job(job));
                    painter.galley(rect.center() - g.size() * 0.5, g, palette.text_strong);
                }
            }
        });
}

fn paint_class_diagram(
    ui: &mut egui::Ui,
    classes: &[MermaidClassDef],
    relations: &[MermaidEdge],
    palette: &Palette,
) {
    let nodes: Vec<MermaidNode> = classes
        .iter()
        .map(|cls| {
            let label = if cls.members.is_empty() {
                cls.name.clone()
            } else {
                let mut text = format!("{}\n────────", cls.name);
                for m in cls.members.iter().take(8) {
                    text.push('\n');
                    text.push_str(m);
                }
                if cls.members.len() > 8 {
                    text.push_str("\n…");
                }
                text
            };
            MermaidNode {
                id: cls.name.clone(),
                label,
                shape: MermaidNodeShape::Rect,
                subgraph: None,
            }
        })
        .collect();
    paint_layered_graph(
        ui,
        MermaidDirection::TopDown,
        &nodes,
        relations,
        &[],
        palette,
    );
}

fn pie_palette_color(palette: &Palette, idx: usize) -> Color32 {
    let roles = [
        palette.accent,
        palette.info,
        palette.success,
        palette.warning,
        palette.calm,
        palette.sand,
        palette.branch,
        palette.link,
    ];
    roles[idx % roles.len()]
}

fn paint_pie_chart(ui: &mut egui::Ui, title: &str, slices: &[MermaidPieSlice], palette: &Palette) {
    let total: f64 = slices.iter().map(|s| s.value.max(0.0)).sum();
    if total <= 0.0 {
        return;
    }
    if !title.is_empty() {
        ui.label(
            RichText::new(title)
                .size(13.5)
                .strong()
                .color(palette.text_strong),
        );
        ui.add_space(4.0);
    }

    ui.horizontal_top(|ui| {
        let radius = 64.0f32;
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(radius * 2.0 + 16.0, radius * 2.0 + 16.0),
            egui::Sense::hover(),
        );
        let center = rect.center();
        let painter = ui.painter_at(rect);

        let mut angle = -std::f32::consts::FRAC_PI_2;
        for (idx, slice) in slices.iter().enumerate() {
            let frac = (slice.value / total) as f32;
            let sweep = frac * std::f32::consts::TAU;
            let color = pie_palette_color(palette, idx);
            let steps = ((sweep / 0.12).ceil() as usize).clamp(2, 48);
            if slices.len() == 1 {
                painter.circle_filled(center, radius, color);
            } else {
                for step in 0..steps {
                    let a0 = angle + sweep * (step as f32 / steps as f32);
                    let a1 = angle + sweep * ((step + 1) as f32 / steps as f32);
                    let p0 = center + egui::vec2(a0.cos(), a0.sin()) * radius;
                    let p1 = center + egui::vec2(a1.cos(), a1.sin()) * radius;
                    painter.add(egui::Shape::convex_polygon(
                        vec![center, p0, p1],
                        color,
                        egui::Stroke::NONE,
                    ));
                }
            }
            angle += sweep;
        }
        painter.circle_stroke(center, radius, egui::Stroke::new(1.5, palette.border));

        ui.add_space(12.0);
        ui.vertical(|ui| {
            for (idx, slice) in slices.iter().enumerate() {
                let pct = (slice.value / total) * 100.0;
                ui.horizontal(|ui| {
                    let (swatch, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().rect_filled(
                        swatch,
                        egui::CornerRadius::same(2),
                        pie_palette_color(palette, idx),
                    );
                    ui.label(
                        RichText::new(format!("{} ({pct:.1}%)", slice.label))
                            .size(12.5)
                            .color(palette.text),
                    );
                });
            }
        });
    });
}

#[allow(dead_code)]
pub(crate) fn paint_mermaid(ui: &mut egui::Ui, diagram: &MermaidDocument, palette: &Palette) {
    let kind_label = match &diagram.kind {
        MermaidDiagramKind::Flowchart { .. } => "mermaid · flowchart",
        MermaidDiagramKind::Sequence { .. } => "mermaid · sequence",
        MermaidDiagramKind::State { .. } => "mermaid · state",
        MermaidDiagramKind::Class { .. } => "mermaid · class",
        MermaidDiagramKind::Pie { .. } => "mermaid · pie",
        MermaidDiagramKind::Unsupported { .. } => "mermaid",
    };

    egui::Frame::new()
        .fill(palette.inset)
        .stroke(egui::Stroke::new(1.0, palette.border_subtle))
        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(kind_label)
                        .size(11.5)
                        .color(palette.text_faint),
                );
                if diagram.truncated {
                    ui.label(RichText::new("(!)").size(11.5).color(palette.warning));
                }
            });
            ui.add_space(4.0);
            match &diagram.kind {
                MermaidDiagramKind::Flowchart {
                    direction,
                    nodes,
                    edges,
                    subgraphs,
                } => {
                    paint_layered_graph(ui, *direction, nodes, edges, subgraphs, palette);
                }
                MermaidDiagramKind::Sequence {
                    participants,
                    messages,
                    notes,
                } => {
                    paint_sequence(ui, participants, messages, notes, &diagram.raw, palette);
                }
                MermaidDiagramKind::State { nodes, edges } => {
                    paint_layered_graph(ui, MermaidDirection::TopDown, nodes, edges, &[], palette);
                }
                MermaidDiagramKind::Class { classes, relations } => {
                    paint_class_diagram(ui, classes, relations, palette);
                }
                MermaidDiagramKind::Pie { title, slices } => {
                    paint_pie_chart(ui, title, slices, palette);
                }
                MermaidDiagramKind::Unsupported { reason, .. } => {
                    if !reason.is_empty() {
                        ui.label(RichText::new(reason).size(11.5).color(palette.warning));
                        ui.add_space(2.0);
                    }
                    ui.label(
                        RichText::new(&diagram.raw)
                            .monospace()
                            .size(12.5)
                            .color(palette.text_muted),
                    );
                }
            }
        });
}
