//! One instruction to the idle agents of a project that the person ticks
//! (changes 282 and 306): the sheet the command palette opens, who may be
//! chosen, and the send.

use crate::app::agent_send::message_agent;
use crate::app::waiting_reply::reply_enter_sends;
use crate::*;

/// The open sheet: what has been typed, whether its field still has to take
/// the keyboard, and the sessions ticked. Nobody is ticked on opening (change
/// 306): an agent that has only just started reads as idle, and a line it was
/// never meant for would become its first instruction.
#[derive(Default)]
pub(crate) struct BroadcastSheet {
    pub(crate) text: String,
    pub(crate) focus: bool,
    pub(crate) chosen: Vec<Uuid>,
}

/// How many recipient rows show before the list scrolls.
pub(crate) const BROADCAST_VISIBLE_ROWS: usize = 6;

impl OperonApp {
    pub(crate) fn open_broadcast_sheet(&mut self) {
        self.broadcast_sheet = Some(BroadcastSheet {
            text: String::new(),
            focus: true,
            chosen: Vec::new(),
        });
    }

    /// The project the sheet speaks to: the workspace's, else the selected.
    pub(crate) fn broadcast_project(&self) -> Option<&Project> {
        let id = self.workspace_project.or(self.selected_project)?;
        self.store.projects.iter().find(|project| project.id == id)
    }

    /// Who may be chosen: that project's agents in アイドル — one that has
    /// finished its turn or has not been asked anything yet (change 308). An
    /// agent that works, waits on a prompt, or has ended is left alone, and so
    /// is a terminal with no agent in it, whose shell would run the line.
    pub(crate) fn broadcast_targets(&self) -> Vec<Uuid> {
        let Some(project) = self.broadcast_project().map(|project| project.id) else {
            return Vec::new();
        };
        self.store
            .sessions
            .iter()
            .filter(|session| {
                session.project_id == project
                    && self.session_status_kind_for(session).takes_a_request()
            })
            .map(|session| session.id)
            .collect()
    }

    /// Who an instruction reaches: the targets that were ticked, in list
    /// order. A ticked session that has started working since is not one.
    pub(crate) fn broadcast_recipients(&self, chosen: &[Uuid]) -> Vec<Uuid> {
        let mut targets = self.broadcast_targets();
        targets.retain(|id| chosen.contains(id));
        targets
    }

    /// Hands `text` to every recipient's agent, off the frame. Nothing is sent
    /// for an empty text, with nobody chosen and idle, or while another is
    /// still on its way. How many it was sent to.
    pub(crate) fn send_broadcast(&mut self, text: &str, chosen: &[Uuid]) -> usize {
        let text = text.trim().to_owned();
        let recipients = self.broadcast_recipients(chosen);
        let of_recipients = |session: &&Session| recipients.contains(&session.id);
        let sessions = self.store.sessions.iter().filter(of_recipients);
        let to: Vec<_> = sessions
            .map(|session| {
                let target = self.agent_target(session);
                (self.shown_title(session), session.agent.clone(), target)
            })
            .collect();
        let count = to.len();
        if text.is_empty()
            || count == 0
            || self.background_tasks.contains(&BackgroundKey::Broadcast)
        {
            return 0;
        }
        #[cfg(test)]
        for id in &recipients {
            self.handed_to_agents.push((*id, text.clone()));
        }
        self.spawn_background(BackgroundKey::Broadcast, move || {
            let sent = to.into_iter().map(|(name, agent, target)| {
                let result = message_agent(&agent, &target, text.clone());
                (name, result)
            });
            BackgroundResult::BroadcastSent(sent.collect())
        });
        count
    }

    /// Says how many agents the broadcast reached, and which ones not and why.
    pub(crate) fn finish_broadcast(&mut self, sent: Vec<(String, UiResult<()>)>) {
        self.background_tasks.remove(&BackgroundKey::Broadcast);
        let all = sent.len();
        let missed: Vec<String> = sent
            .into_iter()
            .filter_map(|(name, result)| {
                let error = result.err()?;
                Some(format!("{name} ({error})"))
            })
            .collect();
        let reached = all - missed.len();
        if missed.is_empty() {
            self.notice_briefly(tf!("{p0} 件のエージェントに送信しました。", p0 = reached));
            return;
        }
        self.notice_failed(tf!(
            "{p0} 件のエージェントに送信しました。送信できなかったエージェント: {names}",
            p0 = reached,
            names = missed.join("、")
        ));
    }

    pub(crate) fn ui_broadcast_sheet(&mut self, ctx: &egui::Context) {
        let Some(mut sheet) = self.broadcast_sheet.take() else {
            return;
        };
        let palette = self.store.theme.palette();
        let mut close = dialog_escape(ctx, "broadcast-sheet");
        let targets = self.broadcast_targets();
        // `broadcast_recipients` without a second pass over the sessions.
        let recipients: Vec<Uuid> = targets
            .iter()
            .copied()
            .filter(|id| sheet.chosen.contains(id))
            .collect();
        let every_chosen = !targets.is_empty() && recipients.len() == targets.len();
        let project = self
            .broadcast_project()
            .map(|project| project.name.clone())
            .unwrap_or_default();
        let mut send = false;
        // Applied after the rows are drawn, which borrow the sessions.
        let mut toggled = None;
        let mut choose_all = None;
        dialog(ctx, palette, "broadcast-sheet", DIALOG_WIDTH, |ui| {
            let title = tr("アイドル中のエージェントへ送信");
            close |= dialog_title(ui, palette, DialogMark::Plain, title, |_| {});
            ui.add_space(SPACE_XS);
            if targets.is_empty() {
                ui.label(
                    RichText::new(tr("アイドル中のエージェントはいません。"))
                        .color(palette.text_muted),
                );
            } else {
                let label = if every_chosen {
                    tr("選択を解除")
                } else {
                    tr("すべて選択")
                };
                let pressed = title_row(
                    ui,
                    |ui| trailing_quiet_button(ui, palette, label).clicked(),
                    |ui| {
                        let count = tf!(
                            "選択 {p0} / {p1} 件",
                            p0 = recipients.len(),
                            p1 = targets.len()
                        );
                        ui.label(RichText::new(count).color(palette.text_muted));
                        meta_separator(ui, palette);
                        let project = RichText::new(project).color(palette.text_muted);
                        ui.add(egui::Label::new(project).truncate());
                    },
                );
                if pressed {
                    choose_all = Some(!every_chosen);
                }
            }
            let row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
            dialog_body(ui, row * BROADCAST_VISIBLE_ROWS as f32, |ui| {
                for session in targets
                    .iter()
                    .filter_map(|id| self.store.sessions.iter().find(|session| session.id == *id))
                {
                    ui.horizontal(|ui| {
                        let mut ticked = sheet.chosen.contains(&session.id);
                        let boxed =
                            choice_mark(ui, palette, |ui| ui.checkbox(&mut ticked, "")).changed();
                        agent_chip(ui, &session.agent, 12.0, palette);
                        let title = ui
                            .add(
                                egui::Label::new(self.shown_title(session))
                                    .truncate()
                                    .sense(egui::Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked();
                        if boxed || title {
                            toggled = Some(session.id);
                        }
                    });
                }
            });
            ui.add_space(SPACE_SM);
            let field = ui.add_enabled(
                !targets.is_empty(),
                egui::TextEdit::singleline(&mut sheet.text)
                    .hint_text(tr("選んだ相手に送る内容を入力"))
                    .desired_width(f32::INFINITY),
            );
            if std::mem::take(&mut sheet.focus) {
                field.request_focus();
            }
            if field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                if ui.input(|input| reply_enter_sends(&input.events)) {
                    send = true;
                } else {
                    // The Enter confirmed a conversion.
                    field.request_focus();
                }
            }
            dialog_rule(ui, palette);
            let ready = !recipients.is_empty() && !sheet.text.trim().is_empty();
            let label = tf!("{p0} 件に送信", p0 = recipients.len());
            let (_, (pressed, cancelled)) = dialog_buttons(
                ui,
                |_| {},
                |ui| {
                    let send = ui
                        .add_enabled_ui(ready, |ui| {
                            primary_button(ui, palette, ICON_START, &label).clicked()
                        })
                        .inner;
                    (send, secondary_button(ui, tr("キャンセル")).clicked())
                },
            );
            send |= pressed;
            close |= cancelled;
        });
        if close {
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
            Some(true) => sheet.chosen = targets,
            Some(false) => sheet.chosen.clear(),
            None => {}
        }
        // The sheet stays, with its text, when there was nothing to send —
        // and the field keeps the keyboard, which the Enter took from it.
        if send {
            if self.send_broadcast(&sheet.text, &sheet.chosen) > 0 {
                return;
            }
            sheet.focus = true;
        }
        self.broadcast_sheet = Some(sheet);
    }
}
