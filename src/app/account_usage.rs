//! Per-account plan usage in the toolbar: one small chip per login, showing
//! the CLI, the account badge, how much of its tightest window is left, and
//! when that window resets. Every CLI a live session runs on has a chip, even
//! before it has reported anything.
//! The tooltip carries what is worth knowing about the plan: its name, every
//! window with its reset, extra usage or credits, and for API keys that the
//! bill has no plan ceiling.
//!
//! File reads run on the background worker (`collect_plan_facts`); drawing
//! only reads what is already in memory.

use crate::*;

/// How often to re-read plan files while the window is focused / not.
const PLAN_POLL_INTERVAL: Duration = Duration::from_secs(60);
const PLAN_POLL_INTERVAL_UNFOCUSED: Duration = Duration::from_secs(300);
/// Chips beyond this, or beyond the room the toolbar has left, collapse into a
/// `+N`.
const MAX_USAGE_CHIPS: usize = 6;
/// Remaining share at or under which a chip turns red.
const USAGE_DANGER_REMAINING: f32 = 10.0;

/// One account's line in the usage strip, assembled from what is in memory.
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
    pub(crate) facts: Option<PlanFacts>,
    /// Estimated cost of this account's open sessions, API accounts only.
    pub(crate) api_cost: Option<f64>,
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

    fn is_stale(&self) -> bool {
        self.limits
            .as_ref()
            .is_some_and(|(_, age)| *age >= STATUSLINE_STALE_AFTER_SECONDS)
    }
}

impl OperonApp {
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
        let limits_for = |owner: &UsageOwner| -> Option<(RateLimits, u64)> {
            let posted = self
                .account_limits
                .get(owner)
                .map(|(limits, at)| (*limits, at.elapsed().as_secs()));
            let filed = self
                .plan_facts
                .get(owner)
                .and_then(|facts| Some((facts.limits?, current.saturating_sub(facts.read_at?))));
            match (posted, filed) {
                (Some(a), Some(b)) => Some(if a.1 <= b.1 { a } else { b }),
                (a, b) => a.or(b),
            }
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
            entries.push(UsageEntry {
                limits: limits_for(&owner),
                facts: self.plan_facts.get(&owner).cloned(),
                has_alternative: logins_of(&account.agent) > 1,
                owner,
                name: account.name.clone(),
                badge_icon: account.badge_icon(),
                accent,
                is_api: account.is_api(),
                api_env: account
                    .is_api()
                    .then(|| account.effective_api_key_env().map(str::to_owned))
                    .flatten(),
                api_cost: api_cost.filter(|cost| *cost > 0.0),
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
            entries.push(UsageEntry {
                limits: limits_for(&owner),
                facts: self.plan_facts.get(&owner).cloned(),
                has_alternative: logins_of(&owner.agent) > 1,
                name: tr("この Mac のログイン").to_owned(),
                badge_icon: icons::DESKTOP,
                accent: palette.text_muted,
                is_api: false,
                api_env: None,
                api_cost: None,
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
            chips.pop()?;
        }
        let hidden = &entries[chips.len()..];
        let more = more(hidden.len());
        let inner = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_XS;
            // The row lays out right to left; reversing keeps the reading
            // order the same as the account list.
            if let Some(more) = more {
                let names: Vec<String> = hidden.iter().map(usage_entry_title).collect();
                ui.label(more).on_hover_text(names.join("\n"));
            }
            for (entry, chip) in chips.into_iter().rev() {
                chip.show(ui, palette, entry)
                    .on_hover_ui(|ui| usage_tooltip(ui, palette, entry, current));
            }
        });
        Some(inner.response.rect)
    }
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

/// `[CLI icon][badge] ▰▱ 38% ↻2時間` — one hover target, painted in one rect so the
/// right-to-left toolbar cannot reorder its parts. Laid out apart from being
/// drawn, so the strip knows how many fit before it places one.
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
    const BAR: egui::Vec2 = egui::vec2(16.0, 4.0);
    const PAD: f32 = 5.0;
    const GAP: f32 = 3.0;

    fn new(ui: &egui::Ui, palette: &Palette, entry: &UsageEntry, current: u64) -> Self {
        let remaining = entry.remaining_percent(current);
        let stale = entry.is_stale();
        let font = FontId::proportional(11.5);
        let (text, ink) = match remaining {
            Some(remaining) => (
                format!("{}%", remaining.round()),
                remaining_ink(palette, remaining, stale),
            ),
            None if entry.is_api => ("API".to_owned(), palette.text_muted),
            None => (
                entry
                    .facts
                    .as_ref()
                    .and_then(|facts| facts.plan.clone())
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

    fn show(self, ui: &mut egui::Ui, palette: &Palette, entry: &UsageEntry) -> egui::Response {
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
            ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter();
        let fill = if response.hovered() {
            palette.control_hovered
        } else {
            entry.accent.gamma_multiply(0.08)
        };
        painter.rect(
            rect,
            egui::CornerRadius::same(5),
            fill,
            egui::Stroke::new(1.0, entry.accent.gamma_multiply(0.3)),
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
    ui.set_max_width(320.0);
    let mode = if entry.is_api { "API" } else { "Plan" };
    ui.label(
        RichText::new(format!("{} ({mode})", usage_entry_title(entry)))
            .strong()
            .color(palette.text_strong),
    );
    let facts = entry.facts.as_ref();
    if let Some(plan) = facts.and_then(|facts| facts.plan.as_deref()) {
        ui.label(tf!("プラン: {p0}", p0 = plan));
    }
    if let Some((limits, age)) = &entry.limits {
        let windows = [
            (tr("5 時間枠"), limits.five_hour),
            (tr("7 日枠"), limits.seven_day),
        ];
        for (name, window) in windows {
            let Some(window) = window else {
                continue;
            };
            let used = effective_used(window, current);
            let remaining = 100.0 - used;
            let line = match window.resets_at {
                Some(resets_at) if resets_at > current => tf!(
                    "{p0}: 残り {p1}%（使用 {p2}%）· {p3}でリセット",
                    p0 = name,
                    p1 = remaining.round(),
                    p2 = used.round(),
                    p3 = time_until(resets_at)
                ),
                Some(_) => tf!("{p0}: リセット済み", p0 = name),
                None => tf!(
                    "{p0}: 残り {p1}%（使用 {p2}%）",
                    p0 = name,
                    p1 = remaining.round(),
                    p2 = used.round()
                ),
            };
            ui.label(RichText::new(line).color(remaining_ink(
                palette,
                remaining,
                entry.is_stale(),
            )));
        }
        let read = tf!(
            "{p0}に取得",
            p0 = relative_time(current.saturating_sub(*age))
        );
        if entry.is_stale() {
            ui.label(
                RichText::new(tf!("{p0}（古い値の可能性があります）", p0 = read))
                    .color(palette.text_faint),
            );
        } else {
            ui.label(RichText::new(read).color(palette.text_faint));
        }
        let exhausted = entry
            .remaining_percent(current)
            .is_some_and(|remaining| remaining <= USAGE_DANGER_REMAINING);
        if exhausted && entry.has_alternative {
            ui.label(
                RichText::new(tr(
                    "上限が近いです。リセットを待つか、別のアカウントでセッションを起動できます。",
                ))
                .color(palette.warning),
            );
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
    if facts.is_some_and(|facts| facts.limit_reached) {
        ui.label(RichText::new(tr("利用上限に達しています。")).color(palette.danger));
    }
    match facts.and_then(|facts| facts.extra_usage) {
        Some(true) => {
            ui.label(tr("追加使用: オン（上限後は従量課金で継続）"));
        }
        Some(false) => {
            ui.label(tr("追加使用: オフ（上限に達すると次のリセットまで停止）"));
        }
        None => {}
    }
    match facts.and_then(|facts| facts.credits) {
        Some(CodexCredits::Unlimited) => {
            ui.label(tr("クレジット: 無制限"));
        }
        Some(CodexCredits::Balance(balance)) => {
            ui.label(tf!("クレジット残高: {p0}", p0 = format_usd(balance)));
        }
        Some(CodexCredits::Available) => {
            ui.label(tr("クレジット: あり（上限後も利用可）"));
        }
        None => {}
    }
    if entry.is_api {
        ui.label(tr(
            "API キー課金: プランの上限はなく、使った分だけ請求されます。",
        ));
        if let Some(cost) = entry.api_cost {
            ui.label(tf!(
                "開いているセッションの推定コスト: {p0}",
                p0 = format_usd(cost)
            ));
        }
        if let Some(env) = &entry.api_env {
            ui.label(RichText::new(tf!("キー: {p0}", p0 = env)).color(palette.text_faint));
        }
        ui.label(
            RichText::new(tr("残高と請求上限は各社のコンソールで確認してください。"))
                .color(palette.text_faint),
        );
    }
}
