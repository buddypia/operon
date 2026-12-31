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
        tf!(
            "{hours} 時間 {minutes} 分",
            hours = hours,
            minutes = minutes
        )
    } else {
        tf!("{minutes} 分", minutes = minutes.max(1))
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

        banner_frame(ui, palette, palette.warning, |ui| {
            if ui.available_width() >= 220.0 {
                if notice_row(
                    ui,
                    palette,
                    ICON_ATTENTION,
                    palette.warning,
                    &message,
                    true,
                    Some(tr("この通知を閉じる")),
                ) {
                    dismiss = true;
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(ICON_ATTENTION)
                            .size(13.5)
                            .color(palette.warning),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if small_icon_button(ui, palette, ICON_CLOSE, tr("この通知を閉じる"))
                            .clicked()
                        {
                            dismiss = true;
                        }
                    });
                });
                ui.add(
                    egui::Label::new(RichText::new(&message).size(13.5).color(palette.text)).wrap(),
                );
            }
            banner_actions(ui, |ui| {
                let avail = ui.available_width();
                let combo_w = if avail >= 260.0 {
                    140.0
                } else {
                    avail.clamp(80.0, 160.0)
                };
                let handoff_busy = self.restore_progress.is_some();
                let draw_controls =
                    |ui: &mut egui::Ui, next_choice: &mut String, do_handoff: &mut bool| {
                        choice_box(("usage-limit-target", session_id))
                            .selected_text(&selected_target.label)
                            .width(combo_w)
                            .truncate()
                            .show_ui(ui, |ui| {
                                for target in &targets {
                                    let id = choice_id(target);
                                    let text = match target.remaining_percent {
                                        Some(pct) => {
                                            format!("{} ({}%)", target.label, pct.round() as i32)
                                        }
                                        None => target.label.clone(),
                                    };
                                    ui.selectable_value(next_choice, id, text);
                                }
                            });
                        if ui
                            .add_enabled_ui(!handoff_busy, |ui| {
                                icon_text_button(ui, ICON_RESTORE, tr("引き継ぐ"))
                            })
                            .inner
                            .clicked()
                        {
                            *do_handoff = true;
                        }
                    };
                if avail >= 260.0 {
                    ui.horizontal(|ui| draw_controls(ui, &mut next_choice, &mut do_handoff));
                } else {
                    ui.vertical(|ui| draw_controls(ui, &mut next_choice, &mut do_handoff));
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
