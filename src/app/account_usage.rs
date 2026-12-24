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
    pub(crate) accent: Color32,
    pub(crate) is_api: bool,
    pub(crate) api_env: Option<String>,
    /// The freshest windows and how many seconds old they are.
    pub(crate) limits: Option<(RateLimits, u64)>,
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
    pub(crate) fn resets_at(&self, now: u64) -> Option<u64> {
        let (limits, _) = self.limits.as_ref()?;
        let (_, window) = tightest_window(limits, now)?;
        window.resets_at.filter(|at| *at > now)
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
        self.account_limits.insert(owner, (limits, now()));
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
        let limits_for = |owner: &UsageOwner| -> (Option<(RateLimits, u64)>, Option<UsageSource>) {
            let posted = self.account_limits.get(owner).map(|(limits, at)| {
                (
                    (limits.clone(), current.saturating_sub(*at)),
                    UsageSource::StatusLine,
                )
            });
            let filed = self.plan_facts.get(owner).and_then(|facts| {
                Some((
                    (
                        facts.limits.clone()?,
                        current.saturating_sub(facts.read_at?),
                    ),
                    UsageSource::CodexLog,
                ))
            });
            match (posted, filed) {
                (Some(a), Some(b)) => {
                    let chosen = if a.0 .1 <= b.0 .1 { a } else { b };
                    (Some(chosen.0), Some(chosen.1))
                }
                (Some(a), None) => (Some(a.0), Some(a.1)),
                (None, Some(b)) => (Some(b.0), Some(b.1)),
                (None, None) => (None, None),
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
            let (limits, source) = limits_for(&owner);
            let (active_sessions, active_tokens, active_cost) = active_stats(&owner);
            entries.push(UsageEntry {
                limits,
                source,
                facts: self.plan_facts.get(&owner).cloned(),
                has_alternative: logins_of(&account.agent) > 1,
                name: account.name.clone(),
                badge_icon: account.badge_icon(),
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
            let (limits, source) = limits_for(&owner);
            let (active_sessions, active_tokens, active_cost) = active_stats(&owner);
            entries.push(UsageEntry {
                limits,
                source,
                facts: self.plan_facts.get(&owner).cloned(),
                has_alternative: logins_of(&owner.agent) > 1,
                name: tr("この Mac のログイン").to_owned(),
                badge_icon: icons::DESKTOP,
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
        let mut chips: Vec<(&UsageEntry, UsageChip)> = entries
            .iter()
            .take(MAX_USAGE_CHIPS)
            .map(|entry| (entry, UsageChip::new(ui, palette, entry, current)))
            .collect();
        let more = |hidden: usize| {
            (hidden > 0).then(|| {
                ui.painter().layout_no_wrap(
                    format!("+{hidden}"),
                    FontId::proportional(11.5),
                    palette.text_muted,
                )
            })
        };
        let room = ui.available_width() - SPACE_SM;
        while more(entries.len() - chips.len())
            .map(|galley| galley.size().x)
            .into_iter()
            .chain(chips.iter().map(|(_, chip)| chip.width))
            .map(|width| width + SPACE_XS)
            .sum::<f32>()
            > room
        {
            // Not even the count fits: the strip gives way to the navigation.
            if chips.pop().is_none() {
                self.usage_strip_rect = None;
                return None;
            }
        }
        let hidden = &entries[chips.len()..];
        let more = more(hidden.len());
        let mut clicked_owner: Option<Option<UsageOwner>> = None;
        let show_hover = !self.usage_popover_open;
        let popover_open = self.usage_popover_open;
        let popover_focus = self.usage_popover_focus.as_ref();
        let inner = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_XS;
            // The row lays out right to left; reversing keeps the reading
            // order the same as the account list.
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
        let mut entries = self.usage_entries(palette);
        if entries.is_empty() {
            self.usage_popover_open = false;
            return;
        }
        if let Some(focus) = &self.usage_popover_focus {
            if let Some(pos) = entries.iter().position(|e| &e.owner == focus) {
                let focused = entries.remove(pos);
                entries.insert(0, focused);
            }
        }
        let current = now();
        let screen = ctx.content_rect();
        let width = 440.0_f32.min((screen.width() - SPACE_LG * 2.0).max(240.0));
        let max_height = (screen.height() - TOOLBAR_HEIGHT - SPACE_XL).clamp(240.0, 560.0);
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
        let refreshing = self
            .background_tasks
            .contains(&BackgroundKey::PlanUsageRefresh)
            || self.background_tasks.contains(&BackgroundKey::MeterRefresh);
        let hooks_enabled = self.hooks_enabled;
        let last_refreshed = self.last_plan_refreshed_at;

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
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(
                                    RichText::new(tr("AI プラン・使用量"))
                                        .size(14.0)
                                        .strong()
                                        .color(palette.text_strong),
                                );
                                let subtitle = if refreshing {
                                    tr("更新中…").to_owned()
                                } else if let Some(at) = last_refreshed {
                                    tf!(
                                        "15 秒ごとに自動更新 · 最終確認 {p0}",
                                        p0 = relative_time(at)
                                    )
                                } else {
                                    tr("15 秒ごとに自動更新").to_owned()
                                };
                                ui.label(
                                    RichText::new(subtitle).size(11.5).color(palette.text_faint),
                                );
                            });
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
                        ui.add_space(SPACE_SM);
                        egui::ScrollArea::vertical()
                            .id_salt("account-usage-popover-scroll")
                            .max_height((max_height - 56.0).max(160.0))
                            .show(ui, |ui| {
                                for (idx, entry) in entries.iter().enumerate() {
                                    if idx > 0 {
                                        ui.add_space(SPACE_SM);
                                    }
                                    usage_popover_card(
                                        ui,
                                        palette,
                                        entry,
                                        current,
                                        hooks_enabled,
                                        &mut enable_wrap,
                                        &mut open_agent_settings,
                                    );
                                }
                            });
                    });
            });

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

fn usage_popover_card(
    ui: &mut egui::Ui,
    palette: &Palette,
    entry: &UsageEntry,
    current: u64,
    hooks_enabled: bool,
    enable_wrap: &mut bool,
    open_agent_settings: &mut bool,
) {
    card_frame(palette).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        // Card header: CLI icon, account title, plan badge, source & age.
        ui.horizontal(|ui| {
            agent_icon(ui, &entry.owner.agent, 16.0);
            ui.label(
                RichText::new(usage_entry_title(entry))
                    .size(13.5)
                    .strong()
                    .color(palette.text_strong),
            );
            let badge_text = if entry.is_api {
                Some("API")
            } else {
                entry.plan_name()
            };
            if let Some(plan) = badge_text {
                ui.label(
                    RichText::new(plan)
                        .size(11.5)
                        .color(palette.text_muted),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some((_, age)) = &entry.limits {
                    let source_label = match entry.source {
                        Some(UsageSource::StatusLine) => "StatusLine",
                        Some(UsageSource::CodexLog) => tr("Codex ログ"),
                        None => "",
                    };
                    let age_text = relative_time(current.saturating_sub(*age));
                    let text = if source_label.is_empty() {
                        age_text
                    } else {
                        format!("{source_label} · {age_text}")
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
                    let label = match bucket.pool.as_deref() {
                        Some(pool) => format!("{pool} · {}", bucket_label(&bucket.label)),
                        None => bucket_label(&bucket.label).to_owned(),
                    };
                    popover_window_row(ui, palette, &label, bucket.window, current, stale);
                }
            } else {
                for (name, window) in [
                    (tr("5 時間枠"), limits.five_hour),
                    (tr("7 日枠"), limits.seven_day),
                ] {
                    if let Some(window) = window {
                        popover_window_row(ui, palette, name, window, current, stale);
                    }
                }
            }
            if stale {
                ui.label(
                    RichText::new(tr("古い値の可能性があります"))
                        .size(11.5)
                        .color(palette.warning),
                );
            }
            let exhausted = entry
                .remaining_percent(current)
                .is_some_and(|remaining| remaining <= USAGE_DANGER_REMAINING);
            if exhausted && entry.has_alternative {
                ui.label(
                    RichText::new(tr(
                        "上限が近いです。リセットを待つか、別のアカウントでセッションを起動できます。",
                    ))
                    .size(11.5)
                    .color(palette.warning),
                );
            }
        } else if !entry.is_api {
            ui.add_space(SPACE_XS);
            if matches!(entry.statusline_state, Some(StatusLineInstallState::UserOwned(_)))
                && reports_usage(&entry.owner.agent)
            {
                ui.label(
                    RichText::new(tr(
                        "既存の StatusLine を保持しているため、リアルタイム残量とリセット時刻を取得できていません。",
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
                RichText::new(tr("利用上限に達しています。"))
                    .size(12.0)
                    .color(palette.danger),
            );
        }
        match facts.and_then(|facts| facts.extra_usage) {
            Some(true) => {
                ui.label(
                    RichText::new(tr("追加使用: オン（上限後は従量課金で継続）"))
                        .size(12.0)
                        .color(palette.text_muted),
                );
            }
            Some(false) => {
                ui.label(
                    RichText::new(tr("追加使用: オフ（上限に達すると次のリセットまで停止）"))
                        .size(12.0)
                        .color(palette.text_muted),
                );
            }
            None => {}
        }
        match facts.and_then(|facts| facts.credits) {
            Some(CodexCredits::Unlimited) => {
                ui.label(
                    RichText::new(tr("クレジット: 無制限"))
                        .size(12.0)
                        .color(palette.text_muted),
                );
            }
            Some(CodexCredits::Balance(balance)) => {
                ui.label(
                    RichText::new(tf!("クレジット残高: {p0}", p0 = format_usd(balance)))
                        .size(12.0)
                        .color(palette.text_muted),
                );
            }
            Some(CodexCredits::Available) => {
                ui.label(
                    RichText::new(tr("クレジット: あり（上限後も利用可）"))
                        .size(12.0)
                        .color(palette.text_muted),
                );
            }
            None => {}
        }
        if entry.is_api {
            ui.add_space(SPACE_XS);
            ui.label(
                RichText::new(tr(
                    "API キー課金: プランの上限はなく、使った分だけ請求されます。",
                ))
                .size(12.0)
                .color(palette.text_muted),
            );
            if let Some(cost) = entry.api_cost {
                ui.label(
                    RichText::new(tf!(
                        "開いているセッションの推定コスト: {p0}",
                        p0 = format_usd(cost)
                    ))
                    .size(12.0)
                    .color(palette.text),
                );
            }
            if let Some(env) = &entry.api_env {
                ui.label(
                    RichText::new(tf!("キー: {p0}", p0 = env))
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
                RichText::new(tr("ローカルログ集計トークン"))
                    .size(11.5)
                    .color(palette.text_faint),
            );
            if let Some(breakdown) = &entry.provider_tokens {
                for (label, totals) in [
                    (tr("直近 5 時間"), &breakdown.last_5h),
                    (tr("直近 24 時間"), &breakdown.last_24h),
                    (tr("直近 7 日間"), &breakdown.last_7d),
                ] {
                    if totals.is_empty() {
                        continue;
                    }
                    popover_token_row(ui, palette, label, totals);
                }
            }
            if entry.active_sessions > 0 && entry.active_tokens > 0 {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tf!("実行中 ({p0})", p0 = entry.active_sessions))
                            .size(12.0)
                            .color(palette.text_muted),
                    );
                    ui.label(
                        RichText::new(format_compact_tokens(entry.active_tokens))
                            .size(12.0)
                            .color(palette.text),
                    );
                    if entry.active_cost > 0.0 {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format_usd(entry.active_cost))
                                    .size(12.0)
                                    .color(palette.text_strong),
                            );
                        });
                    }
                });
            }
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

fn popover_window_row(
    ui: &mut egui::Ui,
    palette: &Palette,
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
            tf!(
                "{p0}でリセット",
                p0 = time_until_detailed_from(resets_at, current)
            )
        }
        Some(_) => tr("リセット済み（次回応答で更新）").to_owned(),
        None => tr("リセット時刻なし").to_owned(),
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).size(12.0).color(palette.text));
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
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(reset_text)
                    .size(11.5)
                    .color(palette.text_faint),
            );
        });
    });
    let bar_width = ui.available_width().max(60.0);
    let (track, _) = ui.allocate_exact_size(egui::vec2(bar_width, 6.0), egui::Sense::hover());
    if ui.is_rect_visible(track) {
        let painter = ui.painter();
        painter.rect_filled(track, egui::CornerRadius::same(3), palette.border);
        let filled = egui::Rect::from_min_size(
            track.min,
            egui::vec2(track.width() * remaining / 100.0, track.height()),
        );
        painter.rect_filled(filled, egui::CornerRadius::same(3), ink);
    }
    ui.add_space(2.0);
}

fn popover_token_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    label: &str,
    totals: &TokenWindowTotals,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(palette.text_muted));
        ui.label(
            RichText::new(tf!(
                "入力 {p0} · 出力 {p1}",
                p0 = format_compact_tokens(totals.input_tokens),
                p1 = format_compact_tokens(totals.output_tokens)
            ))
            .size(12.0)
            .color(palette.text),
        );
        if let Some(cache) = totals.cache_hit_percent() {
            ui.label(
                RichText::new(tf!("キャッシュ {pct}%", pct = cache))
                    .size(11.5)
                    .color(if cache >= 75 {
                        palette.success
                    } else {
                        palette.text_faint
                    }),
            );
        }
        if totals.cost_usd > 0.0 {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format_usd(totals.cost_usd))
                        .size(12.0)
                        .color(palette.text_strong),
                );
            });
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

/// `[CLI icon][badge] ▰▱ 残38% ↻2時間` — one click/hover target, painted in one
/// rect so the right-to-left toolbar cannot reorder its parts. Laid out apart
/// from being drawn, so the strip knows how many fit before it places one.
struct UsageChip {
    remaining: Option<f32>,
    ink: Color32,
    texture: Option<egui::TextureHandle>,
    badge: std::sync::Arc<egui::Galley>,
    label: std::sync::Arc<egui::Galley>,
    reset: Option<std::sync::Arc<egui::Galley>>,
    width: f32,
}

impl UsageChip {
    const ICON: f32 = 13.0;
    const BAR: egui::Vec2 = egui::vec2(14.0, 4.0);
    const PAD: f32 = 4.0;
    const GAP: f32 = 2.5;

    fn new(ui: &egui::Ui, palette: &Palette, entry: &UsageEntry, current: u64) -> Self {
        let remaining = entry.remaining_percent(current);
        let stale = entry.is_stale();
        let font = FontId::proportional(11.5);
        let (text, ink) = match remaining {
            Some(remaining) => (
                tf!("残{p0}%", p0 = remaining.round()),
                remaining_ink(palette, remaining, stale),
            ),
            None if entry.is_api => ("API".to_owned(), palette.text_muted),
            None => (
                entry
                    .plan_name()
                    .map(str::to_owned)
                    .unwrap_or_else(|| "—".to_owned()),
                palette.text_faint,
            ),
        };
        let badge =
            ui.painter()
                .layout_no_wrap(entry.badge_icon.to_owned(), font.clone(), entry.accent);
        let label = ui.painter().layout_no_wrap(text, font.clone(), ink);
        let reset = entry.resets_at(current).map(|resets_at| {
            ui.painter().layout_no_wrap(
                format!("{ICON_REFRESH}{}", time_until_compact(resets_at)),
                font,
                palette.text_faint,
            )
        });
        let texture = agent_icon_texture(ui.ctx(), &entry.owner.agent);
        let mut width = Self::PAD + badge.size().x + Self::GAP + label.size().x + Self::PAD;
        if let Some(reset) = &reset {
            width += Self::GAP + reset.size().x;
        }
        if texture.is_some() {
            width += Self::ICON + Self::GAP;
        }
        if remaining.is_some() {
            width += Self::BAR.x + Self::GAP;
        }
        Self {
            remaining,
            ink,
            texture,
            badge,
            label,
            reset,
            width,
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
            remaining,
            ink,
            texture,
            badge,
            label,
            reset,
            width,
        } = self;
        let height = 20.0;
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter();
        let fill = if active {
            palette.control_active
        } else if response.hovered() {
            palette.control_hovered
        } else {
            entry.accent.gamma_multiply(0.08)
        };
        let stroke = if active {
            egui::Stroke::new(1.0, palette.accent)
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
        let mut x = rect.left() + Self::PAD;
        let cy = rect.center().y;
        if let Some(texture) = texture {
            let icon = egui::Rect::from_center_size(
                egui::pos2(x + Self::ICON / 2.0, cy),
                egui::vec2(Self::ICON, Self::ICON),
            );
            egui::Image::new((texture.id(), icon.size())).paint_at(ui, icon);
            x += Self::ICON + Self::GAP;
        }
        let badge_width = badge.size().x;
        painter.galley(
            egui::pos2(x, cy - badge.size().y / 2.0),
            badge,
            entry.accent,
        );
        x += badge_width + Self::GAP;
        if let Some(remaining) = remaining {
            let track = egui::Rect::from_min_size(egui::pos2(x, cy - Self::BAR.y / 2.0), Self::BAR);
            painter.rect_filled(track, egui::CornerRadius::same(2), palette.border);
            let filled = egui::Rect::from_min_size(
                track.min,
                egui::vec2(Self::BAR.x * remaining / 100.0, Self::BAR.y),
            );
            painter.rect_filled(filled, egui::CornerRadius::same(2), ink);
            x += Self::BAR.x + Self::GAP;
        }
        let label_width = label.size().x;
        painter.galley(egui::pos2(x, cy - label.size().y / 2.0), label, ink);
        if let Some(reset) = reset {
            x += label_width + Self::GAP;
            painter.galley(
                egui::pos2(x, cy - reset.size().y / 2.0),
                reset,
                palette.text_faint,
            );
        }
        response
    }
}

/// Everything worth knowing about one login's plan, one fact a line.
fn usage_tooltip(ui: &mut egui::Ui, palette: &Palette, entry: &UsageEntry, current: u64) {
    ui.set_max_width(340.0);
    let mode = if entry.is_api { "API" } else { "Plan" };
    ui.label(
        RichText::new(format!("{} ({mode})", usage_entry_title(entry)))
            .strong()
            .color(palette.text_strong),
    );
    let facts = entry.facts.as_ref();
    if let Some(plan) = entry.plan_name() {
        ui.label(tf!("プラン: {p0}", p0 = plan));
    }
    if let Some((limits, age)) = &entry.limits {
        let stale = entry.is_stale();
        if !limits.buckets.is_empty() {
            for bucket in &limits.buckets {
                let label = match bucket.pool.as_deref() {
                    Some(pool) => format!("{pool} · {}", bucket_label(&bucket.label)),
                    None => bucket_label(&bucket.label).to_owned(),
                };
                tooltip_window_line(ui, palette, &label, bucket.window, current, stale);
            }
        } else {
            for (name, window) in [
                (tr("5 時間枠"), limits.five_hour),
                (tr("7 日枠"), limits.seven_day),
            ] {
                if let Some(window) = window {
                    tooltip_window_line(ui, palette, name, window, current, stale);
                }
            }
        }
        let read = tf!(
            "{p0}に取得",
            p0 = relative_time(current.saturating_sub(*age))
        );
        if stale {
            ui.label(
                RichText::new(tf!("{p0}（古い値の可能性があります）", p0 = read))
                    .color(palette.text_faint),
            );
        } else {
            ui.label(RichText::new(read).color(palette.text_faint));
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
            ui.label(
                RichText::new(tf!(
                    "直近 5 時間: 入力 {p0} · 出力 {p1}",
                    p0 = format_compact_tokens(breakdown.last_5h.input_tokens),
                    p1 = format_compact_tokens(breakdown.last_5h.output_tokens)
                ))
                .color(palette.text_muted),
            );
        }
    }
    if facts.is_some_and(|facts| facts.limit_reached) {
        ui.label(RichText::new(tr("利用上限に達しています。")).color(palette.danger));
    }
    ui.label(
        RichText::new(tr("クリックで詳細と手動更新を開く"))
            .size(11.5)
            .color(palette.text_faint),
    );
}

fn tooltip_window_line(
    ui: &mut egui::Ui,
    palette: &Palette,
    name: &str,
    window: UsageWindow,
    current: u64,
    stale: bool,
) {
    let used = effective_used(window, current);
    let remaining = (100.0 - used).clamp(0.0, 100.0);
    let line = match window.resets_at {
        Some(resets_at) if resets_at > current => tf!(
            "{p0}: 残り {p1}%（使用 {p2}%）· {p3}でリセット",
            p0 = name,
            p1 = remaining.round(),
            p2 = used.round(),
            p3 = time_until_detailed_from(resets_at, current)
        ),
        Some(_) => tf!("{p0}: リセット済み", p0 = name),
        None => tf!(
            "{p0}: 残り {p1}%（使用 {p2}%）",
            p0 = name,
            p1 = remaining.round(),
            p2 = used.round()
        ),
    };
    ui.label(RichText::new(line).color(remaining_ink(palette, remaining, stale)));
}
