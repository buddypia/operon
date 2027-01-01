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

use crate::models::TerminalInput;
use crate::prelude::*;
use crate::remote::protocol::ApprovalAction;
use crate::{
    append_wrapped_fragment, classify_screen_line, cli_provider_for_agent, composer_start,
    is_agent_input_prompt, is_agent_working, is_numbered_choice, is_screen_rule, screen_grammar,
    strip_ansi_codes, ScreenLine, ScreenRole,
};

const MAX_DIGEST_MESSAGES: usize = 8;
const MAX_MESSAGE_CHARS: usize = 1_200;
const MAX_PROMPT_ROWS: usize = 45;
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
    let without_pem: std::borrow::Cow<'_, str> = if input.contains("-----BEGIN ") {
        std::borrow::Cow::Owned(redact_pem_blocks(input))
    } else {
        std::borrow::Cow::Borrowed(input)
    };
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

fn line_may_contain_secret(line: &str) -> bool {
    let bytes = line.as_bytes();
    if bytes.iter().any(|&b| b == b'=' || b == b':') {
        return true;
    }
    const NEEDLES: &[&str] = &[
        "eyJ",
        "AKIA",
        "ASIA",
        "AIza",
        "SG.",
        "sk-",
        "sk_",
        "rk_",
        "whsec_",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "glpat-",
        "xox",
        "xapp-",
        "gsk_",
        "pplx-",
        "xai-",
        "dop_v1_",
        "sbp_",
        "ya29.",
        "GOCSPX-",
        "npm_",
        "hf_",
        "pypi-",
        "shpat_",
        "shpss_",
        "lin_api_",
        "PMAK-",
        "AGE-SECRET-KEY-1",
    ];
    NEEDLES.iter().any(|n| line.contains(n))
        || line.contains("bearer")
        || line.contains("Bearer")
        || line.contains("BEARER")
        || line.contains("basic")
        || line.contains("Basic")
        || line.contains("BASIC")
}

fn redact_line(line: &str) -> std::borrow::Cow<'_, str> {
    if !line_may_contain_secret(line) {
        return std::borrow::Cow::Borrowed(line);
    }
    let after_env = redact_env_assignments_in_line(line);
    let after_kv = redact_structured_kv_in_line(&after_env);
    let after_inline = redact_inline_tokens(&after_kv);
    if after_inline == line {
        std::borrow::Cow::Borrowed(line)
    } else {
        std::borrow::Cow::Owned(after_inline)
    }
}

fn redact_env_assignments_in_line(line: &str) -> std::borrow::Cow<'_, str> {
    if !line.contains('=') {
        return std::borrow::Cow::Borrowed(line);
    }
    let bytes = line.as_bytes();
    let mut out: Option<String> = None;
    let mut last_copied = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 0x1b {
            i = skip_ansi_sequence(bytes, i);
            continue;
        }
        if bytes[i] == b'=' {
            // Walk backward to find the identifier before `=`.
            let mut k_end = i;
            while k_end > 0 && bytes[k_end - 1] == b' ' {
                k_end -= 1;
            }
            let mut k_start = k_end;
            while k_start > 0
                && (bytes[k_start - 1].is_ascii_alphanumeric()
                    || bytes[k_start - 1] == b'_'
                    || bytes[k_start - 1] == b'-')
            {
                k_start -= 1;
            }
            let key = &line[k_start..k_end];
            let valid_boundary = k_start == 0 || !is_word_byte(bytes[k_start - 1]);
            if valid_boundary && is_sensitive_env_key(key) {
                let mut val_start = i + 1;
                while val_start < bytes.len() && bytes[val_start] == b' ' {
                    val_start += 1;
                }
                if val_start < bytes.len() {
                    let (quote, inner, consumed_len) = extract_env_value_span(&line[val_start..]);
                    if looks_like_secret_value(inner) {
                        let buf = out.get_or_insert_with(|| String::with_capacity(line.len()));
                        buf.push_str(&line[last_copied..val_start]);
                        if let Some(q) = quote {
                            buf.push(q);
                            buf.push_str(REDACTED);
                            buf.push(q);
                        } else {
                            buf.push_str(REDACTED);
                        }
                        last_copied = val_start + consumed_len;
                        i = last_copied;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    match out {
        Some(mut buf) => {
            buf.push_str(&line[last_copied..]);
            std::borrow::Cow::Owned(buf)
        }
        None => std::borrow::Cow::Borrowed(line),
    }
}

fn redact_structured_kv_in_line(line: &str) -> std::borrow::Cow<'_, str> {
    if !line.contains(':') {
        return std::borrow::Cow::Borrowed(line);
    }
    let bytes = line.as_bytes();
    let mut out: Option<String> = None;
    let mut last_copied = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 0x1b {
            i = skip_ansi_sequence(bytes, i);
            continue;
        }
        if bytes[i] == b':' {
            // Skip `://` URL schemes.
            if line[i..].starts_with("://") {
                i += 3;
                continue;
            }
            let mut k_end = i;
            while k_end > 0 && bytes[k_end - 1].is_ascii_whitespace() {
                k_end -= 1;
            }
            let key_quoted = k_end > 0 && matches!(bytes[k_end - 1], b'"' | b'\'');
            if key_quoted {
                k_end -= 1;
            }
            let mut k_start = k_end;
            while k_start > 0
                && (bytes[k_start - 1].is_ascii_alphanumeric()
                    || bytes[k_start - 1] == b'_'
                    || bytes[k_start - 1] == b'-')
            {
                k_start -= 1;
            }
            let key = &line[k_start..k_end];
            let lower_key = key.to_ascii_lowercase();
            let is_http_secret_header = matches!(
                lower_key.as_str(),
                "authorization"
                    | "proxy-authorization"
                    | "x-api-key"
                    | "x-operon-relay-token"
                    | "cookie"
                    | "set-cookie"
            );
            let is_sensitive_kv = is_http_secret_header || is_sensitive_env_key(key);
            if is_sensitive_kv {
                let mut val_start = i + 1;
                while val_start < bytes.len() && bytes[val_start].is_ascii_whitespace() {
                    val_start += 1;
                }
                if val_start < bytes.len() {
                    let tail = &line[val_start..];
                    if is_http_secret_header {
                        // For `Authorization: Basic <val>` or `Token <val>`, preserve the scheme word.
                        let (prefix_len, secret_rest) =
                            if lower_key == "authorization" || lower_key == "proxy-authorization" {
                                if let Some(sp) = tail.find(' ') {
                                    let scheme = &tail[..sp];
                                    if scheme.eq_ignore_ascii_case("basic")
                                        || scheme.eq_ignore_ascii_case("bearer")
                                        || scheme.eq_ignore_ascii_case("token")
                                        || scheme.eq_ignore_ascii_case("digest")
                                    {
                                        (sp + 1, &tail[sp + 1..])
                                    } else {
                                        (0, tail)
                                    }
                                } else {
                                    (0, tail)
                                }
                            } else {
                                (0, tail)
                            };
                        let val_end_rel = secret_rest
                            .find(|c: char| {
                                c == '\x1b' || c == '"' || c == '\'' || c == '\r' || c == '\n'
                            })
                            .unwrap_or(secret_rest.len());
                        let secret_val = secret_rest[..val_end_rel].trim_end();
                        if !secret_val.is_empty() && secret_val != REDACTED {
                            let buf = out.get_or_insert_with(|| String::with_capacity(line.len()));
                            buf.push_str(&line[last_copied..val_start + prefix_len]);
                            buf.push_str(REDACTED);
                            last_copied = val_start + prefix_len + secret_val.len();
                            i = last_copied;
                            continue;
                        }
                    } else {
                        let (quote, inner, consumed_len) = extract_env_value_span(tail);
                        let trimmed_inner = inner.trim_end_matches([',', '}', ']']);
                        let trim_diff = inner.len() - trimmed_inner.len();
                        if looks_like_secret_value(trimmed_inner) {
                            let buf = out.get_or_insert_with(|| String::with_capacity(line.len()));
                            buf.push_str(&line[last_copied..val_start]);
                            if let Some(q) = quote {
                                buf.push(q);
                                buf.push_str(REDACTED);
                                buf.push(q);
                                last_copied = val_start + consumed_len;
                            } else {
                                buf.push_str(REDACTED);
                                last_copied = val_start + consumed_len - trim_diff;
                            }
                            i = last_copied;
                            continue;
                        }
                    }
                }
            }
        }
        i += 1;
    }
    match out {
        Some(mut buf) => {
            buf.push_str(&line[last_copied..]);
            std::borrow::Cow::Owned(buf)
        }
        None => std::borrow::Cow::Borrowed(line),
    }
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
        "_SIGNING_KEY",
        "_ENCRYPTION_KEY",
        "_SERVICE_ROLE_KEY",
        "_TOKEN",
        "_PASSWORD",
        "_PASSWD",
        "_PASS",
        "_AUTH_TOKEN",
        "_CLIENT_SECRET",
        "_DEPLOY_TOKEN",
    ];
    const EXACT: &[&str] = &[
        "API_KEY",
        "SECRET",
        "SECRET_KEY",
        "TOKEN",
        "PASSWORD",
        "PASSWD",
        "PGPASSWORD",
        "DB_PASS",
        "MYSQL_PWD",
        "ACCESS_TOKEN",
        "REFRESH_TOKEN",
        "AUTH_TOKEN",
        "HOST_TOKEN",
        "SIGNING_KEY",
        "SIGNING_KEY_B64",
        "RELAY_DEPLOY_TOKEN",
        "PRIVATE_KEY",
        "ENCRYPTION_KEY",
        "SERVICE_ROLE_KEY",
        "CLIENT_SECRET",
    ];
    EXACT.contains(&upper.as_str()) || SUFFIXES.iter().any(|suffix| upper.ends_with(suffix))
}

fn extract_env_value_span(val: &str) -> (Option<char>, &str, usize) {
    let mut chars = val.chars();
    if let Some(first @ ('"' | '\'')) = chars.next() {
        let rest = chars.as_str();
        let bytes = rest.as_bytes();
        let mut j = 0;
        while j < bytes.len() {
            if bytes[j] == b'\\' {
                j = (j + 2).min(bytes.len());
                continue;
            }
            if bytes[j] == first as u8 {
                return (Some(first), &rest[..j], 1 + j + 1);
            }
            j += 1;
        }
        return (Some(first), rest, val.len());
    }
    // Unquoted: stop at whitespace, shell/JSON delimiters, or ANSI ESC.
    let end = val
        .find(|c: char| {
            c.is_whitespace() || matches!(c, '\x1b' | ';' | '&' | '|' | ',' | '}' | ']')
        })
        .unwrap_or(val.len());
    (None, &val[..end], end)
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

        // Check `Bearer <token>` / `Basic <token>` (case-insensitive).
        if let Some(after_bearer) = match_bearer_prefix(line, i) {
            let tok_end = scan_token_end(bytes, after_bearer);
            if tok_end.saturating_sub(after_bearer) >= 12 {
                out.push_str(&line[i..after_bearer]);
                out.push_str(REDACTED);
                i = tok_end;
                continue;
            }
        }

        // Token boundary: only match prefixed keys, JWTs, or URLs at start of line or after non-alnum.
        let at_boundary = i == 0 || !is_word_byte(bytes[i - 1]);
        if at_boundary {
            if let Some((pass_start, pass_end)) = match_webhook_secret_span(line, i) {
                out.push_str(&line[i..pass_start]);
                out.push_str(REDACTED);
                i = pass_end;
                continue;
            }
            if let Some((pass_start, pass_end)) = match_url_credential_span(line, i) {
                out.push_str(&line[i..pass_start]);
                out.push_str(REDACTED);
                i = pass_end;
                continue;
            }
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

fn match_webhook_secret_span(line: &str, i: usize) -> Option<(usize, usize)> {
    const PREFIXES: &[&str] = &[
        "https://hooks.slack.com/services/",
        "https://discord.com/api/webhooks/",
        "https://discordapp.com/api/webhooks/",
    ];
    let rest = &line[i..];
    let prefix = PREFIXES.iter().find(|p| {
        rest.get(..p.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(p))
    })?;
    let start = i + prefix.len();
    let end = scan_token_end(line.as_bytes(), start);
    if end.saturating_sub(start) >= 8 {
        Some((start, end))
    } else {
        None
    }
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

fn match_url_credential_span(line: &str, i: usize) -> Option<(usize, usize)> {
    const SCHEMES: &[&str] = &[
        "http://",
        "https://",
        "postgres://",
        "postgresql://",
        "mysql://",
        "redis://",
        "rediss://",
        "mongodb://",
        "mongodb+srv://",
        "amqp://",
        "amqps://",
        "ftp://",
        "sftp://",
    ];
    let rest = &line[i..];
    let scheme_len = SCHEMES.iter().find_map(|scheme| {
        rest.get(..scheme.len())
            .filter(|head| head.eq_ignore_ascii_case(scheme))
            .map(|_| scheme.len())
    })?;
    let after_scheme = i + scheme_len;
    let bytes = line.as_bytes();
    let mut authority_end = after_scheme;
    while authority_end < bytes.len() {
        let b = bytes[authority_end];
        if b.is_ascii_whitespace()
            || matches!(b, b'/' | b'?' | b'#' | b'"' | b'\'' | 0x1b | b'<' | b'>')
        {
            break;
        }
        authority_end += 1;
    }
    let authority = &line[after_scheme..authority_end];
    let at_rel = authority.rfind('@')?;
    let userinfo = &authority[..at_rel];
    let colon_rel = userinfo.find(':')?;
    let pass_start = after_scheme + colon_rel + 1;
    let pass_end = after_scheme + at_rel;
    let password = &line[pass_start..pass_end];
    if password.is_empty() || password == REDACTED || password.starts_with('$') {
        return None;
    }
    Some((pass_start, pass_end))
}

fn match_known_secret_prefix(line: &str, i: usize) -> Option<usize> {
    let rest = &line[i..];
    let bytes = line.as_bytes();
    const PREFIXES: &[(&str, usize)] = &[
        ("sk-ant-", 16),
        ("sk-proj-", 16),
        ("sk-live-", 16),
        ("sk-or-", 16),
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
        ("xoxe-", 16),
        ("gsk_", 16),
        ("pplx-", 16),
        ("xai-", 16),
        ("dop_v1_", 16),
        ("sbp_", 16),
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
    // AWS Access Key ID: `AKIA` or `ASIA` (STS) + 16 uppercase ASCII alphanumerics.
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
    let pending_prompt = extract_pending_prompt(agent, &lines, state);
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

/// The part of the screen where a CLI's prompt lives: the last rows that hold
/// anything. A tall pane ends in blank rows, and counting those pushed a short
/// prompt out of view.
fn prompt_rows<'a, 'b>(lines: &'a [&'b str]) -> &'a [&'b str] {
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |last| last + 1);
    &lines[end.saturating_sub(MAX_PROMPT_ROWS)..end]
}

fn awaits_answer(state: &str) -> bool {
    state.eq_ignore_ascii_case("waiting") || state.eq_ignore_ascii_case("blocked")
}

fn extract_pending_prompt(agent: &str, lines: &[&str], state: &str) -> Option<PendingPromptDto> {
    let rows = prompt_rows(lines);
    if let Some(menu) = open_menu(rows) {
        return Some(menu.into_prompt(rows));
    }
    if !awaits_answer(state) {
        return None;
    }
    // What is numbered over a composer at rest is an answer, however late the
    // session is said to wait.
    let at_rest = crate::read_screen_state(agent, &rows.join("\n")).at_rest();
    open_yes_no(agent, rows).or_else(|| {
        let menu = numbered_menu(rows).filter(|_| !at_rest)?;
        Some(menu.into_prompt(rows))
    })
}

/// A list of choices as the CLI has it on screen: every option in screen
/// order, and which one Enter would confirm.
struct ScreenMenu {
    first_row: usize,
    last_row: usize,
    labels: Vec<String>,
    /// What each option answers.
    answers: Vec<Option<MenuAnswer>>,
    cursor: Option<usize>,
}

impl ScreenMenu {
    fn into_prompt(self, rows: &[&str]) -> PendingPromptDto {
        let (title, detail) = extract_prompt_context(rows, self.first_row);
        let cursor = self.cursor;
        PendingPromptDto {
            title,
            detail,
            options: self
                .labels
                .iter()
                .zip(MENU_ACTIONS)
                .enumerate()
                .map(|(index, (label, action))| PromptOptionDto {
                    index: index as u8 + 1,
                    label: truncate_chars(label, 100),
                    selected: cursor == Some(index),
                    action: action.label().to_owned(),
                })
                .collect(),
        }
    }

    /// The keys that choose option `target`. Moving there and confirming is
    /// what every CLI's list understands; a digit is typed only into a list
    /// that shows no cursor to count from.
    fn keys_to(&self, target: usize) -> Vec<TerminalInput> {
        let Some(cursor) = self.cursor else {
            return vec![TerminalInput::Text((target + 1).to_string())];
        };
        let step = if target >= cursor { "Down" } else { "Up" };
        let mut keys = vec![TerminalInput::Key(step.to_owned()); target.abs_diff(cursor)];
        keys.push(TerminalInput::Key("Enter".to_owned()));
        keys
    }
}

/// The choices a client can name, in the order the list shows them.
const MENU_ACTIONS: [ApprovalAction; 4] = [
    ApprovalAction::Digit1,
    ApprovalAction::Digit2,
    ApprovalAction::Digit3,
    ApprovalAction::Digit4,
];

/// The list that is waiting for an answer now: the lowest one with a cursor,
/// and nothing below it that a person types into. An echoed request
/// (`❯ 1. fix this`) looks the same, and has the composer under it.
fn open_menu(rows: &[&str]) -> Option<ScreenMenu> {
    let menu = [numbered_menu(rows), plain_menu(rows)]
        .into_iter()
        .flatten()
        .filter(|menu| menu.cursor.is_some())
        .max_by_key(|menu| menu.first_row)?;
    let composer_below = rows[menu.last_row + 1..]
        .iter()
        .any(|row| strip_box_sides(row.trim()).starts_with(['❯', '›', '>']));
    (!composer_below).then_some(menu)
}

/// `❯ 1. Yes` / `  2. No`: the lowest run of numbered rows, counted from 1.
///
/// A narrow pane folds an option, and what it allows can be in the rest of it:
///
/// ```text
/// ❯ 1. Yes, clear context (12% used) and
///      use auto mode
/// ```
fn numbered_menu(rows: &[&str]) -> Option<ScreenMenu> {
    let column = |line: &str| {
        let before = |c: &char| c.is_whitespace() || "│┃║❯›>●▸".contains(*c);
        line.chars().take_while(before).count()
    };
    let hangs_under = |row: usize| {
        let rest = rows[row + 1..].iter();
        rest.take_while(|line| !line.trim().is_empty() && column(line) > column(rows[row]))
            .count()
    };
    let mut block: Vec<(usize, usize, String, bool)> = Vec::new();
    for (row, line) in rows.iter().enumerate().rev() {
        let Some((number, label, selected)) = parse_numbered_option(line) else {
            continue;
        };
        if let Some((next_row, next_number, ..)) = block.last() {
            // At most 2 rows of blank or explanation between two options, or
            // any number that hang under the first.
            let near = next_row - row <= 3 || row + 1 + hangs_under(row) >= *next_row;
            if !near || number + 1 != *next_number {
                break;
            }
        }
        block.push((row, number, label, selected));
        if number == 1 {
            break;
        }
    }
    block.reverse();
    if block.len() < 2 || block[0].1 != 1 {
        return None;
    }
    Some(ScreenMenu {
        first_row: block[0].0,
        last_row: block[block.len() - 1].0,
        cursor: single_cursor(block.iter().map(|(.., selected)| *selected)),
        answers: block
            .iter()
            .map(|(row, _, label, _)| {
                let rest = &rows[row + 1..=row + hangs_under(*row)];
                let rest = rest
                    .iter()
                    .take_while(|line| parse_numbered_option(line).is_none());
                let rest = rest.map(|line| strip_box_sides(line.trim()));
                menu_answer(&rest.fold(label.clone(), |said, line| said + " " + &line))
            })
            .collect(),
        labels: block.into_iter().map(|(_, _, label, _)| label).collect(),
    })
}

fn parse_numbered_option(line: &str) -> Option<(usize, String, bool)> {
    let row = strip_box_sides(line.trim());
    let (rest, selected) = match strip_selection_cursor(&row) {
        Some(rest) => (rest, true),
        None => (row.as_str(), false),
    };
    if !is_numbered_choice(rest) {
        return None;
    }
    let (number, label) = rest.split_once('.')?;
    let label = label.trim();
    (!label.is_empty()).then_some((number.parse().ok()?, label.to_owned(), selected))
}

/// `❯ No, exit` / `  Yes, I trust this folder`: a list without numbers, which
/// Claude Code and Antigravity draw. Read only when every row beside the
/// cursor answers yes or no, and both are offered: a row that is the rest of a
/// wrapped option would be counted as an option, and the keys would stop on
/// the wrong one.
fn plain_menu(rows: &[&str]) -> Option<ScreenMenu> {
    let option = |line: &str| -> Option<(usize, String, bool)> {
        let row = line.trim_start_matches([' ', '│', '┃', '║']);
        let (label, selected) = match strip_selection_cursor(row) {
            Some(label) => (label, true),
            None => (row, false),
        };
        let column = line.chars().count() - label.chars().count();
        let label = strip_box_sides(label);
        (!label.is_empty()).then_some((column, label, selected))
    };
    let at = rows.iter().rposition(|line| {
        option(line).is_some_and(|(_, label, selected)| selected && menu_answer(&label).is_some())
    })?;
    let column = option(rows[at])?.0;
    let beside = |line: &&str| option(line).is_some_and(|(start, ..)| start == column);
    let first_row = at
        - rows[..at]
            .iter()
            .rev()
            .take_while(|row| beside(row))
            .count();
    let last_row = at + rows[at + 1..].iter().take_while(|row| beside(row)).count();
    let options: Vec<_> = rows[first_row..=last_row]
        .iter()
        .filter_map(|line| option(line))
        .collect();
    let answers: Vec<_> = options
        .iter()
        .map(|(_, label, _)| menu_answer(label))
        .collect::<Option<_>>()?;
    if !answers.contains(&MenuAnswer::Refuse) || answers.iter().all(|a| *a == MenuAnswer::Refuse) {
        return None;
    }
    Some(ScreenMenu {
        first_row,
        last_row,
        cursor: single_cursor(options.iter().map(|(.., selected)| *selected)),
        answers: answers.into_iter().map(Some).collect(),
        labels: options.into_iter().map(|(_, label, _)| label).collect(),
    })
}

fn single_cursor(selected: impl Iterator<Item = bool>) -> Option<usize> {
    let mut at = selected
        .enumerate()
        .filter_map(|(index, on)| on.then_some(index));
    at.next().filter(|_| at.next().is_none())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuAnswer {
    /// Yes, this once.
    Allow,
    /// Yes, and stop asking: never what a plain 「承認」 means.
    AllowMore,
    Refuse,
}

/// What an option answers, by its first word; `None` for any other choice.
fn menu_answer(label: &str) -> Option<MenuAnswer> {
    let label = label.to_ascii_lowercase();
    let first = label
        .split(|c: char| !c.is_ascii_alphabetic())
        .next()
        .unwrap_or_default();
    match first {
        "no" | "deny" | "reject" | "cancel" | "decline" => Some(MenuAnswer::Refuse),
        "always" => Some(MenuAnswer::AllowMore),
        "yes" | "allow" | "approve" | "accept" => Some(
            if [
                "always",
                "don't ask",
                "don’t ask",
                "session",
                " all ",
                "auto",
                "bypass",
            ]
            .iter()
            .any(|more| label.contains(more))
            {
                MenuAnswer::AllowMore
            } else {
                MenuAnswer::Allow
            },
        ),
        _ => None,
    }
}

/// The keys that carry `action` out on the screen as it is now, or why nothing
/// was pressed.
///
/// `y` and `n` answer only a `(y/n)` question. In a list they are ignored, and
/// the Enter behind them confirmed whatever the cursor was on: 「拒否」 could
/// approve, and 「承認」 could choose `No, exit` (change 396).
///
/// Nor do they answer a list drawn in a way nothing here can count: the servers
/// Claude Code finds in a folder, OpenCode's `Allow once   Always allow   Reject`.
/// There the Enter behind 「拒否」 allowed it (change 433).
///
/// While a draft holds a question back, Claude Code draws the list with no
/// cursor and gives it no keys: a digit went into the draft.
pub(crate) fn approval_inputs(
    agent: &str,
    screen: &str,
    state: &str,
    action: ApprovalAction,
) -> std::result::Result<Vec<TerminalInput>, &'static str> {
    match action {
        ApprovalAction::Approve => answer_inputs(agent, screen, state, Answer::Allow),
        ApprovalAction::Deny => answer_inputs(agent, screen, state, Answer::Refuse),
        _ => match MENU_ACTIONS.iter().position(|named| *named == action) {
            Some(choice) => answer_inputs(agent, screen, state, Answer::Choice(choice)),
            None => Ok(action.to_terminal_inputs()),
        },
    }
}

/// What a person answers a question with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Allow,
    Refuse,
    /// The option at this place, from 0.
    Choice(usize),
}

impl Answer {
    /// What a line of a person's own says, when that is an answer and nothing
    /// more.
    fn read(text: &str) -> Option<Self> {
        const YES: [&str; 11] = [
            "はい", "承認", "許可", "yes", "y", "ok", "okay", "네", "예", "응", "승인",
        ];
        const NO: [&str; 8] = [
            "いいえ",
            "拒否",
            "no",
            "n",
            "아니요",
            "아니오",
            "아뇨",
            "거부",
        ];
        let ending = |c: char| c.is_whitespace() || "。．.!！".contains(c);
        let said = text.trim_matches(ending).to_lowercase();
        if YES.contains(&said.as_str()) {
            return Some(Self::Allow);
        }
        if NO.contains(&said.as_str()) {
            return Some(Self::Refuse);
        }
        let digit = |c: char| match c {
            '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32),
            _ => Some(c),
        };
        let number: String = said.chars().filter_map(digit).collect();
        let number: usize = number.parse().ok()?;
        number.checked_sub(1).map(Self::Choice)
    }
}

/// The keys that hand a line the person wrote to an agent on the screen as it
/// is now, or why nothing was pressed.
///
/// A question with a list of choices has no use for the line, and the Enter
/// behind it confirmed whatever the cursor was on: 「いいえ」 allowed what it
/// refused (change 440). There a yes, a no or a number is carried out as the
/// buttons are, and anything else is turned down.
pub(crate) fn reply_inputs(
    agent: &str,
    screen: &str,
    state: &str,
    text: &str,
) -> std::result::Result<Vec<TerminalInput>, &'static str> {
    let typed = || {
        vec![
            TerminalInput::Text(text.to_owned()),
            TerminalInput::Key("Enter".to_owned()),
        ]
    };
    // A shell runs what it is given, whatever its last command printed.
    if crate::is_plain_terminal(agent) {
        return Ok(typed());
    }
    let plain = strip_ansi_codes(screen);
    let lines: Vec<&str> = plain.lines().map(str::trim_end).collect();
    let rows = prompt_rows(&lines);
    let drawn = crate::read_screen_state(agent, &plain);
    let elsewhere = drawn == crate::ScreenState::Working || drawn.at_rest();
    let asks = drawn == crate::ScreenState::Asking
        || open_menu(rows).is_some()
        || crate::draft_holds_question(&plain, awaits_answer(state))
        || !elsewhere && extract_pending_prompt(agent, &lines, state).is_some();
    if !asks {
        return Ok(typed());
    }
    match Answer::read(text) {
        Some(answer) => answer_inputs(agent, screen, state, answer),
        // What asks `(y/n)` on a line of its own takes any line.
        None if open_menu(rows).is_none() && open_yes_no(agent, rows).is_some() => Ok(typed()),
        None => Err(crate::tr(
            "いまの質問には「はい」「いいえ」か選択肢の番号で答えてください",
        )),
    }
}

fn answer_inputs(
    agent: &str,
    screen: &str,
    state: &str,
    answer: Answer,
) -> std::result::Result<Vec<TerminalInput>, &'static str> {
    let wanted = match answer {
        Answer::Allow => Some(MenuAnswer::Allow),
        Answer::Refuse => Some(MenuAnswer::Refuse),
        Answer::Choice(_) => None,
    };
    let choice = match answer {
        Answer::Choice(at) => Some(at),
        _ => None,
    };
    let plain = strip_ansi_codes(screen);
    let waiting = awaits_answer(state);
    if crate::draft_holds_question(&plain, waiting) {
        return Err(crate::tr(
            "入力欄に下書きが残っています。送信するか消してから、もう一度お試しください",
        ));
    }
    let lines: Vec<&str> = plain.lines().map(str::trim_end).collect();
    let rows = prompt_rows(&lines);
    let asks_yes_no = open_yes_no(agent, rows).is_some();
    let asked = !asks_yes_no && is_agent_input_prompt(&rows.join("\n"));
    // The digest offers a list `open_menu` turns down only to a session that is
    // waiting, so only there is a choice from one still a choice. Elsewhere it
    // is a request that was sent, and the Enter would reach the composer.
    let offered = choice.is_some() && waiting;
    let menu = open_menu(rows).or_else(|| numbered_menu(rows).filter(|_| asked || offered));
    let target = match (&menu, choice) {
        (Some(menu), Some(choice)) => (choice < menu.labels.len()).then_some(choice),
        (Some(menu), None) => menu.answers.iter().position(|answer| *answer == wanted),
        (None, _) => None,
    };
    if let (Some(menu), Some(target)) = (&menu, target) {
        return Ok(menu.keys_to(target));
    }
    if choice.is_some() {
        return Err(crate::tr(
            "その選択肢はもう画面にありません。いまの画面を確かめてください。",
        ));
    }
    let on_screen = || crate::read_screen_state(agent, &plain) == crate::ScreenState::Asking;
    if menu.is_some() || asked || !asks_yes_no && on_screen() {
        // Every list closes on Escape without choosing, but for the one in which
        // Codex offers a newer model.
        let confirms = crate::last_paragraph(rows).contains("enter/esc confirm");
        return if answer != Answer::Refuse {
            Err(crate::tr(
                "どれが承認か判断できません。画面の選択肢から選んでください。",
            ))
        } else if confirms {
            Err(crate::tr(
                "この質問に「拒否」はありません。画面の選択肢から選んでください",
            ))
        } else {
            Ok(ApprovalAction::Escape.to_terminal_inputs())
        };
    }
    let action = match answer {
        Answer::Refuse => ApprovalAction::Deny,
        _ => ApprovalAction::Approve,
    };
    Ok(action.to_terminal_inputs())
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

fn offers_yes_no(row: &str) -> bool {
    let row = row.to_ascii_lowercase();
    ["(y/n)", "[y/n]", "(yes/no)", "[yes/no]"]
        .iter()
        .any(|offer| row.contains(offer))
}

/// The `(y/n)` that is waiting for an answer now. Where the screen asks something
/// without it as well, it is part of the command that is asked about, and an `n`
/// would do nothing there but let the Enter behind it allow that command.
fn open_yes_no(agent: &str, rows: &[&str]) -> Option<PendingPromptDto> {
    let rest = rows.iter().filter(|row| !offers_yes_no(row)).copied();
    let rest = rest.collect::<Vec<_>>().join("\n");
    let quoted = crate::read_screen_state(agent, &rest) == crate::ScreenState::Asking;
    let last = rows.len().saturating_sub(1);
    extract_yes_no_prompt(&rows[if quoted { last } else { 0 }..])
}

fn extract_yes_no_prompt(tail: &[&str]) -> Option<PendingPromptDto> {
    let check_start = tail.len().saturating_sub(12);
    for (rel_idx, line) in tail[check_start..].iter().enumerate().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if offers_yes_no(trimmed) {
            let abs_idx = check_start + rel_idx;
            let (_, detail) = extract_prompt_context(tail, abs_idx);
            return Some(PendingPromptDto {
                title: truncate_chars(trimmed, 140),
                detail,
                options: vec![
                    PromptOptionDto {
                        index: 1,
                        label: crate::tr("承認").to_owned(),
                        selected: true,
                        action: "approve".to_owned(),
                    },
                    PromptOptionDto {
                        index: 2,
                        label: crate::tr("拒否").to_owned(),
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
        // Antigravity CLI names what it is doing behind a braille spinner.
        if is_agent_working(trimmed) || trimmed.starts_with(crate::is_braille) {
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
