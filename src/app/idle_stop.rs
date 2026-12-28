//! Stopping the sessions nobody has used for a day, all at once (change 392):
//! the sheet the command palette opens, which sessions it lists, and the stop.

use crate::*;

/// How long ago a conversation's last answer has to be before its session is
/// listed.
pub(crate) const IDLE_STOP_AFTER_SECONDS: u64 = 24 * 60 * 60;

/// The most rows that show before the list scrolls; a low window shows fewer.
const IDLE_STOP_VISIBLE_ROWS: usize = 8;

/// The open sheet: the sessions ticked. Everyone listed is ticked on opening,
/// because each can be resumed from the history; a session that joins the list
/// while the sheet is open is not.
#[derive(Default)]
pub(crate) struct IdleStopSheet {
    pub(crate) chosen: Vec<Uuid>,
}

impl OperonApp {
    pub(crate) fn open_idle_stop_sheet(&mut self) {
        let chosen = self
            .idle_stop_targets(now())
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        self.idle_stop_sheet = Some(IdleStopSheet { chosen });
    }

    /// Every project's running agents that finished their last turn a day or
    /// more before `now`, with when that was, longest unused first.
    ///
    /// The time is the one written in the conversation itself: a restart of the
    /// Mac touches the file and the terminal of every session it brings back.
    /// Left out is whatever a stop could lose or break: a conversation that
    /// cannot be resumed or whose time is not known, a pinned session, one
    /// another session waits for, and one with a server in its folder, which
    /// is not known before the first port scan.
    pub(crate) fn idle_stop_targets(&self, now: u64) -> Vec<(Uuid, u64)> {
        if self.ports_scanned_at.is_none() || self.idle_stop_running() {
            return Vec::new();
        }
        let mut targets: Vec<(Uuid, u64)> = self
            .store
            .sessions
            .iter()
            .filter_map(|session| {
                let last = self.meter.by_session.get(&session.id)?.last_turn_at?;
                (now.saturating_sub(last) >= IDLE_STOP_AFTER_SECONDS
                    && session.status == SessionStatus::Active
                    && session.native_session_id.is_some()
                    && self.session_status_kind_for(session).group()
                        == Some(SessionStatusGroup::Free)
                    && !self.is_session_pinned(session.id)
                    && queued_dependency_count(&self.store.sessions, session.id) == 0
                    && self.session_ports(session).own.is_empty())
                .then_some((session.id, last))
            })
            .collect();
        targets.sort_by_key(|(_, last)| *last);
        targets
    }

    pub(crate) fn idle_stop_running(&self) -> bool {
        self.background_tasks.contains(&BackgroundKey::IdleStop)
    }

    /// Stops the ticked sessions that are still listed and says how many that
    /// is. Every cancellation is written once, before tmux is touched, and
    /// nothing is stopped when it could not be.
    pub(crate) fn stop_idle_sessions(&mut self, chosen: &[Uuid], now: u64) -> usize {
        let mut targets = self.idle_stop_targets(now);
        targets.retain(|(id, _)| chosen.contains(id));
        let stops: Vec<(Uuid, String)> = targets
            .iter()
            .filter_map(|(id, _)| {
                let session = self.store.sessions.iter().find(|s| s.id == *id)?;
                Some((*id, session.tmux_name.clone()))
            })
            .collect();
        if stops.is_empty() {
            return 0;
        }
        let previous_store = self.store.clone();
        for (id, _) in &stops {
            if !self.cancellation_pending(*id) {
                self.store.pending_cancellations.push(*id);
            }
        }
        if !self.persist_cancellation_intent_copies(previous_store) {
            return 0;
        }
        let count = stops.len();
        self.spawn_background(BackgroundKey::IdleStop, move || {
            BackgroundResult::IdleSessionsStopped(
                stops
                    .into_iter()
                    .map(|(id, tmux_name)| (id, close_tmux_session_confirming_gone(&tmux_name)))
                    .collect(),
            )
        });
        self.notice = Some(tf!("{p0} 件のセッションを停止しています…", p0 = count));
        count
    }

    /// Records what the stop did with one write. A session a poll has settled
    /// meanwhile is no longer pending and may be running again: it is left as
    /// it is.
    pub(crate) fn finish_idle_stop(&mut self, results: Vec<(Uuid, UiResult<()>)>) {
        let mut settled = 0;
        let mut stopped = Vec::new();
        let mut failure = None;
        for (id, result) in results {
            if !self.cancellation_pending(id) {
                settled += 1;
                continue;
            }
            match result {
                Ok(()) => stopped.push(id),
                Err(error) => failure = Some(error),
            }
        }
        self.store
            .pending_cancellations
            .retain(|pending| !stopped.contains(pending));
        let ended_at = now();
        for session in &mut self.store.sessions {
            if stopped.contains(&session.id) {
                session.status = SessionStatus::Cancelled;
            }
        }
        for &id in &stopped {
            self.record_session_ended_now(id, ended_at);
        }
        if stopped.len() + settled > 0 {
            self.notice = None;
            self.persist_external_transition(
                &tf!(
                    "{p0} 件のセッションを停止しました。履歴から再開できます。",
                    p0 = stopped.len() + settled
                ),
                tr("tmux セッションはキャンセルされました"),
            );
        }
        if let Some(error) = failure {
            self.notice = Some(tf!(
                "一部のセッションが停止したか確認できませんでした: {error}。保存済みのキャンセル指示は保留のままです。もう一度「停止」を実行してください。",
                error = error
            ));
        }
        for id in stopped {
            if self.remove_after_close.remove(&id) {
                self.remove_session_record(id);
            } else {
                self.clear_cancelled_unread_and_close_tab(id);
            }
        }
        self.save_auto_cleanup_if_dirty();
    }

    pub(crate) fn ui_idle_stop_sheet(&mut self, ctx: &egui::Context) {
        let Some(mut sheet) = self.idle_stop_sheet.take() else {
            return;
        };
        let palette = self.store.theme.palette();
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("idle-stop-sheet-scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(rect, 0.0, palette.scrim);
            });
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            return;
        }
        let now = now();
        let targets = self.idle_stop_targets(now);
        let ticked = targets
            .iter()
            .filter(|(id, _)| sheet.chosen.contains(id))
            .count();
        let every_chosen = !targets.is_empty() && ticked == targets.len();
        let mut close = false;
        let mut stop = false;
        // Applied after the rows are drawn, which borrow the sessions.
        let mut toggled = None;
        let mut choose_all = None;
        const WIDTH: f32 = 520.0;
        egui::Area::new(egui::Id::unique("idle-stop-sheet"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(
                screen.center().x - WIDTH / 2.0 - SPACE_LG,
                screen.top() + screen.height() * 0.1,
            ))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.raised)
                    .stroke(egui::Stroke::new(1.0_f32, palette.border))
                    .corner_radius(egui::CornerRadius::same(RADIUS_WINDOW))
                    .inner_margin(egui::Margin::same(SPACE_LG as i8))
                    .shadow(ui.style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.set_width(WIDTH);
                        ui.label(
                            RichText::new(tr("使っていないセッションを停止"))
                                .size(16.0)
                                .strong()
                                .color(palette.text_strong),
                        );
                        ui.add_space(SPACE_XS);
                        ui.label(
                            RichText::new(tr(
                                "最後の応答から 24 時間以上たった Claude Code と Codex のセッションです。停止すると Mac の負担が減り、会話は履歴から再開できます。ピン留めしたセッションと、サーバーが動いているセッションは含みません。",
                            ))
                            .color(palette.text_muted),
                        );
                        ui.add_space(SPACE_SM);
                        if targets.is_empty() {
                            ui.label(
                                RichText::new(tr("停止できるセッションはありません"))
                                    .color(palette.text_strong),
                            );
                        } else {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tf!(
                                        "選択 {p0} / {p1} 件",
                                        p0 = ticked,
                                        p1 = targets.len()
                                    ))
                                    .color(palette.text_muted),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let label = if every_chosen {
                                            tr("選択を解除")
                                        } else {
                                            tr("すべて選択")
                                        };
                                        if quiet_button(ui, palette, label).clicked() {
                                            choose_all = Some(!every_chosen);
                                        }
                                    },
                                );
                            });
                        }
                        let row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
                        egui::ScrollArea::vertical()
                            .id_salt("idle-stop-sessions")
                            .auto_shrink([false, true])
                            .max_height(
                                (screen.height() * 0.8 - 200.0)
                                    .min(row * IDLE_STOP_VISIBLE_ROWS as f32),
                            )
                            .show(ui, |ui| {
                                for (id, last) in &targets {
                                    if self.ui_idle_stop_row(ui, palette, &sheet, *id, *last) {
                                        toggled = Some(*id);
                                    }
                                }
                            });
                        ui.add_space(SPACE_SM);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_enabled_ui(ticked > 0, |ui| {
                                stop = primary_button(
                                    ui,
                                    palette,
                                    ICON_STOP,
                                    &tf!("{p0} 件を停止", p0 = ticked),
                                )
                                .clicked();
                            });
                            close = secondary_button(ui, tr("キャンセル")).clicked();
                        });
                    });
            });
        if close || (stop && self.stop_idle_sessions(&sheet.chosen, now) > 0) {
            return;
        }
        if let Some(id) = toggled {
            if sheet.chosen.contains(&id) {
                sheet.chosen.retain(|chosen| *chosen != id);
            } else {
                sheet.chosen.push(id);
            }
        }
        match choose_all {
            Some(true) => sheet.chosen = targets.into_iter().map(|(id, _)| id).collect(),
            Some(false) => sheet.chosen.clear(),
            None => {}
        }
        self.idle_stop_sheet = Some(sheet);
    }

    /// One session: its box, agent, title, project and last use. `true` when
    /// it was clicked.
    fn ui_idle_stop_row(
        &self,
        ui: &mut egui::Ui,
        palette: &Palette,
        sheet: &IdleStopSheet,
        id: Uuid,
        last: u64,
    ) -> bool {
        let Some(session) = self.store.sessions.iter().find(|s| s.id == id) else {
            return false;
        };
        let project = self
            .store
            .projects
            .iter()
            .find(|project| project.id == session.project_id)
            .map(|project| project.name.as_str())
            .unwrap_or_default();
        let title = session_list_title(
            session,
            self.session_prompt_turns
                .get(&id)
                .and_then(|turns| turns.first())
                .map(|turn| turn.prompt.as_str()),
        );
        ui.horizontal(|ui| {
            let mut ticked = sheet.chosen.contains(&id);
            let boxed = ui.checkbox(&mut ticked, "").changed();
            agent_chip(ui, &session.agent, 12.0, palette);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{project} · {}", relative_time(last)))
                        .size(11.5)
                        .color(palette.text_muted),
                );
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(title)
                            .truncate()
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                })
                .inner
            })
            .inner
                || boxed
        })
        .inner
    }
}
