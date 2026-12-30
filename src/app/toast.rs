//! The corner overlay: brief toasts on every page, and beside the session
//! column the persistent notice and the durability warning too, so neither
//! takes a row above the column and the terminals and moves them (change 289;
//! the project detail joined the column in change 329).

use crate::*;

impl OperonApp {
    /// Corner overlay for transient toasts everywhere, and for persistent
    /// notices and durability warnings beside the session column so they never
    /// shift it vertically. Each stands on a surface of its own, so that the two
    /// end on one line and nothing between them takes a click (change 430).
    pub(crate) fn ui_brief_notice_toast(&mut self, ctx: &egui::Context, palette: &Palette) {
        let beside_column = self.page.has_session_column();
        // As wide as its words up to this, less the card's padding.
        let room = (ctx.content_rect().width() - SPACE_LG * 2.0).clamp(200.0, 420.0) - 24.0;
        // Clear of 「最新へ」 in the corner of a terminal.
        let mut bottom = if self.page == Page::Sessions {
            SPACE_LG + CONTROL_HEIGHT_SMALL + SPACE_MD
        } else {
            SPACE_LG
        };
        let card = |name: &str, bottom: f32, edge, icon, tone, text: &str, close| {
            egui::Area::new(egui::Id::unique(name))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-SPACE_LG, -bottom))
                .interactable(true)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(palette.raised)
                        .stroke(egui::Stroke::new(1.0_f32, edge))
                        .corner_radius(egui::CornerRadius::same(RADIUS_CARD))
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .shadow(ui.style().visuals.popup_shadow)
                        .show(ui, |ui| {
                            ui.set_max_width(room);
                            notice_row(ui, palette, icon, tone, text, false, close)
                        })
                        .inner
                })
        };
        let brief = notice_is_brief(&self.notice, &self.brief_notice);
        let mut dismissed = false;
        if let Some(text) = self.notice.as_deref().filter(|_| brief || beside_column) {
            let (icon, tone, edge) = if brief {
                (ICON_STATUS_DONE, palette.success, palette.border_subtle)
            } else {
                let (icon, tone) = self.notice_tone(palette);
                (icon, tone, tone)
            };
            let close = Some(tr("この通知を閉じる"));
            let shown = card("brief-notice-toast", bottom, edge, icon, tone, text, close);
            dismissed = shown.inner;
            bottom += shown.response.rect.height() + SPACE_SM;
        }
        if let Some(warning) = self.durability_warning.as_deref().filter(|_| beside_column) {
            let (id, tone) = ("durability-warning-toast", palette.warning);
            card(id, bottom, tone, ICON_ATTENTION, tone, warning, None);
        }
        if dismissed {
            self.notice = None;
            self.brief_notice = None;
        }
    }
}
