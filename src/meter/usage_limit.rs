//! Usage-limit detection and switch-target recommendations backed strictly by
//! structured `PlanFacts` and `RateLimits` telemetry (change 446).
//!
//! No terminal-screen regex scraping or automatic follow-up typing lives here;
//! recommendations respect locked project/group account bindings and skip
//! accounts with extra-usage billing or unlimited credits enabled.

use crate::*;

/// Readings older than this are treated as stale, matching Operon's status-line
/// telemetry window.
pub(crate) const USAGE_LIMIT_STALE_SECONDS: u64 = 30 * 60;

/// Which quota window hit 100% utilization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UsageLimitWindow {
    FiveHour,
    SevenDay,
    Bucket(String),
    ReportedByProvider,
}

impl UsageLimitWindow {
    pub(crate) fn label(&self) -> String {
        match self {
            Self::FiveHour => tr("5 時間枠").to_owned(),
            Self::SevenDay => tr("7 日枠").to_owned(),
            Self::Bucket(label) => label.clone(),
            Self::ReportedByProvider => tr("プラン上限").to_owned(),
        }
    }
}

/// Active plan-limit exhaustion signal for one provider/account login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UsageLimitSignal {
    pub(crate) provider: CliProvider,
    pub(crate) window: UsageLimitWindow,
    pub(crate) resets_at: Option<u64>,
    pub(crate) extra_usage_enabled: bool,
}

/// One candidate handoff target recommended when the current session hits its
/// plan limit.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SwitchTargetRecommendation {
    pub(crate) agent_id: String,
    pub(crate) provider: CliProvider,
    pub(crate) account_id: Option<Uuid>,
    pub(crate) label: String,
    pub(crate) remaining_percent: Option<f32>,
}

fn provider_agent_id(provider: CliProvider) -> &'static str {
    match provider {
        CliProvider::Claude => "claude",
        CliProvider::Codex => "codex",
        CliProvider::Gemini => "gemini",
        CliProvider::OpenCode => "opencode",
        CliProvider::Grok => "grok",
    }
}

fn freshest_limits<'a>(
    account_limits: &'a HashMap<UsageOwner, (RateLimits, u64)>,
    plan_facts: &'a HashMap<UsageOwner, PlanFacts>,
    owner: &UsageOwner,
) -> Option<(&'a RateLimits, u64)> {
    let statusline = account_limits
        .get(owner)
        .map(|(limits, recorded_at)| (limits, *recorded_at));
    let from_facts = plan_facts.get(owner).and_then(|facts| {
        let limits = facts.limits.as_ref()?;
        let read_at = facts.read_at?;
        Some((limits, read_at))
    });
    match (statusline, from_facts) {
        (Some(a), Some(b)) => Some(if b.1 >= a.1 { b } else { a }),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn account_bypasses_hard_limit(facts: Option<&PlanFacts>) -> bool {
    let Some(facts) = facts else {
        return false;
    };
    facts.extra_usage == Some(true) || matches!(facts.credits, Some(CodexCredits::Unlimited))
}

fn active_windows<'a>(
    limits: &'a RateLimits,
    now: u64,
) -> Vec<(UsageLimitWindow, &'a UsageWindow)> {
    let mut windows = Vec::new();
    let fresh_window = |window: &'a UsageWindow| window.resets_at.is_none_or(|at| at > now);
    if let Some(window) = limits.five_hour.as_ref().filter(|w| fresh_window(w)) {
        windows.push((UsageLimitWindow::FiveHour, window));
    }
    if let Some(window) = limits.seven_day.as_ref().filter(|w| fresh_window(w)) {
        windows.push((UsageLimitWindow::SevenDay, window));
    }
    for bucket in &limits.buckets {
        if fresh_window(&bucket.window) {
            windows.push((
                UsageLimitWindow::Bucket(bucket.label.clone()),
                &bucket.window,
            ));
        }
    }
    windows
}

fn remaining_percent_for_owner(
    account_limits: &HashMap<UsageOwner, (RateLimits, u64)>,
    plan_facts: &HashMap<UsageOwner, PlanFacts>,
    owner: &UsageOwner,
    now: u64,
) -> Option<f32> {
    let (limits, recorded_at) = freshest_limits(account_limits, plan_facts, owner)?;
    if now.saturating_sub(recorded_at) > USAGE_LIMIT_STALE_SECONDS {
        return None;
    }
    let windows = active_windows(limits, now);
    windows
        .into_iter()
        .map(|(_, window)| (100.0 - window.used_percent).clamp(0.0, 100.0))
        .fold(None::<f32>, |acc, pct| {
            Some(acc.map_or(pct, |prev| prev.min(pct)))
        })
}

/// Detect whether `provider`/`account_id` has exhausted an active plan window
/// according to fresh structured telemetry.
///
/// Returns `None` when:
/// - Claude extra usage billing (`extra_usage == Some(true)`) is enabled,
/// - Codex reports `CodexCredits::Unlimited`,
/// - the latest reading is older than `USAGE_LIMIT_STALE_SECONDS`, or
/// - every exhausted window's `resets_at` has already passed.
pub(crate) fn detect_plan_usage_limit(
    account_limits: &HashMap<UsageOwner, (RateLimits, u64)>,
    plan_facts: &HashMap<UsageOwner, PlanFacts>,
    provider: CliProvider,
    account_id: Option<Uuid>,
    now: u64,
) -> Option<UsageLimitSignal> {
    let owner = UsageOwner {
        agent: provider_agent_id(provider).to_owned(),
        account: account_id,
    };
    let facts = plan_facts.get(&owner);
    if account_bypasses_hard_limit(facts) {
        return None;
    }

    if let Some((limits, recorded_at)) = freshest_limits(account_limits, plan_facts, &owner) {
        if now.saturating_sub(recorded_at) <= USAGE_LIMIT_STALE_SECONDS {
            let mut exhausted: Option<(UsageLimitWindow, Option<u64>)> = None;
            for (kind, window) in active_windows(limits, now) {
                if window.used_percent >= 100.0 {
                    let replace = match &exhausted {
                        None => true,
                        Some((_, prev_reset)) => match (prev_reset, window.resets_at) {
                            (Some(prev), Some(next)) => next > *prev,
                            (None, Some(_)) => true,
                            _ => false,
                        },
                    };
                    if replace {
                        exhausted = Some((kind, window.resets_at.filter(|at| *at > now)));
                    }
                }
            }
            if let Some((window, resets_at)) = exhausted {
                return Some(UsageLimitSignal {
                    provider,
                    window,
                    resets_at,
                    extra_usage_enabled: false,
                });
            }
        }
    }

    if let Some(facts) = facts {
        if facts.limit_reached
            && facts
                .read_at
                .is_some_and(|read_at| now.saturating_sub(read_at) <= USAGE_LIMIT_STALE_SECONDS)
        {
            let resets_at = facts.limits.as_ref().and_then(|limits| {
                active_windows(limits, now)
                    .into_iter()
                    .filter_map(|(_, w)| w.resets_at.filter(|at| *at > now))
                    .max()
            });
            return Some(UsageLimitSignal {
                provider,
                window: UsageLimitWindow::ReportedByProvider,
                resets_at,
                extra_usage_enabled: false,
            });
        }
    }

    None
}

/// Recommend installed target CLIs/accounts that can receive a handoff from
/// `(source_provider, source_account)`.
///
/// Locked project/group account bindings are strictly honored: if a target
/// agent is locked to one account (or the machine login), only that binding is
/// offered. Exhausted candidates (without extra usage or unlimited credits)
/// are omitted.
#[allow(clippy::too_many_arguments)]
pub(crate) fn recommend_switch_targets(
    tools: &ToolStatus,
    account_limits: &HashMap<UsageOwner, (RateLimits, u64)>,
    plan_facts: &HashMap<UsageOwner, PlanFacts>,
    accounts: &AgentAccounts,
    project_id: Uuid,
    group_id: Option<Uuid>,
    source_provider: CliProvider,
    source_account: Option<Uuid>,
    now: u64,
) -> Vec<SwitchTargetRecommendation> {
    let candidates = [
        CliProvider::Claude,
        CliProvider::Codex,
        CliProvider::Gemini,
        CliProvider::OpenCode,
        CliProvider::Grok,
    ];
    let mut results = Vec::new();
    for provider in candidates {
        if !tools.missing_session_tools(provider).is_empty() {
            continue;
        }
        let agent_id = provider_agent_id(provider);
        let binding = accounts.resolve_binding(project_id, group_id, agent_id);
        let account_choices: Vec<Option<Uuid>> = if let Some(binding) = binding.filter(|b| b.locked)
        {
            vec![binding.account]
        } else {
            let mut list = vec![None];
            for account in &accounts.accounts {
                if account.agent == agent_id {
                    list.push(Some(account.id));
                }
            }
            list
        };
        for account_id in account_choices {
            if provider == source_provider && account_id == source_account {
                continue;
            }
            if account_ready_to_launch(accounts, account_id).is_err() {
                continue;
            }
            if detect_plan_usage_limit(account_limits, plan_facts, provider, account_id, now)
                .is_some()
            {
                continue;
            }
            let owner = UsageOwner {
                agent: agent_id.to_owned(),
                account: account_id,
            };
            let remaining_percent =
                remaining_percent_for_owner(account_limits, plan_facts, &owner, now);
            let account_name = account_id
                .and_then(|id| accounts.get(id))
                .map(|acc| acc.name.clone());
            let label = match account_name {
                Some(name) => format!("{} ({name})", provider.label()),
                None => provider.label().to_owned(),
            };
            results.push(SwitchTargetRecommendation {
                agent_id: agent_id.to_owned(),
                provider,
                account_id,
                label,
                remaining_percent,
            });
        }
    }

    results.sort_by(|a, b| {
        let score = |r: &SwitchTargetRecommendation| -> (u8, i32) {
            match r.remaining_percent {
                Some(pct) => (0, -((pct * 100.0).round() as i32)),
                None => (1, 0),
            }
        };
        score(a).cmp(&score(b)).then_with(|| a.label.cmp(&b.label))
    });
    results
}
