//! The model picker (change 373): one list for every place a model is
//! chosen — the launch sheet, a Handoff card, and the model menu beside an
//! agent under a tab strip's +. A model is shown by its name with the exact
//! `--model` value beside it, under the section its CLI files it in, and the
//! list is searched by typing; what is typed can also be used as an ID no CLI
//! listed. What the list holds is decided in `src/agents/models.rs`.
//!
//! A child of `src/app.rs`, like `launch_menu.rs`, so that neither of them
//! grows past the module-size band.

use crate::*;

/// The list's width: 「Gemini Carbon (Medium)」 with its ID beside it.
const MODEL_LIST_WIDTH: f32 = 380.0;
/// About ten rows; a longer list scrolls and is searched.
const MODEL_LIST_MAX_HEIGHT: f32 = 304.0;
/// A row that also carries the CLI's description of the model.
const MODEL_ROW_HEIGHT_WITH_DETAIL: f32 = 44.0;
const MODEL_ROW_PADDING: f32 = 8.0;
/// Where the chosen row's check mark sits, kept on every row so the names
/// start at one x.
const MODEL_ROW_GUTTER: f32 = 18.0;

/// What a picker lists and what it knows about the list's state.
pub(crate) struct ModelList<'a> {
    pub(crate) options: &'a [AgentModelOption],
    /// The agent's recently used model IDs, newest first.
    pub(crate) recent: &'a [String],
    /// Whether the lists are being fetched again; `None` where the picker
    /// offers no way to fetch them.
    pub(crate) refreshing: Option<bool>,
}

/// What one frame of a picker did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ModelListOutcome {
    /// The `--model` value chosen; empty for the CLI's own default.
    pub(crate) chosen: Option<String>,
    /// 「モデル一覧を再取得」 was pressed.
    pub(crate) refresh: bool,
}

/// One row's words.
struct ModelRow<'a> {
    label: &'a str,
    /// Drawn in the monospace face at the right; empty for none.
    id: &'a str,
    badge: Option<&'a str>,
    detail: &'a str,
}

/// One text on one line, cut with an ellipsis at `max_width`.
fn one_line(
    ui: &egui::Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(0.0));
    ui.painter().layout_job(job)
}

/// A row of the list: the check mark of the chosen one, the name, a badge,
/// and the ID at the right. The whole row is the button.
fn model_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    row: &ModelRow<'_>,
    selected: bool,
    highlighted: bool,
) -> egui::Response {
    let height = if row.detail.is_empty() {
        CONTROL_HEIGHT
    } else {
        MODEL_ROW_HEIGHT_WITH_DETAIL
    };
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::click(),
    );
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, row.label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let fill = if selected {
        palette.row_selected
    } else if highlighted || response.hovered() {
        palette.control_hovered
    } else {
        Color32::TRANSPARENT
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(RADIUS_CONTROL), fill);
    let line_y = if row.detail.is_empty() {
        rect.center().y
    } else {
        rect.top() + 14.0
    };
    let left = rect.left() + MODEL_ROW_PADDING;
    if selected {
        ui.painter().text(
            egui::pos2(left, line_y),
            egui::Align2::LEFT_CENTER,
            ICON_AVAILABLE,
            egui::FontId::proportional(13.5),
            palette.accent_text,
        );
    }
    let text_left = left + MODEL_ROW_GUTTER;
    let right = rect.right() - MODEL_ROW_PADDING;
    let label = one_line(
        ui,
        row.label,
        egui::FontId::proportional(13.5),
        palette.text_strong,
        right - text_left,
    );
    let mut cursor = text_left + label.size().x;
    ui.painter().galley(
        egui::pos2(text_left, line_y - label.size().y / 2.0),
        label,
        palette.text_strong,
    );
    if let Some(badge) = row.badge {
        let badge = one_line(
            ui,
            badge,
            egui::FontId::proportional(11.5),
            palette.accent_text,
            right - cursor - SPACE_SM,
        );
        let at = egui::pos2(cursor + SPACE_SM, line_y - badge.size().y / 2.0);
        cursor = at.x + badge.size().x;
        ui.painter().galley(at, badge, palette.accent_text);
    }
    // The ID takes what the name left, and is dropped rather than shown as
    // three letters and an ellipsis.
    let id_room = right - cursor - SPACE_MD;
    if !row.id.is_empty() && id_room >= 48.0 {
        let id = one_line(
            ui,
            row.id,
            egui::FontId::monospace(12.0),
            palette.text_muted,
            id_room,
        );
        ui.painter().galley(
            egui::pos2(right - id.size().x, line_y - id.size().y / 2.0),
            id,
            palette.text_muted,
        );
    }
    if !row.detail.is_empty() {
        let detail = one_line(
            ui,
            row.detail,
            egui::FontId::proportional(12.0),
            palette.text_muted,
            right - text_left,
        );
        ui.painter().galley(
            egui::pos2(text_left, rect.top() + 24.0),
            detail,
            palette.text_muted,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A section's heading, in the faint ink of a caption.
fn model_section_heading(ui: &mut egui::Ui, palette: &Palette, title: &str) {
    ui.add_space(SPACE_XS);
    ui.horizontal(|ui| {
        ui.add_space(MODEL_ROW_PADDING);
        ui.label(RichText::new(title).size(11.5).color(palette.text_faint));
    });
}

/// The list itself: a search field, 「既定（CLI に任せる）」, the models under
/// their sections, and what was typed as an ID of its own. `selected` is the
/// value in use (`Some("")` for the CLI's default) and gets the check mark.
/// With `keyboard`, the arrow keys move through the rows and Enter chooses;
/// a submenu leaves those keys to the menu it is part of.
///
/// `id` keeps the typed text for as long as the list stays open.
pub(crate) fn ui_model_list(
    ui: &mut egui::Ui,
    palette: &Palette,
    id: egui::Id,
    list: &ModelList<'_>,
    selected: Option<&str>,
    keyboard: bool,
) -> ModelListOutcome {
    let mut outcome = ModelListOutcome::default();
    ui.set_width(MODEL_LIST_WIDTH);
    ui.spacing_mut().item_spacing.y = 2.0;

    // A list not drawn on the frame before has just been opened: it starts
    // with nothing typed and the keyboard in its search field.
    let frame = ui.ctx().cumulative_frame_nr();
    let (query_id, seen_id, highlight_id) = (id.with("query"), id.with("seen"), id.with("at"));
    let last_seen = ui.data(|data| data.get_temp::<u64>(seen_id));
    ui.data_mut(|data| data.insert_temp(seen_id, frame));
    let just_opened = last_seen.is_none_or(|seen| seen + 1 < frame);
    let mut query = if just_opened {
        String::new()
    } else {
        ui.data(|data| data.get_temp::<String>(query_id))
            .unwrap_or_default()
    };
    let mut highlight = if just_opened {
        None
    } else {
        ui.data(|data| data.get_temp::<Option<usize>>(highlight_id))
            .flatten()
    };

    let search = ui.add(
        egui::TextEdit::singleline(&mut query)
            .hint_text(format!(
                "{ICON_SEARCH}  {}",
                tr("モデルを検索、または ID を入力")
            ))
            .char_limit(MAX_FIELD_STRING_LEN)
            .desired_width(f32::INFINITY),
    );
    if just_opened {
        search.request_focus();
    }
    if search.changed() {
        highlight = None;
    }
    let searching = !query.trim().is_empty();
    let rows = model_picker_rows(list.options, list.recent, &query);
    let typed = model_picker_typed_entry(list.options, &query);
    let cli_default = list.options.iter().find(|option| option.cli_default);

    // What the keyboard walks: the default (not while searching), every
    // model row, then the typed ID.
    let models = rows
        .iter()
        .filter(|row| matches!(row, ModelPickerRow::Model(_)))
        .count();
    let choices = usize::from(!searching) + models + usize::from(typed.is_some());
    let mut moved = false;
    let mut enter = false;
    if keyboard && choices > 0 {
        let (down, up) = ui.input(|input| {
            (
                input.key_pressed(egui::Key::ArrowDown),
                input.key_pressed(egui::Key::ArrowUp),
            )
        });
        if down {
            highlight = Some(highlight.map_or(0, |at| (at + 1).min(choices - 1)));
        } else if up {
            highlight = Some(highlight.map_or(choices - 1, |at| at.saturating_sub(1)));
        }
        moved = down || up;
        enter = search.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        // Enter on what was typed takes the first match, as a search does.
        if enter && highlight.is_none() && searching {
            highlight = Some(0);
        }
    }

    ui.add_space(SPACE_XS);
    let mut at = 0;
    let mut choose = |response: egui::Response, value: &str, at: &mut usize| {
        let highlighted = highlight == Some(*at);
        if highlighted && moved {
            response.scroll_to_me(None);
        }
        if response.clicked() || (highlighted && enter) {
            outcome.chosen = Some(value.to_owned());
        }
        *at += 1;
    };
    egui::ScrollArea::vertical()
        .max_height(MODEL_LIST_MAX_HEIGHT)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if !searching {
                let row = ModelRow {
                    label: tr("既定（CLI に任せる）"),
                    id: cli_default.map_or("", |option| option.id.as_str()),
                    badge: None,
                    detail: "",
                };
                let response = model_row(
                    ui,
                    palette,
                    &row,
                    selected == Some(""),
                    highlight == Some(at),
                );
                choose(response, "", &mut at);
            }
            for row in &rows {
                match row {
                    ModelPickerRow::Header(title) => model_section_heading(ui, palette, title),
                    ModelPickerRow::Model(option) => {
                        let row = ModelRow {
                            label: &option.label,
                            id: if option.id == option.label {
                                ""
                            } else {
                                &option.id
                            },
                            badge: option.cli_default.then(|| tr("CLI の既定")),
                            detail: &option.detail,
                        };
                        let mut response = model_row(
                            ui,
                            palette,
                            &row,
                            selected == Some(option.id.as_str()),
                            highlight == Some(at),
                        );
                        if option.group == MODEL_GROUP_LATEST {
                            response = response.on_hover_text(tf!(
                                "エイリアス「{alias}」で起動します。新しい版が出ると自動で切り替わります。",
                                alias = option.id
                            ));
                        }
                        choose(response, &option.id, &mut at);
                    }
                }
            }
            if let Some(typed) = typed {
                if !rows.is_empty() {
                    model_section_heading(ui, palette, tr("入力した ID"));
                }
                let label = tf!("「{model}」を使う", model = typed);
                let row = ModelRow {
                    label: &label,
                    id: "",
                    badge: None,
                    detail: "",
                };
                let response = model_row(ui, palette, &row, false, highlight == Some(at));
                choose(response, typed, &mut at);
            } else if rows.is_empty() {
                let message = if searching {
                    tr("一致するモデルがありません。")
                } else if list.refreshing == Some(true) {
                    tr("モデル一覧を取得中…")
                } else {
                    tr("モデル一覧を取得できませんでした。ID を入力して指定できます。")
                };
                ui.add_space(SPACE_XS);
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(MODEL_ROW_PADDING);
                    ui.label(RichText::new(message).size(12.5).color(palette.text_muted));
                });
            }
        });

    if let Some(refreshing) = list.refreshing {
        ui.add_space(SPACE_XS);
        hairline(ui, palette);
        ui.horizontal(|ui| {
            if refreshing {
                ui.add_space(MODEL_ROW_PADDING);
                ui.spinner();
                ui.label(
                    RichText::new(tr("モデル一覧を取得中…"))
                        .size(12.5)
                        .color(palette.text_muted),
                );
            } else if menu_item(ui, palette, ICON_REFRESH, tr("モデル一覧を再取得"), false)
                .clicked()
            {
                outcome.refresh = true;
            }
        });
    }

    if outcome.chosen.is_some() {
        ui.close();
    }
    ui.data_mut(|data| {
        data.insert_temp(query_id, query);
        data.insert_temp(highlight_id, highlight);
    });
    outcome
}

/// A model field: a button that names the model in use and opens the list
/// under itself. Returns what the list did; a choice is already in `value`.
pub(crate) fn ui_model_picker(
    ui: &mut egui::Ui,
    palette: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    list: &ModelList<'_>,
    width: f32,
) -> ModelListOutcome {
    let popup = egui::Id::unique(("model-picker", id_salt));
    let chosen = value.trim().to_owned();
    let label = model_picker_selected_label(&chosen, list.options).to_owned();
    let mut atoms = egui::Atoms::new(RichText::new(&label).color(if chosen.is_empty() {
        palette.text
    } else {
        palette.text_strong
    }));
    if !chosen.is_empty() && chosen != label {
        atoms.push_right(
            RichText::new(&chosen)
                .monospace()
                .size(12.0)
                .color(palette.text_muted),
        );
    }
    atoms.push_right(egui::Atom::grow());
    atoms.push_right(
        RichText::new(ICON_DISCLOSURE_OPEN)
            .size(12.0)
            .color(palette.text_muted),
    );
    let button = ui
        .add_sized(
            egui::vec2(width, CONTROL_HEIGHT),
            egui::Button::new(atoms).truncate(),
        )
        .on_hover_text(tr("モデルを選ぶ"));
    paint_button_focus(ui, &button, palette);
    let outcome = egui::Popup::from_toggle_button_response(&button)
        .id(popup)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .align(egui::RectAlign::BOTTOM_START)
        .show(|ui| ui_model_list(ui, palette, popup, list, Some(&chosen), true))
        .map(|shown| shown.inner)
        .unwrap_or_default();
    if let Some(model) = &outcome.chosen {
        *value = model.clone();
    }
    outcome
}
