//! The terminal pane's crumb — group › project › session — and the column
//! opening down to the step a person presses.

use crate::*;

/// One step of the pane's crumb, and where in the column it leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CrumbStep {
    Group(Uuid),
    Project(Uuid),
    Session { project: Uuid, session: Uuid },
}

/// The pane's place, small: the group the project is filed under when it is
/// in one, the project, then the session — each a step the column opens to.
pub(crate) fn session_crumb(
    group: Option<(Uuid, &str)>,
    project: (Uuid, &str),
    session: (Uuid, &str),
) -> Vec<(CrumbStep, String)> {
    let mut steps = Vec::with_capacity(3);
    if let Some((id, name)) = group {
        steps.push((CrumbStep::Group(id), name.to_owned()));
    }
    steps.push((CrumbStep::Project(project.0), project.1.to_owned()));
    steps.push((
        CrumbStep::Session {
            project: project.0,
            session: session.0,
        },
        session.1.to_owned(),
    ));
    steps
}

/// What each step may take of `room`: a short name all of its own, the long
/// ones an equal part of the rest.
pub(crate) fn crumb_widths(wanted: &[f32], room: f32) -> Vec<f32> {
    let mut narrowest: Vec<usize> = (0..wanted.len()).collect();
    narrowest.sort_by(|a, b| wanted[*a].total_cmp(&wanted[*b]));
    let mut widths = vec![0.0; wanted.len()];
    let mut left = room.max(0.0);
    for (taken, step) in narrowest.into_iter().enumerate() {
        widths[step] = wanted[step].min(left / (wanted.len() - taken) as f32);
        left -= widths[step];
    }
    widths
}

/// The crumb drawn small and muted, its steps parted by a caret and cut short
/// to stay in the row. A step reads as a link on hover; the one pressed is
/// returned.
pub(crate) fn session_crumb_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    crumb: &[(CrumbStep, String)],
) -> Option<CrumbStep> {
    let mut pressed = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_XS;
        let wanted: Vec<f32> = crumb
            .iter()
            .map(|(_, name)| text_width(ui, name, 11.5).ceil())
            .collect();
        let caret = text_width(ui, ICON_DISCLOSURE_CLOSED, 11.5) + 2.0 * SPACE_XS;
        let carets = caret * crumb.len().saturating_sub(1) as f32;
        let widths = crumb_widths(&wanted, ui.available_width() - SPACE_SM - carets);
        for (at, (step, name)) in crumb.iter().enumerate() {
            if at > 0 {
                ui.label(
                    RichText::new(ICON_DISCLOSURE_CLOSED)
                        .size(11.5)
                        .color(palette.text_faint),
                );
            }
            let hovered_id = ui.scope_id().with(("session-crumb", at));
            let hovered = ui
                .ctx()
                .data(|d| d.get_temp::<bool>(hovered_id))
                .unwrap_or(false);
            let mut text = RichText::new(name).size(11.5).color(if hovered {
                palette.text
            } else {
                palette.text_muted
            });
            if hovered {
                text = text.underline();
            }
            let label = egui::Label::new(text)
                .selectable(false)
                .sense(egui::Sense::click());
            let response = capped(ui, widths[at], label).on_hover_text(match step {
                CrumbStep::Group(_) => tr("グループを開いて表示"),
                CrumbStep::Project(_) => tr("プロジェクトを開いて表示"),
                CrumbStep::Session { .. } => tr("左の列でセッションを表示"),
            });
            ui.ctx()
                .data_mut(|d| d.insert_temp(hovered_id, response.hovered()));
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                pressed = Some(*step);
            }
        }
    });
    pressed
}

impl OperonApp {
    /// A project heading in the column: the current project's is outlined as
    /// a chosen card — not the selection fill and rule, which stay the
    /// session row's — so where you are reads even with it folded; and the
    /// heading a crumb step asked for is scrolled to.
    pub(crate) fn mark_column_heading(
        &self,
        ui: &egui::Ui,
        heading: egui::Rect,
        selected: bool,
        project: Uuid,
    ) {
        if selected {
            ui.painter().rect_stroke(
                heading,
                egui::CornerRadius::same(RADIUS_CARD),
                egui::Stroke::new(1.0_f32, self.store.theme.palette().border),
                egui::StrokeKind::Inside,
            );
        }
        self.reveal_here(ui, heading, project);
    }

    /// Scrolls the column to the heading `rect` when it is what was asked for.
    pub(crate) fn reveal_here(&self, ui: &egui::Ui, rect: egui::Rect, id: Uuid) {
        if self.column_reveal == Some(id) {
            ui.scroll_to_rect(rect, Some(egui::Align::Center));
        }
    }

    /// Scrolls the column until the session row `rect` is at its top, when it
    /// is the row asked for (change 461). A row near the column's end gets
    /// there only with room below it, so `floor` is moved a whole view down
    /// from it, and kept there until another row is asked for: taking the room
    /// back would scroll the column by itself.
    pub(crate) fn reveal_row(
        &mut self,
        ui: &egui::Ui,
        rect: egui::Rect,
        session: Uuid,
        floor: &mut f32,
    ) {
        if self.column_reveal == Some(session) {
            ui.scroll_to_rect(rect, Some(egui::Align::TOP));
            self.column_top_session = Some(session);
        }
        if self.column_top_session == Some(session) {
            *floor = rect.top() + ui.clip_rect().height();
        }
    }

    /// The pane's crumb for `session`; a pressed step opens the column to it.
    pub(crate) fn ui_session_crumb(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        session: &Session,
        project_name: &str,
        title: &str,
    ) {
        let group = self
            .project_group(session.project_id)
            .map(|group| (group.id, group.name.clone()));
        let crumb = session_crumb(
            group.as_ref().map(|(id, name)| (*id, name.as_str())),
            (session.project_id, project_name),
            (session.id, title),
        );
        match session_crumb_row(ui, palette, &crumb) {
            Some(CrumbStep::Session { session, .. }) => self.reveal_session_in_column(session),
            Some(step) => self.reveal_in_column(step),
            None => {}
        }
    }

    /// The group a project is filed under, if any.
    pub(crate) fn project_group(&self, project: Uuid) -> Option<&ProjectGroup> {
        self.session_arrangement
            .groups
            .iter()
            .find(|group| group.projects.contains(&project))
    }

    /// Opens the column down to `step` and scrolls it there on the next
    /// draw: the group a project is in, and the project itself when the step
    /// is the project or one of its sessions. Nothing folds back up.
    pub(crate) fn reveal_in_column(&mut self, step: CrumbStep) {
        let (project, target) = match step {
            CrumbStep::Group(group) => (None, group),
            CrumbStep::Project(project) => (Some(project), project),
            CrumbStep::Session { project, session } => (Some(project), session),
        };
        let mut arrangement = self.session_arrangement.clone();
        let group = match step {
            CrumbStep::Group(group) => Some(group),
            _ => project.and_then(|project| self.project_group(project).map(|group| group.id)),
        };
        if let Some(group) = arrangement
            .groups
            .iter_mut()
            .find(|candidate| Some(candidate.id) == group)
        {
            group.folded = false;
        }
        if let Some(project) = project {
            if !arrangement.unfolded.contains(&project) {
                arrangement.unfolded.push(project);
            }
        }
        if arrangement != self.session_arrangement {
            self.commit_session_arrangement(arrangement);
        }
        self.column_reveal = Some(target);
    }
}
