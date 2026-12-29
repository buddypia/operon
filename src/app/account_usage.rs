//! Per-account plan usage in the toolbar: one small clickable chip per login,
//! showing the CLI, the account badge, remaining % of its tightest window, and
//! when that window resets. Clicking a chip (or `+N`) opens an interactive
//! detail popover with every quota bucket/pool, exact countdowns, local
//! 5h / 24h / 7d token totals, active session totals, refresh controls, and a
//! one-click StatusLine wrapper when a user's own StatusLine blocks telemetry.
//!
//! File reads and cache writes run on background workers (`collect_plan_facts`,
//! `save_plan_usage_cache`); drawing only reads what is already in memory.

use crate::*;

/// How often to re-read plan files while the window is focused / not.
const PLAN_POLL_INTERVAL: Duration = Duration::from_secs(15);
const PLAN_POLL_INTERVAL_UNFOCUSED: Duration = Duration::from_secs(60);
/// Chips beyond this, or beyond the room the toolbar has left, collapse into a
/// `+N`.
const MAX_USAGE_CHIPS: usize = 6;
/// Remaining share at or under which a chip turns red.
const USAGE_DANGER_REMAINING: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UsageSource {
    StatusLine,
    CodexLog,
}

/// One account's line in the usage strip and detail popover.
#[derive(Debug, Clone)]
pub(crate) struct UsageEntry {
    pub(crate) owner: UsageOwner,
    pub(crate) name: String,
    pub(crate) badge_icon: &'static str,
    pub(crate) badge_kind: &'static str,
    pub(crate) accent: Color32,
    pub(crate) is_api: bool,
    pub(crate) api_env: Option<String>,
    /// The freshest windows and how many seconds old they are.
    pub(crate) limits: Option<(RateLimits, u64)>,
    /// Epoch seconds when `limits` was recorded (used on the wire so age jitter
    /// never triggers snapshot diffs).
    pub(crate) limits_recorded_at: Option<u64>,
    pub(crate) source: Option<UsageSource>,
    pub(crate) facts: Option<PlanFacts>,
    /// Estimated cost of this account's open sessions, API accounts only.
    pub(crate) api_cost: Option<f64>,
    /// Open sessions belonging to this owner and their local-meter totals.
    pub(crate) active_sessions: usize,
    pub(crate) active_tokens: u64,
    pub(crate) active_cost: f64,
    /// Rolling 5h / 24h / 7d token usage for this CLI provider.
    pub(crate) provider_tokens: Option<ProviderTokenBreakdown>,
    /// Hook StatusLine install state for this CLI, when hooks are enabled.
    pub(crate) statusline_state: Option<StatusLineInstallState>,
    /// Other logins of the same CLI exist to switch to.
    pub(crate) has_alternative: bool,
}

impl UsageEntry {
    /// Remaining share of the tightest window, 0 to 100.
    pub(crate) fn remaining_percent(&self, now: u64) -> Option<f32> {
        let (limits, _) = self.limits.as_ref()?;
        let (_, window) = tightest_window(limits, now)?;
        Some((100.0 - effective_used(window, now)).clamp(0.0, 100.0))
    }

    /// When the tightest window resets, if that is still ahead.
    #[cfg(test)]
    pub(crate) fn resets_at(&self, now: u64) -> Option<u64> {
        let (limits, _) = self.limits.as_ref()?;
        let (_, window) = tightest_window(limits, now)?;
        window.resets_at.filter(|at| *at > now)
    }

    pub(crate) fn five_hour_window(&self) -> Option<UsageWindow> {
        self.limits.as_ref()?.0.five_hour
    }

    pub(crate) fn seven_day_window(&self) -> Option<UsageWindow> {
        self.limits.as_ref()?.0.seven_day
    }

    /// Best local token total (`input + output`) with its period tag to surface
    /// as a fallback when no quota percentage is available.
    pub(crate) fn recent_tokens_labeled(&self) -> Option<(&'static str, u64)> {
        let sum = |t: &TokenWindowTotals| t.input_tokens.saturating_add(t.output_tokens);
        if self.is_api {
            if self.active_tokens > 0 {
                return Some(("active", self.active_tokens));
            }
            return self
                .provider_tokens
                .as_ref()
                .map(|p| sum(&p.last_7d))
                .filter(|&n| n > 0)
                .map(|n| ("7d", n));
        }
        self.provider_tokens
            .as_ref()
            .map(|p| sum(&p.last_7d))
            .filter(|&n| n > 0)
            .map(|n| ("7d", n))
            .or_else(|| {
                self.provider_tokens
                    .as_ref()
                    .map(|p| sum(&p.last_5h))
                    .filter(|&n| n > 0)
                    .map(|n| ("5h", n))
            })
            .or((self.active_tokens > 0).then_some(("active", self.active_tokens)))
    }

    #[allow(dead_code)]
    pub(crate) fn recent_tokens(&self) -> Option<u64> {
        self.recent_tokens_labeled().map(|(_, n)| n)
    }

    pub(crate) fn plan_name(&self) -> Option<&str> {
        self.facts
            .as_ref()
            .and_then(|facts| facts.plan.as_deref())
            .or_else(|| {
                self.limits
                    .as_ref()
                    .and_then(|(limits, _)| limits.plan_tier.as_deref())
            })
    }

    fn is_stale(&self) -> bool {
        self.limits
            .as_ref()
            .is_some_and(|(_, age)| *age >= STATUSLINE_STALE_AFTER_SECONDS)
    }
}

const RESET_CYCLE_TOLERANCE_SECS: u64 = 60;
const NEW_CYCLE_ADVANCE_SECS: u64 = 1800;
const USED_PERCENT_EPS: f32 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowFreshness {
    Older,
    Same,
    Newer,
}

fn compare_window_freshness(
    existing: UsageWindow,
    incoming: UsageWindow,
    current: u64,
) -> WindowFreshness {
    let by_usage = || {
        if incoming.used_percent > existing.used_percent + USED_PERCENT_EPS {
            WindowFreshness::Newer
        } else if incoming.used_percent + USED_PERCENT_EPS < existing.used_percent {
            WindowFreshness::Older
        } else {
            WindowFreshness::Same
        }
    };
    match (existing.resets_at, incoming.resets_at) {
        (Some(old_at), Some(new_at)) => {
            if old_at > current && new_at <= current {
                WindowFreshness::Older
            } else if old_at <= current && new_at > current {
                WindowFreshness::Newer
            } else if old_at <= current && new_at <= current {
                if new_at > old_at.saturating_add(RESET_CYCLE_TOLERANCE_SECS) {
                    WindowFreshness::Newer
                } else if old_at > new_at.saturating_add(RESET_CYCLE_TOLERANCE_SECS) {
                    WindowFreshness::Older
                } else {
                    by_usage()
                }
            } else if new_at > old_at.saturating_add(NEW_CYCLE_ADVANCE_SECS) {
                WindowFreshness::Newer
            } else {
                by_usage()
            }
        }
        (Some(old_at), None) => {
            if old_at <= current {
                WindowFreshness::Newer
            } else {
                by_usage()
            }
        }
        (None, Some(new_at)) => {
            if new_at <= current {
                WindowFreshness::Older
            } else {
                WindowFreshness::Newer
            }
        }
        (None, None) => WindowFreshness::Same,
    }
}

fn is_older_rate_limits_snapshot(
    existing: &RateLimits,
    incoming: &RateLimits,
    current: u64,
) -> bool {
    let expired_vs_active = |old: Option<UsageWindow>, new: Option<UsageWindow>| {
        old.and_then(|w| w.resets_at).is_some_and(|at| at > current)
            && new
                .and_then(|w| w.resets_at)
                .is_some_and(|at| at <= current)
    };
    if expired_vs_active(existing.five_hour, incoming.five_hour)
        || expired_vs_active(existing.seven_day, incoming.seven_day)
    {
        return true;
    }
    let five_cmp = existing
        .five_hour
        .zip(incoming.five_hour)
        .map(|(old, new)| compare_window_freshness(old, new, current));
    let seven_cmp = existing
        .seven_day
        .zip(incoming.seven_day)
        .map(|(old, new)| compare_window_freshness(old, new, current));
    match five_cmp {
        Some(WindowFreshness::Older) => true,
        Some(WindowFreshness::Newer) => false,
        Some(WindowFreshness::Same) | None => seven_cmp == Some(WindowFreshness::Older),
    }
}

/// Merge an incoming status-line `RateLimits` reading with the previous one so
/// partial payloads (e.g. `five_hour` without `seven_day`) keep unexpired
/// windows instead of erasing them, and stale snapshots from idle sessions
/// cannot roll back active readings.
pub(crate) fn merge_rate_limits(
    existing: Option<&RateLimits>,
    incoming: RateLimits,
    current: u64,
) -> RateLimits {
    if let Some(prev) = existing {
        if is_older_rate_limits_snapshot(prev, &incoming, current) {
            return prev.clone();
        }
    }
    let unexpired = |window: UsageWindow| window.resets_at.is_none_or(|at| at > current);
    let merge_window = |prev: Option<UsageWindow>,
                        next: Option<UsageWindow>|
     -> Option<UsageWindow> {
        match next {
            Some(mut win) => {
                if win.resets_at.is_none() {
                    if let Some(at) = prev.and_then(|w| w.resets_at).filter(|at| *at > current) {
                        win.resets_at = Some(at);
                    }
                }
                Some(win)
            }
            None => prev.filter(|w| unexpired(*w)),
        }
    };
    let five_hour = merge_window(existing.and_then(|e| e.five_hour), incoming.five_hour);
    let seven_day = merge_window(existing.and_then(|e| e.seven_day), incoming.seven_day);
    let mut buckets = incoming.buckets;
    if let Some(existing) = existing {
        for bucket in &mut buckets {
            if bucket.window.resets_at.is_none() {
                if let Some(old_bucket) = existing.buckets.iter().find(|b| b.key == bucket.key) {
                    if let Some(at) = old_bucket.window.resets_at.filter(|at| *at > current) {
                        if bucket.window.used_percent + USED_PERCENT_EPS
                            >= old_bucket.window.used_percent
                        {
                            bucket.window.resets_at = Some(at);
                        }
                    }
                }
            }
        }
        for bucket in &existing.buckets {
            let replaced_orphan = bucket.window.resets_at.is_none()
                && buckets
                    .iter()
                    .any(|b| b.pool == bucket.pool && b.label == bucket.label);
            if unexpired(bucket.window)
                && !buckets.iter().any(|b| b.key == bucket.key)
                && !replaced_orphan
            {
                buckets.push(bucket.clone());
            }
        }
    }
    for bucket in &mut buckets {
        if bucket.key == "five_hour" {
            if let Some(window) = five_hour {
                bucket.window = window;
            }
        } else if bucket.key == "seven_day" {
            if let Some(window) = seven_day {
                bucket.window = window;
            }
        }
    }
    let plan_tier = incoming
        .plan_tier
        .or_else(|| existing.and_then(|e| e.plan_tier.clone()));
    RateLimits {
        five_hour,
        seven_day,
        buckets,
        plan_tier,
    }
}

impl OperonApp {
    /// Store a status-line reading under the posting session's account and
    /// persist the cache on a background worker.
    pub(crate) fn record_statusline_limits(&mut self, event: &HookEvent) {
        let Some(limits) = parse_rate_limits(&event.payload) else {
            return;
        };
        let account = self
            .store
            .sessions
            .iter()
            .find(|session| session.tmux_name == event.session)
            .and_then(|session| self.accounts.account_of_session(session.id));
        let owner = UsageOwner {
            agent: event.source.agent().to_owned(),
            account,
        };
        let current = now();
        if self
            .account_limits
            .get(&owner)
            .is_some_and(|(prev, _)| is_older_rate_limits_snapshot(prev, &limits, current))
        {
            return;
        }
        let merged = merge_rate_limits(
            self.account_limits.get(&owner).map(|(prev, _)| prev),
            limits,
            current,
        );
        self.account_limits.insert(owner, (merged, current));
        self.schedule_plan_usage_cache_save();
    }

    fn schedule_plan_usage_cache_save(&mut self) {
        if self
            .background_tasks
            .contains(&BackgroundKey::PlanUsageCacheSave)
        {
            return;
        }
        let data_file = self.data_file.clone();
        let snapshot = self.account_limits.clone();
        self.spawn_background(BackgroundKey::PlanUsageCacheSave, move || {
            save_plan_usage_cache(&data_file, &snapshot);
            BackgroundResult::PlanUsageCacheSaved
        });
    }

    /// Merge fresh background plan facts without wiping previously known
    /// windows, plan names, credits, or flags when a poll returns partial data.
    pub(crate) fn merge_plan_facts(&mut self, incoming: HashMap<UsageOwner, PlanFacts>) {
        self.last_plan_refreshed_at = Some(now());
        for (owner, next) in incoming {
            let entry = self.plan_facts.entry(owner).or_default();
            if next.plan.is_some() {
                entry.plan = next.plan;
            }
            if next.extra_usage.is_some() {
                entry.extra_usage = next.extra_usage;
            }
            if next.credits.is_some() {
                entry.credits = next.credits;
            }
            if next.limits.is_some() {
                let take_new = match (entry.read_at, next.read_at) {
                    (Some(old_at), Some(new_at)) => new_at >= old_at,
                    _ => true,
                };
                if take_new || entry.limits.is_none() {
                    entry.limits = next.limits;
                    entry.read_at = next.read_at;
                    entry.limit_reached = next.limit_reached;
                }
            } else if next.read_at.is_some() && entry.limits.is_none() {
                entry.read_at = next.read_at;
                entry.limit_reached = next.limit_reached;
            }
        }
    }

    /// Request an immediate refresh of both plan files and local token meters.
    pub(crate) fn trigger_usage_refresh(&mut self) {
        self.last_plan_poll = None;
        self.meter_jobs.force_refresh();
    }

    /// Schedule a background read of every login's plan files when due.
    pub(crate) fn poll_plan_usage_when_due(&mut self, focused: bool, now: Instant) {
        if self
            .background_tasks
            .contains(&BackgroundKey::PlanUsageRefresh)
        {
            return;
        }
        let interval = if focused {
            PLAN_POLL_INTERVAL
        } else {
            PLAN_POLL_INTERVAL_UNFOCUSED
        };
        if self
            .last_plan_poll
            .is_some_and(|last| now.saturating_duration_since(last) < interval)
        {
            return;
        }
        self.last_plan_poll = Some(now);
        let mut targets: Vec<PlanTarget> = ["claude", "codex"]
            .into_iter()
            .filter_map(|agent| {
                Some(PlanTarget {
                    owner: UsageOwner {
                        agent: agent.to_owned(),
                        account: None,
                    },
                    dir: default_login_dir(agent)?,
                })
            })
            .collect();
        targets.extend(
            self.accounts
                .accounts
                .iter()
                .filter(|account| account.is_plan() && !account.path.as_os_str().is_empty())
                .map(|account| PlanTarget {
                    owner: UsageOwner {
                        agent: account.agent.clone(),
                        account: Some(account.id),
                    },
                    dir: account.path.clone(),
                }),
        );
        self.spawn_background(BackgroundKey::PlanUsageRefresh, move || {
            BackgroundResult::PlanUsageRefreshed(collect_plan_facts(&targets))
        });
    }

    /// Registered accounts first, in the order the person keeps them, then
    /// the machine's own logins that have something to say.
    pub(crate) fn usage_entries(&self, palette: &Palette) -> Vec<UsageEntry> {
        let current = now();
        let limits_for =
            |owner: &UsageOwner| -> (Option<(RateLimits, u64)>, Option<UsageSource>, Option<u64>) {
                let posted = self.account_limits.get(owner).map(|(limits, at)| {
                    (
                        (limits.clone(), current.saturating_sub(*at)),
                        UsageSource::StatusLine,
                        *at,
                    )
                });
                let filed = self.plan_facts.get(owner).and_then(|facts| {
                    let read_at = facts.read_at?;
                    Some((
                        (facts.limits.clone()?, current.saturating_sub(read_at)),
                        UsageSource::CodexLog,
                        read_at,
                    ))
                });
                match (posted, filed) {
                    (Some(a), Some(b)) => {
                        let chosen = if a.0 .1 <= b.0 .1 { a } else { b };
                        (Some(chosen.0), Some(chosen.1), Some(chosen.2))
                    }
                    (Some(a), None) => (Some(a.0), Some(a.1), Some(a.2)),
                    (None, Some(b)) => (Some(b.0), Some(b.1), Some(b.2)),
                    (None, None) => (None, None, None),
                }
            };
        let statusline_for = |agent: &str| {
            self.hooks_enabled
                .then(|| {
                    self.hook_installs
                        .iter()
                        .find(|install| install.provider.agent() == agent)
                        .map(|install| install.statusline_state.clone())
                })
                .flatten()
        };
        let active_stats = |owner: &UsageOwner| -> (usize, u64, f64) {
            let mut count = 0usize;
            let mut tokens = 0u64;
            let mut cost = 0.0f64;
            for session in &self.store.sessions {
                if !matches!(
                    session.status,
                    SessionStatus::Starting | SessionStatus::Active
                ) {
                    continue;
                }
                if session.agent != owner.agent {
                    continue;
                }
                if self.accounts.account_of_session(session.id) != owner.account {
                    continue;
                }
                count += 1;
                if let Some(meter) = self.meter.by_session.get(&session.id) {
                    tokens = tokens
                        .saturating_add(meter.input_tokens)
                        .saturating_add(meter.output_tokens);
                    if let Some(c) = meter.cost_usd {
                        cost += c;
                    }
                }
            }
            (count, tokens, cost)
        };
        let provider_tokens_for = |agent: &str| {
            cli_provider_for_agent(agent).and_then(|p| self.meter.by_provider.get(&p).cloned())
        };
        let logins_of = |agent: &str| {
            self.accounts.for_agent(agent).len()
                + usize::from(
                    self.account_limits
                        .keys()
                        .chain(self.plan_facts.keys())
                        .any(|owner| owner.agent == agent && owner.account.is_none()),
                )
        };
        let mut entries = Vec::new();
        for account in &self.accounts.accounts {
            let owner = UsageOwner {
                agent: account.agent.clone(),
                account: Some(account.id),
            };
            let accent = if account.color == AccountColor::None {
                if account.is_api() {
                    AccountColor::Amber.resolve(palette)
                } else {
                    palette.text_muted
                }
            } else {
                account.color.resolve(palette)
            };
            let api_cost = account.is_api().then(|| {
                self.store
                    .sessions
                    .iter()
                    .filter(|session| {
                        self.accounts.account_of_session(session.id) == Some(account.id)
                    })
                    .filter_map(|session| self.meter.by_session.get(&session.id)?.cost_usd)
                    .sum::<f64>()
            });
            let (limits, source, limits_recorded_at) = limits_for(&owner);
            let (active_sessions, active_tokens, active_cost) = active_stats(&owner);
            entries.push(UsageEntry {
                limits,
                limits_recorded_at,
                source,
                facts: self.plan_facts.get(&owner).cloned(),
                has_alternative: logins_of(&account.agent) > 1,
                name: account.name.clone(),
                badge_icon: account.badge_icon(),
                badge_kind: account.badge_wire_name(),
                accent,
                is_api: account.is_api(),
                api_env: account
                    .is_api()
                    .then(|| account.effective_api_key_env().map(str::to_owned))
                    .flatten(),
                api_cost: api_cost.filter(|cost| *cost > 0.0),
                active_sessions,
                active_tokens,
                active_cost,
                provider_tokens: provider_tokens_for(&owner.agent),
                statusline_state: statusline_for(&owner.agent),
                owner,
            });
        }
        // A CLI a live session runs on without a registered account is the
        // machine's own login, shown even before it reports anything.
        let live_machine = self
            .store
            .sessions
            .iter()
            .filter(|session| {
                matches!(
                    session.status,
                    SessionStatus::Starting | SessionStatus::Active
                ) && agent_icon_asset(&session.agent).is_some()
                    && self.accounts.account_of_session(session.id).is_none()
            })
            .map(|session| UsageOwner {
                agent: session.agent.clone(),
                account: None,
            });
        let mut machine: Vec<UsageOwner> = self
            .account_limits
            .keys()
            .chain(self.plan_facts.keys())
            .filter(|owner| owner.account.is_none())
            .cloned()
            .chain(live_machine)
            .collect();
        machine.sort();
        machine.dedup();
        for owner in machine {
            let (limits, source, limits_recorded_at) = limits_for(&owner);
            let (active_sessions, active_tokens, active_cost) = active_stats(&owner);
            entries.push(UsageEntry {
                limits,
                limits_recorded_at,
                source,
                facts: self.plan_facts.get(&owner).cloned(),
                has_alternative: logins_of(&owner.agent) > 1,
                name: tr("この Mac のログイン").to_owned(),
                badge_icon: icons::DESKTOP,
                badge_kind: "desktop",
                accent: palette.text_muted,
                is_api: false,
                api_env: None,
                api_cost: None,
                active_sessions,
                active_tokens,
                active_cost,
                provider_tokens: provider_tokens_for(&owner.agent),
                statusline_state: statusline_for(&owner.agent),
                owner,
            });
        }
        entries
    }

    /// Wire-ready snapshot of every account's plan, quotas, and local token
    /// totals for remote clients. Uses dark-theme accents and epoch timestamps
    /// so layout comparisons remain stable, and never emits local paths or env
    /// var names.
    pub(crate) fn remote_account_usage(
        &self,
    ) -> Vec<crate::remote::protocol::RemoteAccountUsageEntry> {
        use crate::remote::protocol::{
            RemoteAccountUsageEntry, RemoteCodexCredits, RemoteProviderTokens, RemoteQuotaBucket,
            RemoteTokenWindow, RemoteUsageWindow,
        };
        let palette = AppTheme::Dark.palette();
        let to_window = |w: UsageWindow| RemoteUsageWindow {
            used_tenths: (w.used_percent.clamp(0.0, 100.0) * 10.0).round() as u16,
            resets_at: w.resets_at,
        };
        let to_milli_u64 = |usd: f64| -> u64 {
            if usd.is_finite() && usd > 0.0 {
                (usd * 1000.0).round() as u64
            } else {
                0
            }
        };
        let to_tokens = |t: &TokenWindowTotals| RemoteTokenWindow {
            calls: t.calls,
            input_tokens: t.input_tokens,
            cached_tokens: t.cached_tokens,
            output_tokens: t.output_tokens,
            cost_milli_usd: to_milli_u64(t.cost_usd),
        };
        self.usage_entries(palette)
            .into_iter()
            .map(|entry| {
                let id = match entry.owner.account {
                    Some(account_id) => format!("{}:{account_id}", entry.owner.agent),
                    None => format!("{}:machine", entry.owner.agent),
                };
                let accent_rgb = (entry.accent != palette.text_muted).then_some([
                    entry.accent.r(),
                    entry.accent.g(),
                    entry.accent.b(),
                ]);
                let plan = entry.plan_name().map(str::to_owned);
                let source = match entry.source {
                    Some(UsageSource::StatusLine) => Some("statusline".to_owned()),
                    Some(UsageSource::CodexLog) => Some("codex_log".to_owned()),
                    None => None,
                };
                let (five_hour, seven_day, buckets) = match entry.limits.as_ref() {
                    Some((limits, _)) => (
                        limits.five_hour.map(to_window),
                        limits.seven_day.map(to_window),
                        limits
                            .buckets
                            .iter()
                            .map(|bucket| RemoteQuotaBucket {
                                key: bucket.key.clone(),
                                label: bucket.label.clone(),
                                pool: bucket.pool.clone(),
                                window: to_window(bucket.window),
                            })
                            .collect(),
                    ),
                    None => (None, None, Vec::new()),
                };
                let facts = entry.facts.as_ref();
                let limit_reached = facts.is_some_and(|f| f.limit_reached);
                let extra_usage = facts.and_then(|f| f.extra_usage);
                let credits = facts.and_then(|f| f.credits).map(|c| match c {
                    CodexCredits::Unlimited => RemoteCodexCredits::Unlimited,
                    CodexCredits::Balance(balance) => RemoteCodexCredits::Balance {
                        milli_usd: if balance.is_finite() {
                            (balance * 1000.0).round() as i64
                        } else {
                            0
                        },
                    },
                    CodexCredits::Available => RemoteCodexCredits::Available,
                });
                let api_cost_milli_usd = entry
                    .api_cost
                    .filter(|c| c.is_finite() && *c > 0.0)
                    .map(|c| (c * 1000.0).round() as u64);
                let provider_tokens = entry.provider_tokens.as_ref().and_then(|p| {
                    let dto = RemoteProviderTokens {
                        last_5h: to_tokens(&p.last_5h),
                        last_24h: to_tokens(&p.last_24h),
                        last_7d: to_tokens(&p.last_7d),
                    };
                    (!dto.last_5h.is_empty() || !dto.last_24h.is_empty() || !dto.last_7d.is_empty())
                        .then_some(dto)
                });
                let reports = reports_usage(&entry.owner.agent);
                let telemetry_hint = if matches!(
                    entry.statusline_state,
                    Some(StatusLineInstallState::UserOwned(_))
                ) && reports
                {
                    Some("statusline_user_owned".to_owned())
                } else if !self.hooks_enabled
                    && matches!(entry.owner.agent.as_str(), "claude" | "gemini")
                {
                    Some("hooks_disabled".to_owned())
                } else {
                    None
                };
                RemoteAccountUsageEntry {
                    id,
                    agent: entry.owner.agent,
                    name: entry.name,
                    badge: Some(entry.badge_kind.to_owned()),
                    accent_rgb,
                    is_api: entry.is_api,
                    plan,
                    source,
                    recorded_at: entry.limits_recorded_at,
                    five_hour,
                    seven_day,
                    buckets,
                    limit_reached,
                    extra_usage,
                    credits,
                    api_cost_milli_usd,
                    active_sessions: entry.active_sessions,
                    active_tokens: entry.active_tokens,
                    active_cost_milli_usd: to_milli_u64(entry.active_cost),
                    provider_tokens,
                    reports_usage: reports,
                    has_alternative: entry.has_alternative,
                    telemetry_hint,
                }
            })
            .collect()
    }

    /// The usage strip. Absent while no login has anything to show.
    pub(crate) fn ui_account_usage(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
    ) -> Option<egui::Rect> {
        let entries = self.usage_entries(palette);
        if entries.is_empty() {
            self.usage_strip_rect = None;
            return None;
        }
        let current = now();
        // Laid out before any is placed: a right-to-left row does not stop at
        // the navigation on its left, it runs over it (change 393).
        let more_galley = |hidden: usize| {
            (hidden > 0).then(|| {
                ui.painter().layout_no_wrap(
                    format!("+{hidden}"),
                    FontId::proportional(11.5),
                    palette.text_muted,
                )
            })
        };
        let room = (ui.available_width() - SPACE_SM).max(0.0);
        let visible_entries: Vec<&UsageEntry> = entries.iter().take(MAX_USAGE_CHIPS).collect();
        let initial_more = more_galley(entries.len().saturating_sub(visible_entries.len()));
        let build_all = |detail: ChipDetail| -> Vec<(&UsageEntry, UsageChip)> {
            visible_entries
                .iter()
                .map(|&entry| (entry, UsageChip::new(ui, palette, entry, current, detail)))
                .collect()
        };
        let header_active = self.usage_popover_open && self.usage_popover_focus.is_none();
        let labeled_header = UsageHeaderChip::new(ui, palette, HeaderMode::Labeled, header_active);
        let icon_header = UsageHeaderChip::new(ui, palette, HeaderMode::IconOnly, header_active);
        let fits = |header: &UsageHeaderChip,
                    chips: &[(&UsageEntry, UsageChip)],
                    extra: Option<&egui::Galley>|
         -> bool {
            let header_w = if header.mode == HeaderMode::Hidden {
                0.0
            } else {
                header.width + SPACE_XS
            };
            header_w
                + extra
                    .map(|galley| galley.size().x)
                    .into_iter()
                    .chain(chips.iter().map(|(_, chip)| chip.width))
                    .map(|width| width + SPACE_XS)
                    .sum::<f32>()
                <= room
        };
        let mut header = labeled_header;
        let mut chips = build_all(ChipDetail::Full);
        let mut more = initial_more.clone();
        if !fits(&header, &chips, more.as_deref()) {
            if fits(&icon_header, &chips, more.as_deref()) {
                header = icon_header;
            } else {
                let dual = build_all(ChipDetail::DualCompact);
                if fits(&header, &dual, more.as_deref()) {
                    chips = dual;
                } else if fits(&icon_header, &dual, more.as_deref()) {
                    header = icon_header;
                    chips = dual;
                } else {
                    chips = build_all(ChipDetail::Compact);
                    if fits(&icon_header, &chips, initial_more.as_deref()) {
                        header = icon_header;
                        more = initial_more.clone();
                    } else {
                        header =
                            UsageHeaderChip::new(ui, palette, HeaderMode::Hidden, header_active);
                        while !fits(
                            &header,
                            &chips,
                            more_galley(entries.len().saturating_sub(chips.len())).as_deref(),
                        ) {
                            // Not even the count fits: the strip gives way to the navigation.
                            if chips.pop().is_none() {
                                self.usage_strip_rect = None;
                                return None;
                            }
                        }
                        more = more_galley(entries.len().saturating_sub(chips.len()));
                    }
                }
            }
        }
        let hidden = &entries[chips.len()..];
        let mut clicked_owner: Option<Option<UsageOwner>> = None;
        let show_hover = !self.usage_popover_open;
        let popover_open = self.usage_popover_open;
        let popover_focus = self.usage_popover_focus.as_ref();
        let inner = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_XS;
            // The row lays out right to left; reversing keeps the reading
            // order the same as the account list, and placing the header pill
            // last puts it leftmost of the usage group.
            if let Some(more) = more {
                let names: Vec<String> = hidden.iter().map(usage_entry_title).collect();
                let res = ui
                    .add(egui::Label::new(more).sense(egui::Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(names.join("\n"));
                if res.clicked() {
                    clicked_owner = Some(None);
                }
            }
            for (entry, chip) in chips.into_iter().rev() {
                let active = popover_open && popover_focus == Some(&entry.owner);
                let res = chip
                    .show(ui, palette, entry, active)
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let res = if show_hover {
                    res.on_hover_ui(|ui| usage_tooltip(ui, palette, entry, current))
                } else {
                    res
                };
                if res.clicked() {
                    clicked_owner = Some(Some(entry.owner.clone()));
                }
            }
            if header.mode != HeaderMode::Hidden {
                let res = header
                    .show(ui, palette, header_active)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tr("AI プラン・使用量を開く"));
                if res.clicked() {
                    clicked_owner = Some(None);
                }
            }
        });
        if let Some(target) = clicked_owner {
            if self.usage_popover_open && self.usage_popover_focus == target {
                self.usage_popover_open = false;
            } else {
                self.usage_popover_open = true;
                self.usage_popover_focus = target;
                if self
                    .last_plan_poll
                    .is_none_or(|last| last.elapsed() >= Duration::from_secs(5))
                {
                    self.trigger_usage_refresh();
                }
            }
        }
        self.usage_strip_rect = Some(inner.response.rect);
        Some(inner.response.rect)
    }

    /// Anchored interactive detail popover for AI plan usage, quotas, and
    /// local token breakdowns.
    pub(crate) fn ui_account_usage_popover(&mut self, ctx: &egui::Context, palette: &Palette) {
        if !self.usage_popover_open {
            return;
        }
        let entries = self.usage_entries(palette);
        if entries.is_empty() {
            self.usage_popover_open = false;
            return;
        }
        if self
            .usage_popover_focus
            .as_ref()
            .is_some_and(|focus| !entries.iter().any(|e| &e.owner == focus))
        {
            self.usage_popover_focus = None;
        }
        let current = now();
        let screen = ctx.content_rect();
        let width = 520.0_f32.min((screen.width() - SPACE_LG * 2.0).max(280.0));
        let max_height = (screen.height() - TOOLBAR_HEIGHT - SPACE_XL).clamp(260.0, 620.0);
        let anchor = self.usage_strip_rect;
        let x = match anchor {
            Some(rect) => (rect.right() - width).clamp(
                screen.left() + SPACE_MD,
                (screen.right() - width - SPACE_MD).max(screen.left() + SPACE_MD),
            ),
            None => (screen.right() - width - SPACE_MD).max(screen.left() + SPACE_MD),
        };
        let y = match anchor {
            Some(rect) => (rect.bottom() + SPACE_XS).max(screen.top() + TOOLBAR_HEIGHT),
            None => screen.top() + TOOLBAR_HEIGHT + SPACE_XS,
        };
        let mut close = false;
        let mut refresh_now = false;
        let mut enable_wrap = false;
        let mut open_agent_settings = false;
        let mut next_focus: Option<Option<UsageOwner>> = None;
        let refreshing = self
            .background_tasks
            .contains(&BackgroundKey::PlanUsageRefresh)
            || self.background_tasks.contains(&BackgroundKey::MeterRefresh);
        let hooks_enabled = self.hooks_enabled;
        let last_refreshed = self.last_plan_refreshed_at;
        let current_focus = self.usage_popover_focus.clone();

        let area_response = egui::Area::new(egui::Id::unique("account-usage-popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(x, y))
            .interactable(true)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.raised)
                    .stroke(egui::Stroke::new(1.0, palette.border))
                    .corner_radius(egui::CornerRadius::same(RADIUS_WINDOW))
                    .inner_margin(egui::Margin::same(SPACE_MD as i8))
                    .shadow(ui.style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.set_max_height(max_height);
                        // 2-row header so subtitle text never collides with action buttons.
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{ICON_QUOTA}  {}", tr("AI プラン・使用量")))
                                    .size(14.0)
                                    .strong()
                                    .color(palette.text_strong),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if small_icon_button(ui, palette, ICON_CLOSE, tr("閉じる"))
                                        .clicked()
                                    {
                                        close = true;
                                    }
                                    let label = format!("{ICON_REFRESH}  {}", tr("今すぐ更新"));
                                    if secondary_button(ui, label).clicked() {
                                        refresh_now = true;
                                    }
                                },
                            );
                        });
                        let timing = if refreshing {
                            tr("更新中…").to_owned()
                        } else if let Some(at) = last_refreshed {
                            tf!(
                                "15 秒ごとに自動更新 · 最終確認 {p0}",
                                p0 = relative_time(at)
                            )
                        } else {
                            tr("15 秒ごとに自動更新").to_owned()
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "{ICON_LOCAL_SAFE} {} · {timing}",
                                    tr("ローカル取得")
                                ))
                                .size(11.5)
                                .color(palette.text_faint),
                            )
                            .wrap(),
                        );
                        if entries.len() > 1 {
                            ui.add_space(SPACE_SM);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(SPACE_XS, SPACE_XS);
                                let all_label = tf!("すべて ({p0})", p0 = entries.len());
                                if popover_tab_pill(
                                    ui,
                                    palette,
                                    None,
                                    Some(ICON_QUOTA),
                                    &all_label,
                                    current_focus.is_none(),
                                )
                                .clicked()
                                {
                                    next_focus = Some(None);
                                }
                                for entry in &entries {
                                    let same_agent_count = entries
                                        .iter()
                                        .filter(|other| other.owner.agent == entry.owner.agent)
                                        .count();
                                    let tab_label = if same_agent_count > 1 {
                                        format!(
                                            "{} ({})",
                                            agent_label(&entry.owner.agent),
                                            entry.name
                                        )
                                    } else {
                                        agent_label(&entry.owner.agent).to_owned()
                                    };
                                    let selected = current_focus.as_ref() == Some(&entry.owner);
                                    if popover_tab_pill(
                                        ui,
                                        palette,
                                        Some(&entry.owner.agent),
                                        None,
                                        &tab_label,
                                        selected,
                                    )
                                    .clicked()
                                    {
                                        next_focus = Some(Some(entry.owner.clone()));
                                    }
                                }
                            });
                        }
                        ui.add_space(SPACE_SM);
                        let scroll_reserve = if entries.len() > 1 { 108.0 } else { 72.0 };
                        egui::ScrollArea::vertical()
                            .id_salt("account-usage-popover-scroll")
                            .max_height((max_height - scroll_reserve).max(160.0))
                            .show(ui, |ui| {
                                let filtered: Vec<(&UsageEntry, bool)> = match &current_focus {
                                    Some(focus) => entries
                                        .iter()
                                        .filter(|entry| &entry.owner == focus)
                                        .map(|entry| (entry, true))
                                        .collect(),
                                    None => entries.iter().map(|entry| (entry, false)).collect(),
                                };
                                for (idx, (entry, selected)) in filtered.into_iter().enumerate() {
                                    if idx > 0 {
                                        ui.add_space(SPACE_SM);
                                    }
                                    usage_popover_card(
                                        ui,
                                        palette,
                                        entry,
                                        current,
                                        hooks_enabled,
                                        selected,
                                        &mut enable_wrap,
                                        &mut open_agent_settings,
                                    );
                                }
                            });
                    });
            });

        if let Some(focus) = next_focus {
            self.usage_popover_focus = focus;
        }

        // Close when clicking outside both the popover and the toolbar strip.
        let clicked_outside = ctx.input(|input| {
            input.pointer.primary_pressed()
                && input.pointer.interact_pos().is_some_and(|pos| {
                    !area_response.response.rect.contains(pos)
                        && !anchor.is_some_and(|rect| rect.contains(pos))
                })
        });
        if clicked_outside {
            close = true;
        }
        if refresh_now {
            self.trigger_usage_refresh();
        }
        if enable_wrap {
            self.hook_settings.statusline_mode = StatusLineMode::WrapExisting;
            self.hooks_enabled = true;
            self.hook_settings.enabled = true;
            self.save_hook_preferences();
            self.request_hook_apply(true);
            self.notice_briefly(tr(
                "既存 StatusLine のラップを有効にしました。次の応答から残量が表示されます。",
            ));
        }
        if open_agent_settings {
            self.open_settings(SettingsSection::Agents);
            close = true;
        }
        if close {
            self.usage_popover_open = false;
        }
    }
}

fn popover_tab_pill(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon_agent: Option<&str>,
    lead_icon: Option<&str>,
    label: &str,
    selected: bool,
) -> egui::Response {
    let font = FontId::proportional(11.5);
    let text_color = if selected {
        palette.text_strong
    } else {
        palette.text_muted
    };
    let text = match lead_icon {
        Some(icon) => format!("{icon} {label}"),
        None => label.to_owned(),
    };
    let galley = ui.painter().layout_no_wrap(text, font, text_color);
    let texture = icon_agent.and_then(|agent| agent_icon_texture(ui.ctx(), agent));
    let icon_w = if texture.is_some() {
        14.0 + SPACE_XS
    } else {
        0.0
    };
    let pad_x = 8.0;
    let width = pad_x * 2.0 + icon_w + galley.size().x;
    let height = 24.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fill = if selected {
            palette.selection
        } else if response.hovered() {
            palette.control_hovered
        } else {
            palette.card
        };
        let stroke = if selected {
            egui::Stroke::new(1.5, palette.accent)
        } else if response.hovered() {
            egui::Stroke::new(1.0, palette.border)
        } else {
            egui::Stroke::new(1.0, palette.border_subtle)
        };
        painter.rect(
            rect,
            egui::CornerRadius::same(RADIUS_CONTROL),
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );
        let mut x = rect.left() + pad_x;
        let cy = rect.center().y;
        if let Some(texture) = texture {
            let icon_rect =
                egui::Rect::from_center_size(egui::pos2(x + 7.0, cy), egui::vec2(14.0, 14.0));
            egui::Image::new((texture.id(), icon_rect.size())).paint_at(ui, icon_rect);
            x += 14.0 + SPACE_XS;
        }
        let color = if response.hovered() && !selected {
            palette.text
        } else {
            text_color
        };
        painter.galley(egui::pos2(x, cy - galley.size().y / 2.0), galley, color);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[allow(clippy::too_many_arguments)]
fn usage_popover_card(
    ui: &mut egui::Ui,
    palette: &Palette,
    entry: &UsageEntry,
    current: u64,
    hooks_enabled: bool,
    selected: bool,
    enable_wrap: &mut bool,
    open_agent_settings: &mut bool,
) {
    let border = if selected {
        egui::Stroke::new(1.5, palette.accent)
    } else {
        egui::Stroke::new(1.0, palette.border_subtle)
    };
    card_frame(palette).stroke(border).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        // 2-line card header so plan badges never collide with freshness metadata.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_XS + 2.0;
            agent_icon(ui, &entry.owner.agent, 18.0);
            ui.label(
                RichText::new(agent_label(&entry.owner.agent))
                    .size(14.0)
                    .strong()
                    .color(palette.text_strong),
            );
            let badge_text = if entry.is_api {
                Some(format!("{ICON_ACCOUNT_API} API"))
            } else {
                entry.plan_name().map(|plan| format!("{ICON_PLAN} {plan}"))
            };
            if let Some(badge) = badge_text {
                egui::Frame::new()
                    .fill(palette.control)
                    .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                    .corner_radius(egui::CornerRadius::same(4))
                    .inner_margin(egui::Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.label(RichText::new(badge).size(11.5).color(palette.text));
                    });
            }
        });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_XS;
            ui.label(
                RichText::new(entry.badge_icon)
                    .size(11.5)
                    .color(entry.accent),
            );
            ui.label(
                RichText::new(&entry.name)
                    .size(11.5)
                    .color(palette.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some((_, age)) = &entry.limits {
                    let source_label = match entry.source {
                        Some(UsageSource::StatusLine) => "StatusLine",
                        Some(UsageSource::CodexLog) => tr("Codex ログ"),
                        None => "",
                    };
                    let age_text = relative_time(current.saturating_sub(*age));
                    let text = if source_label.is_empty() {
                        format!("{ICON_LOCAL_SAFE} {age_text}")
                    } else {
                        format!("{ICON_LOCAL_SAFE} {source_label} · {age_text}")
                    };
                    let ink = if entry.is_stale() {
                        palette.warning
                    } else {
                        palette.text_faint
                    };
                    ui.label(RichText::new(text).size(11.5).color(ink));
                }
            });
        });

        let facts = entry.facts.as_ref();
        if let Some((limits, _)) = &entry.limits {
            ui.add_space(SPACE_XS);
            let stale = entry.is_stale();
            if !limits.buckets.is_empty() {
                for bucket in &limits.buckets {
                    let icon = bucket_window_icon(&bucket.label);
                    let label = bucket_label(&bucket.label);
                    popover_window_row(
                        ui,
                        palette,
                        icon,
                        bucket.pool.as_deref(),
                        label,
                        bucket.window,
                        current,
                        stale,
                    );
                }
            } else {
                for (icon, name, window) in [
                    (ICON_WINDOW_5H, tr("5 時間枠"), limits.five_hour),
                    (ICON_WINDOW_7D, tr("7 日枠"), limits.seven_day),
                ] {
                    if let Some(window) = window {
                        popover_window_row(ui, palette, icon, None, name, window, current, stale);
                    }
                }
            }
            if stale {
                ui.label(
                    RichText::new(format!(
                        "{ICON_ATTENTION} {}",
                        tr("古い値の可能性があります")
                    ))
                    .size(11.5)
                    .color(palette.warning),
                );
            }
            let exhausted = entry
                .remaining_percent(current)
                .is_some_and(|remaining| remaining <= USAGE_DANGER_REMAINING);
            if exhausted && entry.has_alternative {
                ui.label(
                    RichText::new(format!(
                        "{ICON_ATTENTION} {}",
                        tr("上限が近いです。リセットを待つか、別のアカウントでセッションを起動できます。")
                    ))
                    .size(11.5)
                    .color(palette.warning),
                );
            }
        } else if !entry.is_api {
            ui.add_space(SPACE_XS);
            if matches!(
                entry.statusline_state,
                Some(StatusLineInstallState::UserOwned(_))
            ) && reports_usage(&entry.owner.agent)
            {
                ui.label(
                    RichText::new(format!(
                        "{ICON_ATTENTION} {}",
                        tr("既存の StatusLine を保持しているため、リアルタイム残量とリセット時刻を取得できていません。")
                    ))
                    .size(12.0)
                    .color(palette.warning),
                );
                ui.add_space(SPACE_XS);
                if secondary_button(ui, tr("既存 StatusLine をラップして自動取得を有効化"))
                    .clicked()
                {
                    *enable_wrap = true;
                }
            } else if !hooks_enabled && matches!(entry.owner.agent.as_str(), "claude" | "gemini") {
                ui.label(
                    RichText::new(tr(
                        "CLI フックが無効なため、リアルタイム残量を取得できていません。",
                    ))
                    .size(12.0)
                    .color(palette.text_muted),
                );
                ui.add_space(SPACE_XS);
                if secondary_button(ui, tr("エージェント設定を開く")).clicked() {
                    *open_agent_settings = true;
                }
            } else if entry.owner.agent == "codex" && entry.plan_name() == Some("Business") {
                ui.label(
                    RichText::new(tr(
                        "Business プランのログには残量パーセンテージが含まれないため、下にローカル集計のトークン量を表示しています。",
                    ))
                    .size(12.0)
                    .color(palette.text_muted),
                );
            } else if !reports_usage(&entry.owner.agent) {
                ui.label(
                    RichText::new(tr(
                        "この CLI は残り使用量とリセット時刻を報告しないため、表示できません。",
                    ))
                    .size(12.0)
                    .color(palette.text_muted),
                );
            } else {
                ui.label(
                    RichText::new(tr(
                        "使用量はまだ報告されていません。このアカウントのセッションが 1 回応答すると表示されます。",
                    ))
                    .size(12.0)
                    .color(palette.text_muted),
                );
            }
        }

        if facts.is_some_and(|facts| facts.limit_reached) {
            ui.label(
                RichText::new(format!(
                    "{ICON_ATTENTION} {}",
                    tr("利用上限に達しています。")
                ))
                .size(12.0)
                .color(palette.danger),
            );
        }
        match facts.and_then(|facts| facts.extra_usage) {
            Some(true) => {
                ui.label(
                    RichText::new(format!(
                        "{ICON_COST} {}",
                        tr("追加使用: オン（上限後は従量課金で継続）")
                    ))
                    .size(12.0)
                    .color(palette.text_muted),
                );
            }
            Some(false) => {
                ui.label(
                    RichText::new(format!(
                        "{ICON_COST} {}",
                        tr("追加使用: オフ（上限に達すると次のリセットまで停止）")
                    ))
                    .size(12.0)
                    .color(palette.text_muted),
                );
            }
            None => {}
        }
        match facts.and_then(|facts| facts.credits) {
            Some(CodexCredits::Unlimited) => {
                ui.label(
                    RichText::new(format!("{ICON_COST} {}", tr("クレジット: 無制限")))
                        .size(12.0)
                        .color(palette.text_muted),
                );
            }
            Some(CodexCredits::Balance(balance)) => {
                ui.label(
                    RichText::new(format!(
                        "{ICON_COST} {}",
                        tf!("クレジット残高: {p0}", p0 = format_usd(balance))
                    ))
                    .size(12.0)
                    .color(palette.text_muted),
                );
            }
            Some(CodexCredits::Available) => {
                ui.label(
                    RichText::new(format!(
                        "{ICON_COST} {}",
                        tr("クレジット: あり（上限後も利用可）")
                    ))
                    .size(12.0)
                    .color(palette.text_muted),
                );
            }
            None => {}
        }
        if entry.is_api {
            ui.add_space(SPACE_XS);
            ui.label(
                RichText::new(format!(
                    "{ICON_COST} {}",
                    tr("API キー課金: プランの上限はなく、使った分だけ請求されます。")
                ))
                .size(12.0)
                .color(palette.text_muted),
            );
            if let Some(cost) = entry.api_cost {
                ui.label(
                    RichText::new(format!(
                        "{ICON_COST} {}",
                        tf!(
                            "開いているセッションの推定コスト: {p0}",
                            p0 = format_usd(cost)
                        )
                    ))
                    .size(12.0)
                    .color(palette.text),
                );
            }
            if let Some(env) = &entry.api_env {
                ui.label(
                    RichText::new(format!("{ICON_ACCOUNT_API} {}", tf!("キー: {p0}", p0 = env)))
                        .size(11.5)
                        .color(palette.text_faint),
                );
            }
        }

        // Local token usage breakdown (5h / 24h / 7d / active sessions).
        let has_tokens = entry
            .provider_tokens
            .as_ref()
            .is_some_and(|p| !p.last_7d.is_empty())
            || entry.active_tokens > 0;
        if has_tokens {
            ui.add_space(SPACE_XS);
            ui.separator();
            ui.add_space(SPACE_XS);
            ui.label(
                RichText::new(format!("{ICON_TOKENS} {}", tr("ローカルログ集計トークン")))
                    .size(11.5)
                    .color(palette.text_faint),
            );
            ui.add_space(SPACE_XS);
            popover_token_table(ui, palette, entry);
        }
    });
}

fn bucket_label(label: &str) -> &str {
    match label {
        "5h" => tr("5 時間枠"),
        "7d" => tr("7 日枠"),
        other => other,
    }
}

fn bucket_window_icon(label: &str) -> &'static str {
    let low = label.to_ascii_lowercase();
    if low.contains("7d") || low.contains("week") || low.contains("seven") {
        ICON_WINDOW_7D
    } else {
        ICON_WINDOW_5H
    }
}

fn draw_pool_icons(ui: &mut egui::Ui, pool: &str) {
    match pool {
        "Gemini" => agent_icon(ui, "gemini", 12.0),
        "Claude/GPT" => {
            agent_icon(ui, "claude", 12.0);
            agent_icon(ui, "codex", 12.0);
        }
        "Sonnet" | "Opus" | "Haiku" => agent_icon(ui, "claude", 12.0),
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn popover_window_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    window_icon: &str,
    pool: Option<&str>,
    name: &str,
    window: UsageWindow,
    current: u64,
    stale: bool,
) {
    let used = effective_used(window, current);
    let remaining = (100.0 - used).clamp(0.0, 100.0);
    let ink = remaining_ink(palette, remaining, stale);
    let reset_text = match window.resets_at {
        Some(resets_at) if resets_at > current => {
            format!(
                "{ICON_REFRESH} {}",
                format_reset_with_clock(resets_at, current)
            )
        }
        Some(_) => format!("{ICON_REFRESH} {}", tr("リセット済み（次回応答で更新）")),
        None => tr("リセット時刻なし").to_owned(),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_XS;
        if let Some(pool) = pool {
            draw_pool_icons(ui, pool);
            ui.label(
                RichText::new(format!("{pool} ·"))
                    .size(12.0)
                    .color(palette.text_muted),
            );
        }
        ui.label(
            RichText::new(format!("{window_icon} {name}"))
                .size(12.0)
                .color(palette.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(tf!(
                    "残り {p0}%（使用 {p1}%）",
                    p0 = remaining.round(),
                    p1 = used.round()
                ))
                .size(12.0)
                .strong()
                .color(ink),
            );
        });
    });
    let bar_width = ui.available_width().max(60.0);
    let (track, _) = ui.allocate_exact_size(egui::vec2(bar_width, 7.0), egui::Sense::hover());
    if ui.is_rect_visible(track) {
        let painter = ui.painter();
        painter.rect_filled(track, egui::CornerRadius::same(3), palette.border);
        let filled = egui::Rect::from_min_size(
            track.min,
            egui::vec2(track.width() * remaining / 100.0, track.height()),
        );
        painter.rect_filled(filled, egui::CornerRadius::same(3), ink);
    }
    ui.label(
        RichText::new(reset_text)
            .size(11.5)
            .color(palette.text_faint),
    );
    ui.add_space(SPACE_XS);
}

fn popover_token_table(ui: &mut egui::Ui, palette: &Palette, entry: &UsageEntry) {
    let right_cell = |ui: &mut egui::Ui, text: RichText| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend));
        });
    };
    let cost_header = if entry.is_api {
        tr("推定コスト")
    } else {
        tr("API換算")
    };
    egui::Grid::new(("usage-token-grid", &entry.owner.agent, entry.owner.account))
        .num_columns(4)
        .spacing(egui::vec2(SPACE_MD, SPACE_XS))
        .min_col_width(0.0)
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(tr("期間"))
                        .size(11.5)
                        .color(palette.text_faint),
                )
                .wrap_mode(egui::TextWrapMode::Extend),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(tr("入力 / 出力"))
                        .size(11.5)
                        .color(palette.text_faint),
                )
                .wrap_mode(egui::TextWrapMode::Extend),
            );
            right_cell(
                ui,
                RichText::new(tr("キャッシュ"))
                    .size(11.5)
                    .color(palette.text_faint),
            );
            right_cell(
                ui,
                RichText::new(cost_header)
                    .size(11.5)
                    .color(palette.text_faint),
            );
            ui.end_row();

            if let Some(breakdown) = &entry.provider_tokens {
                for (period_icon, label, totals) in [
                    (ICON_WINDOW_5H, tr("直近 5 時間"), &breakdown.last_5h),
                    (ICON_WINDOW_24H, tr("直近 24 時間"), &breakdown.last_24h),
                    (ICON_WINDOW_7D, tr("直近 7 日間"), &breakdown.last_7d),
                ] {
                    if totals.is_empty() {
                        continue;
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{period_icon} {label}"))
                                .size(12.0)
                                .color(palette.text_muted),
                        )
                        .wrap_mode(egui::TextWrapMode::Extend),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{} / {}",
                                format_compact_tokens(totals.input_tokens),
                                format_compact_tokens(totals.output_tokens)
                            ))
                            .size(12.0)
                            .color(palette.text),
                        )
                        .wrap_mode(egui::TextWrapMode::Extend),
                    );
                    if let Some(cache) = totals.cache_hit_percent() {
                        right_cell(
                            ui,
                            RichText::new(format!("{ICON_CACHE} {cache}%"))
                                .size(12.0)
                                .color(if cache >= 75 {
                                    palette.success
                                } else {
                                    palette.text_faint
                                }),
                        );
                    } else {
                        right_cell(ui, RichText::new("—").size(12.0).color(palette.text_faint));
                    }
                    if totals.cost_usd > 0.0 {
                        right_cell(
                            ui,
                            RichText::new(format!("{ICON_COST} {}", format_usd(totals.cost_usd)))
                                .size(12.0)
                                .color(palette.text_strong),
                        );
                    } else {
                        right_cell(ui, RichText::new("—").size(12.0).color(palette.text_faint));
                    }
                    ui.end_row();
                }
            }
            if entry.active_sessions > 0 && entry.active_tokens > 0 {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{ICON_STATUS_RUNNING} {}",
                            tf!("実行中 ({p0})", p0 = entry.active_sessions)
                        ))
                        .size(12.0)
                        .color(palette.text_muted),
                    )
                    .wrap_mode(egui::TextWrapMode::Extend),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(format_compact_tokens(entry.active_tokens))
                            .size(12.0)
                            .color(palette.text),
                    )
                    .wrap_mode(egui::TextWrapMode::Extend),
                );
                right_cell(ui, RichText::new("—").size(12.0).color(palette.text_faint));
                if entry.active_cost > 0.0 {
                    right_cell(
                        ui,
                        RichText::new(format!("{ICON_COST} {}", format_usd(entry.active_cost)))
                            .size(12.0)
                            .color(palette.text_strong),
                    );
                } else {
                    right_cell(ui, RichText::new("—").size(12.0).color(palette.text_faint));
                }
                ui.end_row();
            }
        });
}

fn agent_label(agent: &str) -> &str {
    match cli_provider_for_agent(agent) {
        Some(provider) => provider.label(),
        None => agent,
    }
}

/// CLIs that tell Operon how much of their plan is left: Claude Code and
/// Antigravity through the status line, Codex through its rollout logs.
pub(crate) fn reports_usage(agent: &str) -> bool {
    matches!(agent, "claude" | "gemini" | "codex")
}

fn usage_entry_title(entry: &UsageEntry) -> String {
    format!("{} · {}", agent_label(&entry.owner.agent), entry.name)
}

/// Colour for a remaining share: red near empty, amber past the warning line.
fn remaining_ink(palette: &Palette, remaining: f32, stale: bool) -> Color32 {
    if stale {
        palette.text_faint
    } else if remaining <= USAGE_DANGER_REMAINING {
        palette.danger
    } else if remaining <= 100.0 - STATUSLINE_WARN_PERCENT {
        palette.warning
    } else {
        palette.text_muted
    }
}

fn format_labeled_tokens_chip(period: &str, tokens: u64) -> String {
    match period {
        "7d" => format!("7d {} tok", format_compact_tokens(tokens)),
        "5h" => format!("5h {} tok", format_compact_tokens(tokens)),
        _ => format!("{} tok", format_compact_tokens(tokens)),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeaderMode {
    Labeled,
    IconOnly,
    Hidden,
}

/// Clickable leading pill naming the toolbar usage cluster as AI plans & usage.
struct UsageHeaderChip {
    mode: HeaderMode,
    galley: Option<std::sync::Arc<egui::Galley>>,
    width: f32,
    height: f32,
}

impl UsageHeaderChip {
    const PAD: f32 = 6.0;
    const HEIGHT: f32 = 22.0;

    fn new(ui: &egui::Ui, palette: &Palette, mode: HeaderMode, active: bool) -> Self {
        let color = if active {
            palette.text_strong
        } else {
            palette.text
        };
        let font = FontId::proportional(11.5);
        match mode {
            HeaderMode::Labeled => {
                let text = format!("{ICON_QUOTA} {}", tr("プラン"));
                let galley = ui.painter().layout_no_wrap(text, font, color);
                let width = Self::PAD * 2.0 + galley.size().x;
                Self {
                    mode,
                    galley: Some(galley),
                    width,
                    height: Self::HEIGHT,
                }
            }
            HeaderMode::IconOnly => {
                let galley = ui
                    .painter()
                    .layout_no_wrap(ICON_QUOTA.to_owned(), font, color);
                Self {
                    mode,
                    galley: Some(galley),
                    width: Self::HEIGHT,
                    height: Self::HEIGHT,
                }
            }
            HeaderMode::Hidden => Self {
                mode,
                galley: None,
                width: 0.0,
                height: Self::HEIGHT,
            },
        }
    }

    fn show(self, ui: &mut egui::Ui, palette: &Palette, active: bool) -> egui::Response {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(self.width, self.height), egui::Sense::click());
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter();
        let fill = if active {
            palette.selection
        } else if response.hovered() {
            palette.control_hovered
        } else {
            palette.control
        };
        let stroke = if active {
            egui::Stroke::new(1.5, palette.accent)
        } else if response.hovered() {
            egui::Stroke::new(1.0, palette.border)
        } else {
            egui::Stroke::new(1.0, palette.border_subtle)
        };
        painter.rect(
            rect,
            egui::CornerRadius::same(5),
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );
        if let Some(galley) = self.galley {
            let color = if active {
                palette.text_strong
            } else {
                palette.text
            };
            let pos = egui::pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            );
            painter.galley(pos, galley, color);
        }
        response
    }
}

/// Responsive detail tier for toolbar usage chips: shows both windows and
/// weekly reset clock when room allows, stepping down cleanly so chips never
/// collide with the navigation tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChipDetail {
    Full,
    DualCompact,
    Compact,
}

enum ChipPart {
    Icon {
        texture: egui::TextureHandle,
        size: f32,
    },
    Text {
        galley: std::sync::Arc<egui::Galley>,
        color: Color32,
    },
    Bar {
        width: f32,
        height: f32,
        remaining: f32,
        color: Color32,
    },
    Divider {
        width: f32,
    },
}

impl ChipPart {
    fn width(&self) -> f32 {
        match self {
            Self::Icon { size, .. } => *size,
            Self::Text { galley, .. } => galley.size().x,
            Self::Bar { width, .. } => *width,
            Self::Divider { width } => *width,
        }
    }
}

/// One click/hover target painted in a single rect so the right-to-left toolbar
/// cannot reorder its parts. Laid out apart from being drawn, so the strip
/// picks the richest detail tier that fits before placing any chip.
struct UsageChip {
    parts: Vec<ChipPart>,
    height: f32,
    width: f32,
    pad: f32,
    gap: f32,
}

impl UsageChip {
    fn new(
        ui: &egui::Ui,
        palette: &Palette,
        entry: &UsageEntry,
        current: u64,
        detail: ChipDetail,
    ) -> Self {
        let font = FontId::proportional(11.5);
        let stale = entry.is_stale();
        let (icon_size, height, pad, gap) = match detail {
            ChipDetail::Full => (14.0, 22.0, 5.0, 3.0),
            ChipDetail::DualCompact => (13.0, 22.0, 4.0, 2.0),
            ChipDetail::Compact => (13.0, 20.0, 4.0, 2.0),
        };
        let mut parts = Vec::with_capacity(12);
        let layout = |text: String, color: Color32| ChipPart::Text {
            galley: ui.painter().layout_no_wrap(text, font.clone(), color),
            color,
        };
        let has_agent_icon = if let Some(texture) = agent_icon_texture(ui.ctx(), &entry.owner.agent)
        {
            parts.push(ChipPart::Icon {
                texture,
                size: icon_size,
            });
            true
        } else {
            false
        };
        if !has_agent_icon || entry.owner.account.is_some() || entry.has_alternative {
            parts.push(layout(entry.badge_icon.to_owned(), entry.accent));
        }

        let push_window = |parts: &mut Vec<ChipPart>,
                           slot: usize,
                           window: UsageWindow,
                           show_bar: bool,
                           bar_w: f32,
                           verbose_pct: bool,
                           always_icon: bool,
                           show_window_tag: bool| {
            let remaining = (100.0 - effective_used(window, current)).clamp(0.0, 100.0);
            let ink = remaining_ink(palette, remaining, stale);
            let win_icon = if slot == 1 {
                ICON_WINDOW_7D
            } else {
                ICON_WINDOW_5H
            };
            if show_window_tag {
                let win_tag = if slot == 1 { "7d" } else { "5h" };
                parts.push(layout(format!("{win_icon}{win_tag}"), ink));
            } else if always_icon {
                parts.push(layout(win_icon.to_owned(), ink));
            }
            if show_bar {
                parts.push(ChipPart::Bar {
                    width: bar_w,
                    height: 5.0,
                    remaining,
                    color: ink,
                });
            }
            let pct_text = if verbose_pct {
                if !always_icon && !show_window_tag && slot == 1 {
                    format!("{ICON_WINDOW_7D}{}", tf!("残{p0}%", p0 = remaining.round()))
                } else {
                    tf!("残{p0}%", p0 = remaining.round())
                }
            } else {
                format!("{}%", remaining.round())
            };
            parts.push(layout(pct_text, ink));
            if let Some(resets_at) = window.resets_at.filter(|at| *at > current) {
                let reset_label = if slot == 1 {
                    format_weekly_reset_chip(resets_at, current)
                } else {
                    time_until_compact_from(resets_at, current)
                };
                let reset_text = format!("{ICON_REFRESH}{reset_label}");
                parts.push(layout(reset_text, palette.text_faint));
            }
        };

        let five = entry.five_hour_window();
        let seven = entry.seven_day_window();
        match detail {
            ChipDetail::Full => match (five, seven) {
                (Some(w5), Some(w7)) => {
                    push_window(&mut parts, 0, w5, true, 14.0, false, true, true);
                    parts.push(ChipPart::Divider { width: 3.0 });
                    push_window(&mut parts, 1, w7, true, 14.0, false, true, true);
                }
                (Some(w5), None) => {
                    push_window(&mut parts, 0, w5, true, 14.0, false, true, true);
                }
                (None, Some(w7)) => {
                    push_window(&mut parts, 1, w7, true, 14.0, false, true, true);
                }
                (None, None) if entry.is_api => {
                    parts.push(layout(
                        format!("{ICON_ACCOUNT_API} API"),
                        palette.text_muted,
                    ));
                    if let Some(cost) = entry.api_cost {
                        parts.push(ChipPart::Divider { width: 3.0 });
                        parts.push(layout(
                            format!("{ICON_COST} {}", format_usd(cost)),
                            palette.text_muted,
                        ));
                    } else if let Some((period, tokens)) = entry.recent_tokens_labeled() {
                        parts.push(ChipPart::Divider { width: 3.0 });
                        parts.push(layout(
                            format!(
                                "{ICON_TOKENS} {}",
                                format_labeled_tokens_chip(period, tokens)
                            ),
                            palette.text_muted,
                        ));
                    }
                }
                (None, None) => {
                    if let Some(plan) = entry.plan_name() {
                        parts.push(layout(format!("{ICON_PLAN} {plan}"), palette.text_faint));
                        if let Some((period, tokens)) = entry.recent_tokens_labeled() {
                            parts.push(ChipPart::Divider { width: 3.0 });
                            parts.push(layout(
                                format!(
                                    "{ICON_TOKENS} {}",
                                    format_labeled_tokens_chip(period, tokens)
                                ),
                                palette.text_muted,
                            ));
                        }
                    } else if let Some((period, tokens)) = entry.recent_tokens_labeled() {
                        parts.push(layout(
                            format!(
                                "{ICON_TOKENS} {}",
                                format_labeled_tokens_chip(period, tokens)
                            ),
                            palette.text_muted,
                        ));
                    } else if !reports_usage(&entry.owner.agent) {
                        parts.push(layout(tr("非対応").to_owned(), palette.text_faint));
                    } else {
                        parts.push(layout("—".to_owned(), palette.text_faint));
                    }
                }
            },
            ChipDetail::DualCompact => match (five, seven) {
                (Some(w5), Some(w7)) => {
                    push_window(&mut parts, 0, w5, false, 0.0, false, true, false);
                    parts.push(ChipPart::Divider { width: 3.0 });
                    push_window(&mut parts, 1, w7, false, 0.0, false, true, false);
                }
                (Some(w5), None) => {
                    push_window(&mut parts, 0, w5, false, 0.0, false, true, false);
                }
                (None, Some(w7)) => {
                    push_window(&mut parts, 1, w7, false, 0.0, false, true, false);
                }
                (None, None) if entry.is_api => {
                    parts.push(layout("API".to_owned(), palette.text_muted));
                    if let Some(cost) = entry.api_cost {
                        parts.push(layout(
                            format!("{ICON_COST}{}", format_usd(cost)),
                            palette.text_muted,
                        ));
                    } else if let Some((period, tokens)) = entry.recent_tokens_labeled() {
                        parts.push(layout(
                            format!(
                                "{ICON_TOKENS}{}",
                                format_labeled_tokens_chip(period, tokens)
                            ),
                            palette.text_muted,
                        ));
                    }
                }
                (None, None) => {
                    if let Some((period, tokens)) = entry.recent_tokens_labeled() {
                        parts.push(layout(
                            format!(
                                "{ICON_TOKENS}{}",
                                format_labeled_tokens_chip(period, tokens)
                            ),
                            palette.text_muted,
                        ));
                    } else if let Some(plan) = entry.plan_name() {
                        parts.push(layout(plan.to_owned(), palette.text_faint));
                    } else {
                        parts.push(layout("—".to_owned(), palette.text_faint));
                    }
                }
            },
            ChipDetail::Compact => {
                let tightest = entry
                    .limits
                    .as_ref()
                    .and_then(|(limits, _)| tightest_window(limits, current));
                match tightest {
                    Some((slot, window)) => {
                        push_window(&mut parts, slot, window, true, 12.0, true, false, false);
                    }
                    None if entry.is_api => {
                        parts.push(layout("API".to_owned(), palette.text_muted));
                    }
                    None => {
                        let text = entry
                            .plan_name()
                            .map(str::to_owned)
                            .unwrap_or_else(|| "—".to_owned());
                        parts.push(layout(text, palette.text_faint));
                    }
                }
            }
        }

        let gaps = parts.len().saturating_sub(1) as f32 * gap;
        let content: f32 = parts.iter().map(ChipPart::width).sum();
        Self {
            parts,
            height,
            width: pad * 2.0 + content + gaps,
            pad,
            gap,
        }
    }

    fn show(
        self,
        ui: &mut egui::Ui,
        palette: &Palette,
        entry: &UsageEntry,
        active: bool,
    ) -> egui::Response {
        let Self {
            parts,
            height,
            width,
            pad,
            gap,
        } = self;
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter();
        let fill = if active {
            palette.selection
        } else if response.hovered() {
            palette.control_hovered
        } else {
            entry.accent.gamma_multiply(0.08)
        };
        let stroke = if active {
            egui::Stroke::new(1.5, palette.accent)
        } else if response.hovered() {
            egui::Stroke::new(1.0, palette.border)
        } else {
            egui::Stroke::new(1.0, entry.accent.gamma_multiply(0.3))
        };
        painter.rect(
            rect,
            egui::CornerRadius::same(5),
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );
        let mut x = rect.left() + pad;
        let cy = rect.center().y;
        for part in parts {
            let part_w = part.width();
            match part {
                ChipPart::Icon { texture, size } => {
                    let icon = egui::Rect::from_center_size(
                        egui::pos2(x + size / 2.0, cy),
                        egui::vec2(size, size),
                    );
                    egui::Image::new((texture.id(), icon.size())).paint_at(ui, icon);
                }
                ChipPart::Text { galley, color } => {
                    let y = cy - galley.size().y / 2.0;
                    painter.galley(egui::pos2(x, y), galley, color);
                }
                ChipPart::Bar {
                    width: bar_w,
                    height: bar_h,
                    remaining,
                    color,
                } => {
                    let track = egui::Rect::from_min_size(
                        egui::pos2(x, cy - bar_h / 2.0),
                        egui::vec2(bar_w, bar_h),
                    );
                    painter.rect_filled(track, egui::CornerRadius::same(2), palette.border);
                    let filled = egui::Rect::from_min_size(
                        track.min,
                        egui::vec2(bar_w * remaining / 100.0, bar_h),
                    );
                    painter.rect_filled(filled, egui::CornerRadius::same(2), color);
                }
                ChipPart::Divider { width } => {
                    let mid = x + width / 2.0;
                    painter.line_segment(
                        [egui::pos2(mid, cy - 5.0), egui::pos2(mid, cy + 5.0)],
                        egui::Stroke::new(1.0, palette.border_subtle),
                    );
                }
            }
            x += part_w + gap;
        }
        response
    }
}

/// Everything worth knowing about one login's plan, one fact a line.
fn usage_tooltip(ui: &mut egui::Ui, palette: &Palette, entry: &UsageEntry, current: u64) {
    ui.set_max_width(380.0);
    let mode = if entry.is_api { "API" } else { "Plan" };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_XS;
        agent_icon(ui, &entry.owner.agent, 16.0);
        ui.label(
            RichText::new(entry.badge_icon)
                .size(12.0)
                .color(entry.accent),
        );
        ui.label(
            RichText::new(format!("{} ({mode})", usage_entry_title(entry)))
                .strong()
                .color(palette.text_strong),
        );
    });
    let facts = entry.facts.as_ref();
    if let Some(plan) = entry.plan_name() {
        ui.label(format!("{ICON_PLAN} {}", tf!("プラン: {p0}", p0 = plan)));
    }
    if let Some((limits, age)) = &entry.limits {
        let stale = entry.is_stale();
        if !limits.buckets.is_empty() {
            for bucket in &limits.buckets {
                let icon = bucket_window_icon(&bucket.label);
                let label = bucket_label(&bucket.label);
                tooltip_window_line(
                    ui,
                    palette,
                    icon,
                    bucket.pool.as_deref(),
                    label,
                    bucket.window,
                    current,
                    stale,
                );
            }
        } else {
            for (icon, name, window) in [
                (ICON_WINDOW_5H, tr("5 時間枠"), limits.five_hour),
                (ICON_WINDOW_7D, tr("7 日枠"), limits.seven_day),
            ] {
                if let Some(window) = window {
                    tooltip_window_line(ui, palette, icon, None, name, window, current, stale);
                }
            }
        }
        let read = tf!(
            "{p0}に取得",
            p0 = relative_time(current.saturating_sub(*age))
        );
        if stale {
            ui.label(
                RichText::new(format!(
                    "{ICON_ATTENTION} {}",
                    tf!("{p0}（古い値の可能性があります）", p0 = read)
                ))
                .color(palette.text_faint),
            );
        } else {
            ui.label(RichText::new(format!("{ICON_LOCAL_SAFE} {read}")).color(palette.text_faint));
        }
    } else if !reports_usage(&entry.owner.agent) {
        ui.label(
            RichText::new(tr(
                "この CLI は残り使用量とリセット時刻を報告しないため、表示できません。",
            ))
            .color(palette.text_muted),
        );
    } else if !entry.is_api {
        ui.label(
            RichText::new(tr(
                "使用量はまだ報告されていません。このアカウントのセッションが 1 回応答すると表示されます。",
            ))
            .color(palette.text_muted),
        );
    }
    if let Some(breakdown) = &entry.provider_tokens {
        if !breakdown.last_5h.is_empty() {
            let mut text = format!(
                "{ICON_TOKENS} {}",
                tf!(
                    "直近 5 時間: 入力 {p0} · 出力 {p1}",
                    p0 = format_compact_tokens(breakdown.last_5h.input_tokens),
                    p1 = format_compact_tokens(breakdown.last_5h.output_tokens)
                )
            );
            if let Some(cache) = breakdown.last_5h.cache_hit_percent() {
                text.push_str(&format!(" · {ICON_CACHE} {cache}%"));
            }
            ui.label(RichText::new(text).color(palette.text_muted));
        }
        if !breakdown.last_7d.is_empty() {
            let mut text = format!(
                "{ICON_WINDOW_7D} {}",
                tf!(
                    "直近 7 日間: 入力 {p0} · 出力 {p1}",
                    p0 = format_compact_tokens(breakdown.last_7d.input_tokens),
                    p1 = format_compact_tokens(breakdown.last_7d.output_tokens)
                )
            );
            if let Some(cache) = breakdown.last_7d.cache_hit_percent() {
                text.push_str(&format!(" · {ICON_CACHE} {cache}%"));
            }
            ui.label(RichText::new(text).color(palette.text_muted));
        }
    }
    if facts.is_some_and(|facts| facts.limit_reached) {
        ui.label(
            RichText::new(format!(
                "{ICON_ATTENTION} {}",
                tr("利用上限に達しています。")
            ))
            .color(palette.danger),
        );
    }
    ui.label(
        RichText::new(tr("クリックで詳細と手動更新を開く"))
            .size(11.5)
            .color(palette.text_faint),
    );
}

#[allow(clippy::too_many_arguments)]
fn tooltip_window_line(
    ui: &mut egui::Ui,
    palette: &Palette,
    window_icon: &str,
    pool: Option<&str>,
    name: &str,
    window: UsageWindow,
    current: u64,
    stale: bool,
) {
    let used = effective_used(window, current);
    let remaining = (100.0 - used).clamp(0.0, 100.0);
    let ink = remaining_ink(palette, remaining, stale);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_XS;
        if let Some(pool) = pool {
            draw_pool_icons(ui, pool);
            ui.label(RichText::new(format!("{pool} ·")).color(palette.text_muted));
        }
        let line = match window.resets_at {
            Some(resets_at) if resets_at > current => format!(
                "{window_icon} {} · {ICON_REFRESH} {}",
                tf!(
                    "{p0}: 残り {p1}%（使用 {p2}%）",
                    p0 = name,
                    p1 = remaining.round(),
                    p2 = used.round()
                ),
                format_reset_with_clock(resets_at, current)
            ),
            Some(_) => format!("{window_icon} {}", tf!("{p0}: リセット済み", p0 = name)),
            None => format!(
                "{window_icon} {}",
                tf!(
                    "{p0}: 残り {p1}%（使用 {p2}%）",
                    p0 = name,
                    p1 = remaining.round(),
                    p2 = used.round()
                )
            ),
        };
        ui.label(RichText::new(line).color(ink));
    });
}
