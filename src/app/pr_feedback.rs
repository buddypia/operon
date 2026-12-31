//! Modal & state for fetching GitHub PR CI failures and review comments,
//! selecting items, and sending them to an active agent session (change 447).

use crate::*;

/// Open modal target for a pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PrFeedbackModalState {
    pub(crate) project_id: Uuid,
    pub(crate) pr_number: u64,
    pub(crate) pr_title: String,
    pub(crate) head_branch: String,
}

/// Per-(project, pr_number) selection & target session state preserved across
/// modal closes and send failures.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PrFeedbackSelectionState {
    pub(crate) selected_ids: HashSet<String>,
    pub(crate) target_session: Option<Uuid>,
    pub(crate) initialized: bool,
    pub(crate) show_resolved_and_bots: bool,
}

fn item_is_hidden_by_default(item: &PrFeedbackItem) -> bool {
    item.is_resolved || item.is_outdated || item.is_bot
}

/// Default items selected when a bundle loads for the first time:
/// unresolved, non-outdated, non-bot CI failures, review comments, and
/// changes-requested summaries.
pub(crate) fn default_selected_pr_feedback_ids(bundle: &PrFeedbackBundle) -> HashSet<String> {
    bundle
        .items
        .iter()
        .filter(|item| !item_is_hidden_by_default(item))
        .filter(|item| {
            matches!(
                item.kind,
                PrFeedbackKind::CiFailure | PrFeedbackKind::ReviewComment
            ) || (item.kind == PrFeedbackKind::ReviewSummary
                && (item.body == "Changes requested"
                    || item.title.ends_with("(changes requested)")))
        })
        .map(|item| item.id.clone())
        .collect()
}

/// Apply a newly loaded bundle to the stored selection state.
/// On initial load, applies default selection; on refresh, retains user choices
/// that still exist in the bundle.
pub(crate) fn apply_pr_feedback_bundle_selection(
    selection: &mut PrFeedbackSelectionState,
    bundle: &PrFeedbackBundle,
) {
    if !selection.initialized {
        selection.selected_ids = default_selected_pr_feedback_ids(bundle);
        selection.initialized = true;
    } else {
        let valid: HashSet<&str> = bundle.items.iter().map(|item| item.id.as_str()).collect();
        selection
            .selected_ids
            .retain(|id| valid.contains(id.as_str()));
    }
}

/// Pick the best default target session in `project_id`:
/// 1. Eligible session whose `branch == head_branch`
/// 2. Currently selected session if eligible in `project_id`
/// 3. First eligible session in `project_id`
pub(crate) fn pick_pr_feedback_target_session(
    sessions: &[Session],
    project_id: Uuid,
    head_branch: &str,
    selected_session: Option<Uuid>,
    is_eligible: impl Fn(&Session) -> bool,
) -> Option<Uuid> {
    let eligible: Vec<&Session> = sessions
        .iter()
        .filter(|session| session.project_id == project_id && is_eligible(session))
        .collect();
    if !head_branch.is_empty() {
        if let Some(matched) = eligible
            .iter()
            .find(|session| session.branch.as_deref() == Some(head_branch))
        {
            return Some(matched.id);
        }
    }
    if let Some(selected) = selected_session {
        if eligible.iter().any(|session| session.id == selected) {
            return Some(selected);
        }
    }
    eligible.first().map(|session| session.id)
}

fn preview_text(text: &str, max_chars: usize) -> String {
    let single = text.replace('\n', " ");
    let mut chars = single.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_none() {
        prefix
    } else {
        format!("{prefix}…")
    }
}

impl OperonApp {
    pub(crate) fn request_pr_feedback(&mut self, project: &Project, pr_number: u64) {
        if !project.has_folder() || pr_number == 0 {
            return;
        }
        let project_id = project.id;
        let path = project.path.clone();
        self.spawn_background(
            BackgroundKey::PrFeedback(project_id, pr_number),
            move || BackgroundResult::PrFeedbackLoaded {
                project_id,
                pr_number,
                result: fetch_pr_feedback(&path, pr_number).map_err(|error| format!("{error:#}")),
            },
        );
    }

    pub(crate) fn finish_pr_feedback_loaded(
        &mut self,
        project_id: Uuid,
        pr_number: u64,
        result: UiResult<PrFeedbackBundle>,
    ) {
        self.background_tasks
            .remove(&BackgroundKey::PrFeedback(project_id, pr_number));
        if let Ok(bundle) = &result {
            let selection = self
                .pr_feedback_selections
                .entry((project_id, pr_number))
                .or_default();
            apply_pr_feedback_bundle_selection(selection, bundle);
        }
        self.pr_feedback_cache
            .insert((project_id, pr_number), result);
    }

    pub(crate) fn finish_pr_feedback_send(&mut self, session_id: Uuid, succeeded: bool) {
        let pending = self.pending_pr_feedback_sends.remove(&session_id);
        if succeeded {
            if let Some(key) = pending {
                self.pr_feedback_selections.remove(&key);
            }
        }
    }

    pub(crate) fn open_pr_feedback_modal(&mut self, project: &Project, pr: &PullRequest) {
        let key = (project.id, pr.number);
        self.pr_feedback_modal = Some(PrFeedbackModalState {
            project_id: project.id,
            pr_number: pr.number,
            pr_title: pr.title.clone(),
            head_branch: pr.head_ref_name.clone(),
        });
        let needs_fetch = match self.pr_feedback_cache.get(&key) {
            None | Some(Err(_)) => true,
            Some(Ok(bundle)) => {
                let selection = self.pr_feedback_selections.entry(key).or_default();
                apply_pr_feedback_bundle_selection(selection, bundle);
                false
            }
        };
        if needs_fetch {
            self.request_pr_feedback(project, pr.number);
        }
    }

    pub(crate) fn ui_pr_feedback_modal(&mut self, ctx: &egui::Context, palette: &Palette) {
        let Some(modal) = self.pr_feedback_modal.clone() else {
            return;
        };
        let Some(project) = self
            .store
            .projects
            .iter()
            .find(|project| project.id == modal.project_id)
            .cloned()
        else {
            self.pr_feedback_modal = None;
            return;
        };

        let key = (modal.project_id, modal.pr_number);
        let loading = self.background_tasks.contains(&BackgroundKey::PrFeedback(
            modal.project_id,
            modal.pr_number,
        ));
        let cached = self.pr_feedback_cache.get(&key).cloned();
        let mut selection = self
            .pr_feedback_selections
            .get(&key)
            .cloned()
            .unwrap_or_default();

        let session_options: Vec<(Uuid, String, Option<String>)> = self
            .store
            .sessions
            .iter()
            .filter(|session| session.project_id == modal.project_id && self.has_an_agent(session))
            .map(|session| {
                let base_title = self.shown_title(session);
                let label = match session.branch.as_deref().filter(|b| !b.is_empty()) {
                    Some(branch) => format!("{base_title} · {branch}"),
                    None => base_title,
                };
                let refusal = self
                    .agent_send_refusal(session.id)
                    .or_else(|| {
                        self.background_tasks
                            .contains(&BackgroundKey::AgentSend(session.id))
                            .then(|| tr("エージェントの応答が終わるまで待ってください。"))
                    })
                    .map(ToOwned::to_owned);
                (session.id, label, refusal)
            })
            .collect();

        if selection
            .target_session
            .is_none_or(|id| !session_options.iter().any(|(opt_id, _, _)| *opt_id == id))
        {
            selection.target_session = pick_pr_feedback_target_session(
                &self.store.sessions,
                modal.project_id,
                &modal.head_branch,
                self.selected_session,
                |session| self.has_an_agent(session),
            );
        }

        let selected_count = match &cached {
            Some(Ok(bundle)) => bundle
                .items
                .iter()
                .filter(|item| selection.selected_ids.contains(&item.id))
                .count(),
            _ => 0,
        };

        let mut close = dialog_escape(ctx, "pr-feedback-modal");
        let mut refresh = false;
        let mut send = false;
        let mut select_all = false;
        let mut clear_all = false;

        dialog(ctx, palette, "pr-feedback-modal", DIALOG_WIDTH, |ui| {
            let title = tf!(
                "PR #{number} のフィードバックを送信",
                number = modal.pr_number
            );
            close |= dialog_title(ui, palette, DialogMark::Plain, &title, |_| {});

            ui.add_space(SPACE_XS);
            ui.horizontal(|ui| {
                if !modal.head_branch.is_empty() {
                    ui.label(
                        RichText::new(format!("{ICON_BRANCH} {}", modal.head_branch))
                            .size(12.0)
                            .color(palette.branch),
                    );
                }
                if !modal.pr_title.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&modal.pr_title)
                                .size(12.5)
                                .color(palette.text_muted),
                        )
                        .truncate(),
                    );
                }
            });
            ui.add_space(SPACE_SM);

            if loading {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(14.0).color(palette.accent));
                    ui.label(tr("PR のチェック・レビューを取得しています…"));
                });
            } else {
                match &cached {
                    Some(Err(error)) => {
                        banner(ui, palette, ICON_ATTENTION, palette.danger, error);
                    }
                    Some(Ok(bundle)) => {
                        if let Some(warning) = &bundle.warning {
                            banner(ui, palette, ICON_ATTENTION, palette.warning, warning);
                            ui.add_space(SPACE_XS);
                        }
                        if bundle.items.is_empty() {
                            ui.label(
                                RichText::new(tr(
                                    "送信できる CI 失敗やレビューコメントはありません。",
                                ))
                                .color(palette.text_muted),
                            );
                        } else {
                            let hidden_count = bundle
                                .items
                                .iter()
                                .filter(|item| item_is_hidden_by_default(item))
                                .count();
                            let visible_items: Vec<&PrFeedbackItem> = bundle
                                .items
                                .iter()
                                .filter(|item| {
                                    selection.show_resolved_and_bots
                                        || !item_is_hidden_by_default(item)
                                        || selection.selected_ids.contains(&item.id)
                                })
                                .collect();
                            let total = visible_items.len();
                            ui.horizontal(|ui| {
                                let count_label =
                                    tf!("選択 {p0} / {p1} 件", p0 = selected_count, p1 = total);
                                ui.label(RichText::new(count_label).color(palette.text_muted));
                                if hidden_count > 0 {
                                    choice_mark(ui, palette, |ui| {
                                        ui.checkbox(
                                            &mut selection.show_resolved_and_bots,
                                            tr("解決済み・自動コメントも表示"),
                                        )
                                    });
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if quiet_button(ui, palette, tr("すべて解除")).clicked()
                                        {
                                            clear_all = true;
                                        }
                                        if quiet_button(ui, palette, tr("すべて選択")).clicked()
                                        {
                                            select_all = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(SPACE_XS);
                            dialog_body(ui, 280.0, |ui| {
                                if visible_items.is_empty() {
                                    ui.label(
                                        RichText::new(tr("未解決のフィードバックはありません。"))
                                            .color(palette.text_muted),
                                    );
                                }
                                for item in &visible_items {
                                    let mut checked = selection.selected_ids.contains(&item.id);
                                    let (kind_label, kind_color) = match item.kind {
                                        PrFeedbackKind::CiFailure => {
                                            (tr("CI 失敗"), palette.danger)
                                        }
                                        PrFeedbackKind::ReviewComment => {
                                            (tr("コメント"), palette.accent)
                                        }
                                        PrFeedbackKind::ReviewSummary => {
                                            (tr("レビュー"), palette.warning)
                                        }
                                    };
                                    ui.horizontal(|ui| {
                                        let toggled = choice_mark(ui, palette, |ui| {
                                            ui.checkbox(&mut checked, "")
                                        })
                                        .changed();
                                        if toggled {
                                            if checked {
                                                selection.selected_ids.insert(item.id.clone());
                                            } else {
                                                selection.selected_ids.remove(&item.id);
                                            }
                                        }
                                        ui.vertical(|ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(kind_label)
                                                        .size(11.5)
                                                        .strong()
                                                        .color(kind_color),
                                                );
                                                let title_res = ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&item.title).strong(),
                                                    )
                                                    .truncate(),
                                                );
                                                if !item.body.is_empty() {
                                                    title_res.on_hover_text(&item.body);
                                                }
                                                if let Some(author) = &item.author {
                                                    if item.kind != PrFeedbackKind::ReviewSummary
                                                        && !item.title.contains(author.as_str())
                                                    {
                                                        ui.label(
                                                            RichText::new(format!("@{author}"))
                                                                .size(11.5)
                                                                .color(palette.text_muted),
                                                        );
                                                    }
                                                }
                                                if item.is_resolved {
                                                    ui.label(
                                                        RichText::new(tr("解決済"))
                                                            .size(11.5)
                                                            .color(palette.text_muted),
                                                    );
                                                }
                                                if item.is_outdated {
                                                    ui.label(
                                                        RichText::new(tr("旧版"))
                                                            .size(11.5)
                                                            .color(palette.text_muted),
                                                    );
                                                }
                                                if item.is_bot {
                                                    ui.label(
                                                        RichText::new("bot")
                                                            .size(11.5)
                                                            .color(palette.text_muted),
                                                    );
                                                }
                                            });
                                            if !item.body.is_empty() {
                                                let preview = preview_text(&item.body, 120);
                                                let preview_res = ui.add(
                                                    egui::Label::new(
                                                        RichText::new(preview)
                                                            .size(11.5)
                                                            .color(palette.text_muted),
                                                    )
                                                    .truncate(),
                                                );
                                                preview_res.on_hover_text(&item.body);
                                            }
                                        });
                                    });
                                    ui.add_space(SPACE_XS);
                                }
                            });
                        }
                    }
                    None => {}
                }
            }

            ui.add_space(SPACE_SM);
            if session_options.is_empty() {
                banner(
                    ui,
                    palette,
                    ICON_ATTENTION,
                    palette.warning,
                    tr("このプロジェクトで動いているエージェントのセッションがありません。"),
                );
            } else {
                ui.horizontal(|ui| {
                    ui.label(tr("送信先セッション"));
                    let selected_label = selection
                        .target_session
                        .and_then(|id| {
                            session_options
                                .iter()
                                .find(|(opt_id, _, _)| *opt_id == id)
                                .map(|(_, label, _)| label.clone())
                        })
                        .unwrap_or_default();
                    choice_box("pr-feedback-target")
                        .selected_text(selected_label)
                        .width(LAUNCH_FIELD_WIDTH)
                        .truncate()
                        .show_ui(ui, |ui| {
                            for (session_id, label, _) in &session_options {
                                ui.selectable_value(
                                    &mut selection.target_session,
                                    Some(*session_id),
                                    label.as_str(),
                                );
                            }
                        });
                });
            }
            let selected_refusal = selection.target_session.and_then(|target_id| {
                session_options
                    .iter()
                    .find(|(id, _, _)| *id == target_id)
                    .and_then(|(_, _, refusal)| refusal.clone())
            });
            if !session_options.is_empty() {
                if let Some(refusal) = &selected_refusal {
                    ui.add_space(SPACE_XS);
                    banner(ui, palette, ICON_ATTENTION, palette.warning, refusal);
                }
            }

            dialog_rule(ui, palette);
            let can_send = !loading
                && selected_count > 0
                && selected_refusal.is_none()
                && selection.target_session.is_some();
            let send_label = tf!("選択した {n} 件を送る", n = selected_count);
            let disabled_reason = if let Some(refusal) = &selected_refusal {
                refusal.as_str()
            } else if selection.target_session.is_none() {
                tr("このプロジェクトで動いているエージェントのセッションがありません。")
            } else {
                tr("送信する項目を 1 件以上選んでください。")
            };

            let (reloaded, (pressed_send, pressed_close)) = dialog_buttons(
                ui,
                |ui| !loading && quiet_button(ui, palette, tr("更新")).clicked(),
                |ui| {
                    let send_resp = ui
                        .add_enabled_ui(can_send, |ui| {
                            primary_button(ui, palette, ICON_START, &send_label)
                        })
                        .inner;
                    let send_clicked = send_resp.on_disabled_hover_text(disabled_reason).clicked();
                    (send_clicked, secondary_button(ui, tr("閉じる")).clicked())
                },
            );
            refresh = reloaded;
            send = pressed_send;
            close |= pressed_close;
        });

        if select_all {
            if let Some(Ok(bundle)) = &cached {
                selection.selected_ids = bundle
                    .items
                    .iter()
                    .filter(|item| {
                        selection.show_resolved_and_bots || !item_is_hidden_by_default(item)
                    })
                    .map(|item| item.id.clone())
                    .collect();
                selection.initialized = true;
            }
        } else if clear_all {
            selection.selected_ids.clear();
            selection.initialized = true;
        }

        self.pr_feedback_selections.insert(key, selection.clone());

        if close {
            self.pr_feedback_modal = None;
            return;
        }
        if refresh {
            self.request_pr_feedback(&project, modal.pr_number);
            return;
        }
        if send {
            if let (Some(Ok(bundle)), Some(target_id)) = (&cached, selection.target_session) {
                if !self
                    .background_tasks
                    .contains(&BackgroundKey::AgentSend(target_id))
                    && self.agent_send_refusal(target_id).is_none()
                {
                    let chosen_items: Vec<PrFeedbackItem> = bundle
                        .items
                        .iter()
                        .filter(|item| selection.selected_ids.contains(&item.id))
                        .cloned()
                        .collect();
                    if !chosen_items.is_empty() {
                        let count = chosen_items.len();
                        let pr_number = modal.pr_number;
                        self.pending_pr_feedback_sends.insert(target_id, key);
                        self.send_to_agent(
                            target_id,
                            AgentSend::PrFeedback { pr_number, count },
                            move || {
                                let refs: Vec<&PrFeedbackItem> = chosen_items.iter().collect();
                                format_pr_feedback_message(pr_number, &refs)
                            },
                        );
                        self.pr_feedback_modal = None;
                    }
                }
            }
        }
    }
}
