//! Local runtime meter and cross-agent efficiency telemetry (change 333).
//!
//! Inspired by Freehand's runtime meter and `freehand stats`: reads local
//! session logs for Freehand, Codex CLI, and Claude Code with zero network
//! calls, bounded file reads, and `(len, mtime)` caching so Operon surfaces
//! live context fullness, prompt-cache hit ratio, token usage, and estimated
//! API cost per session and across the last 7 days.

use crate::*;

/// USD-per-million-token rates for a model family.
#[derive(Debug, Clone, Copy)]
struct ModelRates {
    input: f64,
    cached_input: f64,
    cache_write: f64,
    output: f64,
    long_above: Option<u64>,
    long_rates: Option<(f64, f64, f64, f64)>,
}

const fn flat_rates(input: f64, cached_input: f64, cache_write: f64, output: f64) -> ModelRates {
    ModelRates {
        input,
        cached_input,
        cache_write,
        output,
        long_above: None,
        long_rates: None,
    }
}

const fn tiered_rates(
    input: f64,
    cached_input: f64,
    cache_write: f64,
    output: f64,
    long_above: u64,
    long: (f64, f64, f64, f64),
) -> ModelRates {
    ModelRates {
        input,
        cached_input,
        cache_write,
        output,
        long_above: Some(long_above),
        long_rates: Some(long),
    }
}

/// Built-in API pricing table synchronized with Freehand's runtime price table.
/// Models absent from this table are counted without fabricating a dollar cost.
const MODEL_PRICING: &[(&str, ModelRates)] = &[
    // OpenAI
    (
        "gpt-6.2-astra",
        tiered_rates(8.0, 0.40, 10.0, 40.0, 272_000, (16.0, 0.80, 20.0, 60.0)),
    ),
    (
        "gpt-6.2-sol",
        tiered_rates(2.0, 0.10, 2.50, 10.0, 272_000, (4.0, 0.20, 5.0, 15.0)),
    ),
    (
        "gpt-6.1-sol",
        tiered_rates(2.0, 0.10, 2.50, 10.0, 272_000, (4.0, 0.20, 5.0, 15.0)),
    ),
    (
        "gpt-6.1-terra",
        tiered_rates(1.0, 0.05, 1.25, 5.0, 272_000, (2.0, 0.10, 2.50, 7.50)),
    ),
    (
        "gpt-6-astra",
        tiered_rates(10.0, 1.0, 12.50, 50.0, 272_000, (20.0, 2.0, 25.0, 75.0)),
    ),
    (
        "gpt-6-sol",
        tiered_rates(2.0, 0.20, 2.50, 10.0, 272_000, (4.0, 0.40, 5.0, 15.0)),
    ),
    (
        "gpt-6-luna",
        tiered_rates(0.10, 0.01, 0.125, 0.50, 272_000, (0.20, 0.02, 0.25, 0.75)),
    ),
    (
        "gpt-5.6-sol",
        tiered_rates(4.0, 0.40, 5.0, 20.0, 272_000, (8.0, 0.80, 10.0, 30.0)),
    ),
    (
        "gpt-5.6-terra",
        tiered_rates(2.0, 0.20, 2.50, 12.0, 272_000, (4.0, 0.40, 5.0, 18.0)),
    ),
    (
        "gpt-5.6-luna",
        tiered_rates(0.20, 0.02, 0.25, 1.20, 272_000, (0.40, 0.04, 0.50, 1.80)),
    ),
    ("gpt-5", flat_rates(1.25, 0.125, 1.25, 10.0)),
    ("gpt-5-mini", flat_rates(0.25, 0.025, 0.25, 2.0)),
    ("o3", flat_rates(2.0, 0.50, 2.0, 8.0)),
    ("o4-mini", flat_rates(1.10, 0.275, 1.10, 4.40)),
    // Anthropic
    ("claude-fable-5-2", flat_rates(8.0, 0.20, 10.0, 40.0)),
    ("claude-fable-5-1", flat_rates(10.0, 0.25, 12.50, 50.0)),
    ("claude-fable-5", flat_rates(10.0, 1.0, 12.50, 50.0)),
    ("claude-opus-5-5", flat_rates(4.0, 0.20, 5.0, 20.0)),
    ("claude-opus-5", flat_rates(5.0, 0.50, 6.25, 25.0)),
    ("claude-opus-4-8", flat_rates(5.0, 0.50, 6.25, 25.0)),
    ("claude-opus-4-7", flat_rates(5.0, 0.50, 6.25, 25.0)),
    ("claude-opus-4-6", flat_rates(5.0, 0.50, 6.25, 25.0)),
    ("claude-opus-4-5", flat_rates(5.0, 0.50, 6.25, 25.0)),
    ("claude-sonnet-5-5", flat_rates(2.0, 0.20, 2.50, 10.0)),
    ("claude-sonnet-5", flat_rates(2.0, 0.20, 2.50, 10.0)),
    ("claude-sonnet-4-6", flat_rates(3.0, 0.30, 3.75, 15.0)),
    ("claude-sonnet-4-5", flat_rates(3.0, 0.30, 3.75, 15.0)),
    (
        "claude-haiku-5-5",
        tiered_rates(0.10, 0.01, 0.125, 0.50, 100_000, (0.50, 0.05, 0.625, 2.50)),
    ),
    ("claude-haiku-4-5", flat_rates(1.0, 0.10, 1.25, 5.0)),
    // Google Gemini
    ("gemini-4-neon", flat_rates(3.0, 0.15, 3.0, 15.0)),
    ("gemini-4-hydrogen", flat_rates(1.50, 0.075, 1.50, 7.50)),
    ("gemini-4-carbon", flat_rates(2.0, 0.10, 2.0, 10.0)),
    ("gemini-4-argon", flat_rates(2.0, 0.10, 2.0, 10.0)),
    (
        "gemini-2.5-pro",
        tiered_rates(1.25, 0.125, 1.25, 10.0, 200_000, (2.50, 0.25, 2.50, 15.0)),
    ),
    ("gemini-2.5-flash", flat_rates(0.30, 0.03, 0.30, 2.50)),
    ("gemini-2.5-flash-lite", flat_rates(0.10, 0.01, 0.10, 0.40)),
    // Other frontier families
    ("deepseek-v4-pro", flat_rates(0.66, 0.022, 0.66, 1.98)),
    ("deepseek-v4.1-flash", flat_rates(0.15, 0.003, 0.15, 0.60)),
    ("deepseek-v4-flash", flat_rates(0.15, 0.003, 0.15, 0.60)),
    ("deepseek-chat", flat_rates(0.28, 0.028, 0.28, 0.42)),
    ("deepseek-reasoner", flat_rates(0.28, 0.028, 0.28, 0.42)),
    ("kimi-k3.1-pro", flat_rates(2.0, 0.20, 2.0, 10.0)),
    ("kimi-k3", flat_rates(2.0, 0.20, 3.0, 10.0)),
    ("kimi-k2.7-code", flat_rates(0.60, 0.10, 0.60, 3.50)),
    ("qwen3.8-max", flat_rates(2.0, 0.25, 2.50, 6.0)),
    ("qwen3.8-flash", flat_rates(0.15, 0.016, 0.20, 0.47)),
    ("glm-5.3", flat_rates(1.40, 0.26, 1.40, 4.40)),
    ("glm-5", flat_rates(1.0, 0.20, 1.0, 3.20)),
    (
        "minimax-m3",
        tiered_rates(0.30, 0.06, 0.30, 1.20, 512_000, (0.60, 0.12, 0.60, 2.40)),
    ),
    ("minimax-m3.1-flash", flat_rates(0.15, 0.015, 0.15, 0.60)),
    ("mistral-large-4", flat_rates(0.70, 0.07, 0.70, 2.10)),
    ("gpt-oss-120b", flat_rates(0.15, 0.075, 0.15, 0.60)),
    (
        "grok-4.7",
        tiered_rates(2.0, 0.50, 2.0, 6.0, 200_000, (4.0, 1.0, 4.0, 12.0)),
    ),
    ("grok-4", flat_rates(3.0, 0.75, 3.0, 15.0)),
];

const MODEL_CONTEXT_WINDOWS: &[(&str, u64)] = &[
    ("gpt-6.2-astra", 1_050_000),
    ("gpt-6.2-sol", 1_050_000),
    ("gpt-6.1-terra", 1_050_000),
    ("gpt-6.1-sol", 500_000),
    ("gpt-6-astra", 272_000),
    ("gpt-6-sol", 272_000),
    ("gpt-6-luna", 272_000),
    ("gpt-5.6-sol", 272_000),
    ("gpt-5.6-terra", 272_000),
    ("gpt-5.6-luna", 272_000),
    ("gpt-5", 400_000),
    ("gpt-5-mini", 400_000),
    ("o3", 200_000),
    ("o4-mini", 200_000),
    ("claude-fable-5-2", 1_000_000),
    ("claude-fable-5-1", 1_000_000),
    ("claude-fable-5", 1_000_000),
    ("claude-opus-5-5", 1_000_000),
    ("claude-opus-5", 1_000_000),
    ("claude-opus-4-8", 1_000_000),
    ("claude-opus-4-7", 1_000_000),
    ("claude-opus-4-6", 1_000_000),
    ("claude-opus-4-5", 200_000),
    ("claude-sonnet-5-5", 1_000_000),
    ("claude-sonnet-5", 1_000_000),
    ("claude-sonnet-4-6", 1_000_000),
    ("claude-sonnet-4-5", 200_000),
    ("claude-haiku-5-5", 1_000_000),
    ("claude-haiku-4-5", 200_000),
    ("gemini-4-neon", 1_048_576),
    ("gemini-4-hydrogen", 1_048_576),
    ("gemini-4-carbon", 1_048_576),
    ("gemini-4-argon", 1_048_576),
    ("gemini-2.5-pro", 1_048_576),
    ("gemini-2.5-flash", 1_048_576),
    ("deepseek-v4-pro", 1_048_576),
    ("deepseek-v4.1-flash", 1_048_576),
    ("deepseek-v4-flash", 1_048_576),
    ("deepseek-chat", 128_000),
    ("deepseek-reasoner", 128_000),
    ("kimi-k3.1-pro", 1_048_576),
    ("kimi-k3", 1_048_576),
    ("kimi-k2.7-code", 262_144),
    ("qwen3.8-max", 1_000_000),
    ("qwen3.8-flash", 1_000_000),
    ("glm-5.3", 1_048_576),
    ("glm-5", 200_000),
    ("minimax-m3", 1_000_000),
    ("minimax-m3.1-flash", 1_048_576),
    ("mistral-large-4", 1_048_576),
    ("gpt-oss-120b", 131_072),
    ("grok-4.7", 500_000),
    ("grok-4", 256_000),
];

/// Normalize a gateway or provider-prefixed model name to its canonical key
/// (e.g. `gw/gpt-6-astra@team` -> `gpt-6-astra`, `anthropic/claude-opus-5-5-20261101` -> `claude-opus-5-5`).
pub(crate) fn canonical_model_key(model: &str) -> String {
    let without_account = model.split('@').next().unwrap_or(model);
    let slug = without_account
        .rsplit('/')
        .next()
        .unwrap_or(without_account);
    let slug = slug.split(':').next().unwrap_or(slug);
    let low = slug.trim().to_ascii_lowercase();
    if MODEL_PRICING.iter().any(|(key, _)| *key == low) {
        return low;
    }
    // Strip trailing 8-digit dated snapshot suffix like `-20250929`.
    let stripped = strip_date_suffix(&low);
    if MODEL_PRICING.iter().any(|(key, _)| *key == stripped) {
        return stripped.to_owned();
    }
    // Match known family prefix embedded after a gateway prefix.
    for family in [
        "claude-",
        "gemini-",
        "deepseek-",
        "kimi-",
        "qwen",
        "glm-",
        "minimax-",
        "grok-",
        "gpt-",
    ] {
        if let Some(pos) = stripped.find(family) {
            let tail = &stripped[pos..];
            if MODEL_PRICING.iter().any(|(key, _)| *key == tail) {
                return tail.to_owned();
            }
            // Also normalize dotted Claude versions like `claude-opus-5.5` -> `claude-opus-5-5`.
            let dashed = tail.replace('.', "-");
            if MODEL_PRICING.iter().any(|(key, _)| *key == dashed) {
                return dashed;
            }
            return tail.to_owned();
        }
    }
    MODEL_PRICING
        .iter()
        .map(|(key, _)| *key)
        .filter(|key| stripped.ends_with(&format!("-{key}")))
        .max_by_key(|key| key.len())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| stripped.to_owned())
}

fn strip_date_suffix(slug: &str) -> &str {
    if slug.len() > 9 {
        let (head, tail) = slug.split_at(slug.len() - 9);
        if tail.starts_with('-') && tail[1..].bytes().all(|b| b.is_ascii_digit()) {
            return head;
        }
    }
    slug
}

pub(crate) fn model_context_window(model: &str) -> Option<u64> {
    let key = canonical_model_key(model);
    MODEL_CONTEXT_WINDOWS
        .iter()
        .find_map(|(name, window)| (*name == key).then_some(*window))
}

/// Estimate API cost in USD from cumulative token counts (where `input_tokens`
/// includes `cached_tokens` and `cache_write_tokens`).
pub(crate) fn estimate_cost_usd(
    model: &str,
    input_tokens: u64,
    cached_tokens: u64,
    cache_write_tokens: u64,
    output_tokens: u64,
) -> Option<f64> {
    let key = canonical_model_key(model);
    let rates = MODEL_PRICING
        .iter()
        .find_map(|(name, rates)| (*name == key).then_some(*rates))?;
    let (inp_rate, cache_rate, write_rate, out_rate) = match (rates.long_above, rates.long_rates) {
        (Some(threshold), Some(long)) if input_tokens > threshold => long,
        _ => (
            rates.input,
            rates.cached_input,
            rates.cache_write,
            rates.output,
        ),
    };
    let plain_input = input_tokens
        .saturating_sub(cached_tokens)
        .saturating_sub(cache_write_tokens);
    let usd = (plain_input as f64 * inp_rate
        + cached_tokens as f64 * cache_rate
        + cache_write_tokens as f64 * write_rate
        + output_tokens as f64 * out_rate)
        / 1_000_000.0;
    Some(usd)
}

/// Live per-session runtime telemetry.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SessionMeter {
    pub(crate) model: Option<String>,
    pub(crate) calls: u64,
    pub(crate) input_tokens: u64,
    pub(crate) cached_tokens: u64,
    pub(crate) cache_write_tokens: u64,
    pub(crate) output_tokens: u64,
    pub(crate) last_context_tokens: u64,
    pub(crate) context_window: Option<u64>,
    pub(crate) cost_usd: Option<f64>,
    pub(crate) context_edits: u64,
}

impl SessionMeter {
    pub(crate) fn has_data(&self) -> bool {
        self.calls > 0
            || self.input_tokens > 0
            || self.output_tokens > 0
            || self.last_context_tokens > 0
    }

    pub(crate) fn cache_hit_percent(&self) -> Option<u8> {
        if self.input_tokens == 0 {
            return None;
        }
        let pct = self
            .cached_tokens
            .saturating_mul(100)
            .checked_div(self.input_tokens)?;
        Some(pct.min(100) as u8)
    }

    pub(crate) fn context_percent(&self) -> Option<u8> {
        let window = self.context_window.filter(|w| *w > 0)?;
        if self.last_context_tokens == 0 {
            return None;
        }
        let pct = self
            .last_context_tokens
            .saturating_mul(100)
            .checked_div(window)?;
        Some(pct.min(100) as u8)
    }

    pub(crate) fn is_context_high(&self) -> bool {
        self.context_percent()
            .is_some_and(|pct| pct >= METER_CONTEXT_WARN_PERCENT)
    }

    /// Compact single-line readout for a session header, e.g.
    /// `48K (5%) · 92% cache · $0.42`.
    pub(crate) fn compact_label(&self) -> String {
        let mut parts = Vec::new();
        if self.last_context_tokens > 0 {
            let ctx = format_compact_tokens(self.last_context_tokens);
            if let Some(pct) = self.context_percent() {
                parts.push(format!("{ctx} ({pct}%)"));
            } else {
                parts.push(ctx);
            }
        } else if self.input_tokens > 0 {
            parts.push(format_compact_tokens(self.input_tokens));
        }
        if let Some(cache) = self.cache_hit_percent() {
            parts.push(format!("{cache}% cache"));
        }
        if let Some(cost) = self.cost_usd {
            parts.push(format_usd(cost));
        }
        parts.join(" · ")
    }
}

pub(crate) fn format_compact_tokens(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.2}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 10_000 {
        format!("{:.0}K", tokens as f64 / 1_000.0)
    } else if tokens >= 1_000 {
        format!("{:.1}K", tokens as f64 / 1_000.0)
    } else {
        format!("{tokens}")
    }
}

pub(crate) fn format_usd(usd: f64) -> String {
    if usd < 0.01 && usd > 0.0 {
        format!("${usd:.3}")
    } else {
        format!("${usd:.2}")
    }
}

/// Aggregated usage for one harness (Freehand, Codex CLI, Claude Code) over the
/// configured lookback window (default 7 days).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HarnessStatsRow {
    pub(crate) provider: CliProvider,
    pub(crate) sessions: usize,
    pub(crate) calls: u64,
    pub(crate) input_tokens: u64,
    pub(crate) cached_tokens: u64,
    pub(crate) cache_write_tokens: u64,
    pub(crate) output_tokens: u64,
    pub(crate) cost_usd: f64,
    pub(crate) unpriced_tokens: u64,
    pub(crate) context_edits: u64,
}

impl HarnessStatsRow {
    fn new(provider: CliProvider) -> Self {
        Self {
            provider,
            sessions: 0,
            calls: 0,
            input_tokens: 0,
            cached_tokens: 0,
            cache_write_tokens: 0,
            output_tokens: 0,
            cost_usd: 0.0,
            unpriced_tokens: 0,
            context_edits: 0,
        }
    }

    fn absorb(&mut self, meter: &SessionMeter) {
        self.sessions += 1;
        self.calls = self.calls.saturating_add(meter.calls);
        self.input_tokens = self.input_tokens.saturating_add(meter.input_tokens);
        self.cached_tokens = self.cached_tokens.saturating_add(meter.cached_tokens);
        self.cache_write_tokens = self
            .cache_write_tokens
            .saturating_add(meter.cache_write_tokens);
        self.output_tokens = self.output_tokens.saturating_add(meter.output_tokens);
        self.context_edits = self.context_edits.saturating_add(meter.context_edits);
        match meter.cost_usd {
            Some(cost) => self.cost_usd += cost,
            None => self.unpriced_tokens = self.unpriced_tokens.saturating_add(meter.input_tokens),
        }
    }

    pub(crate) fn cache_hit_percent(&self) -> Option<u8> {
        if self.input_tokens == 0 {
            return None;
        }
        let pct = self
            .cached_tokens
            .saturating_mul(100)
            .checked_div(self.input_tokens)?;
        Some(pct.min(100) as u8)
    }

    pub(crate) fn avg_cost_per_session(&self) -> Option<f64> {
        (self.sessions > 0 && (self.cost_usd > 0.0 || self.unpriced_tokens == 0))
            .then(|| self.cost_usd / self.sessions as f64)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct HarnessEfficiencySummary {
    pub(crate) window_days: u64,
    pub(crate) rows: Vec<HarnessStatsRow>,
}

/// Snapshot returned by the background meter refresh worker.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct MeterSnapshot {
    pub(crate) by_session: HashMap<Uuid, SessionMeter>,
    pub(crate) summary: HarnessEfficiencySummary,
}

/// Cached per-file reading keyed by `(len, modified_ns)` so unchanged logs
/// cost zero file reads across background polls.
#[derive(Debug, Default)]
pub(crate) struct MeterCache {
    entries: HashMap<PathBuf, (u64, u64, Option<SessionMeter>)>,
}

impl MeterCache {
    pub(crate) fn read_cached(
        &mut self,
        provider: CliProvider,
        path: &Path,
    ) -> Option<SessionMeter> {
        let key_path = freehand_meter_fingerprint_path(provider, path);
        let (len, mtime_ns) = file_fingerprint(&key_path)?;
        if let Some((prev_len, prev_mtime, cached)) = self.entries.get(&key_path) {
            if *prev_len == len && *prev_mtime == mtime_ns {
                return cached.clone();
            }
        }
        let reading = read_session_meter(provider, path);
        if self.entries.len() > 2_048 {
            self.entries.clear();
        }
        self.entries
            .insert(key_path, (len, mtime_ns, reading.clone()));
        reading
    }
}

fn freehand_meter_fingerprint_path(provider: CliProvider, path: &Path) -> PathBuf {
    if provider == CliProvider::Freehand {
        if let Some(dir) = freehand_session_dir_from_path(path) {
            let meta = dir.join(FREEHAND_META_RELATIVE_PATH);
            if meta.is_file() {
                return meta;
            }
        }
    }
    path.to_path_buf()
}

fn file_fingerprint(path: &Path) -> Option<(u64, u64)> {
    let meta = fs::metadata(path).ok()?;
    let mtime_ns = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some((meta.len(), u64::try_from(mtime_ns).unwrap_or(u64::MAX)))
}

fn freehand_session_dir_from_path(path: &Path) -> Option<PathBuf> {
    if path.is_dir() && path.join(FREEHAND_SESSION_FILE).is_file() {
        return Some(path.to_path_buf());
    }
    if path.file_name().and_then(|n| n.to_str()) == Some(FREEHAND_SESSION_FILE) {
        return path.parent().map(Path::to_path_buf);
    }
    if path.file_name().and_then(|n| n.to_str()) == Some("journal.jsonl") {
        return path.parent().and_then(Path::parent).map(Path::to_path_buf);
    }
    None
}

/// Read one session's runtime meter from its local provider log.
pub(crate) fn read_session_meter(provider: CliProvider, path: &Path) -> Option<SessionMeter> {
    match provider {
        CliProvider::Freehand => {
            let dir = freehand_session_dir_from_path(path)?;
            read_freehand_session_meter(&dir)
        }
        CliProvider::Codex => read_codex_session_meter(path),
        CliProvider::Claude => read_claude_session_meter(path),
        CliProvider::Gemini => None,
    }
}

/// Read a Freehand session's `.state/meta.json` and `config.json`, plus count
/// any `transcript_edit` self-pruning events in `log/journal.jsonl`.
pub(crate) fn read_freehand_session_meter(session_dir: &Path) -> Option<SessionMeter> {
    let meta_path = session_dir.join(FREEHAND_META_RELATIVE_PATH);
    let raw_meta = read_bounded_bytes(&meta_path, 512 * 1024)?;
    let meta: serde_json::Value = serde_json::from_slice(&raw_meta).ok()?;

    let cfg = read_bounded_bytes(&session_dir.join(FREEHAND_CONFIG_FILE), 256 * 1024)
        .and_then(|raw| serde_json::from_slice::<serde_json::Value>(&raw).ok());
    let model = cfg
        .as_ref()
        .and_then(|c| c.get("model"))
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(ToOwned::to_owned);
    let context_window = cfg
        .as_ref()
        .and_then(|c| c.get("context_window"))
        .and_then(serde_json::Value::as_u64)
        .or_else(|| model.as_deref().and_then(model_context_window));

    let calls = meta
        .get("model_calls")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let input_tokens = meta
        .get("input_tokens")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let cached_tokens = meta
        .get("cached_tokens")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let cache_write_tokens = meta
        .get("cache_write_tokens")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let output_tokens = meta
        .get("output_tokens")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let last_context_tokens = meta
        .get("last_context_tokens")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let cost_known = meta
        .get("cost_known")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let cost_usd = if cost_known {
        meta.get("cost_usd")
            .and_then(serde_json::Value::as_f64)
            .or_else(|| {
                model.as_deref().and_then(|m| {
                    estimate_cost_usd(
                        m,
                        input_tokens,
                        cached_tokens,
                        cache_write_tokens,
                        output_tokens,
                    )
                })
            })
    } else {
        None
    };
    let context_edits =
        count_freehand_context_edits(&session_dir.join(FREEHAND_JOURNAL_RELATIVE_PATH));

    let meter = SessionMeter {
        model,
        calls,
        input_tokens,
        cached_tokens,
        cache_write_tokens,
        output_tokens,
        last_context_tokens,
        context_window,
        cost_usd,
        context_edits,
    };
    meter.has_data().then_some(meter)
}

fn count_freehand_context_edits(journal_path: &Path) -> u64 {
    let Ok(file) = fs::File::open(journal_path) else {
        return 0;
    };
    let mut reader = BufReader::new(file.take(METER_FILE_READ_MAX_BYTES));
    let mut line = String::new();
    let mut edits = 0u64;
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                if line.contains("\"transcript_edit\"") {
                    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) {
                        if value.get("kind").and_then(serde_json::Value::as_str)
                            == Some("transcript_edit")
                        {
                            edits = edits.saturating_add(1);
                        }
                    }
                }
            }
        }
    }
    edits
}

/// Read a Codex rollout JSONL file: tracks model from `turn_context`, cumulative
/// `total_token_usage` and latest `last_token_usage` from `event_msg/token_count`.
pub(crate) fn read_codex_session_meter(path: &Path) -> Option<SessionMeter> {
    let file = fs::File::open(path).ok()?;
    let mut reader = BufReader::new(file.take(METER_FILE_READ_MAX_BYTES));
    let mut line = String::new();
    let mut model: Option<String> = None;
    let mut context_window: Option<u64> = None;
    let mut calls = 0u64;
    let mut input_tokens = 0u64;
    let mut cached_tokens = 0u64;
    let mut cache_write_tokens = 0u64;
    let mut output_tokens = 0u64;
    let mut last_context_tokens = 0u64;
    let mut saw_usage = false;

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if !line.contains("token_count") && !line.contains("turn_context") {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        let Some(payload) = value.get("payload") else {
            continue;
        };
        match value.get("type").and_then(serde_json::Value::as_str) {
            Some("turn_context") => {
                if let Some(m) = payload.get("model").and_then(serde_json::Value::as_str) {
                    if !m.trim().is_empty() {
                        model = Some(m.to_owned());
                    }
                }
            }
            Some("event_msg")
                if payload.get("type").and_then(serde_json::Value::as_str)
                    == Some("token_count") =>
            {
                let Some(info) = payload.get("info").filter(|i| !i.is_null()) else {
                    continue;
                };
                calls = calls.saturating_add(1);
                if let Some(win) = info
                    .get("model_context_window")
                    .and_then(serde_json::Value::as_u64)
                {
                    context_window = Some(win);
                }
                if let Some(total) = info.get("total_token_usage") {
                    saw_usage = true;
                    input_tokens = total
                        .get("input_tokens")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(input_tokens);
                    cached_tokens = total
                        .get("cached_input_tokens")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(cached_tokens);
                    cache_write_tokens = total
                        .get("cache_write_input_tokens")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(cache_write_tokens);
                    output_tokens = total
                        .get("output_tokens")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(output_tokens);
                }
                if let Some(last) = info.get("last_token_usage") {
                    if let Some(inp) = last.get("input_tokens").and_then(serde_json::Value::as_u64)
                    {
                        last_context_tokens = inp;
                    }
                }
            }
            _ => {}
        }
    }
    if !saw_usage {
        return None;
    }
    let context_window = context_window.or_else(|| model.as_deref().and_then(model_context_window));
    let cost_usd = model.as_deref().and_then(|m| {
        estimate_cost_usd(
            m,
            input_tokens,
            cached_tokens,
            cache_write_tokens,
            output_tokens,
        )
    });
    Some(SessionMeter {
        model,
        calls,
        input_tokens,
        cached_tokens,
        cache_write_tokens,
        output_tokens,
        last_context_tokens,
        context_window,
        cost_usd,
        context_edits: 0,
    })
}

/// Read a Claude Code project JSONL file: deduplicates `assistant` records by
/// `(message.id, requestId)` and sums input, cache read, cache write, and output.
pub(crate) fn read_claude_session_meter(path: &Path) -> Option<SessionMeter> {
    let file = fs::File::open(path).ok()?;
    let mut reader = BufReader::new(file.take(METER_FILE_READ_MAX_BYTES));
    let mut line = String::new();
    let mut seen: HashSet<(Option<String>, Option<String>)> = HashSet::new();
    let mut model: Option<String> = None;
    let mut calls = 0u64;
    let mut input_tokens = 0u64;
    let mut cached_tokens = 0u64;
    let mut cache_write_tokens = 0u64;
    let mut output_tokens = 0u64;
    let mut last_context_tokens = 0u64;
    let mut cost_total = 0.0f64;
    let mut all_priced = true;

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if !line.contains("\"assistant\"") || !line.contains("\"usage\"") {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if value.get("type").and_then(serde_json::Value::as_str) != Some("assistant") {
            continue;
        }
        let Some(msg) = value.get("message") else {
            continue;
        };
        let Some(usage) = msg.get("usage") else {
            continue;
        };
        let key = (
            msg.get("id")
                .and_then(serde_json::Value::as_str)
                .map(ToOwned::to_owned),
            value
                .get("requestId")
                .and_then(serde_json::Value::as_str)
                .map(ToOwned::to_owned),
        );
        if !seen.insert(key) {
            continue;
        }
        let plain = usage
            .get("input_tokens")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let cache_read = usage
            .get("cache_read_input_tokens")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let cache_write = usage
            .get("cache_creation_input_tokens")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let out = usage
            .get("output_tokens")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let step_input = plain.saturating_add(cache_read).saturating_add(cache_write);
        if let Some(m) = msg.get("model").and_then(serde_json::Value::as_str) {
            if !m.trim().is_empty() {
                model = Some(m.to_owned());
            }
            match estimate_cost_usd(m, step_input, cache_read, cache_write, out) {
                Some(step_cost) => cost_total += step_cost,
                None => all_priced = false,
            }
        } else {
            all_priced = false;
        }
        calls = calls.saturating_add(1);
        input_tokens = input_tokens.saturating_add(step_input);
        cached_tokens = cached_tokens.saturating_add(cache_read);
        cache_write_tokens = cache_write_tokens.saturating_add(cache_write);
        output_tokens = output_tokens.saturating_add(out);
        if step_input > 0 {
            last_context_tokens = step_input;
        }
    }
    if calls == 0 {
        return None;
    }
    let context_window = model.as_deref().and_then(model_context_window);
    Some(SessionMeter {
        model,
        calls,
        input_tokens,
        cached_tokens,
        cache_write_tokens,
        output_tokens,
        last_context_tokens,
        context_window,
        cost_usd: all_priced.then_some(cost_total),
        context_edits: 0,
    })
}

fn read_bounded_bytes(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    let file = fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut buf).ok()?;
    if buf.len() as u64 > max_bytes {
        return None;
    }
    Some(buf)
}

/// Collect a 7-day cross-agent usage comparison from local Freehand, Codex, and
/// Claude Code directories under `home` (zero network calls).
pub(crate) fn collect_harness_efficiency_in(
    freehand_sessions: &Path,
    codex_sessions: &Path,
    claude_projects: &Path,
    window_days: u64,
    now_secs: u64,
) -> HarnessEfficiencySummary {
    let since_secs = now_secs.saturating_sub(window_days.saturating_mul(86_400));
    let mut rows = Vec::new();

    // Freehand
    let mut fh_row = HarnessStatsRow::new(CliProvider::Freehand);
    if let Ok(entries) = fs::read_dir(freehand_sessions) {
        for entry in entries.flatten().take(METER_SCAN_FILE_LIMIT) {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let meta = dir.join(FREEHAND_META_RELATIVE_PATH);
            if !modified_since(&meta, since_secs) {
                continue;
            }
            if let Some(meter) = read_freehand_session_meter(&dir) {
                fh_row.absorb(&meter);
            }
        }
    }
    if fh_row.sessions > 0 {
        rows.push(fh_row);
    }

    // Codex
    let mut codex_row = HarnessStatsRow::new(CliProvider::Codex);
    let codex_scan = recent_jsonl_files_from_roots(
        &[("Codex".to_owned(), codex_sessions.to_path_buf(), 4)],
        METER_SCAN_FILE_LIMIT,
        FILE_SCAN_VISIT_LIMIT,
    );
    for (_, path) in codex_scan.candidates {
        if !modified_since(&path, since_secs) {
            continue;
        }
        if let Some(meter) = read_codex_session_meter(&path) {
            codex_row.absorb(&meter);
        }
    }
    if codex_row.sessions > 0 {
        rows.push(codex_row);
    }

    // Claude Code
    let mut claude_row = HarnessStatsRow::new(CliProvider::Claude);
    let claude_scan = recent_jsonl_files_from_roots(
        &[("Claude".to_owned(), claude_projects.to_path_buf(), 2)],
        METER_SCAN_FILE_LIMIT,
        FILE_SCAN_VISIT_LIMIT,
    );
    for (_, path) in claude_scan.candidates {
        if !modified_since(&path, since_secs) {
            continue;
        }
        if let Some(meter) = read_claude_session_meter(&path) {
            claude_row.absorb(&meter);
        }
    }
    if claude_row.sessions > 0 {
        rows.push(claude_row);
    }

    rows.sort_by_key(|row| Reverse(row.input_tokens));
    HarnessEfficiencySummary { window_days, rows }
}

pub(crate) fn collect_harness_efficiency(window_days: u64) -> HarnessEfficiencySummary {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return HarnessEfficiencySummary {
            window_days,
            rows: Vec::new(),
        };
    };
    collect_harness_efficiency_in(
        &freehand_sessions_root_for(&home),
        &home.join(CODEX_STORE_DIRECTORY).join("sessions"),
        &home
            .join(CLAUDE_STORE_DIRECTORY)
            .join(CLAUDE_PROJECTS_DIRECTORY),
        window_days,
        now(),
    )
}

fn modified_since(path: &Path, since_secs: u64) -> bool {
    fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|mtime| mtime.duration_since(UNIX_EPOCH).ok())
        .is_some_and(|dur| dur.as_secs() >= since_secs)
}

/// One managed session queued for a background meter read.
#[derive(Debug, Clone)]
pub(crate) struct MeterTarget {
    pub(crate) session_id: Uuid,
    pub(crate) provider: CliProvider,
    pub(crate) explicit_path: Option<PathBuf>,
    pub(crate) native_id: Option<String>,
    pub(crate) workspace: PathBuf,
}

/// Resolve per-session meters for the given managed sessions plus the 7-day
/// cross-agent efficiency summary. Intended to run on a background worker thread.
pub(crate) fn refresh_meter_snapshot(targets: &[MeterTarget]) -> MeterSnapshot {
    let mut by_session = HashMap::new();
    let mut cache = MeterCache::default();
    for target in targets {
        let resolved_path = target
            .explicit_path
            .as_ref()
            .filter(|p| p.is_file() || p.is_dir())
            .cloned()
            .or_else(|| {
                target.native_id.as_deref().and_then(|sid| {
                    native_session_path_for_project(target.provider, &target.workspace, sid)
                })
            });
        let Some(path) = resolved_path else {
            continue;
        };
        if let Some(meter) = cache.read_cached(target.provider, &path) {
            by_session.insert(target.session_id, meter);
        }
    }
    let summary = collect_harness_efficiency(METER_STATS_WINDOW_DAYS);
    MeterSnapshot {
        by_session,
        summary,
    }
}
