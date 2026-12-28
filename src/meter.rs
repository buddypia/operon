//! Local runtime meter and cross-agent efficiency telemetry (change 333).
//!
//! Reads local session logs for Codex CLI and Claude Code with zero network
//! calls, so Operon surfaces live context fullness, prompt-cache hit ratio,
//! token usage, and estimated API cost per session and across the last 7 days.
//! Transcripts are append-only and large, so one `MeterIndex` lives as long as
//! the app and parses only what was appended since the last refresh.

use crate::*;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;

mod plan_usage;
pub(crate) use plan_usage::*;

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

/// Built-in API pricing table.
/// Models absent from this table are counted without fabricating a dollar cost.
const MODEL_PRICING: &[(&str, ModelRates)] = &[
    // OpenAI
    (
        "gpt-6.3-astra",
        tiered_rates(8.0, 0.40, 10.0, 40.0, 272_000, (16.0, 0.80, 20.0, 60.0)),
    ),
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
    ("claude-opus-5-6", flat_rates(4.0, 0.20, 5.0, 20.0)),
    ("claude-opus-5-5", flat_rates(4.0, 0.20, 5.0, 20.0)),
    ("claude-opus-5", flat_rates(5.0, 0.50, 6.25, 25.0)),
    ("claude-opus-4-8", flat_rates(5.0, 0.50, 6.25, 25.0)),
    ("claude-opus-4-7", flat_rates(5.0, 0.50, 6.25, 25.0)),
    ("claude-opus-4-6", flat_rates(5.0, 0.50, 6.25, 25.0)),
    ("claude-opus-4-5", flat_rates(5.0, 0.50, 6.25, 25.0)),
    ("claude-sonnet-5-6", flat_rates(2.0, 0.10, 2.50, 10.0)),
    ("claude-sonnet-5-5", flat_rates(2.0, 0.10, 2.50, 10.0)),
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
    // Carbon/Argon: $2/$10 promo ended 2026-11-30; $4/$20 from 2026-12-01.
    ("gemini-4-carbon", flat_rates(4.0, 0.20, 4.0, 20.0)),
    ("gemini-4-argon", flat_rates(4.0, 0.20, 4.0, 20.0)),
    // 3.8/3.6 Flash: intro $0.75/$3.75 through 2026-12-31; $1.50/$7.50 from 2027-01-01.
    ("gemini-3.8-flash", flat_rates(1.50, 0.15, 1.50, 7.50)),
    ("gemini-3.6-flash", flat_rates(1.50, 0.15, 1.50, 7.50)),
    ("gemini-3.5-flash-lite", flat_rates(0.30, 0.03, 0.30, 2.50)),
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
    ("gpt-6.3-astra", 1_050_000),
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
    ("claude-opus-5-6", 1_000_000),
    ("claude-opus-5-5", 1_000_000),
    ("claude-opus-5", 1_000_000),
    ("claude-opus-4-8", 1_000_000),
    ("claude-opus-4-7", 1_000_000),
    ("claude-opus-4-6", 1_000_000),
    ("claude-opus-4-5", 200_000),
    ("claude-sonnet-5-6", 1_000_000),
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

/// Every model the pricing table names, in table order. The model picker
/// reads Claude's versions off this (`claude_model_options`), so a release is
/// written down once, here.
pub(crate) fn priced_model_keys() -> impl Iterator<Item = &'static str> {
    MODEL_PRICING.iter().map(|(key, _)| *key)
}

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
    /// When the conversation's last answer was written, in Unix seconds.
    pub(crate) last_turn_at: Option<u64>,
}

impl SessionMeter {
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
    if tokens >= 100_000_000_000 {
        format!("{:.0}B", tokens as f64 / 1_000_000_000.0)
    } else if tokens >= 10_000_000_000 {
        format!("{:.1}B", tokens as f64 / 1_000_000_000.0)
    } else if tokens >= 1_000_000_000 {
        format!("{:.2}B", tokens as f64 / 1_000_000_000.0)
    } else if tokens >= 100_000_000 {
        format!("{:.0}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 10_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 1_000_000 {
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
    let sign = if usd < 0.0 { "-" } else { "" };
    let abs = usd.abs();
    if abs < 0.01 && abs > 0.0 {
        return format!("{sign}${abs:.3}");
    }
    let fixed = format!("{abs:.2}");
    let (int_part, frac_part) = fixed.split_once('.').unwrap_or((&fixed, "00"));
    if int_part.len() > 3 {
        let mut with_commas = String::with_capacity(int_part.len() + int_part.len() / 3);
        for (idx, ch) in int_part.chars().enumerate() {
            if idx > 0 && (int_part.len() - idx) % 3 == 0 {
                with_commas.push(',');
            }
            with_commas.push(ch);
        }
        format!("{sign}${with_commas}.{frac_part}")
    } else {
        format!("{sign}${fixed}")
    }
}

/// Aggregated usage for one harness (Codex CLI, Claude Code) over the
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

/// Token and estimated API-cost totals aggregated over a rolling time window.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TokenWindowTotals {
    pub(crate) calls: u64,
    pub(crate) input_tokens: u64,
    pub(crate) cached_tokens: u64,
    pub(crate) cache_write_tokens: u64,
    pub(crate) output_tokens: u64,
    pub(crate) cost_usd: f64,
}

impl TokenWindowTotals {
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

    fn add(&mut self, other: &Self) {
        self.calls = self.calls.saturating_add(other.calls);
        self.input_tokens = self.input_tokens.saturating_add(other.input_tokens);
        self.cached_tokens = self.cached_tokens.saturating_add(other.cached_tokens);
        self.cache_write_tokens = self
            .cache_write_tokens
            .saturating_add(other.cache_write_tokens);
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens);
        self.cost_usd += other.cost_usd;
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.calls == 0 && self.input_tokens == 0 && self.output_tokens == 0
    }
}

/// Rolling 5h / 24h / 7d local token usage for one CLI provider.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ProviderTokenBreakdown {
    pub(crate) last_5h: TokenWindowTotals,
    pub(crate) last_24h: TokenWindowTotals,
    pub(crate) last_7d: TokenWindowTotals,
    pub(crate) latest_activity_at: Option<u64>,
}

/// Snapshot returned by the background meter refresh worker.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct MeterSnapshot {
    pub(crate) by_session: HashMap<Uuid, SessionMeter>,
    pub(crate) summary: HarnessEfficiencySummary,
    pub(crate) by_provider: HashMap<CliProvider, ProviderTokenBreakdown>,
}

/// Bytes the 7-day summary may read in one refresh. A first launch can find
/// gigabytes of transcripts, so the summary catches up over several refreshes.
const METER_SUMMARY_BYTES_PER_REFRESH: u64 = 128 * 1024 * 1024;
/// How long a Codex conversation without a rollout file is left alone.
const METER_PATH_RETRY: Duration = Duration::from_secs(60);

/// When a transcript's record was written, in Unix seconds.
fn record_seconds(record: &serde_json::Value) -> Option<u64> {
    parse_rfc3339_utc_seconds(record.get("timestamp")?.as_str()?)
}

/// Running totals of one transcript.
#[derive(Debug, Default)]
struct Tally {
    meter: SessionMeter,
    /// Claude repeats a response's record; hashes of `(message.id, requestId)`.
    seen: HashSet<u64>,
    cost: f64,
    unpriced: bool,
    saw_usage: bool,
    /// Per-hour token buckets (epoch / 3600) for 5h / 24h / 7d breakdowns.
    hourly: HashMap<u64, TokenWindowTotals>,
    latest_ts: Option<u64>,
    /// Previous Codex cumulative tuple so duplicate heartbeats are not double-counted.
    last_codex_totals: Option<(u64, u64, u64, u64)>,
}

impl Tally {
    fn record_hour(
        &mut self,
        ts: u64,
        inp: u64,
        cached: u64,
        cache_write: u64,
        out: u64,
        cost: f64,
    ) {
        self.latest_ts = Some(self.latest_ts.map_or(ts, |prev| prev.max(ts)));
        let bucket = self.hourly.entry(ts / 3600).or_default();
        bucket.calls = bucket.calls.saturating_add(1);
        bucket.input_tokens = bucket.input_tokens.saturating_add(inp);
        bucket.cached_tokens = bucket.cached_tokens.saturating_add(cached);
        bucket.cache_write_tokens = bucket.cache_write_tokens.saturating_add(cache_write);
        bucket.output_tokens = bucket.output_tokens.saturating_add(out);
        bucket.cost_usd += cost;
    }

    /// Codex: model from `turn_context`, cumulative `total_token_usage` and
    /// latest `last_token_usage` from `event_msg/token_count`.
    fn absorb_codex(&mut self, line: &str) {
        if !line.contains("token_count") && !line.contains("turn_context") {
            return;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            return;
        };
        let Some(payload) = value.get("payload") else {
            return;
        };
        let meter = &mut self.meter;
        match value.get("type").and_then(serde_json::Value::as_str) {
            Some("turn_context") => {
                if let Some(m) = payload.get("model").and_then(serde_json::Value::as_str) {
                    if !m.trim().is_empty() {
                        meter.model = Some(m.to_owned());
                    }
                }
            }
            Some("event_msg")
                if payload.get("type").and_then(serde_json::Value::as_str)
                    == Some("token_count") =>
            {
                let Some(info) = payload.get("info").filter(|i| !i.is_null()) else {
                    return;
                };
                meter.calls = meter.calls.saturating_add(1);
                meter.last_turn_at = meter.last_turn_at.max(record_seconds(&value));
                if let Some(win) = info
                    .get("model_context_window")
                    .and_then(serde_json::Value::as_u64)
                {
                    meter.context_window = Some(win);
                }
                let mut total_changed = false;
                if let Some(total) = info.get("total_token_usage") {
                    self.saw_usage = true;
                    for (name, slot) in [
                        ("input_tokens", &mut meter.input_tokens),
                        ("cached_input_tokens", &mut meter.cached_tokens),
                        ("cache_write_input_tokens", &mut meter.cache_write_tokens),
                        ("output_tokens", &mut meter.output_tokens),
                    ] {
                        if let Some(count) = total.get(name).and_then(serde_json::Value::as_u64) {
                            *slot = count;
                        }
                    }
                    let cur = (
                        meter.input_tokens,
                        meter.cached_tokens,
                        meter.cache_write_tokens,
                        meter.output_tokens,
                    );
                    if self.last_codex_totals != Some(cur) {
                        total_changed = true;
                        self.last_codex_totals = Some(cur);
                    }
                }
                let last = info.get("last_token_usage");
                let last_inp = last
                    .and_then(|l| l.get("input_tokens"))
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0);
                if last_inp > 0 {
                    meter.last_context_tokens = last_inp;
                }
                if total_changed {
                    let ts = value
                        .get("timestamp")
                        .and_then(serde_json::Value::as_str)
                        .and_then(parse_iso8601_epoch);
                    if let (Some(ts), Some(last)) = (ts, last) {
                        let count = |name: &str| {
                            last.get(name)
                                .and_then(serde_json::Value::as_u64)
                                .unwrap_or(0)
                        };
                        let cached = count("cached_input_tokens");
                        let cache_write = count("cache_write_input_tokens");
                        let out = count("output_tokens");
                        let step_cost = meter
                            .model
                            .as_deref()
                            .and_then(|m| estimate_cost_usd(m, last_inp, cached, cache_write, out))
                            .unwrap_or(0.0);
                        self.record_hour(ts, last_inp, cached, cache_write, out, step_cost);
                    }
                }
            }
            _ => {}
        }
    }

    /// Claude Code: `assistant` records deduplicated by
    /// `(message.id, requestId)`; input, cache and output are summed.
    fn absorb_claude(&mut self, line: &str) {
        if !line.contains("\"assistant\"") || !line.contains("\"usage\"") {
            return;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            return;
        };
        if value.get("type").and_then(serde_json::Value::as_str) != Some("assistant") {
            return;
        }
        let Some(msg) = value.get("message") else {
            return;
        };
        let Some(usage) = msg.get("usage") else {
            return;
        };
        self.meter.last_turn_at = self.meter.last_turn_at.max(record_seconds(&value));
        let mut hasher = DefaultHasher::new();
        msg.get("id")
            .and_then(serde_json::Value::as_str)
            .hash(&mut hasher);
        value
            .get("requestId")
            .and_then(serde_json::Value::as_str)
            .hash(&mut hasher);
        if !self.seen.insert(hasher.finish()) {
            return;
        }
        let count = |name: &str| {
            usage
                .get(name)
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0)
        };
        let cache_read = count("cache_read_input_tokens");
        let cache_write = count("cache_creation_input_tokens");
        let out = count("output_tokens");
        let step_input = count("input_tokens")
            .saturating_add(cache_read)
            .saturating_add(cache_write);
        let mut step_cost = 0.0;
        let meter = &mut self.meter;
        if let Some(m) = msg.get("model").and_then(serde_json::Value::as_str) {
            if !m.trim().is_empty() {
                meter.model = Some(m.to_owned());
            }
            match estimate_cost_usd(m, step_input, cache_read, cache_write, out) {
                Some(cost) => {
                    step_cost = cost;
                    self.cost += cost;
                }
                None => self.unpriced = true,
            }
        } else {
            self.unpriced = true;
        }
        self.saw_usage = true;
        meter.calls = meter.calls.saturating_add(1);
        meter.input_tokens = meter.input_tokens.saturating_add(step_input);
        meter.cached_tokens = meter.cached_tokens.saturating_add(cache_read);
        meter.cache_write_tokens = meter.cache_write_tokens.saturating_add(cache_write);
        meter.output_tokens = meter.output_tokens.saturating_add(out);
        if step_input > 0 {
            meter.last_context_tokens = step_input;
        }
        if let Some(ts) = value
            .get("timestamp")
            .and_then(serde_json::Value::as_str)
            .and_then(parse_iso8601_epoch)
        {
            self.record_hour(ts, step_input, cache_read, cache_write, out, step_cost);
        }
    }

    fn reading(&self, provider: CliProvider) -> Option<SessionMeter> {
        if !self.saw_usage {
            return None;
        }
        let mut meter = self.meter.clone();
        meter.context_window = meter
            .context_window
            .or_else(|| meter.model.as_deref().and_then(model_context_window));
        meter.cost_usd = if provider == CliProvider::Claude {
            (!self.unpriced).then_some(self.cost)
        } else {
            meter.model.as_deref().and_then(|model| {
                estimate_cost_usd(
                    model,
                    meter.input_tokens,
                    meter.cached_tokens,
                    meter.cache_write_tokens,
                    meter.output_tokens,
                )
            })
        };
        Some(meter)
    }
}

/// How far one transcript has been read, and what was found up to there.
#[derive(Debug, Default)]
struct IndexedFile {
    /// `(device, inode)`: a replaced file starts over.
    identity: (u64, u64),
    len: u64,
    mtime: (i64, i64),
    /// End of the last complete line parsed.
    offset: u64,
    /// Everything up to `len` has been looked at.
    caught_up: bool,
    tally: Tally,
    reading: Option<SessionMeter>,
}

impl IndexedFile {
    /// Parse what was appended since the last call, stopping at the first line
    /// boundary after `budget` runs out. An unchanged file is not opened.
    fn update(
        &mut self,
        provider: CliProvider,
        path: &Path,
        meta: &fs::Metadata,
        budget: &mut u64,
    ) {
        let identity = (meta.dev(), meta.ino());
        let mtime = (meta.mtime(), meta.mtime_nsec());
        let rewritten = self.identity != identity
            || meta.len() < self.len
            || (meta.len() == self.len && self.mtime != mtime);
        if rewritten {
            *self = Self {
                identity,
                ..Self::default()
            };
        } else if self.caught_up && meta.len() == self.len {
            return;
        }
        self.len = meta.len();
        self.mtime = mtime;
        self.caught_up = false;
        if *budget == 0 {
            return;
        }
        self.caught_up = self.parse_appended(provider, path, budget).unwrap_or(false);
        self.reading = self.tally.reading(provider);
    }

    /// `Ok(true)` when the end was reached. A trailing line without its newline
    /// is still being written and is left for next time.
    fn parse_appended(
        &mut self,
        provider: CliProvider,
        path: &Path,
        budget: &mut u64,
    ) -> std::io::Result<bool> {
        let mut file = fs::File::open(path)?;
        file.seek(SeekFrom::Start(self.offset))?;
        let mut reader = BufReader::new(file.take(self.len.saturating_sub(self.offset)));
        let mut line = Vec::new();
        let mut pending = 0u64;
        let mut oversized = false;
        loop {
            if pending == 0 && *budget == 0 {
                return Ok(false);
            }
            // A line longer than the cap is skipped rather than held in memory.
            let read = (&mut reader)
                .take(METER_FILE_READ_MAX_BYTES)
                .read_until(b'\n', &mut line)? as u64;
            if read == 0 {
                return Ok(true);
            }
            pending += read;
            *budget = budget.saturating_sub(read);
            if line.ends_with(b"\n") {
                if !oversized {
                    let text = String::from_utf8_lossy(&line);
                    match provider {
                        CliProvider::Claude => self.tally.absorb_claude(&text),
                        _ => self.tally.absorb_codex(&text),
                    }
                }
                self.offset += pending;
                pending = 0;
                oversized = false;
                line.clear();
            } else if line.len() as u64 >= METER_FILE_READ_MAX_BYTES {
                oversized = true;
                line.clear();
            }
        }
    }
}

/// Where a Codex conversation's rollout was found, or when it was not.
#[derive(Debug)]
enum RolloutLookup {
    Found(PathBuf),
    Missing(Instant),
}

/// Everything the meter remembers between refreshes. Touched only by the
/// background meter job.
#[derive(Debug, Default)]
pub(crate) struct MeterIndex {
    files: HashMap<PathBuf, IndexedFile>,
    rollouts: HashMap<String, RolloutLookup>,
}

/// Where and when one refresh looks.
pub(crate) struct MeterScan<'a> {
    pub(crate) codex_sessions: &'a Path,
    pub(crate) claude_projects: &'a Path,
    pub(crate) now_secs: u64,
    pub(crate) now: Instant,
    pub(crate) summary_budget: u64,
}

impl MeterIndex {
    /// Per-session meters for `targets`, then the 7-day summary from the same
    /// per-file totals. Sessions' own files are read first and in full.
    pub(crate) fn refresh(&mut self, targets: &[MeterTarget], scan: &MeterScan) -> MeterSnapshot {
        self.find_rollouts(targets, scan);
        let mut live = HashSet::new();
        let mut by_session = HashMap::new();
        for target in targets {
            let Some(path) = self.transcript_of(target, scan.claude_projects) else {
                continue;
            };
            let mut unbounded = u64::MAX;
            if let Some(reading) =
                self.read_session_meter(target.provider, &path, 0, &mut unbounded)
            {
                by_session.insert(target.session_id, reading);
            }
            live.insert(path);
        }
        let (summary, by_provider) = self.collect_harness_efficiency(scan, &mut live);
        self.files.retain(|path, _| live.contains(path));
        MeterSnapshot {
            by_session,
            summary,
            by_provider,
        }
    }

    /// The file's totals, or `None` when it is gone, older than `since_secs`,
    /// or holds no usage so far.
    fn read_session_meter(
        &mut self,
        provider: CliProvider,
        path: &Path,
        since_secs: u64,
        budget: &mut u64,
    ) -> Option<SessionMeter> {
        let meta = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
        if u64::try_from(meta.mtime()).unwrap_or(0) < since_secs {
            return None;
        }
        let file = self.files.entry(path.to_path_buf()).or_default();
        file.update(provider, path, &meta, budget);
        file.reading.clone()
    }

    /// One walk for every Codex conversation whose rollout is not known yet.
    fn find_rollouts(&mut self, targets: &[MeterTarget], scan: &MeterScan) {
        let ids: HashSet<&str> = targets
            .iter()
            .filter(|target| target.provider == CliProvider::Codex)
            .filter(|target| !target.explicit_path.as_ref().is_some_and(|p| p.is_file()))
            .filter_map(|target| target.native_id.as_deref())
            .collect();
        self.rollouts.retain(|id, _| ids.contains(id.as_str()));
        let wanted: HashSet<&str> = ids
            .into_iter()
            .filter(|id| match self.rollouts.get(*id) {
                Some(RolloutLookup::Found(path)) => !path.is_file(),
                Some(RolloutLookup::Missing(at)) => {
                    scan.now.saturating_duration_since(*at) >= METER_PATH_RETRY
                }
                None => true,
            })
            .collect();
        if wanted.is_empty() {
            return;
        }
        let mut found = codex_rollout_paths_in(scan.codex_sessions, &wanted);
        for id in wanted {
            let lookup = found
                .remove(id)
                .map_or(RolloutLookup::Missing(scan.now), RolloutLookup::Found);
            self.rollouts.insert(id.to_owned(), lookup);
        }
    }

    fn transcript_of(&self, target: &MeterTarget, claude_projects: &Path) -> Option<PathBuf> {
        if let Some(path) = target.explicit_path.as_ref().filter(|p| p.is_file()) {
            return Some(path.clone());
        }
        let id = target.native_id.as_deref()?;
        match target.provider {
            // One stat, so there is nothing worth remembering.
            CliProvider::Claude => {
                claude_transcript_path_in(claude_projects, &target.workspace, id)
            }
            CliProvider::Codex => match self.rollouts.get(id) {
                Some(RolloutLookup::Found(path)) => Some(path.clone()),
                _ => None,
            },
            CliProvider::Gemini | CliProvider::OpenCode | CliProvider::Grok => None,
        }
    }

    fn collect_harness_efficiency(
        &mut self,
        scan: &MeterScan,
        live: &mut HashSet<PathBuf>,
    ) -> (
        HarnessEfficiencySummary,
        HashMap<CliProvider, ProviderTokenBreakdown>,
    ) {
        let window_days = METER_STATS_WINDOW_DAYS;
        let since_secs = scan
            .now_secs
            .saturating_sub(window_days.saturating_mul(86_400));
        let hour_5h = scan.now_secs.saturating_sub(5 * 3600) / 3600;
        let hour_24h = scan.now_secs.saturating_sub(24 * 3600) / 3600;
        let hour_7d = since_secs / 3600;
        let mut budget = scan.summary_budget;
        let mut rows = Vec::new();
        let mut by_provider = HashMap::new();
        for (provider, root, depth) in [
            (CliProvider::Codex, scan.codex_sessions, 4),
            (CliProvider::Claude, scan.claude_projects, 2),
        ] {
            let recent = recent_jsonl_files_from_roots(
                &[(String::new(), root.to_path_buf(), depth)],
                METER_SCAN_FILE_LIMIT,
                FILE_SCAN_VISIT_LIMIT,
            );
            let mut row = HarnessStatsRow::new(provider);
            let mut breakdown = ProviderTokenBreakdown::default();
            for (_, path) in recent.candidates {
                if let Some(reading) =
                    self.read_session_meter(provider, &path, since_secs, &mut budget)
                {
                    row.absorb(&reading);
                    if let Some(file) = self.files.get_mut(&path) {
                        file.tally.hourly.retain(|&hour, _| hour >= hour_7d);
                        for (&hour, totals) in &file.tally.hourly {
                            if hour >= hour_5h {
                                breakdown.last_5h.add(totals);
                            }
                            if hour >= hour_24h {
                                breakdown.last_24h.add(totals);
                            }
                            breakdown.last_7d.add(totals);
                        }
                        if let Some(ts) = file.tally.latest_ts {
                            breakdown.latest_activity_at =
                                Some(breakdown.latest_activity_at.map_or(ts, |prev| prev.max(ts)));
                        }
                    }
                }
                live.insert(path);
            }
            if row.sessions > 0 {
                if breakdown.last_7d.is_empty() {
                    breakdown.last_7d = TokenWindowTotals {
                        calls: row.calls,
                        input_tokens: row.input_tokens,
                        cached_tokens: row.cached_tokens,
                        cache_write_tokens: row.cache_write_tokens,
                        output_tokens: row.output_tokens,
                        cost_usd: row.cost_usd,
                    };
                }
                by_provider.insert(provider, breakdown);
                rows.push(row);
            }
        }
        rows.sort_by_key(|row| Reverse(row.input_tokens));
        (HarnessEfficiencySummary { window_days, rows }, by_provider)
    }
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

/// Refresh the meters from the real local stores. Intended to run on a
/// background worker thread.
pub(crate) fn refresh_meter_snapshot(
    index: &mut MeterIndex,
    targets: &[MeterTarget],
) -> MeterSnapshot {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return MeterSnapshot::default();
    };
    index.refresh(
        targets,
        &MeterScan {
            codex_sessions: &home.join(CODEX_STORE_DIRECTORY).join("sessions"),
            claude_projects: &home
                .join(CLAUDE_STORE_DIRECTORY)
                .join(CLAUDE_PROJECTS_DIRECTORY),
            now_secs: now(),
            now: Instant::now(),
            summary_budget: METER_SUMMARY_BYTES_PER_REFRESH,
        },
    )
}
