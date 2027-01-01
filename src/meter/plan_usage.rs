//! What each account's plan has left, and what is worth knowing about it.
//!
//! Every reading is local; nothing here makes a network call.
//! - Claude Code and Antigravity post `rate_limits` / `quota` through the
//!   status-line script (`parse_rate_limits`). The app files each reading
//!   under the account the posting session runs on, so two logins never
//!   overwrite each other's numbers.
//! - Codex CLI writes `rate_limits` (primary and secondary windows, plan type,
//!   credits) into the `token_count` events of its rollout logs under
//!   `$CODEX_HOME/sessions`, so the newest rollout of an account's home holds
//!   its latest reading, even for a session Operon did not launch.
//! - Claude Code caches the signed-in plan in `.claude.json`
//!   (`oauthAccount.planDisplayName`, `hasExtraUsageEnabled`).

use crate::*;
use std::io::{Seek, SeekFrom};
use std::sync::{Mutex, OnceLock};

/// Whose limits a reading is: one CLI under one account, `None` being the
/// machine's own login.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct UsageOwner {
    pub(crate) agent: String,
    pub(crate) account: Option<Uuid>,
}

/// Filename beside the store holding the last known status-line limits so
/// restarting Operon keeps showing recent readings until the next turn.
pub(crate) const PLAN_USAGE_CACHE_FILE_NAME: &str = "plan-usage-cache.json";
const PLAN_USAGE_CACHE_MAX_BYTES: u64 = 256 * 1024;
const CODEX_RECENT_DAY_DIRS: usize = 7;
const CODEX_RECENT_ROLLOUTS: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PlanUsageCacheEntry {
    owner: UsageOwner,
    limits: RateLimits,
    recorded_at: u64,
}

pub(crate) fn plan_usage_cache_path(data_file: &Path) -> PathBuf {
    data_file
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(PLAN_USAGE_CACHE_FILE_NAME)
}

pub(crate) fn load_plan_usage_cache(data_file: &Path) -> HashMap<UsageOwner, (RateLimits, u64)> {
    warm_local_timezone();
    let path = plan_usage_cache_path(data_file);
    let Ok(file) = fs::File::open(&path) else {
        return HashMap::new();
    };
    let mut text = String::new();
    if file
        .take(PLAN_USAGE_CACHE_MAX_BYTES)
        .read_to_string(&mut text)
        .is_err()
    {
        return HashMap::new();
    }
    let Ok(entries) = serde_json::from_str::<Vec<PlanUsageCacheEntry>>(&text) else {
        return HashMap::new();
    };
    entries
        .into_iter()
        .map(|mut entry| {
            sanitize_rate_limits(&mut entry.limits);
            (entry.owner, (entry.limits, entry.recorded_at))
        })
        .collect()
}

pub(crate) fn save_plan_usage_cache(
    data_file: &Path,
    limits: &HashMap<UsageOwner, (RateLimits, u64)>,
) {
    let entries: Vec<PlanUsageCacheEntry> = limits
        .iter()
        .map(|(owner, (rate_limits, recorded_at))| PlanUsageCacheEntry {
            owner: owner.clone(),
            limits: rate_limits.clone(),
            recorded_at: *recorded_at,
        })
        .collect();
    let Ok(encoded) = serde_json::to_vec(&entries) else {
        return;
    };
    let path = plan_usage_cache_path(data_file);
    if let Ok(outcome) = write_file_atomically_no_sync(&path, &encoded) {
        outcome.accept_best_effort_dir_sync();
    }
}

/// Codex's prepaid credit state, as its rollout reports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum CodexCredits {
    Unlimited,
    Balance(f64),
    Available,
}

/// What the files of one account's login say about its plan.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PlanFacts {
    /// Plan name as the provider spells it (`Max 20x`, `Plus`, `business`).
    pub(crate) plan: Option<String>,
    /// Claude: whether usage past the plan limits is billed instead of refused.
    pub(crate) extra_usage: Option<bool>,
    pub(crate) credits: Option<CodexCredits>,
    /// Codex: the windows from the newest rollout.
    pub(crate) limits: Option<RateLimits>,
    /// Codex: the provider said a limit is already reached.
    pub(crate) limit_reached: bool,
    /// Epoch seconds the `limits` reading was written.
    pub(crate) read_at: Option<u64>,
}

impl PlanFacts {
    fn is_empty(&self) -> bool {
        self.plan.is_none()
            && self.extra_usage.is_none()
            && self.credits.is_none()
            && self.limits.is_none()
    }
}

/// One login directory queued for a background read.
#[derive(Debug, Clone)]
pub(crate) struct PlanTarget {
    pub(crate) owner: UsageOwner,
    /// `CLAUDE_CONFIG_DIR` / `CODEX_HOME` of the login.
    pub(crate) dir: PathBuf,
}

/// The directory the machine's own login lives in, for CLIs with a readable
/// plan file. `None` for CLIs this module has nothing to read for.
pub(crate) fn default_login_dir(agent: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match agent {
        "claude" => std::env::var_os(CLAUDE_ACCOUNT_ENV)
            .map(PathBuf::from)
            .or(home),
        "codex" => std::env::var_os(CODEX_ACCOUNT_ENV)
            .map(PathBuf::from)
            .or_else(|| home.map(|home| home.join(".codex"))),
        _ => None,
    }
}

/// Read every target. Runs on a background worker.
pub(crate) fn collect_plan_facts(targets: &[PlanTarget]) -> HashMap<UsageOwner, PlanFacts> {
    warm_local_timezone();
    targets
        .iter()
        .filter_map(|target| {
            let facts = match target.owner.agent.as_str() {
                "claude" => read_claude_plan(&target.dir),
                "codex" => read_codex_plan(&target.dir),
                _ => None,
            }?;
            (!facts.is_empty()).then(|| (target.owner.clone(), facts))
        })
        .collect()
}

type PlanFactsCacheKey = (PathBuf, Option<SystemTime>, u64);
fn plan_facts_cache() -> &'static Mutex<HashMap<PlanFactsCacheKey, Option<PlanFacts>>> {
    static CACHE: OnceLock<Mutex<HashMap<PlanFactsCacheKey, Option<PlanFacts>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn read_claude_plan(dir: &Path) -> Option<PlanFacts> {
    let path = dir.join(".claude.json");
    let meta = fs::metadata(&path).ok()?;
    let key = (path.clone(), meta.modified().ok(), meta.len());
    if let Ok(cache) = plan_facts_cache().lock() {
        if let Some(cached) = cache.get(&key) {
            return cached.clone();
        }
    }
    let file = fs::File::open(&path).ok()?;
    let mut text = String::new();
    file.take(METER_FILE_READ_MAX_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let parsed = Some(parse_claude_profile(&value));
    if let Ok(mut cache) = plan_facts_cache().lock() {
        if cache.len() >= 64 {
            cache.clear();
        }
        cache.insert(key, parsed.clone());
    }
    parsed
}

/// The plan facts in Claude Code's global config.
pub(crate) fn parse_claude_profile(value: &serde_json::Value) -> PlanFacts {
    let account = value.get("oauthAccount");
    let text = |v: Option<&serde_json::Value>| {
        v.and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let plan = text(account.and_then(|a| a.get("planDisplayName"))).or_else(|| {
        text(value.get("claudeMaxTier")).map(|tier| match tier.as_str() {
            "max_20x" => "Max 20x".to_owned(),
            "max_5x" => "Max 5x".to_owned(),
            _ => tier,
        })
    });
    PlanFacts {
        plan,
        extra_usage: account
            .and_then(|a| a.get("hasExtraUsageEnabled"))
            .and_then(serde_json::Value::as_bool),
        ..PlanFacts::default()
    }
}

/// How far back from the end of the newest rollout to look for a reading.
const CODEX_TAIL_BYTES: u64 = 512 * 1024;

fn read_codex_plan(dir: &Path) -> Option<PlanFacts> {
    let rollouts = recent_codex_rollouts(&dir.join("sessions"), CODEX_RECENT_ROLLOUTS);
    let mut best_facts: Option<PlanFacts> = None;
    for (modified, path) in rollouts {
        let fallback_written = modified
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let Some(facts) = read_codex_rollout_facts(&path, fallback_written) else {
            continue;
        };
        if facts.limits.is_some() {
            // Prefer the freshest rollout that actually carries percentage windows.
            return Some(facts);
        }
        if best_facts.is_none() {
            best_facts = Some(facts);
        }
    }
    best_facts
}

fn read_codex_rollout_facts(path: &Path, fallback_written: u64) -> Option<PlanFacts> {
    let meta = fs::metadata(path).ok()?;
    let key = (path.to_path_buf(), meta.modified().ok(), meta.len());
    if let Ok(cache) = plan_facts_cache().lock() {
        if let Some(cached) = cache.get(&key) {
            return cached.clone();
        }
    }
    let mut file = fs::File::open(path).ok()?;
    let len = meta.len();
    let start = len.saturating_sub(CODEX_TAIL_BYTES);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(CODEX_TAIL_BYTES).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut best_without_limits: Option<PlanFacts> = None;
    let mut found = None;
    for line in text.lines().rev() {
        if !line.contains("\"rate_limits\"") {
            continue;
        }
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(payload) = event.get("payload") else {
            continue;
        };
        if payload.get("type").and_then(serde_json::Value::as_str) != Some("token_count") {
            continue;
        }
        let written = event
            .get("timestamp")
            .and_then(serde_json::Value::as_str)
            .and_then(parse_iso8601_epoch)
            .unwrap_or(fallback_written);
        let Some(limits_json) = payload.get("rate_limits") else {
            continue;
        };
        let Some(facts) = parse_codex_rate_limits(limits_json, written) else {
            continue;
        };
        if facts.limits.is_some() {
            found = Some(facts);
            break;
        }
        if best_without_limits.is_none() {
            best_without_limits = Some(facts);
        }
    }
    let result = found.or(best_without_limits);
    if let Ok(mut cache) = plan_facts_cache().lock() {
        if cache.len() >= 64 {
            cache.clear();
        }
        cache.insert(key, result.clone());
    }
    result
}

/// Up to `limit` newest rollout files across the most recent day directories
/// under `sessions/YYYY/MM/DD/`, sorted by modification time descending.
fn recent_codex_rollouts(sessions: &Path, limit: usize) -> Vec<(SystemTime, PathBuf)> {
    fn sorted_dirs(dir: &Path) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort();
        dirs.reverse();
        dirs
    }
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    let mut days_checked = 0usize;
    'outer: for year in sorted_dirs(sessions) {
        for month in sorted_dirs(&year) {
            for day in sorted_dirs(&month) {
                days_checked += 1;
                for entry in fs::read_dir(&day).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if path.extension().is_some_and(|ext| ext == "jsonl") {
                        if let Ok(modified) = fs::metadata(&path).and_then(|m| m.modified()) {
                            found.push((modified, path));
                        }
                    }
                }
                if days_checked >= CODEX_RECENT_DAY_DIRS && !found.is_empty() {
                    break 'outer;
                }
            }
        }
    }
    found.sort_by_key(|(modified, _)| Reverse(*modified));
    found.truncate(limit);
    found
}

/// Read a Codex `rate_limits` object. `written` (epoch seconds) anchors the
/// older relative `resets_in_seconds` spelling.
pub(crate) fn parse_codex_rate_limits(
    limits: &serde_json::Value,
    written: u64,
) -> Option<PlanFacts> {
    if !limits.is_object() {
        return None;
    }
    // A model-specific bucket is a side limit; the account's own is `codex`.
    if let Some(id) = limits.get("limit_id").and_then(serde_json::Value::as_str) {
        if id != "codex" {
            return None;
        }
    }
    let window = |key: &str| -> Option<UsageWindow> {
        let window = limits.get(key)?;
        let used = window
            .get("used_percent")
            .and_then(serde_json::Value::as_f64)?;
        let resets_at = window
            .get("resets_at")
            .and_then(parse_reset_timestamp)
            .or_else(|| {
                window
                    .get("resets_in_seconds")
                    .and_then(serde_json::Value::as_u64)
                    .filter(|secs| *secs > 0)
                    .map(|secs| written.saturating_add(secs))
            });
        Some(UsageWindow {
            used_percent: used.clamp(0.0, 100.0) as f32,
            resets_at,
        })
    };
    let primary_win = window("primary");
    let secondary_win = window("secondary");
    let primary_is_weekly = secondary_win.is_none()
        && limits
            .get("primary")
            .and_then(|w| w.get("window_minutes"))
            .and_then(serde_json::Value::as_u64)
            .is_some_and(|minutes| minutes >= 4_320);
    let (five_hour, seven_day) = if primary_is_weekly {
        (None, primary_win)
    } else {
        (primary_win, secondary_win)
    };
    let rate_limits = (five_hour.is_some() || seven_day.is_some()).then_some(RateLimits {
        five_hour,
        seven_day,
        buckets: Vec::new(),
        plan_tier: None,
    });
    let credits = limits.get("credits").and_then(|credits| {
        if credits
            .get("unlimited")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            return Some(CodexCredits::Unlimited);
        }
        let balance = credits.get("balance").and_then(|b| {
            b.as_f64()
                .or_else(|| b.as_str().and_then(|s| s.trim().parse().ok()))
        });
        match balance {
            Some(balance) => Some(CodexCredits::Balance(balance)),
            None => (credits
                .get("has_credits")
                .and_then(serde_json::Value::as_bool)
                == Some(true))
            .then_some(CodexCredits::Available),
        }
    });
    let facts = PlanFacts {
        plan: limits
            .get("plan_type")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(codex_plan_label),
        extra_usage: None,
        credits,
        limits: rate_limits,
        limit_reached: limits
            .get("rate_limit_reached_type")
            .is_some_and(|v| !v.is_null()),
        read_at: Some(written),
    };
    (!facts.is_empty()).then_some(facts)
}

fn codex_plan_label(plan: &str) -> String {
    match plan {
        "plus" => "Plus".into(),
        "pro" => "Pro".into(),
        "team" => "Team".into(),
        "business" => "Business".into(),
        "enterprise" => "Enterprise".into(),
        "edu" => "Edu".into(),
        "free" => "Free".into(),
        other => other.to_owned(),
    }
}

/// A window whose reset time has passed is empty again, whatever it said.
pub(crate) fn effective_used(window: UsageWindow, now: u64) -> f32 {
    match window.resets_at {
        Some(resets_at) if resets_at <= now => 0.0,
        _ => window.used_percent,
    }
}

/// The window closest to running out, with its slot (`0` = short, `1` = long).
pub(crate) fn tightest_window(limits: &RateLimits, now: u64) -> Option<(usize, UsageWindow)> {
    [limits.five_hour, limits.seven_day]
        .into_iter()
        .enumerate()
        .filter_map(|(slot, window)| window.map(|w| (slot, w)))
        .max_by(|a, b| effective_used(a.1, now).total_cmp(&effective_used(b.1, now)))
}
