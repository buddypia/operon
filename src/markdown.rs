/// Alignment for a Markdown table column, parsed from the `|---|` separator
/// line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableAlign {
    Left,
    Center,
    Right,
    None,
}

/// A block of Markdown, in as much of the syntax as an agent's notes actually
/// use. This is not a CommonMark implementation and does not try to be: it
/// covers headings, lists, quotes, fences, rules, math blocks, footnotes, and
/// tables, and anything it does not recognise stays a paragraph rather than
/// disappearing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MarkdownBlock {
    Heading {
        /// 1 to 6, as written.
        level: u8,
        text: String,
    },
    Paragraph(String),
    Bullet {
        /// How many levels in, counted from the indent two spaces at a time.
        depth: usize,
        /// The bullet or the number, kept as written so an ordered list keeps
        /// its numbering.
        marker: String,
        text: String,
        /// Whether this item is a checklist item, and if so whether it is
        /// ticked. `None` for an ordinary bullet, which is most of them.
        task: Option<bool>,
    },
    Quote(String),
    /// A nested blockquote (`> > ...`), with depth >= 2. Depth 1 remains
    /// `MarkdownBlock::Quote` so existing callers and tests stay untouched.
    NestedQuote {
        depth: usize,
        text: String,
    },
    Code {
        /// The word after the opening fence, empty where there was none.
        language: String,
        lines: Vec<String>,
    },
    Rule,
    /// A whole table. Held as one block rather than a row at a time so the
    /// columns can be laid out against each other.
    Table {
        header: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    /// Display math block delimited by `$$ ... $$`.
    MathBlock(String),
    /// Footnote definition `[^id]: ...`.
    FootnoteDef {
        label: String,
        text: String,
    },
}

/// A run of text inside a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MarkdownSpan {
    Text(String),
    Strong(String),
    Emphasis(String),
    Strike(String),
    Code(String),
    Link { text: String, url: String },
    Image { alt: String, url: String },
    MathInline(String),
    FootnoteRef(String),
}

/// Full parsed Markdown output including sidecar metadata (such as per-table
/// column alignments) so `MarkdownBlock::Table` keeps its exact struct shape.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct MarkdownDocumentAst {
    pub(crate) blocks: Vec<MarkdownBlock>,
    pub(crate) table_alignments: Vec<Vec<TableAlign>>,
}

/// Split Markdown into blocks.
///
/// Fences win over everything: text inside one is never re-read as Markdown,
/// which is what stops a `#` comment in a shell snippet from becoming a
/// heading. A fence that is never closed runs to the end of the file, the same
/// way every renderer treats it.
#[allow(dead_code)]
pub(crate) fn parse_markdown(text: &str) -> Vec<MarkdownBlock> {
    parse_markdown_with_meta(text).blocks
}

/// Split Markdown into blocks along with column alignment metadata for every
/// `MarkdownBlock::Table` in document order.
pub(crate) fn parse_markdown_with_meta(text: &str) -> MarkdownDocumentAst {
    let mut blocks = Vec::new();
    let mut table_alignments = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let mut lines = text
        .split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .peekable();

    fn flush(paragraph: &mut Vec<String>, blocks: &mut Vec<MarkdownBlock>) {
        if !paragraph.is_empty() {
            blocks.push(MarkdownBlock::Paragraph(paragraph.join("\n")));
            paragraph.clear();
        }
    }

    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        let indent = line[..line.len() - trimmed.len()]
            .chars()
            .map(|ch| if ch == '\t' { 2 } else { 1 })
            .sum::<usize>();

        if let Some((fence_char, fence_len, info)) = parse_fence_open(trimmed) {
            flush(&mut paragraph, &mut blocks);
            let mut body = Vec::new();
            for line in lines.by_ref() {
                if is_fence_close(line.trim_start(), fence_char, fence_len) {
                    break;
                }
                body.push(line.to_owned());
            }
            blocks.push(MarkdownBlock::Code {
                language: info.to_owned(),
                lines: body,
            });
            continue;
        }
        if let Some(after_open) = trimmed.strip_prefix("$$") {
            flush(&mut paragraph, &mut blocks);
            let after_trimmed = after_open.trim();
            if let Some(close_pos) = after_trimmed.rfind("$$") {
                if after_trimmed[close_pos + 2..].trim().is_empty() {
                    blocks.push(MarkdownBlock::MathBlock(
                        after_trimmed[..close_pos].trim().to_owned(),
                    ));
                    continue;
                }
            }
            let mut body = Vec::new();
            if !after_trimmed.is_empty() {
                body.push(after_open.trim_start().to_owned());
            }
            for line in lines.by_ref() {
                let line_trimmed = line.trim();
                if let Some(before_close) = line_trimmed.strip_suffix("$$") {
                    if !before_close.trim().is_empty() {
                        body.push(before_close.trim_end().to_owned());
                    }
                    break;
                }
                if line_trimmed.starts_with("$$") {
                    break;
                }
                body.push(line.to_owned());
            }
            blocks.push(MarkdownBlock::MathBlock(body.join("\n")));
            continue;
        }
        if trimmed.is_empty() {
            flush(&mut paragraph, &mut blocks);
            continue;
        }
        // `---` under a line of text is a setext heading rather than a rule,
        // and `***`/`___` are rules too.
        if is_thematic_break(trimmed) {
            if trimmed.starts_with('-') && !paragraph.is_empty() {
                let text = paragraph.join(" ");
                paragraph.clear();
                blocks.push(MarkdownBlock::Heading { level: 2, text });
                continue;
            }
            flush(&mut paragraph, &mut blocks);
            blocks.push(MarkdownBlock::Rule);
            continue;
        }
        if trimmed.starts_with('=')
            && trimmed.chars().all(|mark| mark == '=')
            && !paragraph.is_empty()
        {
            let text = paragraph.join(" ");
            paragraph.clear();
            blocks.push(MarkdownBlock::Heading { level: 1, text });
            continue;
        }
        if let Some((level, text)) = parse_atx_heading(trimmed) {
            flush(&mut paragraph, &mut blocks);
            blocks.push(MarkdownBlock::Heading { level, text });
            continue;
        }
        if let Some((depth, first_rest)) = parse_blockquote_line(trimmed) {
            flush(&mut paragraph, &mut blocks);
            let mut quote_lines = vec![first_rest.to_owned()];
            while let Some(next) = lines.peek() {
                let next_trimmed = next.trim_start();
                let Some((next_depth, next_rest)) = parse_blockquote_line(next_trimmed) else {
                    break;
                };
                if next_depth != depth {
                    break;
                }
                quote_lines.push(next_rest.to_owned());
                lines.next();
            }
            let joined = quote_lines.join("\n");
            if depth <= 1 {
                blocks.push(MarkdownBlock::Quote(joined));
            } else {
                blocks.push(MarkdownBlock::NestedQuote {
                    depth,
                    text: joined,
                });
            }
            continue;
        }
        if let Some((label, first_body)) = parse_footnote_def(trimmed) {
            flush(&mut paragraph, &mut blocks);
            let mut body_lines = Vec::new();
            if !first_body.is_empty() {
                body_lines.push(first_body);
            }
            while let Some(next) = lines.peek() {
                let next_trimmed = next.trim_start();
                let next_indent = next.len() - next_trimmed.len();
                if next_trimmed.is_empty() || next_indent < 2 {
                    break;
                }
                if next_trimmed.starts_with("```")
                    || next_trimmed.starts_with("~~~")
                    || parse_footnote_def(next_trimmed).is_some()
                {
                    break;
                }
                body_lines.push(next_trimmed.to_owned());
                lines.next();
            }
            blocks.push(MarkdownBlock::FootnoteDef {
                label,
                text: body_lines.join(" "),
            });
            continue;
        }
        if let Some((marker, rest)) = parse_list_marker(trimmed) {
            flush(&mut paragraph, &mut blocks);
            let (task, text) = split_task_marker(&rest);
            blocks.push(MarkdownBlock::Bullet {
                depth: indent / 2,
                marker,
                text: text.to_owned(),
                task,
            });
            continue;
        }
        // A table is a `|`-delimited line whose next line is the `---|---`
        // separator. Without that separator it is just a line with pipes in
        // it, which is a great deal more common than a table.
        if trimmed.starts_with('|') && lines.peek().is_some_and(|next| is_table_separator(next)) {
            flush(&mut paragraph, &mut blocks);
            let header = parse_table_row(trimmed);
            let sep_line = lines.next().unwrap_or("");
            let aligns = parse_table_alignments(sep_line);
            let mut rows = Vec::new();
            while let Some(next) = lines.peek() {
                if !next.trim_start().starts_with('|') {
                    break;
                }
                rows.push(parse_table_row(next.trim_start()));
                lines.next();
            }
            table_alignments.push(aligns);
            blocks.push(MarkdownBlock::Table { header, rows });
            continue;
        }
        paragraph.push(trimmed.to_owned());
    }
    flush(&mut paragraph, &mut blocks);
    MarkdownDocumentAst {
        blocks,
        table_alignments,
    }
}

fn parse_fence_open(trimmed: &str) -> Option<(char, usize, &str)> {
    let fence_char = trimmed.chars().next()?;
    if fence_char != '`' && fence_char != '~' {
        return None;
    }
    let fence_len = trimmed
        .bytes()
        .take_while(|&b| b == fence_char as u8)
        .count();
    if fence_len < 3 {
        return None;
    }
    let info = trimmed[fence_len..].trim();
    if fence_char == '`' && info.contains('`') {
        return None;
    }
    Some((fence_char, fence_len, info))
}

fn is_fence_close(trimmed: &str, fence_char: char, min_len: usize) -> bool {
    let close_len = trimmed
        .bytes()
        .take_while(|&b| b == fence_char as u8)
        .count();
    close_len >= min_len && trimmed[close_len..].trim().is_empty()
}

fn parse_blockquote_line(trimmed: &str) -> Option<(usize, &str)> {
    let mut rest = trimmed;
    let mut depth = 0usize;
    while let Some(after) = rest.strip_prefix('>') {
        depth += 1;
        rest = after.strip_prefix(' ').unwrap_or(after);
        let peek = rest.trim_start();
        if peek.starts_with('>') {
            rest = peek;
        } else {
            break;
        }
    }
    if depth == 0 {
        None
    } else {
        Some((depth, rest.trim_start()))
    }
}

fn parse_footnote_def(trimmed: &str) -> Option<(String, String)> {
    let after = trimmed.strip_prefix("[^")?;
    let close = after.find("]:")?;
    let label = &after[..close];
    if label.is_empty()
        || label.len() > 64
        || label
            .chars()
            .any(|ch| ch.is_whitespace() || ch == '[' || ch == ']')
    {
        return None;
    }
    let body = after[close + 2..].trim_start().to_owned();
    Some((label.to_owned(), body))
}

pub(crate) fn is_thematic_break(line: &str) -> bool {
    let stripped = line.replace(' ', "");
    stripped.len() >= 3
        && (stripped.chars().all(|mark| mark == '-')
            || stripped.chars().all(|mark| mark == '*')
            || stripped.chars().all(|mark| mark == '_'))
}

pub(crate) fn parse_atx_heading(line: &str) -> Option<(u8, String)> {
    let hashes = line.chars().take_while(|mark| *mark == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &line[hashes..];
    // `#tag` is a word, not a heading. A heading has a space after its hashes.
    let text = rest.strip_prefix(' ')?;
    Some((
        hashes as u8,
        text.trim().trim_end_matches('#').trim().to_owned(),
    ))
}

/// The `-`, `*`, or `1.` at the head of a list item, with the text after it.
pub(crate) fn parse_list_marker(line: &str) -> Option<(String, String)> {
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(marker) {
            // A bullet, and deliberately not an `ICON_*`: it is punctuation
            // inside a line of prose rather than a pictogram standing in for a
            // word, so it has to come from the text face at the weight of the
            // words beside it. `the_typographic_marks_in_text_come_from_the_
            // text_face` is what holds that.
            //
            // A task list's `[ ]` is left in `rest` for `split_task_marker` to
            // take off, which is the one place that decision is made. This used
            // to argue that a checkbox is content rather than syntax and leave
            // the brackets in the text; the renderer had no box to draw at the
            // time, and that is the whole of the argument it was making.
            return Some(("•".to_owned(), rest.to_owned()));
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let rest = &line[digits..];
    let rest = rest
        .strip_prefix(". ")
        .or_else(|| rest.strip_prefix(") "))?;
    Some((format!("{}.", &line[..digits]), rest.to_owned()))
}

/// The `[ ]` or `[x]` at the head of a checklist item, and the text after it.
///
/// Agents write checklists constantly — a plan is a list of steps and a review
/// is a list of findings — so this is the one Markdown mark in this parser that
/// exists because of who writes the documents rather than because CommonMark
/// says so. It is deliberately strict: the brackets have to be at the head of
/// the item, hold exactly one of a space, an `x`, or an `X`, and be followed by
/// a space or by nothing. `[z] pick one` is a list item that starts with a
/// bracket, and `see [x](url)` is a link.
pub(crate) fn split_task_marker(text: &str) -> (Option<bool>, &str) {
    let Some(rest) = text.strip_prefix('[') else {
        return (None, text);
    };
    let mut marks = rest.chars();
    let ticked = match marks.next() {
        Some(' ') => false,
        Some('x' | 'X') => true,
        _ => return (None, text),
    };
    if marks.next() != Some(']') {
        return (None, text);
    }
    // Both marks consumed above are one byte, so the box is exactly two.
    let after = &rest[2..];
    match after.strip_prefix(' ') {
        Some(body) => (Some(ticked), body),
        // A box with nothing after it is still a box. An agent writing a
        // checklist a line at a time produces one every time.
        None if after.is_empty() => (Some(ticked), after),
        None => (None, text),
    }
}

pub(crate) fn is_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with('|')
        && trimmed.contains('-')
        && trimmed
            .chars()
            .all(|mark| matches!(mark, '|' | '-' | ':' | ' '))
}

/// Parse column alignments (`:---`, `:---:`, `---:`, `---`) from a Markdown
/// table separator line.
pub(crate) fn parse_table_alignments(line: &str) -> Vec<TableAlign> {
    parse_table_row(line)
        .into_iter()
        .map(|cell| {
            let trimmed = cell.trim();
            let left = trimmed.starts_with(':');
            let right = trimmed.ends_with(':');
            match (left, right) {
                (true, true) => TableAlign::Center,
                (true, false) => TableAlign::Left,
                (false, true) => TableAlign::Right,
                (false, false) => TableAlign::None,
            }
        })
        .collect()
}

/// Parse a `|`-delimited table row while preserving escaped `\|` inside cells.
pub(crate) fn parse_table_row(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let body = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut chars = body.chars().peekable();
    let mut ended_with_unescaped_pipe = false;

    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(&next) = chars.peek() {
                if next == '|' || next == '\\' {
                    current.push(next);
                    chars.next();
                    ended_with_unescaped_pipe = false;
                    continue;
                }
            }
        }
        if ch == '|' {
            cells.push(current.trim().to_owned());
            current.clear();
            ended_with_unescaped_pipe = true;
            continue;
        }
        ended_with_unescaped_pipe = false;
        current.push(ch);
    }
    if !(ended_with_unescaped_pipe && current.trim().is_empty()) {
        cells.push(current.trim().to_owned());
    }
    cells
}

fn skip_code_span(text: &str, pos: usize) -> Option<usize> {
    let rest = text.get(pos..)?;
    if !rest.starts_with('`') {
        return None;
    }
    let tick_len = rest.bytes().take_while(|&b| b == b'`').count();
    let mut i = pos + tick_len;
    let bytes = text.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'\n' || bytes[i] == b'\r' {
            return None;
        }
        if bytes[i] == b'`' {
            let run = text[i..].bytes().take_while(|&b| b == b'`').count();
            if run == tick_len {
                return Some(i + run);
            }
            i += run;
            continue;
        }
        i += text[i..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

fn find_closing_inline_marker(
    body: &str,
    marker: &str,
    check_underscore_after: bool,
) -> Option<usize> {
    let bytes = body.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1 + body[i + 1..].chars().next().map_or(1, char::len_utf8);
            continue;
        }
        if bytes[i] == b'`' {
            if let Some(after_code) = skip_code_span(body, i) {
                i = after_code;
                continue;
            }
        }
        if i > 0 && body[i..].starts_with(marker) {
            let after_ok = !check_underscore_after
                || !body[i + marker.len()..]
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_alphanumeric());
            if after_ok {
                return Some(i);
            }
        }
        i += body[i..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

fn find_double_dollar_end(body: &str) -> Option<usize> {
    let bytes = body.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1 + body[i + 1..].chars().next().map_or(1, char::len_utf8);
            continue;
        }
        if bytes[i] == b'\n' || bytes[i] == b'\r' {
            return None;
        }
        if bytes[i] == b'`' {
            if let Some(after_code) = skip_code_span(body, i) {
                i = after_code;
                continue;
            }
        }
        if body[i..].starts_with("$$") {
            return (i > 0).then_some(i);
        }
        i += body[i..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

fn find_inline_math_end(body: &str) -> Option<usize> {
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1 + body[i + 1..].chars().next().map_or(0, char::len_utf8);
            continue;
        }
        if bytes[i] == b'\n' || bytes[i] == b'\r' {
            return None;
        }
        if bytes[i] == b'`' {
            if let Some(after_code) = skip_code_span(body, i) {
                i = after_code;
                continue;
            }
        }
        if bytes[i] == b'$' {
            if i == 0 {
                return None;
            }
            let prev_ws = body[..i]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace);
            let next_digit = body[i + 1..]
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_digit());
            if !prev_ws && !next_digit {
                return Some(i);
            }
            // An unescaped `$` inside `$...$` that cannot close this span
            // (for example, `$50 (see $x$)` or `$5 and $10`) means the earlier
            // `$` was a literal currency sign rather than an open math delimiter.
            return None;
        }
        i += body[i..].chars().next().map(char::len_utf8).unwrap_or(1);
    }
    None
}

pub(crate) fn is_safe_markdown_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn find_closing_paren(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, ch) in text.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    return Some(idx);
                }
                depth -= 1;
            }
            '\n' | '\r' => return None,
            _ => {}
        }
    }
    None
}

fn parse_autolink_url(rest: &str, prev: Option<char>) -> Option<(usize, String)> {
    if let Some(after) = rest
        .strip_prefix("<https://")
        .or_else(|| rest.strip_prefix("<http://"))
    {
        let scheme_len = if rest.starts_with("<https://") {
            "https://".len()
        } else {
            "http://".len()
        };
        if let Some(close) = after.find('>') {
            let inside = &after[..close];
            if !inside.is_empty() && !inside.chars().any(char::is_whitespace) {
                let url = format!("{}{}", &rest[1..1 + scheme_len], inside);
                return Some((1 + scheme_len + close + 1, url));
            }
        }
    }

    let is_http = rest.starts_with("https://") || rest.starts_with("http://");
    if !is_http {
        return None;
    }
    if let Some(ch) = prev {
        if ch.is_ascii_alphanumeric() || matches!(ch, '/' | ':' | '=' | '_') {
            return None;
        }
    }
    let mut end = 0usize;
    for (idx, ch) in rest.char_indices() {
        if ch.is_whitespace() || !ch.is_ascii() || matches!(ch, '<' | '>' | '"' | '\'' | ']') {
            break;
        }
        end = idx + ch.len_utf8();
    }
    let mut candidate = &rest[..end];
    while let Some(last) = candidate.chars().next_back() {
        if matches!(last, '.' | ',' | ';' | ':' | '!' | '?') {
            candidate = &candidate[..candidate.len() - last.len_utf8()];
        } else if last == ')' {
            let opens = candidate.chars().filter(|c| *c == '(').count();
            let closes = candidate.chars().filter(|c| *c == ')').count();
            if closes > opens {
                candidate = &candidate[..candidate.len() - 1];
            } else {
                break;
            }
        } else {
            break;
        }
    }
    let min_len = if candidate.starts_with("https://") {
        "https://".len()
    } else {
        "http://".len()
    };
    if candidate.len() <= min_len {
        return None;
    }
    Some((candidate.len(), candidate.to_owned()))
}

/// Split a line into its inline runs.
///
/// Markers only count where they close: an unmatched `*` in prose is an
/// asterisk, and a lone backtick in a sentence about backticks stays one.
pub(crate) fn parse_markdown_spans(text: &str) -> Vec<MarkdownSpan> {
    let mut spans = Vec::new();
    let mut plain = String::new();
    let bytes = text.as_bytes();
    let mut index = 0;

    // Bitmask of inline opener families already known to have no closing
    // delimiter anywhere in the remaining suffix, turning pathological
    // unclosed input like `"*".repeat(50_000)` from O(N^2) into O(N).
    const NO_STRONG: u16 = 1 << 0;
    const NO_STRIKE: u16 = 1 << 1;
    const NO_CODE: u16 = 1 << 2;
    const NO_DDOLAR: u16 = 1 << 3;
    const NO_DOLAR: u16 = 1 << 4;
    const NO_STAR: u16 = 1 << 5;
    const NO_UNDER: u16 = 1 << 6;
    const NO_IMAGE: u16 = 1 << 7;
    const NO_FOOTNOTE: u16 = 1 << 8;
    const NO_LINK: u16 = 1 << 9;
    let mut no_more_close = 0u16;

    fn flush(plain: &mut String, spans: &mut Vec<MarkdownSpan>) {
        if !plain.is_empty() {
            spans.push(MarkdownSpan::Text(std::mem::take(plain)));
        }
    }

    while index < bytes.len() {
        let rest = &text[index..];
        let prev = text[..index].chars().next_back();

        if let Some(after_slash) = rest.strip_prefix('\\') {
            if let Some(escaped) = after_slash.chars().next() {
                if matches!(
                    escaped,
                    '\\' | '$' | '*' | '`' | '_' | '~' | '[' | ']' | '!' | '|'
                ) {
                    plain.push(escaped);
                    index += 1 + escaped.len_utf8();
                    continue;
                }
            }
        }
        if no_more_close & NO_STRONG == 0 {
            if let Some(body) = rest.strip_prefix("**") {
                if let Some(end) = find_closing_inline_marker(body, "**", false) {
                    flush(&mut plain, &mut spans);
                    spans.push(MarkdownSpan::Strong(body[..end].to_owned()));
                    index += 2 + end + 2;
                    continue;
                }
                no_more_close |= NO_STRONG;
            }
        }
        if no_more_close & NO_STRIKE == 0 {
            if let Some(body) = rest.strip_prefix("~~") {
                if let Some(end) = find_closing_inline_marker(body, "~~", false) {
                    flush(&mut plain, &mut spans);
                    spans.push(MarkdownSpan::Strike(body[..end].to_owned()));
                    index += 2 + end + 2;
                    continue;
                }
                no_more_close |= NO_STRIKE;
            }
        }
        if no_more_close & NO_CODE == 0 {
            if let Some(body) = rest.strip_prefix('`') {
                if let Some(end) = body.find('`') {
                    flush(&mut plain, &mut spans);
                    spans.push(MarkdownSpan::Code(body[..end].to_owned()));
                    index += 1 + end + 1;
                    continue;
                }
                no_more_close |= NO_CODE;
            }
        }
        if no_more_close & NO_DDOLAR == 0 {
            if let Some(body) = rest.strip_prefix("$$") {
                if let Some(end) = find_double_dollar_end(body) {
                    let inner = body[..end].trim();
                    if !inner.is_empty() {
                        flush(&mut plain, &mut spans);
                        spans.push(MarkdownSpan::MathInline(inner.to_owned()));
                        index += 2 + end + 2;
                        continue;
                    }
                } else {
                    no_more_close |= NO_DDOLAR;
                }
                plain.push_str("$$");
                index += 2;
                continue;
            }
        } else if rest.starts_with("$$") {
            plain.push_str("$$");
            index += 2;
            continue;
        }
        if no_more_close & NO_DOLAR == 0 {
            if let Some(body) = rest.strip_prefix('$') {
                let next_ws = body.chars().next().is_none_or(char::is_whitespace);
                let prev_digit = prev.is_some_and(|ch| ch.is_ascii_digit());
                if !next_ws && !prev_digit {
                    if let Some(end) = find_inline_math_end(body) {
                        flush(&mut plain, &mut spans);
                        spans.push(MarkdownSpan::MathInline(body[..end].to_owned()));
                        index += 1 + end + 1;
                        continue;
                    }
                    // Only cache when there is truly no later `$` at all.
                    if !body.contains('$') {
                        no_more_close |= NO_DOLAR;
                    }
                }
            }
        }
        if let Some(body) = rest.strip_prefix('*').or_else(|| rest.strip_prefix('_')) {
            let marker = &rest[..1];
            let bit = if marker == "*" { NO_STAR } else { NO_UNDER };
            let allow_underscore =
                marker != "_" || !prev.is_some_and(|ch| ch.is_ascii_alphanumeric());
            if allow_underscore && no_more_close & bit == 0 {
                if let Some(end) = find_closing_inline_marker(body, marker, marker == "_") {
                    flush(&mut plain, &mut spans);
                    spans.push(MarkdownSpan::Emphasis(body[..end].to_owned()));
                    index += 1 + end + 1;
                    continue;
                }
                if marker == "*" || !body.contains('_') {
                    no_more_close |= bit;
                }
            }
        }
        if no_more_close & NO_IMAGE == 0 {
            if let Some(body) = rest.strip_prefix("![") {
                if let Some(close) = body.find("](") {
                    if let Some(end) = find_closing_paren(&body[close + 2..]) {
                        flush(&mut plain, &mut spans);
                        let raw_target = body[close + 2..close + 2 + end].trim();
                        let url = raw_target
                            .split_once(" \"")
                            .or_else(|| raw_target.split_once(" '"))
                            .map_or(raw_target, |(u, _)| u.trim());
                        spans.push(MarkdownSpan::Image {
                            alt: body[..close].to_owned(),
                            url: url.to_owned(),
                        });
                        index += 2 + close + 2 + end + 1;
                        continue;
                    }
                } else {
                    no_more_close |= NO_IMAGE;
                }
            }
        }
        if no_more_close & NO_FOOTNOTE == 0 {
            if let Some(body) = rest.strip_prefix("[^") {
                if let Some(close) = body.find(']') {
                    let label = &body[..close];
                    let after = &body[close + 1..];
                    if !label.is_empty()
                        && label.len() <= 64
                        && !label.chars().any(char::is_whitespace)
                        && !after.starts_with('(')
                    {
                        flush(&mut plain, &mut spans);
                        spans.push(MarkdownSpan::FootnoteRef(label.to_owned()));
                        index += 2 + close + 1;
                        continue;
                    }
                } else {
                    no_more_close |= NO_FOOTNOTE;
                }
            }
        }
        if no_more_close & NO_LINK == 0 {
            if let Some(body) = rest.strip_prefix('[') {
                if let Some(close) = body.find("](") {
                    if let Some(end) = find_closing_paren(&body[close + 2..]) {
                        flush(&mut plain, &mut spans);
                        let raw_target = body[close + 2..close + 2 + end].trim();
                        let url = raw_target
                            .split_once(" \"")
                            .or_else(|| raw_target.split_once(" '"))
                            .map_or(raw_target, |(u, _)| u.trim());
                        spans.push(MarkdownSpan::Link {
                            text: body[..close].to_owned(),
                            url: url.to_owned(),
                        });
                        index += 1 + close + 2 + end + 1;
                        continue;
                    }
                } else {
                    no_more_close |= NO_LINK;
                }
            }
        }
        if let Some((consumed, url)) = parse_autolink_url(rest, prev) {
            flush(&mut plain, &mut spans);
            spans.push(MarkdownSpan::Link {
                text: url.clone(),
                url,
            });
            index += consumed;
            continue;
        }
        let width = rest.chars().next().map(char::len_utf8).unwrap_or(1);
        plain.push_str(&rest[..width]);
        index += width;
    }
    flush(&mut plain, &mut spans);
    spans
}
