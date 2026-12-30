//! The 要対応 section and the reply a person can send from one of its rows
//! without opening the session (change 279).

use crate::*;

impl OperonApp {
    /// The 要対応 section at the head of the session list: the queue, longest
    /// waiting first, each row saying how long and — when the hooks said it —
    /// what the agent last said. `matching` holds the store indices the list
    /// is showing. Returns how many rows it drew.
    pub(crate) fn ui_pinned_sessions(&mut self, ui: &mut egui::Ui, matching: &[usize]) -> usize {
        let palette = self.store.theme.palette();
        let ink = palette.status(SessionStatusGroup::NeedsYou.tone());
        let now = Instant::now();
        // The queue holds exactly the sessions that have waited.
        let count = self.attention_rows(matching).count();
        if count == 0 {
            return 0;
        }
        let mut open = None;
        let mut reply = None;
        // Out of `self` for the pass, as `track_attention` takes its map: the
        // rows borrow the app while a field edits its draft.
        let mut drafts = std::mem::take(&mut self.waiting_reply_drafts);
        // A card of its own, like each project below it (change 163).
        card_frame(palette)
            .inner_margin(egui::Margin::same(SPACE_SM as i8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_XS;
                    ui.label(RichText::new(tr("要対応")).size(11.5).strong().color(ink));
                    ui.label(
                        RichText::new(count.to_string())
                            .size(11.5)
                            .color(palette.text_muted),
                    );
                });
                let by_id: HashMap<Uuid, &Session> = self
                    .attention_rows(matching)
                    .map(|session| (session.id, session))
                    .collect();
                for &session_id in &self.attention_order {
                    let Some(&session) = by_id.get(&session_id) else {
                        continue;
                    };
                    let title = self.shown_title(session);
                    let project = self
                        .store
                        .projects
                        .iter()
                        .find(|project| project.id == session.project_id)
                        .map(|project| project.name.as_str())
                        .unwrap_or_default();
                    let meta = match session.branch.as_deref() {
                        Some(branch) => format!("{project} · {ICON_BRANCH} {branch}"),
                        None => project.to_owned(),
                    };
                    let wait = self
                        .attention_wait(session_id, now)
                        .map(attention_wait_label)
                        .unwrap_or_default();
                    let line = self.session_attention_line(session_id);
                    let selected = self.selected_session == Some(session_id);
                    let row = ui.scope_builder(
                        egui::UiBuilder::new()
                            .id_salt(("pinned-session", session_id))
                            .sense(egui::Sense::click()),
                        |ui| {
                            // A selectable label takes the click for itself, and the
                            // row would then open only from its padding.
                            ui.style_mut().interaction.selectable_labels = false;
                            egui::Frame::default()
                                .fill(if selected {
                                    palette.row_selected
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                                .inner_margin(egui::Margin::symmetric(6, 5))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = SESSION_MARK_GAP;
                                        // The state's own mark, as on every
                                        // other row of the session.
                                        let kind = self.status_view(session).kind;
                                        let (mark, _) = ui.allocate_exact_size(
                                            egui::Vec2::splat(TAB_STATUS_MARK_SIZE),
                                            egui::Sense::hover(),
                                        );
                                        let mark_ink = if selected {
                                            palette.selected_ink()
                                        } else {
                                            palette.status(kind.tone())
                                        };
                                        kind.status_mark().paint(ui.painter(), mark, mark_ink);
                                        agent_chip(ui, &session.agent, 12.0, palette);
                                        let title_width = (ui.available_width() - 56.0).max(40.0);
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(title_width, 20.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&title)
                                                            .strong()
                                                            .size(13.5)
                                                            .color(if selected {
                                                                palette.selected_ink()
                                                            } else {
                                                                palette.text_strong
                                                            }),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(RichText::new(wait).size(11.5).color(
                                                    if selected {
                                                        palette.selected_ink()
                                                    } else {
                                                        ink
                                                    },
                                                ));
                                            },
                                        );
                                    });
                                    ui.add(
                                        egui::Label::new(RichText::new(meta).size(12.0).color(
                                            if selected {
                                                palette.selected_secondary_ink()
                                            } else {
                                                palette.text_muted
                                            },
                                        ))
                                        .truncate(),
                                    );
                                    if let Some(line) = line {
                                        let mut job = egui::text::LayoutJob::single_section(
                                            line.to_owned(),
                                            egui::TextFormat {
                                                font_id: egui::FontId::proportional(12.0),
                                                color: if selected {
                                                    palette.selected_secondary_ink()
                                                } else {
                                                    palette.text
                                                },
                                                ..Default::default()
                                            },
                                        );
                                        job.wrap = egui::text::TextWrapping {
                                            max_width: ui.available_width(),
                                            max_rows: 2,
                                            break_anywhere: true,
                                            overflow_character: Some('…'),
                                        };
                                        ui.add(egui::Label::new(job));
                                    }
                                    if session.status == SessionStatus::Active
                                        && reply_field(ui, drafts.entry(session_id).or_default())
                                    {
                                        reply = Some(session_id);
                                    }
                                });
                        },
                    );
                    if row.response.clicked() {
                        open = Some(session_id);
                    }
                }
            });
        if let Some(session_id) = reply {
            if let Some(text) = drafts.remove(&session_id) {
                if !self.send_waiting_reply(session_id, &text) && !text.trim().is_empty() {
                    drafts.insert(session_id, text);
                }
            }
        }
        self.waiting_reply_drafts = drafts;
        if let Some(session_id) = open {
            self.open_session_in_terminal(session_id);
        }
        ui.add_space(SPACE_SM);
        count
    }

    fn attention_rows<'a>(&'a self, matching: &'a [usize]) -> impl Iterator<Item = &'a Session> {
        matching
            .iter()
            .map(|&at| &self.store.sessions[at])
            .filter(|session| {
                self.attention_since.contains_key(&session.id)
                    && self.session_matches_filters(session)
            })
    }

    /// Hands `text` to a waiting session's agent, as an answer where its screen
    /// asks something (`reply_inputs`). False when there was nothing to send,
    /// no running terminal to send it to, or one reply still on its way there.
    pub(crate) fn send_waiting_reply(&mut self, session_id: Uuid, text: &str) -> bool {
        let text = text.trim().to_owned();
        let key = BackgroundKey::AgentSend(session_id);
        let mut sessions = self.store.sessions.iter();
        let running = sessions
            .find(|session| session.id == session_id && session.status == SessionStatus::Active);
        let Some(session) = running else {
            return false;
        };
        if text.is_empty() || self.background_tasks.contains(&key) {
            return false;
        }
        let (agent, target) = (session.agent.clone(), self.agent_target(session));
        let state = agent_state_token(self.session_status_kind_for(session)).unwrap_or_default();
        #[cfg(test)]
        self.handed_to_agents.push((session_id, text.clone()));
        self.spawn_background(key, move || BackgroundResult::AgentInputSent {
            session_id,
            result: reply_to_agent(&agent, &target, state, &text),
            sent: AgentSend::Reply { text },
        });
        true
    }

    /// A reply that did not go is back in its row to be sent again, unless the
    /// person has begun another there.
    pub(crate) fn keep_waiting_reply(&mut self, session_id: Uuid, text: String) {
        let draft = self.waiting_reply_drafts.entry(session_id).or_default();
        if draft.is_empty() {
            *draft = text;
        }
    }
}

fn reply_to_agent(agent: &str, target: &str, state: &str, text: &str) -> UiResult<()> {
    let screen = tmux_capture_screen(target).map_err(|error| error.to_string())?;
    let input = remote::agent_view::reply_inputs(agent, &screen, state, text)?;
    tmux_send_input(target, &input).map_err(|error| error.to_string())
}

/// Whether an Enter among `events` is the person's to send with. One Enter
/// belongs to each conversion the IME confirmed in the frame, as in
/// `terminal_input_events`: the Enter that ends 「はい」's conversion is not
/// the one that sends it.
pub(crate) fn reply_enter_sends(events: &[egui::Event]) -> bool {
    let confirmed = crate::text_input::enters_the_ime_owns(events);
    let pressed = events
        .iter()
        .filter(|event| {
            matches!(
                event,
                egui::Event::Key {
                    key: egui::Key::Enter,
                    pressed: true,
                    ..
                }
            )
        })
        .count();
    pressed > confirmed
}

/// The row's one-line reply. True on the frame its Enter sends.
fn reply_field(ui: &mut egui::Ui, draft: &mut String) -> bool {
    let response = ui.add(
        egui::TextEdit::singleline(draft)
            .hint_text(tr("返信を入力して Enter"))
            .font(egui::FontId::proportional(12.0))
            .desired_width(f32::INFINITY),
    );
    if !response.lost_focus() || !ui.input(|input| input.key_pressed(egui::Key::Enter)) {
        return false;
    }
    if ui.input(|input| reply_enter_sends(&input.events)) {
        return true;
    }
    // The Enter confirmed a conversion: the person is still typing.
    response.request_focus();
    false
}
