use crate::prelude::*;
use crate::*;

/// The geometry every widget in the app inherits: one control height, one
/// button padding, one type scale. Set on the context rather than at the call
/// sites, because a control that picks its own height is exactly what makes a
/// row of them read as a row of accidents.
///
/// egui's defaults are drawn for a debug inspector — 12.5px body text, 2px of
/// vertical button padding, a scrollbar that takes a column of its own. None of
/// those are wrong there and all of them are wrong here.
pub(crate) fn apply_interface_metrics(ctx: &egui::Context) {
    use egui::{FontFamily, FontId, TextStyle};

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size = egui::vec2(28.0, CONTROL_HEIGHT);
        style.spacing.indent = SPACE_LG;
        style.spacing.icon_width = 16.0;
        style.spacing.icon_width_inner = 9.0;
        style.spacing.icon_spacing = SPACE_SM;
        style.spacing.menu_margin = egui::Margin::same(6);
        style.spacing.window_margin = egui::Margin::same(16);
        style.spacing.combo_width = 160.0;
        style.spacing.text_edit_width = 320.0;
        style.spacing.tooltip_width = 420.0;
        // A scrollbar that reserves a column of its own puts a moving edge on
        // the right of every list. Floating it keeps the column still.
        style.spacing.scroll.floating = true;
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating_allocated_width = 0.0;
        // The disclosure triangles in the project tree and the settings page
        // are not buttons, so they do not get a button's frame or its rule.
        style.visuals.collapsing_header_frame = false;
        // egui 0.37 raised the default from 1/12s to 0.2s; the app keeps 0.31's
        // pace for disclosures and scroll jumps (change 295).
        style.animation_time = 1.0 / 12.0;
        style.visuals.indent_has_left_vline = false;
        // The scale `DESIGN.md` documents. egui only carries five slots, so the
        // rest of the scale is named at the call site through `RichText::size`.
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(20.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(13.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(12.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(MONOSPACE_SIZE, FontFamily::Monospace),
            ),
        ]
        .into();
    });
    ctx.add_widget_theme::<egui::widget_style::ButtonStyle>(ButtonTextAtButtonSize);
}

/// egui's own look for every button, except the size of its text. egui 0.37's
/// default button theme sets a plain label in `TextStyle::Body`, so every
/// button would grow from the 13.5px `DESIGN.md` gives `Button` to the 14px of
/// `Body`. The theme API is behind egui's `experimental` feature, the only way
/// to put this in one place rather than on each call site (change 295).
struct ButtonTextAtButtonSize;

impl egui::theme::StyleProvider<egui::widget_style::ButtonStyle> for ButtonTextAtButtonSize {
    fn style(
        &mut self,
        args: &egui::widget_style::StyleArgs<'_>,
    ) -> egui::widget_style::ButtonStyle {
        let mut style: egui::widget_style::ButtonStyle = egui::theme::DefaultStyle.style(args);
        let text = &mut style.atom_layout.text_style;
        *text =
            egui::widget_style::TextVisuals::new(args.style, egui::TextStyle::Button, text.color);
        style
    }
}

/// The surface a group of related things sits on. One radius, one hairline, one
/// padding — a card is one object, and the only thing a call site chooses is
/// what goes inside it.
pub(crate) fn card_frame(palette: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.raised)
        .stroke(egui::Stroke::new(1.0_f32, palette.border_subtle))
        .corner_radius(egui::CornerRadius::same(RADIUS_CARD))
        .inner_margin(egui::Margin::same(14))
}

/// A card as wide as its column: what the parts of a page are listed in.
pub(crate) fn wide_card<R>(
    ui: &mut egui::Ui,
    palette: &Palette,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    card_frame(palette)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui)
        })
        .inner
}

/// The name over one part of a page: the `section` level of the type scale.
pub(crate) fn section_title(ui: &mut egui::Ui, palette: &Palette, title: &str) {
    ui.label(
        RichText::new(title)
            .size(15.0)
            .strong()
            .color(palette.text_strong),
    );
}

/// One point of a list: the mark a rendered document gives a point, then the
/// words, whose second line starts under the first (change 430).
pub(crate) fn list_point(ui: &mut egui::Ui, palette: &Palette, words: &str, size: f32) {
    ui.horizontal_top(|ui| {
        ui.label(RichText::new("•").size(size).color(palette.accent_soft));
        let words = RichText::new(words).size(size).color(palette.text_muted);
        ui.add(egui::Label::new(words).wrap());
    });
}

/// The first lines of a script the repository carries, as they would run. Shown
/// before either script is approved, and it says when there is more of the file
/// than is on the screen.
pub(crate) fn script_preview(ui: &mut egui::Ui, palette: &Palette, script: &SetupScript) {
    egui::Frame::new()
        .fill(palette.inset)
        .stroke(egui::Stroke::new(1.0_f32, palette.border_subtle))
        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(egui::Margin::same(SPACE_SM as i8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            for line in &script.preview {
                ui.add(egui::Label::new(RichText::new(line).monospace()).wrap());
            }
            if script.total_lines > script.preview.len() {
                ui.label(
                    RichText::new(tf!("… 全 {p0} 行", p0 = script.total_lines))
                        .small()
                        .color(palette.text_muted),
                );
            }
        });
}

/// A card that is itself the way into the thing it describes. A list row whose
/// only target is one small glyph at the far right makes a person aim at
/// something they cannot see from the name they just read, so the whole surface
/// takes the click and marks itself with the hover outline.
///
/// `UiBuilder::sense` is what makes that safe: it registers this row's rect
/// *behind* everything drawn inside it, so the buttons on the row still take
/// their own clicks. An `ui.interact` over the finished card would sit on top
/// of them and swallow every one.
///
/// Text selection is off inside a card like this. egui's labels sense a click
/// and a drag so their text can be selected, and a row is mostly labels — left
/// on, the title and the branch name would be the two places on the row where
/// tapping it does nothing.
pub(crate) fn clickable_card<R>(
    ui: &mut egui::Ui,
    palette: &Palette,
    id_salt: impl egui::AsIdSalt,
    clickable: bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let scope = ui.scope_builder(
        egui::UiBuilder::new().id_salt(id_salt).sense(if clickable {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        }),
        |ui| {
            let hovered = clickable && ui.response().hovered();
            card_frame(palette)
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    if hovered {
                        palette.border
                    } else {
                        palette.border_subtle
                    },
                ))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if clickable {
                        ui.style_mut().interaction.selectable_labels = false;
                    }
                    add_contents(ui)
                })
                .inner
        },
    );
    let response = if clickable {
        scope
            .response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        scope.response
    };
    if clickable {
        // Standard buttons take egui's `active` style while focused, which
        // already carries the strong outline. A custom row paints its own
        // frame, so it says the same thing by hand, or keyboard focus lands
        // on it invisibly.
        if let Some(stroke) = focus_stroke(response.has_focus(), palette) {
            ui.painter().rect_stroke(
                response.rect,
                egui::CornerRadius::same(RADIUS_CARD),
                stroke,
                egui::StrokeKind::Outside,
            );
        }
    }
    egui::InnerResponse::new(scope.inner, response)
}

/// The mark keyboard focus leaves on a custom-drawn row or card, or nothing.
///
/// A pure decision so the contrast test can pin the ink and a unit test can
/// pin both arms: `Some` while focused, `None` otherwise.
pub(crate) fn focus_stroke(has_focus: bool, palette: &Palette) -> Option<egui::Stroke> {
    has_focus.then(|| egui::Stroke::new(1.0_f32, palette.border_strong))
}

/// The keyboard focus mark on a button: the same 1px ring at `RADIUS_CONTROL`
/// for every button, painted only while the button holds focus. It adds an
/// outline and nothing else, so the fill the button is drawn with stays as it is.
pub(crate) fn paint_button_focus(ui: &egui::Ui, response: &egui::Response, palette: &Palette) {
    if let Some(stroke) = focus_stroke(response.has_focus(), palette) {
        ui.painter().rect_stroke(
            response.rect,
            egui::CornerRadius::same(RADIUS_CONTROL),
            stroke,
            egui::StrokeKind::Inside,
        );
    }
}

/// What a status means, rather than what it looks like. Naming the meaning
/// here keeps this function free of any theme: the palette in force when the
/// chip is drawn decides whether "needs you" is amber or ochre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatusTone {
    /// On its way somewhere, with nothing to do about it yet.
    Info,
    /// Doing work right now.
    Running,
    /// Finished its turn and ready for the next request.
    Idle,
    /// Waiting on the person reading the screen.
    Attention,
    /// Ended badly.
    Failed,
    /// Over, and nothing came of it either way.
    Neutral,
    /// Picked up from a terminal this app did not start, or stopped by hand.
    Recovered,
}

/// A path as a person writes it rather than as the filesystem stores it. Every
/// path in this app is under the home directory, so spelling that prefix out on
/// every row spends the width that the part telling two projects apart needs.
/// Caches `$HOME` lookup once so per-frame labels avoid probing user dirs.
pub(crate) fn friendly_path(path: &Path) -> String {
    static HOME: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    let home =
        HOME.get_or_init(|| directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf()));
    match home
        .as_deref()
        .and_then(|home| path.strip_prefix(home).ok())
    {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// The 1px rule that separates two bands of content. Thinner and quieter than
/// egui's own separator, which is drawn for a debug panel.
pub(crate) fn hairline(ui: &mut egui::Ui, palette: &Palette) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, palette.border_subtle);
}

/// Paints a horizontal splitter divider line and a centered pill grip handle.
pub(crate) fn paint_splitter_h(ui: &egui::Ui, rect: egui::Rect, palette: &Palette, active: bool) {
    let center_y = rect.center().y;
    let line_stroke = egui::Stroke::new(
        1.0_f32,
        if active {
            palette.accent
        } else {
            palette.border_subtle
        },
    );
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), center_y),
            egui::pos2(rect.right(), center_y),
        ],
        line_stroke,
    );
    const GRIP_W: f32 = 32.0;
    const GRIP_H: f32 = 4.0;
    let grip_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(GRIP_W, GRIP_H));
    let grip_fill = if active {
        palette.accent
    } else {
        palette.border
    };
    ui.painter()
        .rect_filled(grip_rect, egui::CornerRadius::same(2), grip_fill);
}

/// Paints a vertical splitter divider line and a centered pill grip handle.
pub(crate) fn paint_splitter_v(ui: &egui::Ui, rect: egui::Rect, palette: &Palette, active: bool) {
    let center_x = rect.center().x;
    let line_stroke = egui::Stroke::new(
        1.0_f32,
        if active {
            palette.accent
        } else {
            palette.border_subtle
        },
    );
    ui.painter().line_segment(
        [
            egui::pos2(center_x, rect.top()),
            egui::pos2(center_x, rect.bottom()),
        ],
        line_stroke,
    );
    const GRIP_W: f32 = 4.0;
    const GRIP_H: f32 = 32.0;
    let grip_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(GRIP_W, GRIP_H));
    let grip_fill = if active {
        palette.accent
    } else {
        palette.border
    };
    ui.painter()
        .rect_filled(grip_rect, egui::CornerRadius::same(2), grip_fill);
}

/// How wide a page draws itself inside the window it was given.
///
/// The page takes the window less a gutter each side. A window somebody dragged
/// wider was dragged wider to hold more — a column of a fixed width answers that
/// by growing its own margins, which is the app declining to use the screen it
/// was handed. Nothing on these pages is prose read line after line: they are
/// cards, rows, and counts, and each of those reads better with room than
/// squeezed against its neighbour.
///
/// The gutter is a fraction of a narrow window rather than a constant, because
/// 26px off each side of a 400px window is a page that is mostly margin.
pub(crate) fn page_column_width(available_width: f32) -> f32 {
    let gutter = PAGE_GUTTER.min(available_width * 0.04).max(0.0);
    (available_width - gutter * 2.0).max(0.0)
}

/// One open tab, a session's or a file's: a row of `contents` on the fill that
/// says which tab is shown, with the accent under that one. The row is compact
/// (change 273): 4px between its parts and a 24px line, which with the margin
/// is the 28px strip.
pub(crate) fn tab_frame(
    ui: &mut egui::Ui,
    palette: &Palette,
    active: bool,
    contents: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let response = egui::Frame::new()
        .fill(if active {
            palette.row_selected
        } else {
            palette.card
        })
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = SPACE_XS;
            ui.spacing_mut().interact_size.y = CONTROL_HEIGHT_SMALL;
            ui.spacing_mut().button_padding = egui::Vec2::ZERO;
            ui.horizontal(contents);
        })
        .response;
    if active {
        paint_tab_mark(ui, response.rect, palette);
    }
    response
}

/// The accent line under the tab that is shown.
pub(crate) fn paint_tab_mark(ui: &egui::Ui, tab: egui::Rect, palette: &Palette) {
    ui.painter().hline(
        tab.x_range(),
        tab.bottom() - 1.0,
        egui::Stroke::new(2.0_f32, palette.accent),
    );
}

/// The accent line at the left of the row whose page is shown.
pub(crate) fn paint_row_mark(ui: &egui::Ui, row: egui::Rect, palette: &Palette) {
    ui.painter().vline(
        row.left() + 1.0,
        egui::Rangef::new(row.top() + 2.0, row.bottom() - 2.0),
        egui::Stroke::new(2.0_f32, palette.accent),
    );
}

/// What `editor_frame` takes of the height it is given: its margin and its
/// outline, above and below.
pub(crate) const EDITOR_FRAME: f32 = SPACE_XS * 2.0 + 2.0;

/// The pane width from which a document's views and its actions fit on one row
/// in every language.
pub(crate) const EDITOR_BAR_ONE_ROW: f32 = 960.0;

/// The surface a file's text is shown on, being edited, read, or annotated.
pub(crate) fn editor_frame(palette: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.inset)
        .stroke(egui::Stroke::new(1.0_f32, palette.border_subtle))
        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(egui::Margin::same(SPACE_XS as i8))
}

/// The page's column as a surface of its own, for a page whose parts scroll by
/// themselves: the gutter is the one every other page has.
pub(crate) fn page_column(ui: &mut egui::Ui, id_salt: &str) -> egui::Ui {
    let page = ui.available_rect_before_wrap();
    let gutter = (page.width() - page_column_width(page.width())) / 2.0;
    ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id_salt)
            .max_rect(page.shrink2(egui::vec2(gutter, 0.0)))
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    )
}

/// A page's own header: what this page is, on the left, and what a person can
/// do to it, on the right, on one baseline. Every page uses it, so no page has
/// to invent where its title goes or how far the content below it starts.
pub(crate) fn page_header(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    subtitle: Option<&str>,
    actions: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            // The page's title (change 320): the `title` level, with room
            // between it and the toolbar's rule.
            ui.add_space(SPACE_SM);
            ui.label(
                RichText::new(title)
                    .size(24.0)
                    .strong()
                    .color(palette.text_strong),
            );
            if let Some(subtitle) = subtitle {
                ui.label(RichText::new(subtitle).size(12.5).color(palette.text_muted));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
    });
    ui.add_space(SPACE_MD);
    hairline(ui, palette);
    ui.add_space(SPACE_LG);
}

/// The filled button: 「新しいセッション」 in the toolbar, and the one that
/// answers a dialog (change 430). A page has none of its own. The toolbar's is on
/// the screen with every page, and two filled buttons are two things claiming
/// to be the answer.
pub(crate) fn primary_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: &str,
    label: &str,
) -> egui::Response {
    let response = ui.add(
        egui::Button::new(
            RichText::new(format!("{icon}  {label}"))
                .strong()
                .color(palette.on_accent),
        )
        .fill(palette.accent)
        .stroke(egui::Stroke::NONE)
        .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
    );
    paint_button_focus(ui, &response, palette);
    response
}

/// Transient CLI filter slots: known vendors first, all other commands last.
pub(crate) fn session_agent_filter_index(agent: &str) -> usize {
    match agent {
        "codex" => 0,
        "claude" => 1,
        "gemini" => 2,
        "opencode" => 3,
        "grok" => 4,
        _ => 5,
    }
}

/// One status group as a sidebar filter tile (change 252): the group's mark in
/// its status colour, its word, and how many sessions choosing it would show.
///
/// A hairline at rest and a fill under the pointer, like every other control;
/// chosen, it takes a wash of its own status colour, so the tile and the rows
/// it leaves share a colour. A zero count draws faint but stays clickable — it
/// is still a true answer to "what would this show".
pub(crate) fn status_filter_tile(
    ui: &mut egui::Ui,
    palette: &Palette,
    group: SessionStatusGroup,
    count: usize,
    selected: bool,
    width: f32,
) -> egui::Response {
    let label = tr(group.message_id());
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, CONTROL_HEIGHT), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let tone = palette.status(group.tone());
        let quiet = count == 0 && !selected;
        let fill = if selected {
            tone.gamma_multiply(0.14)
        } else if response.hovered() {
            palette.control_hovered
        } else {
            Color32::TRANSPARENT
        };
        let edge = if selected {
            tone.gamma_multiply(0.6)
        } else {
            palette.border_subtle
        };
        let painter = ui.painter();
        painter.rect(
            rect,
            egui::CornerRadius::same(RADIUS_CONTROL),
            fill,
            egui::Stroke::new(1.0_f32, edge),
            egui::StrokeKind::Inside,
        );
        // The glyph the sidebar's rows and project counts already use for the
        // group, so a tile and the rows it leaves carry the same mark.
        let mark = painter.text(
            egui::pos2(rect.left() + SPACE_SM, rect.center().y),
            egui::Align2::LEFT_CENTER,
            group.icon(),
            egui::FontId::proportional(13.5),
            if quiet { palette.text_faint } else { tone },
        );
        let count_ink = if selected { tone } else { palette.text_faint };
        let count = painter.layout_no_wrap(
            count.to_string(),
            egui::FontId::proportional(12.0),
            count_ink,
        );
        let count_at = egui::pos2(
            rect.right() - SPACE_SM - count.size().x,
            rect.center().y - count.size().y / 2.0,
        );
        let ink = if selected {
            palette.text_strong
        } else if quiet {
            palette.text_faint
        } else {
            palette.text
        };
        let word_left = mark.right() + SPACE_XS;
        let mut job = egui::text::LayoutJob::simple_singleline(
            label.to_owned(),
            egui::FontId::proportional(12.5),
            ink,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(
            (count_at.x - SPACE_XS - word_left).max(0.0),
        );
        let word = ui.fonts_mut(|fonts| fonts.layout_job(job));
        painter.galley(
            egui::pos2(word_left, rect.center().y - word.size().y / 2.0),
            word,
            ink,
        );
        painter.galley(count_at, count, count_ink);
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label)
    });
    paint_button_focus(ui, &response, palette);
    response
}

/// One CLI choice in the sidebar's CLI segment (change 252): the official mark
/// alone, or `glyph` for the slot that has none, with `label` on hover and as
/// its accessible name. `faded` is set while some other CLI is chosen, so what
/// the column is narrowed to reads from the marks that keep their colour.
pub(crate) fn agent_filter_toggle(
    ui: &mut egui::Ui,
    palette: &Palette,
    label: &str,
    agent: Option<&str>,
    glyph: &str,
    selected: bool,
    faded: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(CONTROL_HEIGHT, CONTROL_HEIGHT_SMALL),
        egui::Sense::click(),
    );
    if ui.is_rect_visible(rect) {
        let corner = egui::CornerRadius::same(RADIUS_CONTROL);
        if selected {
            ui.painter().rect(
                rect,
                corner,
                palette.control_active,
                egui::Stroke::new(1.0_f32, palette.border),
                egui::StrokeKind::Inside,
            );
        } else if response.hovered() {
            ui.painter()
                .rect_filled(rect, corner, palette.control_hovered);
        }
        let mut mark = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        if faded && !selected && !response.hovered() {
            mark.multiply_opacity(0.4);
        }
        match agent.and_then(|agent| agent_icon_texture(ui.ctx(), agent)) {
            Some(texture) => egui::Image::new((texture.id(), egui::Vec2::splat(AGENT_FILTER_MARK)))
                .paint_at(
                    &mark,
                    egui::Rect::from_center_size(
                        rect.center(),
                        egui::Vec2::splat(AGENT_FILTER_MARK),
                    ),
                ),
            None => {
                mark.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    glyph,
                    egui::FontId::proportional(14.0),
                    if selected {
                        palette.text_strong
                    } else {
                        palette.text_muted
                    },
                );
            }
        }
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label)
    });
    paint_button_focus(ui, &response, palette);
    response.on_hover_text(label)
}

/// Everything that is not the primary action: a hairline at rest, a fill under
/// the pointer. This is the app's ordinary button and it is what `ui.button`
/// already draws, wrapped only to hold the shared height.
pub(crate) fn secondary_button(ui: &mut egui::Ui, label: impl Into<String>) -> egui::Response {
    ui.add(egui::Button::new(label.into()).min_size(egui::vec2(0.0, CONTROL_HEIGHT)))
}

/// The button that deletes or stops something, in the confirmation that asks
/// first (change 430). An outline in the danger ink rather than a red fill:
/// `accent` stays the one fill on the screen, so nothing dangerous is ever the
/// loudest thing to press. A verb that sits in a row and confirms elsewhere is
/// `verb_button`.
pub(crate) fn danger_button(ui: &mut egui::Ui, palette: &Palette, label: &str) -> egui::Response {
    let response = ui.add(
        egui::Button::new(RichText::new(label).color(palette.danger))
            .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
    );
    paint_button_focus(ui, &response, palette);
    response
}

/// The question a page asks before it deletes something, right under the thing
/// it is about (change 430). `true` is the deed, `false` is キャンセル, `None`
/// is no answer yet. A question that stops everything else is a dialog
/// (`src/ui/dialog.rs`); both keep the way out on the left.
pub(crate) fn delete_question(
    ui: &mut egui::Ui,
    palette: &Palette,
    question: &str,
    detail: &str,
    deed: &str,
) -> Option<bool> {
    card_frame(palette)
        .stroke(egui::Stroke::new(1.0_f32, palette.danger))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add(
                egui::Label::new(RichText::new(question).strong().color(palette.text_strong))
                    .wrap(),
            );
            ui.add(
                egui::Label::new(RichText::new(detail).size(12.5).color(palette.text_muted)).wrap(),
            );
            ui.add_space(SPACE_XS);
            ui.horizontal_wrapped(|ui| {
                let keep = secondary_button(ui, tr("キャンセル")).clicked();
                let delete = danger_button(ui, palette, deed).clicked();
                (keep || delete).then_some(delete)
            })
            .inner
        })
        .inner
}

/// The quietest control there is: wording alone until the pointer reaches it.
/// For the actions that belong beside a heading rather than under it.
pub(crate) fn quiet_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    label: impl Into<String>,
) -> egui::Response {
    let response = ui.add(
        egui::Button::new(RichText::new(label.into()).color(palette.link))
            .stroke(egui::Stroke::NONE)
            .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
    );
    paint_button_focus(ui, &response, palette);
    response
}

/// How far the words of a quiet button stand in from its edge. A button without
/// its outline keeps the margin the outline would have taken a pixel of.
fn quiet_inset(ui: &egui::Ui) -> f32 {
    ui.spacing().button_padding.x - ui.visuals().widgets.inactive.bg_stroke.width
}

/// The way back from a page that stands where the terminals were. Its words
/// start at the page's left edge: a quiet button's padding pushed them in, past
/// the title under them. The button hangs over the gutter in a surface of its
/// own, so the page still starts where it did: a row that reached out there
/// took everything after it along.
pub(crate) fn back_button(ui: &mut egui::Ui, palette: &Palette, label: &str) -> egui::Response {
    let (row, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), CONTROL_HEIGHT),
        egui::Sense::hover(),
    );
    let inset = quiet_inset(ui);
    let mut hanging = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row.with_min_x(row.left() - inset))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    quiet_button(&mut hanging, palette, format!("{ICON_BACK}  {label}"))
}

/// A quiet button at the end of a row laid out from the right. Its words end
/// where the cards under the row end, as those of `back_button` start where the
/// page does.
pub(crate) fn trailing_quiet_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    label: impl Into<String>,
) -> egui::Response {
    let inset = quiet_inset(ui);
    let row = ui.available_rect_before_wrap();
    let mut hanging = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row.with_max_x(row.right() + inset))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    let response = quiet_button(&mut hanging, palette, label);
    ui.advance_cursor_after_rect(response.rect.with_max_x(row.right()));
    response
}

/// Draws a check box or a radio button (`add`). An empty one is nothing but its
/// edge, so the edge takes `border`; the hairline around a button at rest was
/// close to invisible on paper (change 430).
pub(crate) fn choice_mark(
    ui: &mut egui::Ui,
    palette: &Palette,
    add: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> egui::Response {
    let resting = ui.visuals().widgets.inactive.bg_stroke;
    ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, palette.border);
    let response = add(ui);
    ui.visuals_mut().widgets.inactive.bg_stroke = resting;
    response
}

/// A file in a narrow list: its name, then the folder in a quieter ink, so what
/// a long path loses is the folder and not the name (change 430).
pub(crate) fn path_label(
    ui: &egui::Ui,
    palette: &Palette,
    path: &str,
    selected: bool,
) -> egui::text::LayoutJob {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let (ink, quiet) = if selected {
        (palette.selected_ink(), palette.selected_secondary_ink())
    } else {
        (palette.text, palette.text_muted)
    };
    let mut job = egui::text::LayoutJob::default();
    RichText::new(name).size(13.5).color(ink).append_to(
        &mut job,
        ui.style(),
        egui::FontSelection::Default,
        egui::Align::Center,
    );
    if !folder.is_empty() {
        RichText::new(format!("  {folder}"))
            .size(12.0)
            .color(quiet)
            .append_to(
                &mut job,
                ui.style(),
                egui::FontSelection::Default,
                egui::Align::Center,
            );
    }
    job
}

/// A one-line label cut short at `width` rather than at whatever is left, for a
/// row that has more than one to fit.
pub(crate) fn capped_label(
    ui: &mut egui::Ui,
    width: f32,
    label: impl Into<egui::WidgetText>,
) -> egui::Response {
    capped(ui, width, egui::Label::new(label))
}

/// The same for a label that is more than its words: one to click or drag.
pub(crate) fn capped(ui: &mut egui::Ui, width: f32, label: egui::Label) -> egui::Response {
    ui.scope(|ui| {
        ui.set_max_width(width.max(0.0));
        ui.add(label.truncate())
    })
    .inner
}

/// A path on one line no wider than `width`. What a narrow place loses is the
/// outer folders and not the file's own name; the whole path is on hover.
pub(crate) fn capped_path(
    ui: &mut egui::Ui,
    width: f32,
    path: &str,
    size: f32,
    ink: Color32,
) -> egui::Response {
    let mut shown = path.to_owned();
    let mut rest = path;
    while text_width(ui, &shown, size) > width {
        let Some((_, inner)) = rest.split_once('/') else {
            break;
        };
        rest = inner;
        shown = format!("…/{rest}");
    }
    let whole = shown == path;
    let label = egui::Label::new(RichText::new(shown).size(size).color(ink))
        .show_tooltip_when_elided(whole);
    let response = capped(ui, width, label);
    if whole {
        response
    } else {
        response.on_hover_text(path)
    }
}

/// In a row that wraps: takes the next line when `width` does not fit in what is
/// left of this one, so a name and the control it names are never parted.
/// Returns whether it did.
pub(crate) fn keep_together(ui: &mut egui::Ui, width: f32) -> bool {
    let breaks = ui.available_size_before_wrap().x < width;
    if breaks {
        ui.end_row();
    }
    breaks
}

/// One row whose `actions` keep the right end while `title`, laid out in what
/// is left, is what a narrow row cuts short.
pub(crate) fn title_row<R>(
    ui: &mut egui::Ui,
    actions: impl FnOnce(&mut egui::Ui) -> R,
    title: impl FnOnce(&mut egui::Ui),
) -> R {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let result = actions(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), title);
            result
        })
        .inner
    })
    .inner
}

/// A heading with what can be done about it at the row's right end. Where the
/// two do not fit beside each other the actions take the row under it: a
/// heading is not broken to make room for a button.
pub(crate) fn heading_row<R>(
    ui: &mut egui::Ui,
    palette: &Palette,
    heading: &str,
    labels: &[&str],
    beside: impl FnOnce(&mut egui::Ui),
    actions: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let gap = ui.spacing().item_spacing.x;
    let buttons: f32 = labels
        .iter()
        .map(|label| gap + button_width(ui, label))
        .sum();
    let title = |ui: &mut egui::Ui| {
        ui.with_layout(
            egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
            |ui| {
                section_title(ui, palette, heading);
                beside(ui);
            },
        );
    };
    if text_width(ui, heading, 15.0) + buttons <= ui.available_width() {
        title_row(ui, actions, title)
    } else {
        ui.horizontal(title);
        title_row(ui, actions, |_| {})
    }
}

/// The row over a list read from disk, Git or GitHub: `leading` at the left,
/// 「更新」 at the right end. Returns whether that was pressed. Each tab used to
/// put the button somewhere else (change 430).
pub(crate) fn refresh_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    leading: impl FnOnce(&mut egui::Ui),
) -> bool {
    title_row(
        ui,
        |ui| icon_button(ui, palette, ICON_REFRESH, tr("更新")).clicked(),
        leading,
    )
}

/// An entry of a right-click or + menu (change 331): its icon, then its word,
/// so what it does is seen before it is read. The icon is an atom of its own
/// and every Phosphor glyph has the same advance, so the words of one menu
/// start at one x. `danger` draws both in `palette.danger`, for the entry that
/// removes something.
pub(crate) fn menu_item(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: &str,
    label: &str,
    danger: bool,
) -> egui::Response {
    let ink = if danger { palette.danger } else { palette.link };
    let response = ui.add(
        egui::Button::new(menu_item_text(icon, label, ink))
            .stroke(egui::Stroke::NONE)
            .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
    );
    paint_button_focus(ui, &response, palette);
    response
}

/// How tall a `pick_row` with a second line is.
const PICK_ROW_HEIGHT_WITH_DETAIL: f32 = 44.0;
/// Where the check mark of the row in use sits, kept on every row of its list so
/// the labels start at one x.
const PICK_ROW_GUTTER: f32 = 18.0;

/// One row of a list something is picked from: the model picker (change 373)
/// and the ⌘K palette (change 430).
pub(crate) struct PickRow<'a> {
    pub(crate) label: &'a str,
    pub(crate) badge: Option<&'a str>,
    /// At the right end: a model's ID, a key. Empty for none.
    pub(crate) aside: &'a str,
    pub(crate) aside_mono: bool,
    /// On a line of its own under the label. Empty for none.
    pub(crate) detail: &'a str,
    /// Whether the list marks the row in use, and so keeps room for the mark.
    pub(crate) marks_chosen: bool,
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

/// Draws a `PickRow`. The whole width is the button and carries the fill.
pub(crate) fn pick_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    row: &PickRow<'_>,
    selected: bool,
    highlighted: bool,
) -> egui::Response {
    let height = if row.detail.is_empty() {
        CONTROL_HEIGHT
    } else {
        PICK_ROW_HEIGHT_WITH_DETAIL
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
    let mut text_left = rect.left() + SPACE_SM;
    if row.marks_chosen {
        if selected {
            ui.painter().text(
                egui::pos2(text_left, line_y),
                egui::Align2::LEFT_CENTER,
                ICON_AVAILABLE,
                egui::FontId::proportional(13.5),
                palette.accent_text,
            );
        }
        text_left += PICK_ROW_GUTTER;
    }
    let right = rect.right() - SPACE_SM;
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
    let (badge_ink, quiet) = if selected {
        (palette.selected_ink(), palette.selected_secondary_ink())
    } else {
        (palette.accent_text, palette.text_muted)
    };
    if let Some(badge) = row.badge {
        let badge = one_line(
            ui,
            badge,
            egui::FontId::proportional(11.5),
            badge_ink,
            right - cursor - SPACE_SM,
        );
        let at = egui::pos2(cursor + SPACE_SM, line_y - badge.size().y / 2.0);
        cursor = at.x + badge.size().x;
        ui.painter().galley(at, badge, badge_ink);
    }
    // What stands at the right takes what the label left, and is dropped rather
    // than shown as three letters and an ellipsis.
    let room = right - cursor - SPACE_MD;
    if !row.aside.is_empty() && room >= 48.0 {
        let font = if row.aside_mono {
            egui::FontId::monospace(12.0)
        } else {
            egui::FontId::proportional(12.0)
        };
        let aside = one_line(ui, row.aside, font, quiet, room);
        ui.painter().galley(
            egui::pos2(right - aside.size().x, line_y - aside.size().y / 2.0),
            aside,
            quiet,
        );
    }
    if !row.detail.is_empty() {
        let detail = one_line(
            ui,
            row.detail,
            egui::FontId::proportional(12.0),
            quiet,
            right - text_left,
        );
        ui.painter()
            .galley(egui::pos2(text_left, rect.top() + 24.0), detail, quiet);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A session's 「閉じる」, last in its menu below a separator (change 370),
/// and, as the tab's ×, not on a pinned session (change 286). Closes the menu
/// and returns `true` when clicked.
pub(crate) fn menu_close_item(ui: &mut egui::Ui, palette: &Palette, pinned: bool) -> bool {
    if pinned {
        return false;
    }
    ui.separator();
    let clicked = menu_item(ui, palette, ICON_CLOSE, tr("閉じる"), false).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// `menu_item`'s icon and word in `ink`, also a submenu's title in
/// `ui.menu_button`.
pub(crate) fn menu_item_text(icon: &str, label: &str, ink: Color32) -> (RichText, RichText) {
    (
        RichText::new(icon).color(ink),
        RichText::new(label).color(ink),
    )
}

/// The restore's live status and its dismissal action occupy separate rows.
///
/// A long label followed by a right-to-left child in one horizontal layout can
/// spend the same pixels twice: the label claims the row before the child puts
/// its button at the right edge. Because the restore spinner requests constant
/// repaints, the doubled glyphs then visibly flicker. Keeping the paint rects
/// vertically disjoint makes the footer stable at every supported width.
pub(crate) fn restore_progress_footer(
    ui: &mut egui::Ui,
    palette: &Palette,
    elapsed_seconds: u64,
) -> (egui::Response, egui::Response) {
    let status = ui.add(
        egui::Label::new(
            RichText::new(tf!(
                "ローカル履歴のスナップショットを取り、コンパクトな Handoff バンドルを組み立てています · 経過 {elapsed_seconds} 秒",
                elapsed_seconds = elapsed_seconds
            ))
            .size(11.5)
            .color(palette.text_muted),
        )
        .wrap(),
    );
    ui.add_space(SPACE_XS);
    let (_, action) = dialog_buttons(
        ui,
        |_| {},
        |ui| secondary_button(ui, tr("バックグラウンドで続ける")),
    );
    (status, action)
}

/// Adds a button whose words rest in `ink`. Words given a colour of their own
/// keep it under the pointer, where those of every other button turn to the
/// strongest ink (change 430).
pub(crate) fn add_resting_in(
    ui: &mut egui::Ui,
    ink: Color32,
    button: egui::Button<'_>,
) -> egui::Response {
    let resting = ui.visuals().widgets.inactive.fg_stroke.color;
    ui.visuals_mut().widgets.inactive.fg_stroke.color = ink;
    let response = ui.add(button);
    ui.visuals_mut().widgets.inactive.fg_stroke.color = resting;
    response
}

/// Toolbar and workspace navigation share a neutral selected fill and a fine
/// accent rule. The strong focus ring remains the last mark painted.
pub(crate) fn nav_tab(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: &str,
    label: &str,
    selected: bool,
) -> egui::Response {
    let mut text = RichText::new(if icon.is_empty() {
        label.to_owned()
    } else {
        format!("{icon}  {label}")
    });
    if selected {
        text = text.color(palette.selected_ink());
    }
    let mut button = egui::Button::new(text)
        .stroke(egui::Stroke::NONE)
        .min_size(egui::vec2(0.0, CONTROL_HEIGHT));
    if selected {
        button = button.fill(palette.row_selected);
    }
    let response = add_resting_in(ui, palette.text_muted, button);
    if selected {
        paint_tab_mark(ui, response.rect, palette);
    }
    paint_button_focus(ui, &response, palette);
    response
}

/// One row of a list of pages beside the page itself, as wide as the list and
/// selected as a session's row is: the selection fill, and the accent line at
/// its left. `note` is a word about that page at the right end.
pub(crate) fn nav_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    label: &str,
    note: Option<(&str, Color32)>,
    selected: bool,
) -> egui::Response {
    let (word, tone) = note.unwrap_or(("", palette.text_muted));
    let (name, tone) = if selected {
        (
            RichText::new(label).color(palette.selected_ink()),
            palette.selected_secondary_ink(),
        )
    } else {
        (RichText::new(label), tone)
    };
    let mut button = egui::Button::new(name)
        .right_text(RichText::new(word).size(12.0).color(tone))
        .frame_when_inactive(selected)
        .stroke(egui::Stroke::NONE)
        .min_size(egui::vec2(ui.available_width(), CONTROL_HEIGHT));
    if selected {
        button = button.fill(palette.row_selected);
    }
    let response = add_resting_in(ui, palette.text_muted, button);
    if selected {
        paint_row_mark(ui, response.rect, palette);
    }
    paint_button_focus(ui, &response, palette);
    response
}

/// One tab of an in-page tab bar, marked by an accent rule along its bottom
/// edge that lands on the hairline under the row.
///
/// A filled chip would be a third kind of selected-thing in an app that already
/// has two — the toolbar's selected nav and a selected list row — and a filled
/// chip beside a hairline button reads as a button that is stuck down. A rule
/// under a word is the mark every tool of this kind uses, and it is the only
/// one that says "this is where you are" rather than "this is pressed".
///
/// A tab can also say how much is behind it: 「変更 3」. The number is a plain
/// figure after the label, not a pill — the accent rule is already this row's
/// one mark — and it takes the accent colour only when `emphasise` asks and
/// there is something to count, so 「変更 0」 never calls for attention.
pub(crate) fn tab_item_with_count(
    ui: &mut egui::Ui,
    palette: &Palette,
    label: &str,
    count: Option<usize>,
    emphasise: bool,
    selected: bool,
) -> egui::Response {
    let inked = |text: RichText| {
        if selected {
            text.color(palette.selected_ink())
        } else {
            text
        }
    };
    let text: egui::WidgetText = match count {
        None => inked(RichText::new(label)).into(),
        Some(count) => {
            // A laid-out job keeps the fonts written into it; `Button` gives
            // its own `TextStyle::Button` only to plain text. Name it here, or
            // a tab with a count is drawn a size larger than one without.
            let style = ui.style();
            let mut job = egui::text::LayoutJob::default();
            inked(RichText::new(label)).append_to(
                &mut job,
                style,
                egui::FontSelection::Style(egui::TextStyle::Button),
                egui::Align::Center,
            );
            let figure = RichText::new(format!(" {count}"));
            let figure = if emphasise && count > 0 {
                figure.color(palette.accent_text)
            } else {
                inked(figure)
            };
            figure.append_to(
                &mut job,
                style,
                egui::FontSelection::Style(egui::TextStyle::Button),
                egui::Align::Center,
            );
            job.into()
        }
    };
    let response = add_resting_in(
        ui,
        palette.text_muted,
        egui::Button::new(text)
            .stroke(egui::Stroke::NONE)
            .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
    );
    paint_button_focus(ui, &response, palette);
    if selected {
        paint_page_tab_mark(ui, response.rect, palette);
    }
    response
}

/// The accent line under the tab that is shown inside a page. It covers the
/// rule `over_tab_rule` draws, 2px below the row.
pub(crate) fn paint_page_tab_mark(ui: &egui::Ui, tab: egui::Rect, palette: &Palette) {
    let y = tab.bottom() + 2.5;
    ui.painter().line_segment(
        [egui::pos2(tab.left(), y), egui::pos2(tab.right(), y)],
        egui::Stroke::new(2.0_f32, palette.accent),
    );
}

/// Draws a row of tabs and, right under it, the rule their marks lie on. The
/// room egui leaves between two things kept the rule 8 to 10px lower, so that
/// the marks hung over it (change 430).
pub(crate) fn over_tab_rule<R>(
    ui: &mut egui::Ui,
    palette: &Palette,
    row: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let between = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
    let shown = row(ui);
    ui.add_space(2.0);
    ui.spacing_mut().item_spacing.y = between;
    hairline(ui, palette);
    shown
}

/// The tabs inside a page: `tabs` adds a `tab_item_with_count` for each, and one
/// that has no room left goes to the next line whole.
pub(crate) fn tab_bar(ui: &mut egui::Ui, palette: &Palette, tabs: impl FnOnce(&mut egui::Ui)) {
    over_tab_rule(ui, palette, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(SPACE_XS, SPACE_SM);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            tabs(ui);
        });
    });
    ui.add_space(SPACE_MD);
}

/// Draws a control that is only an icon as a square of `side`: `button` gives
/// up the padding a button keeps around its words, and the height every button
/// takes at least. With them the same icon was 34 × 28 on a page, 32 × 28 in a
/// list and 24 × 24 in the row under it (change 430).
pub(crate) fn icon_square<R>(
    ui: &mut egui::Ui,
    side: f32,
    button: egui::Button<'_>,
    add: impl FnOnce(&mut egui::Ui, egui::Button<'_>) -> R,
) -> R {
    let spacing = ui.spacing();
    let (padding, height) = (spacing.button_padding, spacing.interact_size.y);
    let spacing = ui.spacing_mut();
    spacing.button_padding = egui::Vec2::ZERO;
    spacing.interact_size.y = side;
    let added = add(ui, button.min_size(egui::Vec2::splat(side)));
    let spacing = ui.spacing_mut();
    spacing.button_padding = padding;
    spacing.interact_size.y = height;
    added
}

/// The two icons whose button takes `danger` without being asked: neither is
/// ever drawn on a button that does something else.
fn deletes_or_stops(icon: &str) -> bool {
    matches!(icon, ICON_DELETE | ICON_STOP)
}

/// An icon-only action. The wording the icon replaces becomes its hover text,
/// so the button stays discoverable for anyone who does not recognise the glyph.
/// Square, frameless, and the same size everywhere — a toolbar is a row of
/// equal targets or it is a row of buttons that happen to be near each other.
pub(crate) fn icon_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: &str,
    tooltip: &str,
) -> egui::Response {
    let mark = RichText::new(icon).size(16.0);
    let mark = if deletes_or_stops(icon) {
        mark.color(palette.danger)
    } else {
        mark
    };
    let button = egui::Button::new(mark).stroke(egui::Stroke::NONE);
    let response =
        icon_square(ui, CONTROL_HEIGHT, button, |ui, button| ui.add(button)).on_hover_text(tooltip);
    paint_button_focus(ui, &response, palette);
    response
}

/// The same control at the size dense surfaces use — session rows, list rows.
pub(crate) fn small_icon_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: &str,
    tooltip: &str,
) -> egui::Response {
    small_verb_icon(ui, palette, icon, tooltip, deletes_or_stops(icon))
}

/// `small_icon_button` for a session's state verb, which says itself whether it
/// is loud: the stop of an idle session is not.
pub(crate) fn small_verb_icon(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: &str,
    tooltip: &str,
    danger: bool,
) -> egui::Response {
    let mark = RichText::new(icon).size(14.0);
    let mark = if danger {
        mark.color(palette.danger)
    } else {
        mark
    };
    let button = egui::Button::new(mark).stroke(egui::Stroke::NONE);
    let response = icon_square(ui, CONTROL_HEIGHT_SMALL, button, |ui, button| {
        ui.add(button)
    })
    .on_hover_text(tooltip);
    paint_button_focus(ui, &response, palette);
    response
}

/// A button that keeps its wording but leads with the shared icon, for the
/// primary actions that are worth reading in full.
pub(crate) fn icon_text_button(ui: &mut egui::Ui, icon: &str, label: &str) -> egui::Response {
    ui.add(egui::Button::new(format!("{icon}  {label}")).min_size(egui::vec2(0.0, CONTROL_HEIGHT)))
}

/// The verb that changes a session's state — 停止, 再試行, 今すぐ開始 — with
/// its word visible outright. A session's state verb used to be a bare
/// pictogram in a row of utility glyphs, so the one action that does something
/// irreversible-shaped was the one that said nothing until hovered. The word is
/// the whole point; the icon only keeps the verb recognisable at a glance.
///
/// A `danger` verb has its words in that ink and keeps the hairline at rest: the
/// red outline and wash come under the pointer, so a screen at rest stays quiet
/// and the fill still marks exactly one control, the one under the pointer.
pub(crate) fn verb_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: &str,
    label: &str,
    danger: bool,
) -> egui::Response {
    verb_button_in(ui, palette, f32::INFINITY, icon, label, danger)
}

/// How wide a `verb_button` is with its word.
pub(crate) fn verb_width(ui: &egui::Ui, icon: &str, label: &str) -> f32 {
    2.0 * ui.spacing().button_padding.x + text_width(ui, &format!("{icon}  {label}"), 13.5)
}

/// The same button where there is `room` for it and no more: a word that does
/// not fit is the hover of its icon instead (change 430).
pub(crate) fn verb_button_in(
    ui: &mut egui::Ui,
    palette: &Palette,
    room: f32,
    icon: &str,
    label: &str,
    danger: bool,
) -> egui::Response {
    let worded = verb_width(ui, icon, label) <= room;
    ui.scope(|ui| {
        if danger {
            // The wash is derived from the role rather than written as a
            // literal, the same way the vendor-tinted selection is.
            let wash = palette.danger.gamma_multiply(0.16);
            let pressed = palette.danger.gamma_multiply(0.28);
            let visuals = ui.visuals_mut();
            visuals.widgets.hovered.weak_bg_fill = wash;
            visuals.widgets.hovered.bg_fill = wash;
            visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, palette.danger);
            visuals.widgets.active.weak_bg_fill = pressed;
            visuals.widgets.active.bg_fill = pressed;
            visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, palette.danger);
        }
        // Said outright, so that the icon alone is as red as the word is.
        let inked = |text: RichText| match danger {
            true => text.color(palette.danger),
            false => text,
        };
        let radius = egui::CornerRadius::same(RADIUS_CONTROL);
        let response = if worded {
            let words = RichText::new(format!("{icon}  {label}"))
                .size(13.5)
                .strong();
            ui.add(
                egui::Button::new(inked(words))
                    .corner_radius(radius)
                    .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
            )
        } else {
            let icon = inked(RichText::new(icon).size(16.0));
            let button = egui::Button::new(icon).corner_radius(radius);
            icon_square(ui, CONTROL_HEIGHT, button, |ui, button| ui.add(button))
                .on_hover_text(label)
        };
        // A plain verb already takes egui's own focus outline, which is the
        // same ring. A danger verb overwrites that outline with the danger
        // stroke above, so the shared ring is painted again over it.
        if danger {
            paint_button_focus(ui, &response, palette);
        }
        response
    })
    .inner
}

/// Render a status as icon + label in its own colour, with the explanation of
/// what that state means on hover.
pub(crate) fn status_chip(
    ui: &mut egui::Ui,
    view: &SessionStatusView,
    size: f32,
    palette: &Palette,
) {
    ui.add(egui::Label::new(
        RichText::new(format!("{} {}", view.icon, view.label))
            .size(size)
            .strong()
            .color(palette.status(view.tone)),
    ))
    .on_hover_text(&view.hint);
}

/// How wide `text` is drawn at `size`. A row that would run under its neighbour
/// instead of stopping at it asks this before it draws anything (change 430).
pub(crate) fn text_width(ui: &egui::Ui, text: &str, size: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(
            text.to_owned(),
            egui::FontId::proportional(size),
            Color32::TRANSPARENT,
        )
        .size()
        .x
}

/// How wide a button that says `label` is drawn.
pub(crate) fn button_width(ui: &egui::Ui, label: &str) -> f32 {
    let words = egui::TextStyle::Button.resolve(ui.style()).size;
    2.0 * ui.spacing().button_padding.x + text_width(ui, label, words)
}

/// The dot between two pieces of metadata on the same line. Punctuation inside
/// a phrase rather than a pictogram standing in for one, so it comes from the
/// text face at the weight of the words beside it — the same rule the arrow in
/// `old → new` answers to.
pub(crate) fn meta_separator(ui: &mut egui::Ui, palette: &Palette) {
    ui.label(RichText::new("·").size(12.0).color(palette.text_faint));
}

/// One more fact on a line of them that wraps: after the dot, or at the start
/// of the next line where it does not fit whole on this one.
pub(crate) fn meta_fact(
    ui: &mut egui::Ui,
    palette: &Palette,
    text: &str,
    ink: Color32,
) -> egui::Response {
    let dot = text_width(ui, "·", 12.0) + ui.spacing().item_spacing.x;
    let room = dot + text_width(ui, text, 12.0);
    if !keep_together(ui, room) {
        meta_separator(ui, palette);
    }
    ui.label(RichText::new(text).size(12.0).color(ink))
}

/// The one click that turns a row into a command line.
///
/// The conversation ID beside this button is the whole identity of a CLI
/// session, and it is the thing a person compares two rows by — so the row shows
/// the ID. But an ID on its own is not something anybody can run: each CLI
/// resumes with its own verb and its own flag, and remembering that Codex takes
/// `resume` while Claude Code takes `--resume` is exactly the kind of thing this
/// app exists so that nobody has to. So the button hands over the command, with
/// the command as its hover text — a copy button that will not say what it
/// copied is one you have to paste somewhere else to read.
pub(crate) fn resume_copy_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    provider: CliProvider,
    native_session_id: &str,
) {
    let command = native_resume_display(provider, native_session_id);
    if small_icon_button(
        ui,
        palette,
        ICON_COPY,
        &tf!("「{command}」をコピー", command = command),
    )
    .clicked()
    {
        ui.ctx().copy_text(command);
    }
}

/// How wide the column of names is in rows of name and value.
const PLUMBING_LABEL_WIDTH: f32 = 110.0;

/// One fact about a job: its name in a column of its own, the value cut short
/// where it does not fit, and a button that copies all of it.
pub(crate) fn plumbing_row(ui: &mut egui::Ui, palette: &Palette, label: &str, value: &str) {
    ui.horizontal(|ui| {
        // The button first. After a value that fills the row there is no room
        // left for it, and it was drawn past the edge of the card.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if small_icon_button(ui, palette, ICON_COPY, tr("コピー")).clicked() {
                ui.ctx().copy_text(value.to_owned());
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let left = ui.cursor().left();
                ui.label(RichText::new(label).size(11.5).color(palette.text_faint));
                let after = ui.cursor().left() - left;
                ui.add_space((PLUMBING_LABEL_WIDTH - after).max(0.0));
                ui.add(
                    egui::Label::new(
                        RichText::new(value)
                            .size(11.5)
                            .monospace()
                            .color(palette.text_muted),
                    )
                    .truncate(),
                )
                .on_hover_text(value);
            });
        });
    });
}

/// The frame of a message the app owes the person about something that just
/// happened, or is still happening. The edge carries the tone and the mark
/// repeats it, so the difference between "done" and "look at this" survives
/// being the wrong colour for the reader.
pub(crate) fn banner_frame<R>(
    ui: &mut egui::Ui,
    palette: &Palette,
    tone: Color32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    card_frame(palette)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .stroke(egui::Stroke::new(1.0_f32, tone))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui)
        })
        .inner
}

/// A banner that only says something.
pub(crate) fn banner(ui: &mut egui::Ui, palette: &Palette, icon: &str, tone: Color32, text: &str) {
    banner_frame(ui, palette, tone, |ui| {
        notice_row(ui, palette, icon, tone, text, true, None);
    });
}

/// The width a notice's mark takes from its words.
const NOTICE_MARK: f32 = 15.0;

/// A notice's words with its mark before them and, when it can be put away, ×
/// after them: all three stand on the row of the first line, however many
/// lines follow (change 430). With `fill` the × keeps the right end of the
/// room; without it the row is as wide as its words. True when × was pressed.
/// The reason a command gave ends with a line feed, which is not a line to show.
pub(crate) fn notice_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: &str,
    tone: Color32,
    text: &str,
    fill: bool,
    close: Option<&str>,
) -> bool {
    let line = ui.fonts_mut(|fonts| fonts.row_height(&egui::FontId::proportional(13.5)));
    let above = ((CONTROL_HEIGHT - line) / 2.0).max(0.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_SM;
        ui.horizontal(|ui| ui.label(RichText::new(icon).size(NOTICE_MARK).color(tone)));
        let kept = close.map_or(0.0, |_| SPACE_SM + CONTROL_HEIGHT_SMALL);
        let room = (ui.available_width() - kept).max(0.0);
        // A column of its own, not a wrapping row: a label that starts partway
        // along one is laid out with a first-row indent that egui 0.37 keeps
        // subtracting, and a long path was drawn outside the frame (change 295).
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_max_width(room);
            if fill {
                ui.set_min_width(room);
            }
            ui.add_space(above);
            let words = RichText::new(text.trim_end()).size(13.5);
            ui.add(egui::Label::new(words.color(palette.text)).wrap());
            ui.add_space(above);
        });
        close.is_some_and(|words| {
            ui.horizontal(|ui| small_icon_button(ui, palette, ICON_CLOSE, words).clicked())
                .inner
        })
    })
    .inner
}

/// What can be done about a banner's message: its buttons, under its words.
pub(crate) fn banner_actions(ui: &mut egui::Ui, add_buttons: impl FnOnce(&mut egui::Ui)) {
    let under_the_words = egui::Margin {
        left: (NOTICE_MARK + SPACE_SM) as i8,
        ..egui::Margin::ZERO
    };
    egui::Frame::new()
        .inner_margin(under_the_words)
        .show(ui, |ui| ui.horizontal_wrapped(add_buttons));
}

/// What a list says when it is empty. A bare sentence in dimmed text reads as
/// something that failed to load; a mark and a centred line reads as a place
/// that is waiting for its first item.
pub(crate) fn empty_state(ui: &mut egui::Ui, palette: &Palette, icon: &str, message: &str) {
    card_frame(palette)
        .inner_margin(egui::Margin::symmetric(14, 30))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(icon).size(28.0).color(palette.text_faint));
                ui.add_space(SPACE_SM);
                ui.label(RichText::new(message).color(palette.text_muted));
            });
        });
}

/// One number on a page, under the word for what it counts. `None` is a count
/// still being read: 「—」 rather than a zero that is not true yet. The colour
/// is spent only on a count that is not zero: an amber nought is an alarm about
/// nothing, and a page of them teaches a person to ignore amber.
pub(crate) fn number_tile(
    ui: &mut egui::Ui,
    palette: &Palette,
    label: &str,
    value: Option<usize>,
    tone: Color32,
) -> egui::Response {
    let ink = match value {
        None | Some(0) => palette.text_faint,
        Some(_) => tone,
    };
    let number = value.map_or_else(|| "—".to_owned(), |value| value.to_string());
    card_frame(palette)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            // One line, or this tile's number stands lower than its
            // neighbours'; a word that is cut is whole under the pointer.
            ui.add(
                egui::Label::new(RichText::new(label).size(12.0).color(palette.text_muted))
                    .truncate(),
            );
            ui.add_space(2.0);
            ui.label(RichText::new(number).size(28.0).color(ink));
        })
        .response
}

/// A `number_tile` worth watching: marked with an icon, and pressed to see what
/// it counts.
pub(crate) fn metric_tile(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: &str,
    label: &str,
    value: usize,
    tone: Color32,
) -> egui::Response {
    let label = format!("{icon}  {label}");
    let response =
        number_tile(ui, palette, &label, Some(value), tone).interact(egui::Sense::click());
    if let Some(stroke) = focus_stroke(response.has_focus(), palette) {
        ui.painter().rect_stroke(
            response.rect,
            egui::CornerRadius::same(RADIUS_CARD),
            stroke,
            egui::StrokeKind::Outside,
        );
    }
    response
}

/// The theme picker's own preview: the roles a person is actually choosing
/// between, drawn in the theme they name rather than described in words. A
/// swatch says what "ハイコントラスト" does to a status colour in a way that a
/// sentence about contrast ratios cannot.
pub(crate) fn theme_swatches(ui: &mut egui::Ui, palette: &Palette) {
    let swatches = [
        (tr("背景"), palette.panel),
        (tr("カード"), palette.raised),
        (tr("文字"), palette.text),
        (tr("アクセント"), palette.accent),
        (tr("実行中"), palette.success),
        (tr("回答待ち"), palette.warning),
        (tr("失敗"), palette.danger),
    ];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (name, colour) in swatches {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(20.0, 14.0), egui::Sense::hover());
            ui.painter().rect(
                rect,
                2.0,
                colour,
                egui::Stroke::new(1.0_f32, palette.border_subtle),
                egui::StrokeKind::Inside,
            );
            response.on_hover_text(name);
        }
    });
}

/// The mark that says a control opens something under itself.
fn paint_caret(ui: &egui::Ui, at: egui::Rect, caret: &str, ink: Color32) {
    ui.painter().text(
        at.center(),
        egui::Align2::CENTER_CENTER,
        caret,
        egui::FontId::proportional(12.0),
        ink,
    );
}

/// A pull-down. egui marks its own with a filled triangle; this one wears the
/// caret of every other control here that opens a list.
pub(crate) fn choice_box(id_salt: impl egui::AsIdSalt) -> egui::ComboBox<'static> {
    egui::ComboBox::from_id_salt(id_salt).icon(|ui, at, visuals, _open| {
        paint_caret(ui, at, ICON_DISCLOSURE_OPEN, visuals.fg_stroke.color);
    })
}

/// A section that folds, marked as a folder of the file tree is.
pub(crate) fn fold(title: impl Into<egui::WidgetText>) -> egui::CollapsingHeader {
    egui::CollapsingHeader::new(title).icon(|ui, openness, header| {
        let caret = if openness > 0.5 {
            ICON_DISCLOSURE_OPEN
        } else {
            ICON_DISCLOSURE_CLOSED
        };
        let ink = ui.style().interact(header).fg_stroke.color;
        paint_caret(ui, header.rect, caret, ink);
    })
}

/// A button that opens a menu: its name, then the pull-down's caret, which is
/// what tells it from a button that acts at once. In a row too narrow for both,
/// the name is cut and the caret stays.
pub(crate) fn named_menu<R>(
    ui: &mut egui::Ui,
    name: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::Response {
    let button = egui::Button::new((name.to_owned(), ICON_DISCLOSURE_OPEN))
        .truncate()
        .gap(SPACE_SM);
    menu_custom_button(ui, button, add_contents)
}

/// The column a launch-sheet question's name stands in, wide enough for
/// 「ほかのセッションの後に開始」 on one line.
const LAUNCH_FIELD_NAME_WIDTH: f32 = 184.0;
/// What is typed or picked by name beside it.
pub(crate) const LAUNCH_FIELD_WIDTH: f32 = 300.0;

/// One question of the launch sheet: its name in a column of its own and the
/// control beside it, so that controls under each other start at one edge. A
/// longer name takes a second line rather than pushing its control aside.
pub(crate) fn launch_field<R>(
    ui: &mut egui::Ui,
    name: &str,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.horizontal_top(|ui| {
        let column = egui::vec2(LAUNCH_FIELD_NAME_WIDTH, CONTROL_HEIGHT);
        ui.allocate_ui_with_layout(
            column,
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_size(column);
                ui.add(egui::Label::new(name).wrap());
            },
        );
        ui.horizontal_wrapped(control).inner
    })
    .inner
}

/// The ··· that holds the rarer actions of what it stands beside: one square,
/// as tall as the buttons next to it (change 430: it was drawn at two sizes,
/// and at one of them taller than its row).
pub(crate) fn more_menu<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::Response {
    let dots = egui::Button::new(RichText::new(ICON_MORE).size(14.0));
    icon_square(ui, CONTROL_HEIGHT, dots, |ui, dots| {
        menu_custom_button(ui, dots, add_contents)
    })
    .on_hover_text(tr("その他の操作"))
}

/// A menu behind a custom button: egui 0.31's `menu::menu_custom_button`, on
/// 0.37's `MenuButton`, returning the button's response as the old one did.
pub(crate) fn menu_custom_button<R>(
    ui: &mut egui::Ui,
    button: egui::Button<'_>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::Response {
    egui::menu::MenuButton::from_button(button)
        .ui(ui, add_contents)
        .0
}

pub(crate) fn dropped_project_folders(
    dropped: &[egui::DroppedFileHandle],
) -> (Vec<PathBuf>, usize) {
    let folders = dropped
        .iter()
        .map(|file| file.path())
        .filter(|path| path.is_dir())
        .map(Path::to_path_buf)
        .collect::<Vec<_>>();
    let rejected = dropped.len().saturating_sub(folders.len());
    (folders, rejected)
}

pub(crate) fn readiness_row(
    ui: &mut egui::Ui,
    available: bool,
    label: &str,
    detail: &str,
    palette: &Palette,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_SM;
        ui.label(
            RichText::new(if available {
                ICON_AVAILABLE
            } else {
                ICON_UNAVAILABLE
            })
            .size(13.5)
            .strong()
            .color(if available {
                palette.success
            } else {
                palette.warning
            }),
        );
        ui.label(RichText::new(label).size(13.5).color(palette.text));
        ui.label(RichText::new(detail).size(12.0).color(palette.text_muted));
    });
}

/// One line of the settings list, led by the CLI's own mark where there is one.
/// This list is where a person works out which of three similarly worded rows
/// is the tool they meant, so it is where the marks earn the most — but tmux
/// and git have no mark, and their box is reserved anyway so every row on the
/// list keeps one left edge.
///
/// `action` stands beside the verdict: what to do about a tool that is missing.
/// `facts` goes on after `purpose`, on a line that wraps: its accounts, its
/// hook. None of it is somewhere else on the page (change 094), and none of it
/// takes the name's room: beside the verdict it left the name one letter wide
/// in a narrow window (change 430).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tool_status_row(
    ui: &mut egui::Ui,
    agent: Option<&str>,
    label: &str,
    available: bool,
    purpose: &str,
    palette: &Palette,
    action: impl FnOnce(&mut egui::Ui),
    facts: impl FnOnce(&mut egui::Ui),
) {
    // The name and what it is for on the left, whether it is there on the
    // right: the column a person scans down is the answer, not the question.
    title_row(
        ui,
        |ui| {
            let (icon, word, ink) = if available {
                (ICON_AVAILABLE, tr("使用可能"), palette.success)
            } else {
                (ICON_UNAVAILABLE, tr("未検出"), palette.warning)
            };
            ui.label(
                RichText::new(format!("{icon}  {word}"))
                    .size(12.5)
                    .strong()
                    .color(ink),
            );
            action(ui);
        },
        |ui| {
            agent_icon_slot(ui, agent, 16.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(label).size(13.5).color(palette.text));
                // As tall as its words, not as a button.
                ui.spacing_mut().interact_size.y = 0.0;
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(purpose).size(12.0).color(palette.text_muted));
                    facts(ui);
                });
            });
        },
    );
}

/// What a row of a settings card is about, and under it what that means.
fn name_and_detail(ui: &mut egui::Ui, palette: &Palette, name: &str, detail: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(name).size(13.5).color(palette.text));
        ui.label(RichText::new(detail).size(12.0).color(palette.text_muted));
    });
}

/// One setting: what it is on the left, and the control that changes it at the
/// right end, where a tool's row says whether the tool is there.
pub(crate) fn setting_row<R>(
    ui: &mut egui::Ui,
    palette: &Palette,
    name: &str,
    detail: &str,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    title_row(ui, control, |ui| name_and_detail(ui, palette, name, detail))
}

/// The pull-down of a `setting_row`, `width` wide: one width to a card, so that
/// its choices stand in one column.
pub(crate) fn setting_choice(
    ui: &mut egui::Ui,
    id_salt: &str,
    width: f32,
    chosen: &str,
    choices: impl FnOnce(&mut egui::Ui),
) {
    choice_box(id_salt)
        .selected_text(chosen)
        .width(width)
        .show_ui(ui, choices);
}

/// One CLI's hook registration, as a fact in its tool row. Three verdicts
/// rather than two: "not registered" and "failed" are the same absence to a
/// reader who is only told whether it worked, and only one of them is
/// something they can act on — so both carry their reason on hover.
pub(crate) fn hook_cell(ui: &mut egui::Ui, state: &HookInstallState, palette: &Palette) {
    let (word, ink, reason) = match state {
        HookInstallState::Installed => (tr("フック 導入済み"), palette.success, None),
        HookInstallState::NotInstalled(reason) => {
            (tr("フック 未導入"), palette.text_faint, Some(reason))
        }
        HookInstallState::Failed(error) => (tr("フック 失敗"), palette.danger, Some(error)),
    };
    let response = meta_fact(ui, palette, word, ink);
    if let Some(reason) = reason {
        response.on_hover_text(reason);
    }
}

/// Which state a session is in, as a value rather than as the word that gets
/// drawn. Run state alone is not the whole story — a terminal whose CLI is
/// blocked on a permission prompt is "running" exactly like one that is
/// mid-turn, and only one of them is waiting on the person reading the list —
/// so this is what the three inputs collapse to, and the mark, the token, the
/// colour, and the filter group all hang off it.
///
/// It exists as its own type so that the session list can count how many
/// sessions are in each filter group on every frame without building the two
/// `String`s a `SessionStatusView` carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionStatusKind {
    Stopping,
    Starting,
    Working,
    Waiting,
    Idle,
    /// Idle before the conversation's first request (change 308).
    NotStarted,
    /// Live, with nothing known of what it is doing.
    Running,
    /// A terminal with only a shell in front, waiting for a command
    /// (change 433).
    AtPrompt,
    /// A terminal with a command in front that is not an agent.
    RunningCommand,
    Blocked,
    Ready,
    Queued,
    Done,
    Failed,
    Stopped,
    Lost,
    Checking,
}

impl SessionStatusKind {
    /// Every variant, for the guards that check the mapping is total. Nothing
    /// the app draws iterates the states — a session is in one of them — so
    /// this list exists for the tests and is compiled only for them.
    #[cfg(test)]
    pub(crate) const ALL: [SessionStatusKind; 17] = [
        SessionStatusKind::Stopping,
        SessionStatusKind::Starting,
        SessionStatusKind::Working,
        SessionStatusKind::Waiting,
        SessionStatusKind::Idle,
        SessionStatusKind::NotStarted,
        SessionStatusKind::Running,
        SessionStatusKind::AtPrompt,
        SessionStatusKind::RunningCommand,
        SessionStatusKind::Blocked,
        SessionStatusKind::Ready,
        SessionStatusKind::Queued,
        SessionStatusKind::Done,
        SessionStatusKind::Failed,
        SessionStatusKind::Stopped,
        SessionStatusKind::Lost,
        SessionStatusKind::Checking,
    ];

    pub(crate) fn icon(self) -> &'static str {
        match self {
            SessionStatusKind::Stopping => ICON_STOP,
            SessionStatusKind::Starting => ICON_STATUS_STARTING,
            SessionStatusKind::Working => ICON_STATUS_RUNNING,
            SessionStatusKind::Waiting => ICON_ATTENTION,
            SessionStatusKind::Idle | SessionStatusKind::AtPrompt => ICON_STATUS_IDLE,
            SessionStatusKind::NotStarted => ICON_STATUS_NOT_STARTED,
            SessionStatusKind::Running | SessionStatusKind::RunningCommand => ICON_STATUS_RUNNING,
            SessionStatusKind::Blocked => ICON_ATTENTION,
            SessionStatusKind::Ready => ICON_STATUS_QUEUED,
            SessionStatusKind::Queued => ICON_PENDING,
            SessionStatusKind::Done => ICON_STATUS_DONE,
            SessionStatusKind::Failed => ICON_STATUS_FAILED,
            SessionStatusKind::Stopped => ICON_STOP,
            SessionStatusKind::Lost => ICON_STATUS_LOST,
            SessionStatusKind::Checking => ICON_STATUS_UNKNOWN,
        }
    }

    pub(crate) fn status_mark(self) -> StatusMark {
        match self {
            SessionStatusKind::Stopping | SessionStatusKind::Stopped => StatusMark::Stop,
            SessionStatusKind::Starting => StatusMark::Power,
            SessionStatusKind::Working
            | SessionStatusKind::Running
            | SessionStatusKind::RunningCommand => StatusMark::Progress,
            SessionStatusKind::Waiting | SessionStatusKind::Blocked => StatusMark::Attention,
            SessionStatusKind::Idle | SessionStatusKind::AtPrompt => StatusMark::Pause,
            SessionStatusKind::NotStarted => StatusMark::Dot,
            SessionStatusKind::Ready => StatusMark::Play,
            SessionStatusKind::Queued => StatusMark::Hourglass,
            SessionStatusKind::Done => StatusMark::Check,
            SessionStatusKind::Failed => StatusMark::Cross,
            SessionStatusKind::Lost => StatusMark::Minus,
            SessionStatusKind::Checking => StatusMark::Question,
        }
    }

    /// The word a person reads for this state: its group's word for live or
    /// actionable states, or its own exit word for clean exit and explicit stop
    /// now that the fourth `終了` filter group is retired (change 291). Not
    /// started has a word of its own inside アイドル: the group says the session
    /// can take work, the word says nothing has been asked of it (change 308).
    pub(crate) fn label(self) -> &'static str {
        match self {
            SessionStatusKind::Done => "正常終了",
            SessionStatusKind::Stopped => "停止済み",
            SessionStatusKind::NotStarted => "未開始",
            _ => self
                .group()
                .expect("every live or failed state belongs to one of the three status groups")
                .message_id(),
        }
    }

    pub(crate) fn tone(self) -> StatusTone {
        match self {
            SessionStatusKind::Stopping => StatusTone::Attention,
            SessionStatusKind::Starting => StatusTone::Info,
            SessionStatusKind::Working => StatusTone::Running,
            SessionStatusKind::Waiting => StatusTone::Attention,
            SessionStatusKind::Idle
            | SessionStatusKind::NotStarted
            | SessionStatusKind::AtPrompt => StatusTone::Idle,
            SessionStatusKind::Running | SessionStatusKind::RunningCommand => StatusTone::Running,
            SessionStatusKind::Blocked => StatusTone::Attention,
            SessionStatusKind::Ready => StatusTone::Info,
            SessionStatusKind::Queued => StatusTone::Attention,
            SessionStatusKind::Done => StatusTone::Neutral,
            SessionStatusKind::Failed => StatusTone::Failed,
            SessionStatusKind::Stopped => StatusTone::Recovered,
            SessionStatusKind::Lost => StatusTone::Recovered,
            SessionStatusKind::Checking => StatusTone::Neutral,
        }
    }

    /// Which of the three actionable status groups this state belongs to, or
    /// `None` once the session exited cleanly or was stopped by hand (change
    /// 291). Exhaustive so a new state cannot compile without choosing.
    pub(crate) fn group(self) -> Option<SessionStatusGroup> {
        match self {
            // Stopped on a question, blocked on a failed prerequisite, or ended
            // unexpectedly without automatic recovery.
            SessionStatusKind::Waiting
            | SessionStatusKind::Blocked
            | SessionStatusKind::Failed
            | SessionStatusKind::Lost => Some(SessionStatusGroup::NeedsYou),
            // Live, with nothing to do — after a turn, or before the first — or
            // a terminal with no command running.
            SessionStatusKind::Idle
            | SessionStatusKind::NotStarted
            | SessionStatusKind::AtPrompt => Some(SessionStatusGroup::Free),
            // In flight, including queued and stopping states.
            SessionStatusKind::Starting
            | SessionStatusKind::Working
            | SessionStatusKind::Running
            | SessionStatusKind::RunningCommand
            | SessionStatusKind::Ready
            | SessionStatusKind::Queued
            | SessionStatusKind::Stopping
            | SessionStatusKind::Checking => Some(SessionStatusGroup::Busy),
            // Cleanly exited or explicitly cancelled: retired to History (`すべて`).
            SessionStatusKind::Done | SessionStatusKind::Stopped => None,
        }
    }

    /// Whether an instruction can be handed to the agent now. アイドル holds
    /// terminals with no agent in them as well.
    pub(crate) fn takes_a_request(self) -> bool {
        matches!(self, Self::Idle | Self::NotStarted)
    }
}

/// Between a session's state mark and what it stands before in a list row.
pub(crate) const SESSION_MARK_GAP: f32 = SPACE_XS + 2.0;

/// A passive status indicator with a full-height hover target. Wording is
/// accessible without making it a permanent label beside the tab title.
pub(crate) fn session_status_icon(
    ui: &mut egui::Ui,
    palette: &Palette,
    kind: SessionStatusKind,
) -> egui::Response {
    session_status_icon_sized(ui, palette, kind, CONTROL_HEIGHT_SMALL)
}

/// The mark alone where there is no room for the state's word, which its hover
/// says with what the state means.
pub(crate) fn session_status_mark(ui: &mut egui::Ui, palette: &Palette, view: &SessionStatusView) {
    session_status_icon(ui, palette, view.kind).on_hover_ui(|ui| {
        ui.label(&view.label);
        ui.label(&view.hint);
    });
}

/// Same passive status indicator as [`session_status_icon`], with an explicit
/// row height for compact sidebar rows.
pub(crate) fn session_status_icon_sized(
    ui: &mut egui::Ui,
    palette: &Palette,
    kind: SessionStatusKind,
    height: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(TAB_STATUS_MARK_SIZE, height),
        egui::Sense::hover(),
    );
    if ui.is_rect_visible(rect) {
        kind.status_mark().paint(
            ui.painter(),
            egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(TAB_STATUS_MARK_SIZE)),
            palette.status(kind.tone()),
        );
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, tr(kind.label())));
    response
}

/// The three answers to "what can I do with this session right now" (change
/// 291): respond/inspect (`NeedsYou`), let it run (`Busy`), or hand it work
/// (`Free`). Completed and stopped sessions move to History (`すべて`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionStatusGroup {
    NeedsYou,
    Free,
    Busy,
}

impl SessionStatusGroup {
    /// In the order the chips and the Home tiles are drawn, most actionable
    /// first: what needs you, what is moving, what is free.
    pub(crate) const GROUPS: [SessionStatusGroup; 3] = [
        SessionStatusGroup::NeedsYou,
        SessionStatusGroup::Busy,
        SessionStatusGroup::Free,
    ];

    /// Its slot in the `[bool; 3]` of selected groups.
    pub(crate) fn index(self) -> usize {
        match self {
            SessionStatusGroup::NeedsYou => 0,
            SessionStatusGroup::Busy => 1,
            SessionStatusGroup::Free => 2,
        }
    }

    /// The chip's word. A message id, so the drawing code translates it — a
    /// `const` cannot call `tr`.
    pub(crate) fn message_id(self) -> &'static str {
        match self {
            SessionStatusGroup::NeedsYou => "要対応",
            SessionStatusGroup::Free => "アイドル",
            SessionStatusGroup::Busy => "実行中",
        }
    }

    /// The mark a project's count for this group carries in the session
    /// page's column: the glyph of the state that most often puts a session
    /// there.
    pub(crate) fn icon(self) -> &'static str {
        match self {
            SessionStatusGroup::NeedsYou => ICON_ATTENTION,
            SessionStatusGroup::Free => ICON_STATUS_IDLE,
            SessionStatusGroup::Busy => ICON_STATUS_RUNNING,
        }
    }

    /// The group's generated mark (change 284), of the same state its `icon`
    /// names, for the left column's counts.
    pub(crate) fn status_mark(self) -> StatusMark {
        match self {
            SessionStatusGroup::NeedsYou => StatusMark::Attention,
            SessionStatusGroup::Free => StatusMark::Pause,
            SessionStatusGroup::Busy => StatusMark::Progress,
        }
    }

    pub(crate) fn tone(self) -> StatusTone {
        match self {
            SessionStatusGroup::NeedsYou => StatusTone::Attention,
            SessionStatusGroup::Free => StatusTone::Idle,
            SessionStatusGroup::Busy => StatusTone::Running,
        }
    }

    /// What the chip says on hover: which states it will show.
    pub(crate) fn hint_id(self) -> &'static str {
        match self {
            Self::NeedsYou => "回答待ち・異常終了・前提が壊れて止まっている・未読のセッション",
            Self::Free => "未開始・ターン終了後のセッションと、何も動いていないターミナル",
            Self::Busy => "実行中・起動中・順番待ちのセッション",
        }
    }
}

/// Everything one session's state needs at a glance: a glyph, a short label,
/// the colour they share, and the sentence that says what the state means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionStatusView {
    pub(crate) kind: SessionStatusKind,
    pub(crate) icon: &'static str,
    pub(crate) label: String,
    pub(crate) hint: String,
    pub(crate) tone: StatusTone,
}

/// Which state a session is in, and nothing else. No `String` is built here,
/// which is what lets the list count its filter groups every frame.
///
/// `awaiting_first_request` is whether the CLI said its current conversation
/// is new and nothing has been asked of it since (change 308); it turns idle
/// into not started and changes no other state.
pub(crate) fn session_status_kind(
    sessions: &[Session],
    session: &Session,
    cancellation_pending: bool,
    activity: Option<AgentActivity>,
    awaiting_first_request: bool,
) -> SessionStatusKind {
    if cancellation_pending {
        return SessionStatusKind::Stopping;
    }
    match session.status {
        SessionStatus::Starting => SessionStatusKind::Starting,
        SessionStatus::Active => match activity {
            Some(AgentActivity::Working) => SessionStatusKind::Working,
            Some(AgentActivity::AwaitingInput) => SessionStatusKind::Waiting,
            // The CLI is up and has nothing to do: the state every agent
            // terminal calls idle. IDLE names the session's own state,
            // leaving the hint to describe what the reader may do next.
            Some(AgentActivity::Idle) if awaiting_first_request => SessionStatusKind::NotStarted,
            Some(AgentActivity::Idle) => SessionStatusKind::Idle,
            None => SessionStatusKind::Running,
        },
        SessionStatus::Queued => {
            if blocking_dependency(sessions, session).is_some() {
                SessionStatusKind::Blocked
            } else if dependencies_finished(sessions, &session.depends_on) {
                SessionStatusKind::Ready
            } else {
                SessionStatusKind::Queued
            }
        }
        SessionStatus::Exited => SessionStatusKind::Done,
        SessionStatus::Failed => SessionStatusKind::Failed,
        SessionStatus::Cancelled => SessionStatusKind::Stopped,
        SessionStatus::Lost => SessionStatusKind::Lost,
        SessionStatus::Unknown => SessionStatusKind::Checking,
    }
}

/// What to say about a session in state `kind`.
pub(crate) fn session_status_view(
    sessions: &[Session],
    session: &Session,
    kind: SessionStatusKind,
) -> SessionStatusView {
    let hint = match kind {
        SessionStatusKind::Stopping => tr("ターミナルの終了待ち").to_owned(),
        SessionStatusKind::Starting => tr("tmux と CLI を準備中").to_owned(),
        SessionStatusKind::Working => tr("応答を生成中").to_owned(),
        SessionStatusKind::Waiting => tr("ターミナルを開いて回答してください").to_owned(),
        SessionStatusKind::Idle => tr("ターンを終え、次の依頼を出せます").to_owned(),
        SessionStatusKind::NotStarted => tr("まだ最初の依頼を受けていません").to_owned(),
        SessionStatusKind::Running => tr("ターミナル稼働中").to_owned(),
        SessionStatusKind::AtPrompt => tr("コマンドは動いていません").to_owned(),
        SessionStatusKind::RunningCommand => tr("コマンドを実行中").to_owned(),
        // The only hint that is not a constant: it names the prerequisite,
        // which is data, and is why `hint` lives on the view and not on the
        // kind.
        SessionStatusKind::Blocked => match blocking_dependency_label(sessions, session) {
            Some(parent) => tf!("前提「{parent}」が完了しませんでした", parent = parent),
            None => tr("前提の完了待ち").to_owned(),
        },
        SessionStatusKind::Ready => tr("前提が完了しました").to_owned(),
        SessionStatusKind::Queued => tr("前提の完了待ち").to_owned(),
        SessionStatusKind::Done => tr("ターミナルは正常に終了しました").to_owned(),
        SessionStatusKind::Failed => tr("異常終了。出力を確認してください").to_owned(),
        SessionStatusKind::Stopped => tr("停止操作による終了").to_owned(),
        SessionStatusKind::Lost => tr("ターミナルが残っておらず、結果を確認できません").to_owned(),
        SessionStatusKind::Checking => tr("tmux を確認中").to_owned(),
    };
    SessionStatusView {
        kind,
        icon: kind.icon(),
        // Translated once here, so every surface that draws the view — chip,
        // row, card, palette — reads the same word in the same language.
        label: tr(kind.label()).to_owned(),
        hint,
        tone: kind.tone(),
    }
}

#[cfg(test)]
static PNG_DECODE_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
pub(crate) fn png_decode_count() -> usize {
    PNG_DECODE_COUNT.load(std::sync::atomic::Ordering::Acquire)
}

/// Decodes one of the PNGs bundled into the binary, memoizing the decoded RGBA
/// `ColorImage` across `egui::Context` instances so repeated test or window
/// setups do not re-run PNG decompression (change 322).
pub(crate) fn cached_png_color_image(
    name: &'static str,
    bytes: &'static [u8],
) -> Option<Arc<egui::ColorImage>> {
    use std::sync::{Mutex, OnceLock};
    static DECODED: OnceLock<Mutex<HashMap<&'static str, Arc<egui::ColorImage>>>> = OnceLock::new();
    let map = DECODED.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = map.lock() {
        if let Some(existing) = guard.get(name) {
            return Some(Arc::clone(existing));
        }
    }
    #[cfg(test)]
    PNG_DECODE_COUNT.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    let decoded = Arc::new(decode_png_mark(bytes)?);
    if let Ok(mut guard) = map.lock() {
        let entry = guard.entry(name).or_insert_with(|| Arc::clone(&decoded));
        return Some(Arc::clone(entry));
    }
    Some(decoded)
}

/// Decodes one of the PNGs bundled into the binary. Every mark the app draws as
/// a picture rather than as a glyph comes through here: the three vendor marks
/// and Operon's own.
pub(crate) fn decode_png_mark(bytes: &[u8]) -> Option<egui::ColorImage> {
    let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let size = [decoded.width() as usize, decoded.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        decoded.as_raw(),
    ))
}

/// Decodes and uploads each mark once, then keeps the handle in egui's own
/// frame-to-frame store. `load_texture` hands a fresh copy to the GPU on every
/// call, so doing this inline would upload one texture per drawn mark per
/// frame. A 128px mark drawn at 12pt needs mipmaps to stay readable; without
/// them the minified sample picks single texels and the mark sparkles.
///
/// `name` is both the cache key and the name egui uploads under, so it has to
/// be unique per asset — not per place the asset is drawn.
pub(crate) fn png_texture(
    ctx: &egui::Context,
    name: &'static str,
    bytes: &'static [u8],
) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("png-mark", name));
    if let Some(texture) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id)) {
        return Some(texture);
    }
    let color_image = cached_png_color_image(name, bytes)?;
    let texture = ctx.load_texture(
        name,
        (*color_image).clone(),
        egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)),
    );
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Some(texture)
}

/// Decodes a bundled WebP project/group artwork icon into an RGBA `ColorImage`.
pub(crate) fn decode_webp_mark(bytes: &[u8]) -> Option<egui::ColorImage> {
    let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::WebP)
        .ok()?
        .into_rgba8();
    let size = [decoded.width() as usize, decoded.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        decoded.as_raw(),
    ))
}

/// Memoizes decoded WebP artwork icons across `egui::Context` instances.
pub(crate) fn cached_webp_color_image(
    name: &'static str,
    bytes: &'static [u8],
) -> Option<Arc<egui::ColorImage>> {
    use std::sync::{Mutex, OnceLock};
    static DECODED: OnceLock<Mutex<HashMap<&'static str, Arc<egui::ColorImage>>>> = OnceLock::new();
    let map = DECODED.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = map.lock() {
        if let Some(existing) = guard.get(name) {
            return Some(Arc::clone(existing));
        }
    }
    let decoded = Arc::new(decode_webp_mark(bytes)?);
    if let Ok(mut guard) = map.lock() {
        let entry = guard.entry(name).or_insert_with(|| Arc::clone(&decoded));
        return Some(Arc::clone(entry));
    }
    Some(decoded)
}

/// Uploads a bundled WebP icon once with mipmaps so 128px art renders cleanly at 18px.
pub(crate) fn webp_texture(
    ctx: &egui::Context,
    name: &'static str,
    bytes: &'static [u8],
) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("webp-mark", name));
    if let Some(texture) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id)) {
        return Some(texture);
    }
    let color_image = cached_webp_color_image(name, bytes)?;
    let texture = ctx.load_texture(
        name,
        (*color_image).clone(),
        egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)),
    );
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Some(texture)
}

/// Uploads a normalized custom user icon PNG from memory with mipmaps.
pub(crate) fn custom_icon_texture(
    ctx: &egui::Context,
    file_name: &str,
    revision: u64,
    bytes: &[u8],
) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("custom-icon-mark", file_name, revision));
    if let Some(texture) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id)) {
        return Some(texture);
    }
    let color_image = decode_image_bytes(bytes)?;
    let texture = ctx.load_texture(
        format!("custom-icon-{file_name}"),
        color_image,
        egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)),
    );
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Some(texture)
}

/// Decode an arbitrary supported image (PNG, JPEG, GIF, WebP, BMP, ICO) into ColorImage.
pub(crate) fn decode_image_bytes(bytes: &[u8]) -> Option<egui::ColorImage> {
    let decoded = image::load_from_memory(bytes).ok()?.into_rgba8();
    let size = [decoded.width() as usize, decoded.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        decoded.as_raw(),
    ))
}

/// Key for the bounded LRU GPU texture cache shared across raster images,
/// Markdown inline images, and rasterized PDF pages.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum ViewerTextureKey {
    DocumentImage {
        document: DocumentId,
        bytes_len: usize,
        hash: u64,
    },
    MarkdownAsset {
        path: PathBuf,
        stamp: Option<FileStamp>,
    },
    PdfPage {
        path: PathBuf,
        stamp: FileStamp,
        page_index: usize,
        scale_key: u32,
    },
    VisualFrame {
        tab_id: Uuid,
        capture_nonce: u64,
    },
}

struct ViewerTextureEntry {
    texture: egui::TextureHandle,
    approx_bytes: usize,
    size: [u32; 2],
}

/// Bounded LRU GPU texture cache (`MAX_GPU_TEXTURES = 24`,
/// `MAX_GPU_TEXTURE_CACHE_BYTES = 64 MiB`). Evicts oldest textures when either
/// limit is exceeded so rapid document/page/image switching cannot leak VRAM.
#[derive(Default)]
pub(crate) struct ViewerTextureCache {
    order: std::collections::VecDeque<ViewerTextureKey>,
    entries: HashMap<ViewerTextureKey, ViewerTextureEntry>,
    total_bytes: usize,
}

impl ViewerTextureCache {
    #[allow(dead_code)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    #[allow(dead_code)]
    pub(crate) fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    fn touch(&mut self, key: &ViewerTextureKey) {
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            self.order.remove(pos);
        }
        self.order.push_back(key.clone());
    }

    pub(crate) fn get(
        &mut self,
        key: &ViewerTextureKey,
    ) -> Option<(egui::TextureHandle, [u32; 2])> {
        let entry = self.entries.get(key)?;
        let out = (entry.texture.clone(), entry.size);
        self.touch(key);
        Some(out)
    }

    pub(crate) fn insert_color_image(
        &mut self,
        ctx: &egui::Context,
        key: ViewerTextureKey,
        debug_name: &str,
        image: egui::ColorImage,
    ) -> (egui::TextureHandle, [u32; 2]) {
        let size = [image.width() as u32, image.height() as u32];
        let approx_bytes = (image.width().saturating_mul(image.height())).saturating_mul(4);
        let texture = ctx.load_texture(debug_name, image, egui::TextureOptions::LINEAR);
        if let Some(prev) = self.entries.insert(
            key.clone(),
            ViewerTextureEntry {
                texture: texture.clone(),
                approx_bytes,
                size,
            },
        ) {
            self.total_bytes = self.total_bytes.saturating_sub(prev.approx_bytes);
        }
        self.total_bytes = self.total_bytes.saturating_add(approx_bytes);
        self.touch(&key);
        self.evict_excess();
        (texture, size)
    }

    pub(crate) fn insert_rgba(
        &mut self,
        ctx: &egui::Context,
        key: ViewerTextureKey,
        debug_name: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Option<(egui::TextureHandle, [u32; 2])> {
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        let slice = rgba.get(..expected)?;
        let color_image =
            egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], slice);
        Some(self.insert_color_image(ctx, key, debug_name, color_image))
    }

    pub(crate) fn get_or_upload(
        &mut self,
        ctx: &egui::Context,
        key: ViewerTextureKey,
        debug_name: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Option<(egui::TextureHandle, [u32; 2])> {
        if let Some(hit) = self.get(&key) {
            return Some(hit);
        }
        self.insert_rgba(ctx, key, debug_name, width, height, rgba)
    }

    pub(crate) fn remove_visual_tab(&mut self, tab_id: Uuid) {
        let keys: Vec<ViewerTextureKey> = self
            .entries
            .keys()
            .filter(
                |k| matches!(k, ViewerTextureKey::VisualFrame { tab_id: id, .. } if *id == tab_id),
            )
            .cloned()
            .collect();
        for key in keys {
            if let Some(removed) = self.entries.remove(&key) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.approx_bytes);
            }
            self.order.retain(|k| k != &key);
        }
    }

    pub(crate) fn remove_document(&mut self, doc: &DocumentId) {
        let keys: Vec<ViewerTextureKey> = self
            .entries
            .keys()
            .filter(|k| matches!(k, ViewerTextureKey::DocumentImage { document, .. } if document == doc))
            .cloned()
            .collect();
        for key in keys {
            if let Some(removed) = self.entries.remove(&key) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.approx_bytes);
            }
            self.order.retain(|k| k != &key);
        }
    }

    #[allow(dead_code)]
    pub(crate) fn clear(&mut self) {
        self.order.clear();
        self.entries.clear();
        self.total_bytes = 0;
    }

    fn evict_excess(&mut self) {
        while self.entries.len() > MAX_GPU_TEXTURES
            || (self.total_bytes > MAX_GPU_TEXTURE_CACHE_BYTES && self.entries.len() > 1)
        {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.approx_bytes);
            }
        }
    }
}

pub(crate) fn hash_image_bytes(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = FastHasher::new();
    bytes.len().hash(&mut h);
    let prefix = bytes.len().min(4096);
    bytes[..prefix].hash(&mut h);
    if bytes.len() > 4096 {
        bytes[bytes.len() - 4096..].hash(&mut h);
    }
    h.finish()
}

/// Get or load an egui texture for an open document image using a bounded LRU
/// GPU texture cache stored in `ctx` temp data.
#[allow(dead_code)]
pub(crate) fn document_image_texture(
    ctx: &egui::Context,
    doc_id: &DocumentId,
    bytes: &[u8],
) -> Option<egui::TextureHandle> {
    let key = ViewerTextureKey::DocumentImage {
        document: doc_id.clone(),
        bytes_len: bytes.len(),
        hash: hash_image_bytes(bytes),
    };
    let cache_id = egui::Id::unique("bounded-doc-image-cache");
    let cache: Arc<std::sync::Mutex<ViewerTextureCache>> = ctx.data_mut(|data| {
        data.get_temp_mut_or_insert_with(cache_id, || {
            Arc::new(std::sync::Mutex::new(ViewerTextureCache::default()))
        })
        .clone()
    });
    if let Ok(mut guard) = cache.lock() {
        if let Some((texture, _)) = guard.get(&key) {
            return Some(texture);
        }
    }
    let color_image = decode_image_bytes(bytes)?;
    let debug_name = format!("doc-img-{}", doc_id.path.display());
    if let Ok(mut guard) = cache.lock() {
        let (texture, _) = guard.insert_color_image(ctx, key, &debug_name, color_image);
        return Some(texture);
    }
    Some(ctx.load_texture(debug_name, color_image, egui::TextureOptions::LINEAR))
}

/// Operon's own mark, as a `size`-point square. This is the artwork the bundle
/// icon draws — the same ring the Dock shows — with the icon's dark plate keyed
/// out, so it sits on the surface it is drawn on instead of putting a tile of
/// its own on a light theme.
///
/// It is a picture and not an `ICON_*` constant on purpose: the glyph
/// vocabulary is for actions, drawn in one stroke weight and recoloured per
/// theme, and a logo is neither. Returns `None` only if the bundled PNG will
/// not decode, which every caller has to answer for rather than draw a gap.
pub(crate) fn brand_mark_image(ctx: &egui::Context, size: f32) -> Option<egui::Image<'static>> {
    // The key names the asset, not the product: a literal opening with
    // `MANAGED_TMUX_PREFIX` is refused outside `src/config.rs` by
    // `the_session_prefix_is_written_in_exactly_one_place`, which does not care
    // that this one could never name a tmux session.
    let texture = png_texture(ctx, "brand-mark", BRAND_MARK)?;
    Some(egui::Image::new((texture.id(), egui::vec2(size, size))))
}

/// The mark that says which CLI a session runs (change 267): its vendor's for
/// the three agents, Operon's terminal mark for a plain or recovered terminal,
/// and `None` for a custom command or an older record's binary, which have
/// neither a vendor nor a shell behind them.
///
/// It sits beside `agent_icon_texture` rather than inside it so that "vendor
/// mark" keeps meaning exactly that: the left column, the CLI filter and the
/// launch sheet draw what they drew before, and `src/agents.rs`, the launch
/// gates' file, is not touched for a picture.
pub(crate) fn session_mark_texture(
    ctx: &egui::Context,
    agent: &str,
) -> Option<egui::TextureHandle> {
    match agent {
        agent if is_plain_terminal(agent) => png_texture(ctx, "terminal-mark", TERMINAL_MARK),
        _ => agent_icon_texture(ctx, agent),
    }
}

/// Whether a session's mark carries a state dot (change 283). A plain
/// terminal waits at its prompt most of the time, so a dot there would repeat
/// one fact on every terminal; it speaks once that changes.
pub(crate) fn session_mark_speaks(agent: &str, kind: SessionStatusKind) -> bool {
    !(is_plain_terminal(agent)
        && matches!(
            kind,
            SessionStatusKind::Running | SessionStatusKind::AtPrompt
        ))
}

/// A session's one mark (change 283): its CLI's mark, with its state as a
/// dot on the lower right corner, ringed in `surface` — the fill the mark is
/// drawn on — so the dot stays apart from the artwork. A session with no mark
/// of its own keeps the circled state mark, so its state is not lost. The
/// caller adds the hover that names the CLI and the state.
pub(crate) fn session_badge(
    ui: &mut egui::Ui,
    palette: &Palette,
    agent: &str,
    kind: SessionStatusKind,
    size: f32,
    surface: Color32,
) -> egui::Response {
    let Some(texture) = session_mark_texture(ui.ctx(), agent) else {
        return session_status_icon(ui, palette, kind);
    };
    // The mark's own square: the row centres it, and a column row keeps the
    // height a 16px vendor mark gave it. The dot's ring reaches past the
    // corner into the item spacing, which is at least 4px wherever this draws.
    let (mark, response) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
    if ui.is_rect_visible(mark) {
        egui::Image::new((texture.id(), egui::Vec2::splat(size))).paint_at(ui, mark);
        if session_mark_speaks(agent, kind) {
            paint_status_dot(ui.painter(), mark, kind, palette, surface);
        }
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, tr(kind.label())));
    response
}

/// The state badge on a mark (change 284): the state's ink inside a ring of
/// `surface`, holding the state's `StatusMark` glyph in the surface colour, so
/// every state is told by its shape as well as its colour (`DESIGN.md`,
/// *Colour*).
fn paint_status_dot(
    painter: &egui::Painter,
    mark: egui::Rect,
    kind: SessionStatusKind,
    palette: &Palette,
    surface: Color32,
) {
    let radius = mark.width() * STATUS_DOT_RATIO / 2.0;
    // Over the corner rather than inside it: the artwork keeps its face.
    let center = mark.right_bottom() - egui::Vec2::splat(radius * 0.6);
    painter.circle_filled(center, radius + STATUS_DOT_RING, surface);
    painter.circle_filled(center, radius, palette.status(kind.tone()));
    kind.status_mark()
        .paint_badge(painter, center, radius, surface);
}

/// Same as `session_badge`, plus an account accent marker on the top-left
/// corner of the CLI icon when the session runs under a named account.
pub(crate) fn session_badge_with_account(
    ui: &mut egui::Ui,
    palette: &Palette,
    agent: &str,
    kind: SessionStatusKind,
    size: f32,
    surface: Color32,
    account: Option<&AgentAccount>,
) -> egui::Response {
    let response = session_badge(ui, palette, agent, kind, size, surface);
    if let Some(account) = account {
        let mark = response.rect;
        if ui.is_rect_visible(mark) {
            let radius = (mark.width() * 0.24).clamp(2.5, 4.5);
            let center = mark.left_top() + egui::Vec2::splat(radius * 0.55);
            ui.painter().circle_filled(center, radius + 1.0, surface);
            ui.painter()
                .circle_filled(center, radius, account.ink(palette));
        }
    }
    response
}

/// How much of itself an account says on its chip, from the least.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum AccountChip {
    /// Its mark; the hover has the name.
    Mark,
    Name,
    NameAndMode,
}

impl AccountChip {
    /// The widest the words on a chip are; the hover has the whole name.
    const NAME_WIDEST: f32 = 160.0;

    fn text(self, account: &AgentAccount) -> String {
        let mark = account.badge_icon();
        match self {
            Self::Mark => mark.to_owned(),
            Self::Name => format!("{mark} {}", account.name),
            Self::NameAndMode => format!("{mark} {} · {}", account.name, account.mode_tag()),
        }
    }

    /// How wide `account_chip` is drawn.
    pub(crate) fn width(self, ui: &egui::Ui, account: &AgentAccount) -> f32 {
        let words = text_width(ui, &self.text(account), 11.5).min(Self::NAME_WIDEST);
        words + 2.0 * (f32::from(ACCOUNT_CHIP_MARGIN) + 1.0)
    }

    /// As much of this as `room` holds, and the mark at the least.
    pub(crate) fn within(self, ui: &egui::Ui, account: &AgentAccount, room: f32) -> Self {
        [Self::NameAndMode, Self::Name]
            .into_iter()
            .find(|shown| *shown <= self && shown.width(ui, account) <= room)
            .unwrap_or(Self::Mark)
    }
}

const ACCOUNT_CHIP_MARGIN: i8 = 5;

/// An account's badge, name, and Plan/API mode in its colour, or as much of
/// that as the place it stands in has room for.
pub(crate) fn account_chip(
    ui: &mut egui::Ui,
    palette: &Palette,
    account: &AgentAccount,
    shown: AccountChip,
) -> egui::Response {
    let ink = account.ink(palette);
    let fill = ink.gamma_multiply(ACCOUNT_CHIP_TINT);
    let stroke = ink.gamma_multiply(ACCOUNT_CHIP_EDGE);
    let text = RichText::new(shown.text(account)).size(11.5).color(ink);
    egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, stroke))
        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(egui::Margin::symmetric(ACCOUNT_CHIP_MARGIN, 1))
        .show(ui, |ui| {
            let widest = AccountChip::NAME_WIDEST.min(ui.available_width());
            capped_label(ui, widest, text)
        })
        .response
        .on_hover_text(tf!(
            "アカウント: {name}（{mode}）",
            name = account.name,
            mode = account.mode_tag()
        ))
}

/// A state group's count in the left column's project row (change 284): the
/// group's circled mark in its tone, then the count, one click target. The
/// mark is the generated vocabulary the tabs draw, not a font glyph.
pub(crate) fn status_count_chip(
    ui: &mut egui::Ui,
    palette: &Palette,
    group: SessionStatusGroup,
    count: usize,
) -> egui::Response {
    let ink = palette.status(group.tone());
    let galley =
        ui.painter()
            .layout_no_wrap(count.to_string(), egui::FontId::proportional(11.5), ink);
    let gap = SPACE_XS / 2.0;
    let size = egui::vec2(
        STATUS_COUNT_MARK_SIZE + gap + galley.size().x,
        CONTROL_HEIGHT_SMALL,
    );
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let mark = egui::Rect::from_min_size(
            egui::pos2(rect.left(), rect.center().y - STATUS_COUNT_MARK_SIZE / 2.0),
            egui::Vec2::splat(STATUS_COUNT_MARK_SIZE),
        );
        group.status_mark().paint(ui.painter(), mark, ink);
        ui.painter().galley(
            egui::pos2(mark.right() + gap, rect.center().y - galley.size().y / 2.0),
            galley,
            ink,
        );
    }
    // A button, not a label: it opens the group's first session. Its name
    // carries the count, as the old label's text did.
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            tf!("{p0} {p1} 件", p0 = tr(group.message_id()), p1 = count),
        )
    });
    paint_button_focus(ui, &response, palette);
    response
}

/// One choice in the tab strip's + menu (change 273): the mark of what it
/// starts and its name, a 28px row like every menu item. `None` for the mark
/// keeps the name alone rather than leaving a gap. A row that cannot be chosen
/// is drawn disabled and says why on hover.
pub(crate) fn launch_choice_button(
    ui: &mut egui::Ui,
    mark: Option<egui::TextureHandle>,
    label: &str,
    enabled: bool,
    disabled_reason: &str,
) -> egui::Response {
    let image =
        mark.map(|texture| egui::Image::new((texture.id(), egui::Vec2::splat(SESSION_MARK_SIZE))));
    ui.add_enabled(
        enabled,
        egui::Button::opt_image_and_text(image, Some(label.into()))
            .stroke(egui::Stroke::NONE)
            .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
    )
    .on_disabled_hover_text(disabled_reason)
}

/// One choice of what to run on the launch sheet: the mark and the name the +
/// menu shows for it, then `note`. The chosen one wears the selection's fill
/// and line, as a chosen row does, whichever vendor it is.
pub(crate) fn launch_chip(
    ui: &mut egui::Ui,
    palette: &Palette,
    mark: Option<egui::TextureHandle>,
    name: &str,
    note: Option<(&str, Color32)>,
    enabled: bool,
    selected: bool,
) -> egui::Response {
    let mut atoms = egui::Atoms::default();
    if let Some(mark) = mark {
        atoms.push_right(egui::Image::new((
            mark.id(),
            egui::Vec2::splat(SESSION_MARK_SIZE),
        )));
    }
    atoms.push_right(RichText::new(name));
    if let Some((note, ink)) = note {
        // The muted and coloured inks measure under AA on the selection.
        let ink = if selected {
            palette.selected_ink()
        } else {
            ink
        };
        atoms.push_right(RichText::new(note).size(12.0).color(ink));
    }
    let mut chip = egui::Button::new(atoms).min_size(egui::vec2(0.0, CONTROL_HEIGHT));
    if selected {
        chip = chip
            .fill(palette.row_selected)
            .stroke(egui::Stroke::new(1.0_f32, palette.selection_border));
    }
    let response = ui.add_enabled(enabled, chip);
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, name));
    paint_button_focus(ui, &response, palette);
    response
}

pub(crate) fn code_block(ui: &mut egui::Ui, text: &str) {
    let area = egui::ScrollArea::vertical().id_salt("code-block");
    area.show(ui, |ui| {
        ui.add(
            egui::Label::new(
                RichText::new(if text.trim().is_empty() {
                    tr("未コミットの変更はありません。")
                } else {
                    text
                })
                .text_style(TextStyle::Monospace),
            )
            .wrap(),
        );
    });
}

/// Environment variable that opens Operon in its widget-catalog showcase mode
/// (`dark`, `light`, or `high-contrast`), used by `scripts/capture-screens.py`
/// (`--widgets`) to photograph `src/ui/widgets.rs` across all three themes without touching user data.
pub(crate) const WIDGET_CATALOG_THEME_ENV: &str = "OPERON_WIDGET_CATALOG_THEME";

/// Parses a theme slug for the widget-catalog showcase.
pub(crate) fn parse_widget_catalog_theme(value: &str) -> Option<AppTheme> {
    match value.trim() {
        "dark" => Some(AppTheme::Dark),
        "light" => Some(AppTheme::Light),
        "high-contrast" => Some(AppTheme::HighContrast),
        _ => None,
    }
}

/// Specimen sheet of the main reusable controls in `src/ui/widgets.rs`, drawn
/// in the given theme so the product map's catalog can show real app renders
/// across all three themes (change 346, #7). Pure draw code; touches no disk.
pub(crate) fn ui_widget_catalog_showcase(ui: &mut egui::Ui, palette: &Palette, theme: AppTheme) {
    let section = |ui: &mut egui::Ui, title: &str| {
        ui.label(
            RichText::new(title)
                .size(12.0)
                .strong()
                .color(palette.text_muted),
        );
        ui.add_space(SPACE_XS);
    };

    ui.vertical(|ui| {
        ui.add_space(SPACE_SM);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Operon · src/ui/widgets.rs · {}", theme.label()))
                    .size(20.0)
                    .strong()
                    .color(palette.text_strong),
            );
            ui.add_space(SPACE_MD);
            theme_swatches(ui, palette);
        });
        ui.add_space(SPACE_SM);
        hairline(ui, palette);
        ui.add_space(SPACE_MD);

        section(
            ui,
            "primary_button / secondary_button / quiet_button / icon_text_button / choice_mark",
        );
        ui.horizontal_wrapped(|ui| {
            let _ = primary_button(ui, palette, ICON_ADD, tr("新しいセッション"));
            let _ = secondary_button(ui, tr("キャンセル"));
            let _ = quiet_button(ui, palette, tr("開く"));
            let _ = icon_text_button(ui, ICON_REFRESH, tr("ツールを再確認"));
            let _ = choice_mark(ui, palette, |ui| ui.checkbox(&mut false, tr("固定")));
            let _ = choice_mark(ui, palette, |ui| ui.radio(true, tr("すべて")));
        });
        ui.add_space(SPACE_MD);

        section(
            ui,
            "verb_button / verb_button_in / icon_button / small_icon_button / menu_item",
        );
        ui.horizontal_wrapped(|ui| {
            let _ = verb_button(ui, palette, ICON_START, tr("再試行"), false);
            let _ = verb_button(ui, palette, ICON_STOP, tr("停止"), true);
            let _ = verb_button_in(ui, palette, 0.0, ICON_STOP, tr("停止"), true);
            let _ = icon_button(ui, palette, ICON_SEARCH, tr("検索・操作"));
            let _ = small_icon_button(ui, palette, ICON_CLOSE, tr("閉じる"));
            let _ = menu_item(
                ui,
                palette,
                ICON_SEARCH,
                tr("ワークスペースをスキャン…"),
                false,
            );
            let _ = menu_item(ui, palette, ICON_DELETE, tr("削除"), true);
        });
        ui.add_space(SPACE_MD);

        section(ui, "nav_tab / tab_item_with_count / tab_bar");
        ui.horizontal_wrapped(|ui| {
            let _ = nav_tab(ui, palette, ICON_PLACE_HOME, tr("ホーム"), true);
            let _ = nav_tab(ui, palette, ICON_SHOW, tr("セッション"), false);
        });
        tab_bar(ui, palette, |ui| {
            let _ = tab_item_with_count(ui, palette, tr("変更"), Some(3), true, true);
            let _ = tab_item_with_count(ui, palette, tr("設定"), Some(0), false, false);
        });

        section(ui, "status_filter_tile / status_count_chip / status_chip");
        ui.horizontal_wrapped(|ui| {
            let _ = status_filter_tile(ui, palette, SessionStatusGroup::NeedsYou, 2, true, 148.0);
            let _ = status_filter_tile(ui, palette, SessionStatusGroup::Busy, 4, false, 148.0);
            let _ = status_filter_tile(ui, palette, SessionStatusGroup::Free, 1, false, 148.0);
            ui.add_space(SPACE_SM);
            let _ = status_count_chip(ui, palette, SessionStatusGroup::NeedsYou, 2);
            meta_separator(ui, palette);
            let _ = status_count_chip(ui, palette, SessionStatusGroup::Busy, 4);
            meta_separator(ui, palette);
            let _ = status_count_chip(ui, palette, SessionStatusGroup::Free, 1);
        });
        ui.add_space(SPACE_MD);

        section(ui, "card_frame / clickable_card / banner");
        ui.columns(2, |columns| {
            let _ = clickable_card(
                &mut columns[0],
                palette,
                "catalog-card-sample",
                true,
                |ui| {
                    ui.label(
                        RichText::new("clickable_card")
                            .strong()
                            .color(palette.text_strong),
                    );
                    ui.label(
                        RichText::new("card_frame · RADIUS_CARD · border_subtle")
                            .size(12.0)
                            .color(palette.text_muted),
                    );
                },
            );
            let words = "banner · StatusTone::Attention";
            banner(
                &mut columns[1],
                palette,
                ICON_ATTENTION,
                palette.warning,
                words,
            );
        });
    });
}

/// The × at the right end of a session row while the pointer is on the row:
/// true when clicked. Its backdrop hides the title's end beneath it.
pub(crate) fn session_row_close_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    row: egui::Rect,
    id: Uuid,
    surface: Color32,
) -> bool {
    if !ui.rect_contains_pointer(row) {
        return false;
    }
    let size = egui::vec2(CONTROL_HEIGHT_SMALL, CONTROL_HEIGHT_SMALL.min(row.height()));
    let rect = egui::Rect::from_center_size(
        egui::pos2(row.right() - SPACE_XS - size.x / 2.0, row.center().y),
        size,
    );
    ui.painter().rect_filled(
        rect.expand2(egui::vec2(SPACE_XS, 0.0)),
        RADIUS_CONTROL,
        surface,
    );
    ui.push_id(("session-row-close", id), |ui| {
        let button =
            egui::Button::new(RichText::new(ICON_CLOSE).size(12.0)).stroke(egui::Stroke::NONE);
        let response = icon_square(ui, size.y, button, |ui, button| ui.put(rect, button))
            .on_hover_text(tr("閉じる"));
        paint_button_focus(ui, &response, palette);
        response.clicked()
    })
    .inner
}
