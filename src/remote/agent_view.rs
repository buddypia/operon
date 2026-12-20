//! Secret redaction and structured CLI-agent screen digests for mobile remote
//! control.
//!
//! Runs on the Mac host before any frame leaves over E2EE:
//! - `redact_remote_secrets` masks high-confidence tokens, API keys, JWTs,
//!   PEM private keys, and sensitive `KEY=VALUE` assignments while keeping
//!   ANSI SGR color sequences intact.
//! - `extract_agent_digest` turns a raw tmux pane into structured conversation
//!   turns, an actionable approval/choice prompt card, and a 1-line waiting
//!   summary so iOS can display a clean hybrid UI and a cross-project Waiting
//!   Inbox without forcing the user to squint at wrapped terminal text.

use crate::prelude::*;
use crate::{
    append_wrapped_fragment, classify_screen_line, cli_provider_for_agent, composer_start,
    is_agent_working, is_numbered_choice, is_screen_rule, screen_grammar, strip_ansi_codes,
    ScreenLine, ScreenRole,
};

const MAX_DIGEST_MESSAGES: usize = 8;
const MAX_MESSAGE_CHARS: usize = 1_200;
const MAX_PROMPT_DETAIL_LINES: usize = 6;
const MAX_PROMPT_DETAIL_CHARS: usize = 600;
const MAX_SUMMARY_CHARS: usize = 140;
const REDACTED: &str = "[REDACTED]";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AgentMessageDto {
    pub(crate) role: String,
    pub(crate) text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PromptOptionDto {
    pub(crate) index: u8,
    pub(crate) label: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) selected: bool,
    /// Symbolic action understood by `SendApproval` (e.g. `"digit_1"`,
    /// `"approve"`, `"deny"`), so options work even in `ChatAndApprove` mode.
    pub(crate) action: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PendingPromptDto {
    pub(crate) title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) detail: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) options: Vec<PromptOptionDto>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AgentDigestDto {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) messages: Vec<AgentMessageDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pending_prompt: Option<PendingPromptDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) activity_line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) waiting_summary: Option<String>,
}

impl AgentDigestDto {
    pub(crate) fn is_empty(&self) -> bool {
        self.messages.is_empty()
            && self.pending_prompt.is_none()
            && self.activity_line.is_none()
            && self.waiting_summary.is_none()
    }
}

/// Mask high-confidence secrets in terminal output or text previews before they
/// leave the Mac host. ANSI escape sequences are preserved untouched.
pub(crate) fn redact_remote_secrets(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    let without_pem = redact_pem_blocks(input);
    let mut out = String::with_capacity(without_pem.len());
    for (idx, line) in without_pem.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&redact_line(line));
    }
    out
}

fn redact_pem_blocks(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("-----BEGIN ") {
        let after_begin = &rest[start..];
        let Some(header_end) = after_begin.find("-----") else {
            break;
        };
        let after_marker = &after_begin[header_end + 5..];
        let Some(header_close) = after_marker.find("-----") else {
            break;
        };
        let header = &after_begin[..header_end + 5 + header_close + 5];
        if !header.contains("PRIVATE KEY") {
            let advance = start + header.len();
            out.push_str(&rest[..advance]);
            rest = &rest[advance..];
            continue;
        }
        out.push_str(&rest[..start]);
        out.push_str("[REDACTED_PRIVATE_KEY]");
        if let Some(end_idx) = after_begin.find("-----END ") {
            let tail = &after_begin[end_idx + 9..];
            if let Some(end_close) = tail.find("-----") {
                rest = &tail[end_close + 5..];
                continue;
            }
        }
        // Unterminated private key block: mask the remainder of the frame.
        return out;
    }
    out.push_str(rest);
    out
}

fn redact_line(line: &str) -> String {
    let after_env = redact_env_assignment_in_line(line);
    let after_url = redact_url_passwords(&after_env);
    redact_inline_tokens(&after_url)
}

/// `scheme://user:password@host` to `scheme://user:***@host`, for every URL
/// in the line: a database or registry URL carries its password in plain
/// sight. A URL with no password (`https://user@host`, `https://host:443`) is
/// left as it is.
fn redact_url_passwords(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(scheme_end) = rest.find("://") {
        let authority_start = scheme_end + 3;
        out.push_str(&rest[..authority_start]);
        let after = &rest[authority_start..];
        let authority_end = after
            .find(|c: char| matches!(c, '/' | '?' | '#' | '\x1b' | '"' | '\'') || c.is_whitespace())
            .unwrap_or(after.len());
        let authority = &after[..authority_end];
        match authority.rfind('@') {
            Some(at) => match authority[..at].split_once(':') {
                Some((user, password)) if !password.is_empty() && password != REDACTED => {
                    out.push_str(user);
                    out.push(':');
                    out.push_str(REDACTED);
                    out.push_str(&authority[at..]);
                }
                _ => out.push_str(authority),
            },
            None => out.push_str(authority),
        }
        rest = &after[authority_end..];
    }
    out.push_str(rest);
    out
}

fn redact_env_assignment_in_line(line: &str) -> String {
    // Handle optional leading `export ` or whitespace; skip ANSI prefixes.
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b {
            i = skip_ansi_sequence(bytes, i);
            continue;
        }
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        break;
    }
    let trimmed_start = &line[i..];
    let after_export = trimmed_start
        .strip_prefix("export ")
        .map(|s| s.trim_start())
        .unwrap_or(trimmed_start);
    let offset = line.len() - after_export.len();
    let Some(eq_rel) = after_export.find('=') else {
        return line.to_owned();
    };
    let key = after_export[..eq_rel].trim();
    if !is_sensitive_env_key(key) {
        return line.to_owned();
    }
    let val_start = offset + eq_rel + 1;
    let raw_val = &line[val_start..];
    let val_trimmed = raw_val.trim();
    if val_trimmed.is_empty() {
        return line.to_owned();
    }
    let (quote, inner, suffix) = extract_env_value(val_trimmed);
    if !looks_like_secret_value(inner) {
        return line.to_owned();
    }
    let mut result = String::with_capacity(line.len());
    result.push_str(&line[..val_start]);
    if let Some(q) = quote {
        result.push(q);
        result.push_str(REDACTED);
        result.push(q);
    } else {
        result.push_str(REDACTED);
    }
    result.push_str(suffix);
    result
}

fn is_sensitive_env_key(key: &str) -> bool {
    if key.is_empty()
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return false;
    }
    let upper = key.to_ascii_uppercase();
    const SUFFIXES: &[&str] = &[
        "_API_KEY",
        "_SECRET",
        "_SECRET_KEY",
        "_ACCESS_KEY",
        "_PRIVATE_KEY",
        "_TOKEN",
        "_PASSWORD",
        "_PASSWD",
        "_AUTH_TOKEN",
        "_CLIENT_SECRET",
    ];
    const EXACT: &[&str] = &[
        "API_KEY",
        "SECRET",
        "SECRET_KEY",
        "TOKEN",
        "PASSWORD",
        "PASSWD",
        "ACCESS_TOKEN",
        "REFRESH_TOKEN",
        "AUTH_TOKEN",
    ];
    EXACT.contains(&upper.as_str()) || SUFFIXES.iter().any(|suffix| upper.ends_with(suffix))
}

fn extract_env_value(val: &str) -> (Option<char>, &str, &str) {
    let mut chars = val.chars();
    if let Some(first @ ('"' | '\'')) = chars.next() {
        let rest = chars.as_str();
        if let Some(end) = rest.find(first) {
            return (Some(first), &rest[..end], &rest[end + 1..]);
        }
        return (Some(first), rest, "");
    }
    // Unquoted: stop at whitespace or ANSI ESC.
    let end = val
        .find(|c: char| c.is_whitespace() || c == '\x1b')
        .unwrap_or(val.len());
    (None, &val[..end], &val[end..])
}

fn looks_like_secret_value(val: &str) -> bool {
    let trimmed = val.trim();
    if trimmed.len() < 8 {
        return false;
    }
    if trimmed == REDACTED
        || trimmed.starts_with('$')
        || trimmed.starts_with('<')
        || trimmed.starts_with('[')
        || trimmed.chars().all(|c| c == '*' || c == '.' || c == 'x')
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    !matches!(
        lower.as_str(),
        "placeholder" | "changeme" | "your_api_key" | "your-api-key" | "example" | "redacted"
    )
}

fn redact_inline_tokens(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < bytes.len() {
        // Preserve ANSI escape sequences verbatim.
        if bytes[i] == 0x1b {
            let next = skip_ansi_sequence(bytes, i);
            out.push_str(&line[i..next]);
            i = next;
            continue;
        }

        // Check `Bearer <token>` (case-insensitive).
        if let Some(after_bearer) = match_bearer_prefix(line, i) {
            let tok_end = scan_token_end(bytes, after_bearer);
            if tok_end.saturating_sub(after_bearer) >= 16 {
                out.push_str(&line[i..after_bearer]);
                out.push_str(REDACTED);
                i = tok_end;
                continue;
            }
        }

        // Token boundary: only match prefixed keys at start of line or after non-alnum.
        let at_boundary = i == 0 || !is_word_byte(bytes[i - 1]);
        if at_boundary {
            if let Some(end) = match_known_secret_prefix(line, i) {
                out.push_str(REDACTED);
                i = end;
                continue;
            }
            if let Some(end) = match_jwt(line, i) {
                out.push_str(REDACTED);
                i = end;
                continue;
            }
        }

        let ch = line[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn skip_ansi_sequence(bytes: &[u8], start: usize) -> usize {
    if start + 1 >= bytes.len() {
        return bytes.len();
    }
    match bytes[start + 1] {
        b'[' => {
            let mut j = start + 2;
            while j < bytes.len() {
                let b = bytes[j];
                j += 1;
                if (0x40..=0x7E).contains(&b) {
                    break;
                }
            }
            j
        }
        b']' => {
            let mut j = start + 2;
            while j < bytes.len() {
                if bytes[j] == 0x07 {
                    return j + 1;
                }
                if bytes[j] == 0x1b && j + 1 < bytes.len() && bytes[j + 1] == b'\\' {
                    return j + 2;
                }
                j += 1;
            }
            bytes.len()
        }
        _ => (start + 2).min(bytes.len()),
    }
}

fn match_bearer_prefix(line: &str, i: usize) -> Option<usize> {
    let slice = line.get(i..i + 7)?;
    if !slice.eq_ignore_ascii_case("bearer ") {
        return None;
    }
    if i > 0 && is_word_byte(line.as_bytes()[i - 1]) {
        return None;
    }
    let mut j = i + 7;
    let bytes = line.as_bytes();
    while j < bytes.len() && bytes[j] == b' ' {
        j += 1;
    }
    Some(j)
}

fn match_known_secret_prefix(line: &str, i: usize) -> Option<usize> {
    let rest = &line[i..];
    let bytes = line.as_bytes();
    const PREFIXES: &[(&str, usize)] = &[
        ("sk-ant-", 16),
        ("sk-proj-", 16),
        ("sk-live-", 16),
        // Stripe secret, restricted and webhook signing keys, live and test.
        ("sk_live_", 16),
        ("sk_test_", 16),
        ("rk_live_", 16),
        ("rk_test_", 16),
        ("whsec_", 16),
        ("github_pat_", 16),
        ("ghp_", 16),
        ("gho_", 16),
        ("ghu_", 16),
        ("ghs_", 16),
        ("ghr_", 16),
        ("glpat-", 16),
        ("xoxb-", 16),
        ("xoxp-", 16),
        ("xoxa-", 16),
        ("xoxr-", 16),
        ("xoxs-", 16),
        ("xapp-", 16),
        ("AIza", 30),
        // Google OAuth access tokens and client secrets.
        ("ya29.", 20),
        ("GOCSPX-", 16),
        ("npm_", 20),
        ("hf_", 20),
        ("pypi-", 16),
        ("SG.", 20),
        ("shpat_", 16),
        ("shpss_", 16),
        ("sbp_", 16),
        ("dop_v1_", 16),
        ("lin_api_", 16),
        ("PMAK-", 16),
        ("AGE-SECRET-KEY-1", 16),
        ("sk-", 24),
    ];
    for &(prefix, min_tail) in PREFIXES {
        if rest.starts_with(prefix) {
            let tail_start = i + prefix.len();
            let end = scan_token_end(bytes, tail_start);
            if end.saturating_sub(tail_start) >= min_tail {
                return Some(end);
            }
        }
    }
    // AWS access key ID, long-lived (`AKIA`) or temporary (`ASIA`), + 16
    // uppercase ASCII alphanumerics.
    if (rest.starts_with("AKIA") || rest.starts_with("ASIA")) && rest.len() >= 20 {
        let end = i + 20;
        if bytes[i + 4..end]
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            && (end == bytes.len() || !is_word_byte(bytes[end]))
        {
            return Some(end);
        }
    }
    None
}

fn match_jwt(line: &str, i: usize) -> Option<usize> {
    if !line[i..].starts_with("eyJ") {
        return None;
    }
    let bytes = line.as_bytes();
    let end = scan_token_end(bytes, i);
    let token = &line[i..end];
    if token.len() < 36 {
        return None;
    }
    let mut parts = token.split('.');
    let p1 = parts.next()?;
    let p2 = parts.next()?;
    let p3 = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if p1.len() >= 10 && p2.len() >= 10 && p3.len() >= 10 && p2.starts_with("eyJ") {
        return Some(end);
    }
    None
}

fn scan_token_end(bytes: &[u8], start: usize) -> usize {
    let mut j = start;
    while j < bytes.len() && is_token_byte(bytes[j]) {
        j += 1;
    }
    j
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'+' | b'/' | b'=' | b'~')
}

// MARK: - Structured CLI Agent Screen Digest

/// Extract a structured mobile-friendly digest from a session's tmux screen.
///
/// The input `screen` should already have secrets redacted when redaction is
/// enabled.
pub(crate) fn extract_agent_digest(
    agent: &str,
    state: &str,
    raw_screen: &str,
) -> Option<AgentDigestDto> {
    let plain = strip_ansi_codes(raw_screen);
    let lines: Vec<&str> = plain.lines().map(str::trim_end).collect();
    if lines.is_empty() {
        return None;
    }

    let messages = extract_messages(agent, &lines);
    let pending_prompt = extract_pending_prompt(&lines, state);
    let activity_line = extract_activity_line(&lines, state);
    let waiting_summary = build_waiting_summary(state, pending_prompt.as_ref(), &messages);

    let digest = AgentDigestDto {
        messages,
        pending_prompt,
        activity_line,
        waiting_summary,
    };
    if digest.is_empty() {
        None
    } else {
        Some(digest)
    }
}

fn extract_messages(agent: &str, lines: &[&str]) -> Vec<AgentMessageDto> {
    let Some(grammar) = cli_provider_for_agent(agent).map(screen_grammar) else {
        return Vec::new();
    };
    let mut raw_messages: Vec<(ScreenRole, String)> = Vec::new();
    let mut open = false;
    let limit = composer_start(lines, grammar).min(lines.len());
    for line in &lines[..limit] {
        match classify_screen_line(line, grammar, open) {
            ScreenLine::Opens(role, text) => {
                raw_messages.push((role, text.to_owned()));
                open = true;
            }
            ScreenLine::Continues(text) => {
                if let Some((_, body)) = raw_messages.last_mut() {
                    append_wrapped_fragment(body, text);
                }
            }
            ScreenLine::Ends => open = false,
        }
    }
    let start = raw_messages.len().saturating_sub(MAX_DIGEST_MESSAGES);
    raw_messages
        .into_iter()
        .skip(start)
        .filter_map(|(role, body)| {
            let trimmed = body.trim();
            if trimmed.is_empty() {
                return None;
            }
            Some(AgentMessageDto {
                role: match role {
                    ScreenRole::Request => "user".to_owned(),
                    ScreenRole::Reply => "assistant".to_owned(),
                },
                text: truncate_chars(trimmed, MAX_MESSAGE_CHARS),
            })
        })
        .collect()
}

fn extract_pending_prompt(lines: &[&str], state: &str) -> Option<PendingPromptDto> {
    // Scan only the visible tail (bottom ~45 lines) where CLI prompts live.
    let window_start = lines.len().saturating_sub(45);
    let tail = &lines[window_start..];

    if let Some(prompt) = extract_numbered_menu_prompt(tail) {
        return Some(prompt);
    }
    if state.eq_ignore_ascii_case("waiting") || state.eq_ignore_ascii_case("blocked") {
        if let Some(prompt) = extract_yes_no_prompt(tail) {
            return Some(prompt);
        }
    }
    None
}

fn extract_numbered_menu_prompt(tail: &[&str]) -> Option<PendingPromptDto> {
    // Find the lowest contiguous block of numbered options (e.g. `❯ 1. Yes`, `2. No`).
    let mut parsed: Vec<(usize, PromptOptionDto)> = Vec::new();
    for (idx, line) in tail.iter().enumerate() {
        if let Some(opt) = parse_numbered_option(line) {
            parsed.push((idx, opt));
        }
    }
    if parsed.len() < 2 {
        return None;
    }

    // Walk backwards from the bottom-most numbered option to collect the active menu.
    let mut block: Vec<(usize, PromptOptionDto)> = Vec::new();
    for item in parsed.into_iter().rev() {
        if let Some((prev_idx, _)) = block.last() {
            // Allow at most 2 blank/subtext lines between options.
            if prev_idx.saturating_sub(item.0) > 3 {
                break;
            }
        }
        block.push(item);
    }
    block.reverse();

    // Must start at option 1 and have at least 2 options in ascending order.
    if block.len() < 2 || block[0].1.index != 1 {
        return None;
    }
    for pair in block.windows(2) {
        if pair[1].1.index != pair[0].1.index + 1 {
            return None;
        }
    }
    // Cap at 4 options to keep wire actions bounded (`digit_1`..`digit_4`).
    block.truncate(4);

    let first_option_idx = block[0].0;
    let (title, detail) = extract_prompt_context(tail, first_option_idx);
    let options = block.into_iter().map(|(_, opt)| opt).collect();
    Some(PendingPromptDto {
        title,
        detail,
        options,
    })
}

fn parse_numbered_option(line: &str) -> Option<PromptOptionDto> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut selected = false;
    let rest = if let Some(after) = strip_selection_cursor(trimmed) {
        selected = true;
        after
    } else {
        trimmed
    };
    if !is_numbered_choice(rest) {
        return None;
    }
    let dot_pos = rest.find('.')?;
    let num: u8 = rest[..dot_pos].parse().ok()?;
    if !(1..=4).contains(&num) {
        return None;
    }
    let label = rest[dot_pos + 1..].trim();
    if label.is_empty() {
        return None;
    }
    let action = match num {
        1 => "digit_1",
        2 => "digit_2",
        3 => "digit_3",
        4 => "digit_4",
        _ => return None,
    };
    Some(PromptOptionDto {
        index: num,
        label: truncate_chars(label, 100),
        selected,
        action: action.to_owned(),
    })
}

fn strip_selection_cursor(trimmed: &str) -> Option<&str> {
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if matches!(first, '❯' | '›' | '>' | '●' | '▸') {
        Some(chars.as_str().trim_start())
    } else {
        None
    }
}

fn extract_prompt_context(tail: &[&str], first_option_idx: usize) -> (String, Option<String>) {
    let mut context_lines: Vec<String> = Vec::new();
    let mut idx = first_option_idx;
    while idx > 0 && context_lines.len() < MAX_PROMPT_DETAIL_LINES + 2 {
        idx -= 1;
        let trimmed = tail[idx].trim();
        if trimmed.is_empty() {
            if !context_lines.is_empty() {
                break;
            }
            continue;
        }
        if is_screen_rule(trimmed) || is_box_border(trimmed) {
            if !context_lines.is_empty() {
                break;
            }
            continue;
        }
        let cleaned = strip_box_sides(trimmed);
        if !cleaned.is_empty() {
            context_lines.push(cleaned);
        }
    }
    context_lines.reverse();
    if context_lines.is_empty() {
        return (crate::tr("承認・選択待ち").to_owned(), None);
    }
    // If the last context line looks like a question (ends with `?` / `？` / `:`),
    // use it as the title and the preceding lines as detail (e.g. Bash command).
    let title_at_end = context_lines.len() > 1
        && context_lines
            .last()
            .is_some_and(|l| l.ends_with('?') || l.ends_with('？') || l.ends_with(':'));
    let (title, detail_lines) = if title_at_end {
        let t = context_lines.pop().unwrap_or_default();
        (t, context_lines)
    } else {
        let t = context_lines.remove(0);
        (t, context_lines)
    };
    let detail = if detail_lines.is_empty() {
        None
    } else {
        let joined = detail_lines
            .into_iter()
            .take(MAX_PROMPT_DETAIL_LINES)
            .collect::<Vec<_>>()
            .join("\n");
        Some(truncate_chars(&joined, MAX_PROMPT_DETAIL_CHARS))
    };
    (truncate_chars(&title, 140), detail)
}

fn extract_yes_no_prompt(tail: &[&str]) -> Option<PendingPromptDto> {
    let check_start = tail.len().saturating_sub(12);
    for (rel_idx, line) in tail[check_start..].iter().enumerate().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        let is_yn = lower.contains("(y/n)")
            || lower.contains("[y/n]")
            || lower.contains("(yes/no)")
            || lower.contains("[yes/no]");
        if is_yn {
            let abs_idx = check_start + rel_idx;
            let (_, detail) = extract_prompt_context(tail, abs_idx);
            return Some(PendingPromptDto {
                title: truncate_chars(trimmed, 140),
                detail,
                options: vec![
                    PromptOptionDto {
                        index: 1,
                        label: crate::tr("承認 (y)").to_owned(),
                        selected: true,
                        action: "approve".to_owned(),
                    },
                    PromptOptionDto {
                        index: 2,
                        label: crate::tr("拒否 (n)").to_owned(),
                        selected: false,
                        action: "deny".to_owned(),
                    },
                ],
            });
        }
    }
    None
}

fn extract_activity_line(lines: &[&str], state: &str) -> Option<String> {
    if !state.eq_ignore_ascii_case("working") {
        return None;
    }
    let start = lines.len().saturating_sub(16);
    for line in lines[start..].iter().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() || is_screen_rule(trimmed) {
            continue;
        }
        if is_agent_working(trimmed) {
            return Some(truncate_chars(trimmed, MAX_SUMMARY_CHARS));
        }
    }
    None
}

fn build_waiting_summary(
    state: &str,
    pending_prompt: Option<&PendingPromptDto>,
    messages: &[AgentMessageDto],
) -> Option<String> {
    if let Some(prompt) = pending_prompt {
        if let Some(detail) = &prompt.detail {
            if let Some(first_detail) = detail.lines().map(str::trim).find(|l| !l.is_empty()) {
                return Some(truncate_chars(
                    &format!("{} — {}", prompt.title, first_detail),
                    MAX_SUMMARY_CHARS,
                ));
            }
        }
        return Some(truncate_chars(&prompt.title, MAX_SUMMARY_CHARS));
    }
    if state.eq_ignore_ascii_case("waiting") {
        if let Some(last_assistant) = messages.iter().rev().find(|m| m.role == "assistant") {
            return Some(truncate_chars(&last_assistant.text, MAX_SUMMARY_CHARS));
        }
    }
    None
}

fn is_box_border(trimmed: &str) -> bool {
    !trimmed.is_empty()
        && trimmed.chars().all(|c| {
            matches!(
                c,
                '╭' | '╮' | '╰' | '╯' | '┌' | '┐' | '└' | '┘' | '─' | '━' | '═'
            )
        })
}

fn strip_box_sides(trimmed: &str) -> String {
    let s = trimmed
        .trim_start_matches(['│', '┃', '║'])
        .trim_end_matches(['│', '┃', '║'])
        .trim();
    s.to_owned()
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}
