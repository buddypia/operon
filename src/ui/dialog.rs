//! The one frame every sheet, confirmation and progress card is drawn in
//! (change 430).
//!
//! There were thirteen of them in two families, `egui::Window`s and hand-drawn
//! cards, with six widths, six distances from the top of the window, and a
//! close button on half. What they share is decided here and nowhere else: the
//! veil, the width, the place, the title's line with its ×, Esc, and the row of
//! buttons at the end. `DESIGN.md` § Dialogs says it in words.

use crate::*;

/// Every dialog but the folder picker, so that nothing jumps when one dialog
/// hands over to the next.
pub(crate) const DIALOG_WIDTH: f32 = 560.0;
/// The folder picker, which holds a column of places beside its listing.
pub(crate) const DIALOG_WIDTH_WIDE: f32 = 820.0;
/// How far down the window a dialog starts, as a share of the window's height.
pub(crate) const DIALOG_TOP: f32 = 0.1;
/// The least of a list that is still a list: two rows.
const DIALOG_BODY_MIN: f32 = 56.0;
/// The card around the contents, on each side: its margin and its outline.
pub(crate) const DIALOG_EDGE: f32 = SPACE_LG + 1.0;

/// What stands before a dialog's title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DialogMark {
    /// Nothing: the title says it all.
    Plain,
    /// The dialog waits for something that is running. It has no ×, because
    /// closing it does not stop what it waits for; its one button says so.
    Working,
    /// What it waited for failed.
    Failed,
}

pub(crate) struct DialogShown<R> {
    pub(crate) inner: R,
    /// The veil was clicked. A dialog somebody has typed or chosen something in
    /// ignores it: a stray click must not throw that away.
    pub(crate) outside: bool,
}

/// The veil over the window and the dialog's card on it, `width` wide without
/// its margins. `id` names the dialog's area.
pub(crate) fn dialog<R>(
    ctx: &egui::Context,
    palette: &Palette,
    id: &'static str,
    width: f32,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> DialogShown<R> {
    let screen = ctx.content_rect();
    let veil = egui::Area::new(egui::Id::unique((id, "scrim")))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            // Takes the click, so the page behind is out of the pointer's reach.
            let (rect, response) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(rect, 0.0, palette.scrim);
            response
        });
    let width = width.min(screen.width() - 2.0 * (DIALOG_EDGE + SPACE_SM));
    let area = egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(
            screen.center().x - width / 2.0 - DIALOG_EDGE,
            screen.top() + screen.height() * DIALOG_TOP,
        ));
    // And out of the keyboard's: a terminal behind a dialog reads every key it
    // has the focus for, so an answer typed here would reach the agent too.
    ctx.memory_mut(|memory| memory.set_modal_layer(area.layer()));
    let shown = area.show(ctx, |ui| {
        egui::Frame::new()
            .fill(palette.raised)
            .stroke(egui::Stroke::new(1.0_f32, palette.border))
            .corner_radius(egui::CornerRadius::same(RADIUS_WINDOW))
            .inner_margin(egui::Margin::same(SPACE_LG as i8))
            .shadow(ui.style().visuals.popup_shadow)
            .show(ui, |ui| {
                ui.set_width(width);
                contents(ui)
            })
            .inner
    });
    DialogShown {
        inner: shown.inner,
        outside: veil.inner.clicked(),
    }
}

/// Where a dialog keeps how tall its `dialog_body` was drawn.
fn body_height_id(ui: &egui::Ui) -> egui::Id {
    ui.layer_id().id.with("body-height")
}

/// How tall the part of a dialog that scrolls may be: at most `max`, and never
/// so tall that the buttons under it leave the window. What the rest of the
/// dialog takes is what it took on the frame before, so a warning that appears
/// makes room for itself. The height drawn goes back with `dialog_body_drawn`.
pub(crate) fn dialog_body_height(ui: &egui::Ui, max: f32) -> f32 {
    let card = ui
        .ctx()
        .memory(|memory| memory.area_rect(ui.layer_id().id))
        .map(|card| card.height());
    let drawn = ui.data(|data| data.get_temp::<f32>(body_height_id(ui)));
    let rest = match (card, drawn) {
        (Some(card), Some(drawn)) => card - drawn,
        _ => 240.0,
    };
    let below = ui.ctx().content_rect().height() * (1.0 - DIALOG_TOP);
    (below - SPACE_SM - rest).max(DIALOG_BODY_MIN).min(max)
}

pub(crate) fn dialog_body_drawn(ui: &egui::Ui, height: f32) {
    ui.data_mut(|data| data.insert_temp(body_height_id(ui), height));
}

/// The list or the form of a dialog, scrolling once it is taller than `max` or
/// than the window leaves it.
pub(crate) fn dialog_body<R>(
    ui: &mut egui::Ui,
    max: f32,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let max = dialog_body_height(ui, max);
    // A page shows its handle under the pointer. A form cut off at a gap
    // between two fields looks complete, so here it always shows (change 430).
    let page = ui.spacing().scroll;
    ui.spacing_mut().scroll.dormant_handle_opacity = page.active_handle_opacity;
    let shown = egui::ScrollArea::vertical()
        .id_salt("dialog-body")
        .max_height(max)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().scroll = page;
            contents(ui)
        });
    ui.spacing_mut().scroll = page;
    dialog_body_drawn(ui, shown.inner_rect.height());
    shown.inner
}

/// Whether the dialog `id` is the front one, which is the one a key is for: a
/// launch can fail while a sheet is open, and what says so comes up over it.
/// egui knows the order from the frame before (change 430).
pub(crate) fn dialog_in_front(ctx: &egui::Context, id: &'static str) -> bool {
    ctx.memory(|memory| memory.top_modal_layer())
        .is_none_or(|layer| layer.id == egui::Id::unique(id))
}

/// Whether Esc closes the dialog `id` this frame, taking the key.
pub(crate) fn dialog_escape(ctx: &egui::Context, id: &'static str) -> bool {
    dialog_in_front(ctx, id) && take_escape(ctx)
}

/// Whether Esc was pressed, taking the key. An open list or menu keeps it for
/// itself, and so does the input method while it converts.
pub(crate) fn take_escape(ctx: &egui::Context) -> bool {
    !egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|input| {
            !input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::Ime(_)))
                && input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
        })
}

/// A dialog's first line: its mark, its title, whatever `beside` adds, and the
/// × at the right end. `true` on the click that closes it.
pub(crate) fn dialog_title(
    ui: &mut egui::Ui,
    palette: &Palette,
    mark: DialogMark,
    title: &str,
    beside: impl FnOnce(&mut egui::Ui),
) -> bool {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let closed = mark != DialogMark::Working
                && small_icon_button(ui, palette, ICON_CLOSE, tr("閉じる")).clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let ink = match mark {
                    DialogMark::Plain => palette.text_strong,
                    DialogMark::Working => {
                        ui.add(egui::Spinner::new().size(16.0).color(palette.accent));
                        palette.text_strong
                    }
                    DialogMark::Failed => {
                        ui.label(
                            RichText::new(ICON_ATTENTION)
                                .size(16.0)
                                .color(palette.danger),
                        );
                        palette.danger
                    }
                };
                ui.add(
                    egui::Label::new(RichText::new(title).size(16.0).strong().color(ink))
                        .truncate(),
                );
                beside(ui);
            });
            closed
        })
        .inner
    })
    .inner
}

/// Words quoted from elsewhere under their heading: the request a launch or a
/// restore carries.
pub(crate) fn dialog_quote(ui: &mut egui::Ui, palette: &Palette, heading: &str, text: &str) {
    ui.label(RichText::new(heading).size(11.5).color(palette.text_faint));
    ui.label(
        RichText::new(truncate_chars(text, 220))
            .size(12.5)
            .color(palette.text),
    );
}

/// The rule between what a dialog says and what it is answered with.
pub(crate) fn dialog_rule(ui: &mut egui::Ui, palette: &Palette) {
    ui.add_space(SPACE_MD);
    hairline(ui, palette);
    ui.add_space(SPACE_SM);
}

/// A dialog's last line. `aside` stands at the left; `answer` is laid out from
/// the right, so the button that acts is added first and 「キャンセル」 after it.
pub(crate) fn dialog_buttons<A, B>(
    ui: &mut egui::Ui,
    aside: impl FnOnce(&mut egui::Ui) -> A,
    answer: impl FnOnce(&mut egui::Ui) -> B,
) -> (A, B) {
    ui.horizontal(|ui| {
        let aside = aside(ui);
        let answer = ui
            .with_layout(egui::Layout::right_to_left(egui::Align::Center), answer)
            .inner;
        (aside, answer)
    })
    .inner
}
