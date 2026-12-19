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

/// Whose limits a reading is: one CLI under one account, `None` being the
/// machine's own login.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct UsageOwner {
    pub(crate) agent: String,
    pub(crate) account: Option<Uuid>,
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

fn read_claude_plan(dir: &Path) -> Option<PlanFacts> {
    let file = fs::File::open(dir.join(".claude.json")).ok()?;
    let mut text = String::new();
    file.take(METER_FILE_READ_MAX_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some(parse_claude_profile(&value))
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
    let path = newest_codex_rollout(&dir.join("sessions"))?;
    let mut file = fs::File::open(&path).ok()?;
    let len = file.metadata().ok()?.len();
    let written = file
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    let start = len.saturating_sub(CODEX_TAIL_BYTES);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(CODEX_TAIL_BYTES).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    text.lines()
        .rev()
        .filter(|line| line.contains("\"rate_limits\""))
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find_map(|event| {
            let payload = event.get("payload")?;
            (payload.get("type")?.as_str()? == "token_count")
                .then(|| parse_codex_rate_limits(payload.get("rate_limits")?, written))?
        })
}

/// The newest rollout file under `sessions/YYYY/MM/DD/`, looking only at the
/// latest day directory that holds one.
fn newest_codex_rollout(sessions: &Path) -> Option<PathBuf> {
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
    for year in sorted_dirs(sessions) {
        for month in sorted_dirs(&year) {
            for day in sorted_dirs(&month) {
                let newest = fs::read_dir(&day)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
                    .filter_map(|path| {
                        let modified = fs::metadata(&path).ok()?.modified().ok()?;
                        Some((modified, path))
                    })
                    .max_by_key(|(modified, _)| *modified);
                if let Some((_, path)) = newest {
                    return Some(path);
                }
            }
        }
    }
    None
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
            .and_then(serde_json::Value::as_u64)
            .or_else(|| {
                window
                    .get("resets_in_seconds")
                    .and_then(serde_json::Value::as_u64)
                    .map(|secs| written.saturating_add(secs))
            });
        Some(UsageWindow {
            used_percent: used.clamp(0.0, 100.0) as f32,
            resets_at,
        })
    };
    let five_hour = window("primary");
    let seven_day = window("secondary");
    let rate_limits = (five_hour.is_some() || seven_day.is_some()).then_some(RateLimits {
        five_hour,
        seven_day,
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
