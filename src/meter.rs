//! Local runtime meter and cross-agent efficiency telemetry (change 333).
//!
//! Reads local session logs for Codex CLI and Claude Code with zero network
//! calls, so Operon surfaces live context fullness, prompt-cache hit ratio,
//! token usage, and estimated API cost per session and across the last 7 days.
//! Transcripts are append-only and large, so one `MeterIndex` lives as long as
//! the app and parses only what was appended since the last refresh.

use crate::*;
use std::borrow::Cow;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

mod plan_usage;
pub(crate) use plan_usage::*;
mod usage_limit;
pub(crate) use usage_limit::*;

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
        tiered_rates(5.0, 0.50, 6.25, 30.0, 272_000, (10.0, 1.0, 12.50, 45.0)),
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
    ("gemini-helium", flat_rates(1.50, 0.075, 1.50, 7.50)),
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
    ("gemini-helium", 1_048_576),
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
#[allow(dead_code)]
pub(crate) fn canonical_model_key(model: &str) -> String {
    canonical_model_key_cow(model).into_owned()
}

fn canonical_model_key_cow(model: &str) -> Cow<'_, str> {
    let without_account = model.split('@').next().unwrap_or(model);
    let slug = without_account
        .rsplit('/')
        .next()
        .unwrap_or(without_account);
    let slug = slug.split(':').next().unwrap_or(slug).trim();
    let low: Cow<'_, str> = if slug.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(slug.to_ascii_lowercase())
    } else {
        Cow::Borrowed(slug)
    };
    if MODEL_PRICING.iter().any(|(key, _)| *key == low.as_ref()) {
        return low;
    }
    // Strip trailing 8-digit dated snapshot suffix like `-20250929`.
    let stripped = strip_date_suffix(low.as_ref());
    if MODEL_PRICING.iter().any(|(key, _)| *key == stripped) {
        return Cow::Owned(stripped.to_owned());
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
                return Cow::Owned(tail.to_owned());
            }
            // Also normalize dotted Claude versions like `claude-opus-5.5` -> `claude-opus-5-5`.
            let dashed = tail.replace('.', "-");
            if MODEL_PRICING.iter().any(|(key, _)| *key == dashed) {
                return Cow::Owned(dashed);
            }
            return Cow::Owned(tail.to_owned());
        }
    }
    MODEL_PRICING
        .iter()
        .map(|(key, _)| *key)
        .filter(|key| {
            stripped
                .strip_suffix(key)
                .is_some_and(|prefix| prefix.ends_with('-'))
        })
        .max_by_key(|key| key.len())
        .map(Cow::Borrowed)
        .unwrap_or_else(|| Cow::Owned(stripped.to_owned()))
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

fn model_rates(model: &str) -> Option<ModelRates> {
    let key = canonical_model_key_cow(model);
    MODEL_PRICING
        .iter()
        .find_map(|(name, rates)| (*name == key.as_ref()).then_some(*rates))
}

fn estimate_cost_from_rates(
    rates: ModelRates,
    input_tokens: u64,
    cached_tokens: u64,
    cache_write_tokens: u64,
    output_tokens: u64,
) -> f64 {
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
    (plain_input as f64 * inp_rate
        + cached_tokens as f64 * cache_rate
        + cache_write_tokens as f64 * write_rate
        + output_tokens as f64 * out_rate)
        / 1_000_000.0
}

pub(crate) fn model_context_window(model: &str) -> Option<u64> {
    let key = canonical_model_key_cow(model);
    MODEL_CONTEXT_WINDOWS
        .iter()
        .find_map(|(name, window)| (*name == key.as_ref()).then_some(*window))
}

/// Estimate API cost in USD from cumulative token counts (where `input_tokens`
/// includes `cached_tokens` and `cache_write_tokens`).
#[allow(dead_code)]
pub(crate) fn estimate_cost_usd(
    model: &str,
    input_tokens: u64,
    cached_tokens: u64,
    cache_write_tokens: u64,
    output_tokens: u64,
) -> Option<f64> {
    let rates = model_rates(model)?;
    Some(estimate_cost_from_rates(
        rates,
        input_tokens,
        cached_tokens,
        cache_write_tokens,
        output_tokens,
    ))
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

#[inline]
fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.len() < needle.len() {
        return false;
    }
    let anchor = needle.len() / 2;
    let anchor_byte = needle[anchor];
    let after = needle.len() - anchor;
    let max_start = haystack.len() - needle.len();
    let search_end = haystack.len() - after + 1;
    let mut pos = 0;
    while pos <= max_start {
        let Some(rel) = haystack[pos + anchor..search_end]
            .iter()
            .position(|&b| b == anchor_byte)
        else {
            return false;
        };
        let start = pos + rel;
        if &haystack[start..start + needle.len()] == needle {
            return true;
        }
        pos = start + 1;
    }
    false
}

#[inline]
fn contains_bytes_tail_first(haystack: &[u8], needle: &[u8]) -> bool {
    const TAIL_WINDOW: usize = 512;
    if haystack.len() <= TAIL_WINDOW {
        return contains_bytes(haystack, needle);
    }
    let tail_start = haystack.len() - TAIL_WINDOW;
    if contains_bytes(&haystack[tail_start..], needle) {
        return true;
    }
    let prefix_end = (tail_start + needle.len().saturating_sub(1)).min(haystack.len());
    contains_bytes(&haystack[..prefix_end], needle)
}

#[derive(Debug, Default)]
struct FileReadScratch {
    chunk: Vec<u8>,
    line: Vec<u8>,
}

/// Distinguishes a missing JSON object field from an explicit `null`, matching
/// `serde_json::Value::get(...)` semantics on fallback-free fast paths.
#[derive(Default)]
enum MaybeNull<T> {
    #[default]
    Missing,
    Null,
    Present(T),
}

impl<'de, T: serde::Deserialize<'de>> serde::Deserialize<'de> for MaybeNull<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Option::<T>::deserialize(deserializer)? {
            Some(value) => Ok(Self::Present(value)),
            None => Ok(Self::Null),
        }
    }
}

#[derive(serde::Deserialize)]
struct ClaudeMeterLine<'a> {
    #[serde(rename = "type", borrow)]
    kind: Option<Cow<'a, str>>,
    #[serde(rename = "requestId", borrow)]
    request_id: Option<Cow<'a, str>>,
    #[serde(borrow)]
    timestamp: Option<Cow<'a, str>>,
    #[serde(borrow)]
    message: Option<ClaudeMeterMessage<'a>>,
}

#[derive(serde::Deserialize)]
struct ClaudeMeterMessage<'a> {
    #[serde(borrow)]
    id: Option<Cow<'a, str>>,
    #[serde(borrow)]
    model: Option<Cow<'a, str>>,
    #[serde(default)]
    usage: MaybeNull<ClaudeMeterUsage>,
}

#[derive(Default, serde::Deserialize)]
struct ClaudeMeterUsage {
    input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    output_tokens: Option<u64>,
}

#[derive(serde::Deserialize)]
struct CodexMeterLine<'a> {
    #[serde(rename = "type", borrow)]
    kind: Option<Cow<'a, str>>,
    #[serde(borrow)]
    timestamp: Option<Cow<'a, str>>,
    #[serde(borrow)]
    payload: Option<CodexMeterPayload<'a>>,
}

#[derive(serde::Deserialize)]
struct CodexMeterPayload<'a> {
    #[serde(rename = "type", borrow)]
    kind: Option<Cow<'a, str>>,
    #[serde(borrow)]
    model: Option<Cow<'a, str>>,
    info: Option<CodexMeterInfo>,
}

#[derive(serde::Deserialize)]
struct CodexMeterInfo {
    model_context_window: Option<u64>,
    #[serde(default)]
    total_token_usage: MaybeNull<CodexMeterUsage>,
    #[serde(default)]
    last_token_usage: MaybeNull<CodexMeterUsage>,
}

#[derive(Default, serde::Deserialize)]
struct CodexMeterUsage {
    input_tokens: Option<u64>,
    cached_input_tokens: Option<u64>,
    cache_write_input_tokens: Option<u64>,
    output_tokens: Option<u64>,
}

fn parse_json_value_fallback(line: &[u8]) -> Option<serde_json::Value> {
    if let Ok(value) = serde_json::from_slice::<serde_json::Value>(line) {
        return Some(value);
    }
    if line.iter().any(|&b| b >= 0x80) {
        let text = String::from_utf8_lossy(line);
        return serde_json::from_str::<serde_json::Value>(&text).ok();
    }
    None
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
    /// Cached pricing rates for `meter.model` to avoid re-scanning `MODEL_PRICING`.
    cached_rates: Option<Option<ModelRates>>,
}

impl Tally {
    fn set_model(&mut self, model: &str) {
        if !model.trim().is_empty() && self.meter.model.as_deref() != Some(model) {
            self.meter.model = Some(model.to_owned());
            self.cached_rates = Some(model_rates(model));
        }
    }

    fn estimate_current_model_cost(
        &self,
        input_tokens: u64,
        cached_tokens: u64,
        cache_write_tokens: u64,
        output_tokens: u64,
    ) -> Option<f64> {
        let rates = match self.cached_rates {
            Some(rates) => rates?,
            None => model_rates(self.meter.model.as_deref()?)?,
        };
        Some(estimate_cost_from_rates(
            rates,
            input_tokens,
            cached_tokens,
            cache_write_tokens,
            output_tokens,
        ))
    }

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
    fn absorb_codex(&mut self, line: &[u8]) {
        if !contains_bytes(line, b"token_count") && !contains_bytes(line, b"turn_context") {
            return;
        }
        if let Ok(record) = serde_json::from_slice::<CodexMeterLine<'_>>(line) {
            let Some(payload) = record.payload else {
                return;
            };
            match record.kind.as_deref() {
                Some("turn_context") => {
                    if let Some(m) = payload.model.as_deref() {
                        self.set_model(m);
                    }
                }
                Some("event_msg") if payload.kind.as_deref() == Some("token_count") => {
                    let Some(info) = payload.info else {
                        return;
                    };
                    let ts_str = record.timestamp.as_deref();
                    self.apply_codex_token_count(
                        ts_str,
                        info.model_context_window,
                        info.total_token_usage,
                        info.last_token_usage,
                    );
                }
                _ => {}
            }
            return;
        }
        let Some(value) = parse_json_value_fallback(line) else {
            return;
        };
        self.absorb_codex_value(&value);
    }

    fn apply_codex_token_count(
        &mut self,
        ts_str: Option<&str>,
        context_window: Option<u64>,
        total_token_usage: MaybeNull<CodexMeterUsage>,
        last_token_usage: MaybeNull<CodexMeterUsage>,
    ) {
        self.meter.calls = self.meter.calls.saturating_add(1);
        self.meter.last_turn_at = self
            .meter
            .last_turn_at
            .max(ts_str.and_then(parse_rfc3339_utc_seconds));
        if let Some(win) = context_window {
            self.meter.context_window = Some(win);
        }
        let mut total_changed = false;
        match total_token_usage {
            MaybeNull::Missing => {}
            MaybeNull::Null => {
                self.saw_usage = true;
                let cur = (
                    self.meter.input_tokens,
                    self.meter.cached_tokens,
                    self.meter.cache_write_tokens,
                    self.meter.output_tokens,
                );
                if self.last_codex_totals != Some(cur) {
                    total_changed = true;
                    self.last_codex_totals = Some(cur);
                }
            }
            MaybeNull::Present(total) => {
                self.saw_usage = true;
                if let Some(count) = total.input_tokens {
                    self.meter.input_tokens = count;
                }
                if let Some(count) = total.cached_input_tokens {
                    self.meter.cached_tokens = count;
                }
                if let Some(count) = total.cache_write_input_tokens {
                    self.meter.cache_write_tokens = count;
                }
                if let Some(count) = total.output_tokens {
                    self.meter.output_tokens = count;
                }
                let cur = (
                    self.meter.input_tokens,
                    self.meter.cached_tokens,
                    self.meter.cache_write_tokens,
                    self.meter.output_tokens,
                );
                if self.last_codex_totals != Some(cur) {
                    total_changed = true;
                    self.last_codex_totals = Some(cur);
                }
            }
        }
        let last = match last_token_usage {
            MaybeNull::Missing => None,
            MaybeNull::Null => Some(CodexMeterUsage::default()),
            MaybeNull::Present(usage) => Some(usage),
        };
        let last_inp = last.as_ref().and_then(|l| l.input_tokens).unwrap_or(0);
        if last_inp > 0 {
            self.meter.last_context_tokens = last_inp;
        }
        if total_changed {
            let ts = ts_str.and_then(parse_iso8601_epoch);
            if let (Some(ts), Some(last)) = (ts, last) {
                let cached = last.cached_input_tokens.unwrap_or(0);
                let cache_write = last.cache_write_input_tokens.unwrap_or(0);
                let out = last.output_tokens.unwrap_or(0);
                let step_cost = self
                    .estimate_current_model_cost(last_inp, cached, cache_write, out)
                    .unwrap_or(0.0);
                self.record_hour(ts, last_inp, cached, cache_write, out, step_cost);
            }
        }
    }

    fn absorb_codex_value(&mut self, value: &serde_json::Value) {
        let Some(payload) = value.get("payload") else {
            return;
        };
        match value.get("type").and_then(serde_json::Value::as_str) {
            Some("turn_context") => {
                if let Some(m) = payload.get("model").and_then(serde_json::Value::as_str) {
                    self.set_model(m);
                }
            }
            Some("event_msg")
                if payload.get("type").and_then(serde_json::Value::as_str)
                    == Some("token_count") =>
            {
                let Some(info) = payload.get("info").filter(|i| !i.is_null()) else {
                    return;
                };
                let parse_usage = |obj: &serde_json::Value| CodexMeterUsage {
                    input_tokens: obj.get("input_tokens").and_then(serde_json::Value::as_u64),
                    cached_input_tokens: obj
                        .get("cached_input_tokens")
                        .and_then(serde_json::Value::as_u64),
                    cache_write_input_tokens: obj
                        .get("cache_write_input_tokens")
                        .and_then(serde_json::Value::as_u64),
                    output_tokens: obj.get("output_tokens").and_then(serde_json::Value::as_u64),
                };
                let total_token_usage = match info.get("total_token_usage") {
                    None => MaybeNull::Missing,
                    Some(v) if v.is_null() => MaybeNull::Null,
                    Some(v) => MaybeNull::Present(parse_usage(v)),
                };
                let last_token_usage = match info.get("last_token_usage") {
                    None => MaybeNull::Missing,
                    Some(v) if v.is_null() => MaybeNull::Null,
                    Some(v) => MaybeNull::Present(parse_usage(v)),
                };
                self.apply_codex_token_count(
                    value.get("timestamp").and_then(serde_json::Value::as_str),
                    info.get("model_context_window")
                        .and_then(serde_json::Value::as_u64),
                    total_token_usage,
                    last_token_usage,
                );
            }
            _ => {}
        }
    }

    /// Claude Code: `assistant` records deduplicated by
    /// `(message.id, requestId)`; input, cache and output are summed.
    fn absorb_claude(&mut self, line: &[u8]) {
        if !contains_bytes(line, b"\"assistant\"") || !contains_bytes_tail_first(line, b"\"usage\"")
        {
            return;
        }
        if let Ok(record) = serde_json::from_slice::<ClaudeMeterLine<'_>>(line) {
            if record.kind.as_deref() != Some("assistant") {
                return;
            }
            let Some(msg) = record.message else {
                return;
            };
            let usage = match msg.usage {
                MaybeNull::Missing => return,
                MaybeNull::Null => ClaudeMeterUsage::default(),
                MaybeNull::Present(usage) => usage,
            };
            self.apply_claude_usage(
                record.timestamp.as_deref(),
                msg.id.as_deref(),
                record.request_id.as_deref(),
                msg.model.as_deref(),
                usage,
            );
            return;
        }
        let Some(value) = parse_json_value_fallback(line) else {
            return;
        };
        self.absorb_claude_value(&value);
    }

    fn apply_claude_usage(
        &mut self,
        ts_str: Option<&str>,
        msg_id: Option<&str>,
        request_id: Option<&str>,
        model: Option<&str>,
        usage: ClaudeMeterUsage,
    ) {
        self.meter.last_turn_at = self
            .meter
            .last_turn_at
            .max(ts_str.and_then(parse_rfc3339_utc_seconds));
        let mut hasher = DefaultHasher::new();
        msg_id.hash(&mut hasher);
        request_id.hash(&mut hasher);
        if !self.seen.insert(hasher.finish()) {
            return;
        }
        let cache_read = usage.cache_read_input_tokens.unwrap_or(0);
        let cache_write = usage.cache_creation_input_tokens.unwrap_or(0);
        let out = usage.output_tokens.unwrap_or(0);
        let step_input = usage
            .input_tokens
            .unwrap_or(0)
            .saturating_add(cache_read)
            .saturating_add(cache_write);
        let mut step_cost = 0.0;
        let rates = if let Some(m) = model {
            self.set_model(m);
            if self.meter.model.as_deref() == Some(m) {
                self.cached_rates.flatten()
            } else {
                model_rates(m)
            }
        } else {
            None
        };
        if let Some(rates) = rates {
            let cost = estimate_cost_from_rates(rates, step_input, cache_read, cache_write, out);
            step_cost = cost;
            self.cost += cost;
        } else {
            self.unpriced = true;
        }
        self.saw_usage = true;
        self.meter.calls = self.meter.calls.saturating_add(1);
        self.meter.input_tokens = self.meter.input_tokens.saturating_add(step_input);
        self.meter.cached_tokens = self.meter.cached_tokens.saturating_add(cache_read);
        self.meter.cache_write_tokens = self.meter.cache_write_tokens.saturating_add(cache_write);
        self.meter.output_tokens = self.meter.output_tokens.saturating_add(out);
        if step_input > 0 {
            self.meter.last_context_tokens = step_input;
        }
        if let Some(ts) = ts_str.and_then(parse_iso8601_epoch) {
            self.record_hour(ts, step_input, cache_read, cache_write, out, step_cost);
        }
    }

    fn absorb_claude_value(&mut self, value: &serde_json::Value) {
        if value.get("type").and_then(serde_json::Value::as_str) != Some("assistant") {
            return;
        }
        let Some(msg) = value.get("message") else {
            return;
        };
        let Some(usage) = msg.get("usage") else {
            return;
        };
        let count = |name: &str| usage.get(name).and_then(serde_json::Value::as_u64);
        self.apply_claude_usage(
            value.get("timestamp").and_then(serde_json::Value::as_str),
            msg.get("id").and_then(serde_json::Value::as_str),
            value.get("requestId").and_then(serde_json::Value::as_str),
            msg.get("model").and_then(serde_json::Value::as_str),
            ClaudeMeterUsage {
                input_tokens: count("input_tokens"),
                cache_read_input_tokens: count("cache_read_input_tokens"),
                cache_creation_input_tokens: count("cache_creation_input_tokens"),
                output_tokens: count("output_tokens"),
            },
        );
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
            self.estimate_current_model_cost(
                meter.input_tokens,
                meter.cached_tokens,
                meter.cache_write_tokens,
                meter.output_tokens,
            )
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
    fn update_with_scratch(
        &mut self,
        provider: CliProvider,
        path: &Path,
        meta: &fs::Metadata,
        budget: &mut u64,
        scratch: &mut FileReadScratch,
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
        self.caught_up = self
            .parse_appended_with_scratch(provider, path, budget, scratch)
            .unwrap_or(false);
        self.reading = self.tally.reading(provider);
    }

    /// `Ok(true)` when the end was reached. A trailing line without its newline
    /// is still being written and is left for next time.
    fn parse_appended_with_scratch(
        &mut self,
        provider: CliProvider,
        path: &Path,
        budget: &mut u64,
        scratch: &mut FileReadScratch,
    ) -> std::io::Result<bool> {
        scratch.line.clear();
        let mut file = fs::File::open(path)?;
        file.seek(SeekFrom::Start(self.offset))?;
        let mut remaining = self.len.saturating_sub(self.offset);
        if remaining == 0 {
            return Ok(true);
        }
        let target_cap = usize::try_from(remaining)
            .unwrap_or(usize::MAX)
            .clamp(4 * 1024, 256 * 1024);
        if scratch.chunk.len() < target_cap {
            scratch.chunk.resize(target_cap, 0);
        }
        let mut pos = 0usize;
        let mut filled = 0usize;
        let mut pending = 0u64;
        let mut oversized = false;
        loop {
            if pending == 0 && *budget == 0 {
                scratch.line.clear();
                return Ok(false);
            }
            if pos == filled {
                if remaining == 0 {
                    scratch.line.clear();
                    return Ok(true);
                }
                let to_read = usize::try_from(remaining)
                    .unwrap_or(usize::MAX)
                    .min(scratch.chunk.len());
                let n = loop {
                    match file.read(&mut scratch.chunk[..to_read]) {
                        Ok(n) => break n,
                        Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(err) => {
                            scratch.line.clear();
                            return Err(err);
                        }
                    }
                };
                if n == 0 {
                    scratch.line.clear();
                    return Ok(true);
                }
                remaining = remaining.saturating_sub(n as u64);
                pos = 0;
                filled = n;
            }

            let avail = &scratch.chunk[pos..filled];
            let max_take = if oversized {
                METER_FILE_READ_MAX_BYTES as usize
            } else {
                (METER_FILE_READ_MAX_BYTES as usize).saturating_sub(scratch.line.len())
            };
            let window = &avail[..avail.len().min(max_take)];
            if let Some(nl) = window.iter().position(|&b| b == b'\n') {
                let seg = &window[..=nl];
                let read = seg.len() as u64;
                pending += read;
                *budget = budget.saturating_sub(read);
                pos += seg.len();
                if !oversized {
                    if scratch.line.is_empty() {
                        match provider {
                            CliProvider::Claude => self.tally.absorb_claude(seg),
                            _ => self.tally.absorb_codex(seg),
                        }
                    } else {
                        scratch.line.extend_from_slice(seg);
                        match provider {
                            CliProvider::Claude => self.tally.absorb_claude(&scratch.line),
                            _ => self.tally.absorb_codex(&scratch.line),
                        }
                    }
                }
                self.offset += pending;
                pending = 0;
                oversized = false;
                scratch.line.clear();
            } else {
                let read = window.len() as u64;
                pending += read;
                *budget = budget.saturating_sub(read);
                pos += window.len();
                if !oversized {
                    scratch.line.extend_from_slice(window);
                    if scratch.line.len() as u64 >= METER_FILE_READ_MAX_BYTES {
                        oversized = true;
                        scratch.line.clear();
                    }
                }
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
    scratch: FileReadScratch,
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
        file.update_with_scratch(provider, path, &meta, budget, &mut self.scratch);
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
        struct ParseJob {
            provider: CliProvider,
            cand_idx: usize,
            meta: fs::Metadata,
            rewritten: bool,
        }

        struct ParallelJob {
            provider: CliProvider,
            path: PathBuf,
            meta: fs::Metadata,
            file: IndexedFile,
            bytes_consumed: u64,
        }

        enum BatchItem {
            Cached {
                provider: CliProvider,
                cand_idx: usize,
            },
            Parse(usize),
        }

        let window_days = METER_STATS_WINDOW_DAYS;
        let since_secs = scan
            .now_secs
            .saturating_sub(window_days.saturating_mul(86_400));
        let hour_5h = scan.now_secs.saturating_sub(5 * 3600) / 3600;
        let hour_24h = scan.now_secs.saturating_sub(24 * 3600) / 3600;
        let hour_7d = since_secs / 3600;
        let mut budget = scan.summary_budget;

        let codex_recent = recent_jsonl_files_from_roots(
            &[(String::new(), scan.codex_sessions.to_path_buf(), 4)],
            METER_SCAN_FILE_LIMIT,
            FILE_SCAN_VISIT_LIMIT,
        );
        let claude_recent = recent_jsonl_files_from_roots(
            &[(String::new(), scan.claude_projects.to_path_buf(), 2)],
            METER_SCAN_FILE_LIMIT,
            FILE_SCAN_VISIT_LIMIT,
        );
        let mut candidates =
            Vec::with_capacity(codex_recent.candidates.len() + claude_recent.candidates.len());
        for (_, path) in codex_recent.candidates {
            candidates.push((CliProvider::Codex, path));
        }
        for (_, path) in claude_recent.candidates {
            candidates.push((CliProvider::Claude, path));
        }

        let mut codex_row = HarnessStatsRow::new(CliProvider::Codex);
        let mut codex_breakdown = ProviderTokenBreakdown::default();
        let mut claude_row = HarnessStatsRow::new(CliProvider::Claude);
        let mut claude_breakdown = ProviderTokenBreakdown::default();

        let absorb_file =
            |file: &mut IndexedFile,
             provider: CliProvider,
             codex_row: &mut HarnessStatsRow,
             codex_breakdown: &mut ProviderTokenBreakdown,
             claude_row: &mut HarnessStatsRow,
             claude_breakdown: &mut ProviderTokenBreakdown| {
                let Some(reading) = file.reading.as_ref() else {
                    return;
                };
                let (row, breakdown) = match provider {
                    CliProvider::Codex => (codex_row, codex_breakdown),
                    _ => (claude_row, claude_breakdown),
                };
                row.absorb(reading);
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
            };

        let mut pos = 0usize;
        while pos < candidates.len() {
            if budget == 0 {
                let (provider, ref path) = candidates[pos];
                live.insert(path.clone());
                if let Some(meta) = fs::metadata(path).ok().filter(fs::Metadata::is_file) {
                    if u64::try_from(meta.mtime()).unwrap_or(0) >= since_secs {
                        let file = self.files.entry(path.clone()).or_default();
                        file.update_with_scratch(
                            provider,
                            path,
                            &meta,
                            &mut budget,
                            &mut self.scratch,
                        );
                        absorb_file(
                            file,
                            provider,
                            &mut codex_row,
                            &mut codex_breakdown,
                            &mut claude_row,
                            &mut claude_breakdown,
                        );
                    }
                }
                pos += 1;
                continue;
            }

            let mut batch: Vec<BatchItem> = Vec::new();
            let mut jobs: Vec<ParseJob> = Vec::new();
            let mut batch_bytes = 0u64;
            let mut batch_paths: HashSet<&Path> = HashSet::new();
            let mut boundary_meta: Option<fs::Metadata> = None;

            while pos < candidates.len() {
                let (provider, ref path) = candidates[pos];
                if candidates.len() > 1 && !batch_paths.insert(path.as_path()) {
                    break;
                }
                if !live.contains(path) {
                    live.insert(path.clone());
                }
                let Some(meta) = fs::metadata(path).ok().filter(fs::Metadata::is_file) else {
                    pos += 1;
                    continue;
                };
                if u64::try_from(meta.mtime()).unwrap_or(0) < since_secs {
                    pos += 1;
                    continue;
                }

                let identity = (meta.dev(), meta.ino());
                let mtime = (meta.mtime(), meta.mtime_nsec());
                let (cache_hit, rewritten, bytes_needed) = match self.files.get(path) {
                    Some(existing) => {
                        let rewritten = existing.identity != identity
                            || meta.len() < existing.len
                            || (meta.len() == existing.len && existing.mtime != mtime);
                        if !rewritten && existing.caught_up && meta.len() == existing.len {
                            (true, false, 0)
                        } else {
                            let needed = if rewritten {
                                meta.len()
                            } else {
                                meta.len().saturating_sub(existing.offset)
                            };
                            (false, rewritten, needed)
                        }
                    }
                    None => (false, true, meta.len()),
                };

                if cache_hit {
                    if jobs.is_empty() {
                        if let Some(file) = self.files.get_mut(path) {
                            absorb_file(
                                file,
                                provider,
                                &mut codex_row,
                                &mut codex_breakdown,
                                &mut claude_row,
                                &mut claude_breakdown,
                            );
                        }
                    } else {
                        batch.push(BatchItem::Cached {
                            provider,
                            cand_idx: pos,
                        });
                    }
                    pos += 1;
                    continue;
                }

                if bytes_needed > 0
                    && budget != u64::MAX
                    && batch_bytes.saturating_add(bytes_needed) >= budget
                {
                    boundary_meta = Some(meta);
                    break;
                }

                let job_idx = jobs.len();
                jobs.push(ParseJob {
                    provider,
                    cand_idx: pos,
                    meta,
                    rewritten,
                });
                batch.push(BatchItem::Parse(job_idx));
                batch_bytes = batch_bytes.saturating_add(bytes_needed);
                pos += 1;
            }

            if !jobs.is_empty() {
                if jobs.len() >= 2 && batch_bytes >= 64 * 1024 {
                    let threads = std::thread::available_parallelism()
                        .map(std::num::NonZeroUsize::get)
                        .unwrap_or(1)
                        .clamp(1, 8)
                        .min(jobs.len());
                    let next = AtomicUsize::new(0);
                    let slots: Vec<Mutex<Option<ParallelJob>>> = jobs
                        .into_iter()
                        .map(|job| {
                            let path = candidates[job.cand_idx].1.clone();
                            let file = if job.rewritten {
                                IndexedFile::default()
                            } else {
                                self.files.remove(&path).unwrap_or_default()
                            };
                            Mutex::new(Some(ParallelJob {
                                provider: job.provider,
                                path,
                                meta: job.meta,
                                file,
                                bytes_consumed: 0,
                            }))
                        })
                        .collect();
                    std::thread::scope(|scope| {
                        for _ in 0..threads {
                            scope.spawn(|| {
                                let mut scratch = FileReadScratch::default();
                                loop {
                                    let idx = next.fetch_add(1, Ordering::Relaxed);
                                    let Some(slot) = slots.get(idx) else {
                                        break;
                                    };
                                    let Some(mut job) =
                                        slot.lock().ok().and_then(|mut guard| guard.take())
                                    else {
                                        continue;
                                    };
                                    let mut local_budget = u64::MAX;
                                    job.file.update_with_scratch(
                                        job.provider,
                                        &job.path,
                                        &job.meta,
                                        &mut local_budget,
                                        &mut scratch,
                                    );
                                    job.bytes_consumed = u64::MAX - local_budget;
                                    if let Ok(mut guard) = slot.lock() {
                                        *guard = Some(job);
                                    }
                                }
                            });
                        }
                    });
                    let mut job_slots: Vec<Option<ParallelJob>> = slots
                        .into_iter()
                        .map(|slot| slot.into_inner().ok().flatten())
                        .collect();
                    for item in batch {
                        match item {
                            BatchItem::Cached { provider, cand_idx } => {
                                let path = &candidates[cand_idx].1;
                                if let Some(file) = self.files.get_mut(path) {
                                    absorb_file(
                                        file,
                                        provider,
                                        &mut codex_row,
                                        &mut codex_breakdown,
                                        &mut claude_row,
                                        &mut claude_breakdown,
                                    );
                                }
                            }
                            BatchItem::Parse(job_idx) => {
                                if let Some(mut job) =
                                    job_slots.get_mut(job_idx).and_then(Option::take)
                                {
                                    budget = budget.saturating_sub(job.bytes_consumed);
                                    absorb_file(
                                        &mut job.file,
                                        job.provider,
                                        &mut codex_row,
                                        &mut codex_breakdown,
                                        &mut claude_row,
                                        &mut claude_breakdown,
                                    );
                                    self.files.insert(job.path, job.file);
                                }
                            }
                        }
                    }
                } else {
                    for item in batch {
                        match item {
                            BatchItem::Cached { provider, cand_idx } => {
                                let path = &candidates[cand_idx].1;
                                if let Some(file) = self.files.get_mut(path) {
                                    absorb_file(
                                        file,
                                        provider,
                                        &mut codex_row,
                                        &mut codex_breakdown,
                                        &mut claude_row,
                                        &mut claude_breakdown,
                                    );
                                }
                            }
                            BatchItem::Parse(job_idx) => {
                                let job = &jobs[job_idx];
                                let path = &candidates[job.cand_idx].1;
                                let mut local_budget = u64::MAX;
                                let file = if let Some(file) = self.files.get_mut(path) {
                                    file
                                } else {
                                    self.files.entry(path.clone()).or_default()
                                };
                                file.update_with_scratch(
                                    job.provider,
                                    path,
                                    &job.meta,
                                    &mut local_budget,
                                    &mut self.scratch,
                                );
                                budget = budget.saturating_sub(u64::MAX - local_budget);
                                absorb_file(
                                    file,
                                    job.provider,
                                    &mut codex_row,
                                    &mut codex_breakdown,
                                    &mut claude_row,
                                    &mut claude_breakdown,
                                );
                            }
                        }
                    }
                }
            }

            if pos < candidates.len() {
                let (provider, ref path) = candidates[pos];
                let meta = if let Some(meta) = boundary_meta.take() {
                    Some(meta)
                } else {
                    live.insert(path.clone());
                    fs::metadata(path)
                        .ok()
                        .filter(fs::Metadata::is_file)
                        .filter(|m| u64::try_from(m.mtime()).unwrap_or(0) >= since_secs)
                };
                if let Some(meta) = meta {
                    let file = self.files.entry(path.clone()).or_default();
                    file.update_with_scratch(provider, path, &meta, &mut budget, &mut self.scratch);
                    absorb_file(
                        file,
                        provider,
                        &mut codex_row,
                        &mut codex_breakdown,
                        &mut claude_row,
                        &mut claude_breakdown,
                    );
                }
                pos += 1;
            }
        }

        let mut rows = Vec::new();
        let mut by_provider = HashMap::new();
        for (provider, row, mut breakdown) in [
            (CliProvider::Codex, codex_row, codex_breakdown),
            (CliProvider::Claude, claude_row, claude_breakdown),
        ] {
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
