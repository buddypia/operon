//! Non-intrusive inline session-header banner for plan usage limits (change 446).
//!
//! When structured `PlanFacts`/`RateLimits` telemetry reports that a session's
//! active CLI login has exhausted a quota window, this banner offers a compact
//! target picker and one-click zero-cost handoff respecting locked bindings.

use crate::*;

/// Extra options passed when executing a handoff from the usage-limit banner
/// (or other callers that specify a target account).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HandoffExecutionOptions {
    pub(crate) target_account: Option<Option<Uuid>>,
}

fn format_reset_countdown(resets_at: u64, now: u64) -> String {
    let remaining = resets_at.saturating_sub(now);
    let hours = remaining / 3600;
    let minutes = (remaining % 3600) / 60;
    if hours > 0 {
        tf!("{hours}時間{minutes}分", hours = hours, minutes = minutes)
    } else {
        tf!("{minutes}分", minutes = minutes.max(1))
    }
}

fn dismissal_key(signal: &UsageLimitSignal) -> u64 {
    signal.resets_at.unwrap_or(1)
}

impl OperonApp {
    /// Draw a compact inline banner when the session's active CLI login has
    /// hit a fresh plan usage limit and can be handed off to another CLI.
    pub(crate) fn ui_usage_limit_banner(&mut self, ui: &mut egui::Ui, session_id: Uuid) {
        let Some(session) = self
            .store
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .cloned()
        else {
            return;
        };
        let Some(source_provider) = cli_provider_for_agent(&session.agent) else {
            return;
        };
        if !can_handoff_from_provider(source_provider) {
            return;
        }
        let Some(project) = self
            .store
            .projects
            .iter()
            .find(|p| p.id == session.project_id)
            .cloned()
        else {
            return;
        };
        let current_epoch = now();
        let source_account = self.accounts.account_of_session(session_id);
        let Some(signal) = detect_plan_usage_limit(
            &self.account_limits,
            &self.plan_facts,
            source_provider,
            source_account,
            current_epoch,
        ) else {
            return;
        };
        let key = dismissal_key(&signal);
        if self.dismissed_usage_limits.get(&session_id) == Some(&key) {
            return;
        }
        let group_id = self.project_group(project.id).map(|g| g.id);
        let targets = recommend_switch_targets(
            &self.tools,
            &self.account_limits,
            &self.plan_facts,
            &self.accounts,
            project.id,
            group_id,
            source_provider,
            source_account,
            current_epoch,
        );
        if targets.is_empty() {
            return;
        }

        let palette = self.store.theme.palette();
        let choice_id = |target: &SwitchTargetRecommendation| match target.account_id {
            Some(id) => format!("{}:{id}", target.agent_id),
            None => target.agent_id.clone(),
        };
        let selected_choice = self
            .usage_limit_target_choices
            .get(&session_id)
            .filter(|saved| targets.iter().any(|t| choice_id(t) == **saved))
            .cloned()
            .unwrap_or_else(|| choice_id(&targets[0]));
        let selected_target = targets
            .iter()
            .find(|t| choice_id(t) == selected_choice)
            .cloned()
            .unwrap_or_else(|| targets[0].clone());

        let mut next_choice = selected_choice.clone();
        let mut do_handoff = false;
        let mut dismiss = false;

        let message = match signal.resets_at {
            Some(resets_at) if resets_at > current_epoch => tf!(
                "{provider} の使用上限に達しました（{window}・あと {remaining} でリセット）",
                provider = source_provider.label(),
                window = signal.window.label(),
                remaining = format_reset_countdown(resets_at, current_epoch),
            ),
            _ => tf!(
                "{provider} の使用上限に達しました（{window}）",
                provider = source_provider.label(),
                window = signal.window.label(),
            ),
        };

        egui::Frame::new()
            .fill(palette.warning.gamma_multiply(0.12))
            .inner_margin(egui::Margin::symmetric(SPACE_SM as i8, SPACE_XS as i8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("{ICON_ATTENTION} {message}"))
                            .size(12.0)
                            .color(palette.warning),
                    );
                    choice_box(("usage-limit-target", session_id))
                        .selected_text(&selected_target.label)
                        .width(160.0)
                        .show_ui(ui, |ui| {
                            for target in &targets {
                                let id = choice_id(target);
                                let text = match target.remaining_percent {
                                    Some(pct) => {
                                        format!("{} ({}%)", target.label, pct.round() as i32)
                                    }
                                    None => target.label.clone(),
                                };
                                ui.selectable_value(&mut next_choice, id, text);
                            }
                        });
                    let handoff_busy = self.restore_progress.is_some();
                    if ui
                        .add_enabled_ui(!handoff_busy, |ui| {
                            primary_button(ui, palette, ICON_RESTORE, tr("引き継ぐ"))
                        })
                        .inner
                        .clicked()
                    {
                        do_handoff = true;
                    }
                    if quiet_button(ui, palette, "×").clicked() {
                        dismiss = true;
                    }
                });
            });

        self.usage_limit_target_choices
            .insert(session_id, next_choice.clone());
        if dismiss {
            self.dismissed_usage_limits.insert(session_id, key);
            return;
        }
        if do_handoff {
            let chosen = targets
                .iter()
                .find(|t| choice_id(t) == next_choice)
                .unwrap_or(&selected_target);
            self.handoff_managed_session_with_options(
                session_id,
                &chosen.agent_id,
                HandoffExecutionOptions {
                    target_account: Some(chosen.account_id),
                },
            );
        }
    }
}
