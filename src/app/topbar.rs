//! The toolbar, which on macOS is also the window's title bar. A child of
//! `src/app.rs` like the screens it was lifted out of (change 430).

use crate::*;

/// The room the usage strip needs to say anything — one of its shortest chips
/// and the count of the rest. The toolbar gives up its keys before that.
const USAGE_ROOM: f32 = 160.0;

/// One of the toolbar's buttons: the words on it, and all there is to say.
struct ToolbarLabel {
    text: String,
    full: String,
}

impl ToolbarLabel {
    /// The words a button leaves out, on hover.
    fn hint(&self, response: egui::Response) -> egui::Response {
        if self.text == self.full {
            response
        } else {
            response.on_hover_text(&self.full)
        }
    }
}

/// What the toolbar's right half writes at one step (change 430): the words
/// with their keys, the words, or marks and counts. That half is laid out right
/// to left and runs over the navigation instead of stopping at it, so the step
/// is settled before anything is drawn. The filled button keeps its word at
/// every one of them.
struct ToolbarLabels {
    marks: bool,
    new_session: ToolbarLabel,
    search: ToolbarLabel,
    attention: Option<ToolbarLabel>,
    remote: Option<RemotePill>,
}

impl ToolbarLabels {
    /// How wide the half is, from the settings button to the gap before the
    /// usage strip.
    fn width(&self, ui: &egui::Ui) -> f32 {
        let gap = ui.spacing().item_spacing.x;
        let button = |icon: &str, text: &str| {
            gap + text_width(ui, &format!("{icon}  {text}"), 13.5)
                + 2.0 * ui.spacing().button_padding.x
        };
        let search = if self.marks {
            gap + CONTROL_HEIGHT
        } else {
            button(ICON_SEARCH, &self.search.text)
        };
        let attention = self
            .attention
            .as_ref()
            .map_or(0.0, |label| button(ICON_ATTENTION, &label.text));
        let remote = self.remote.as_ref().map_or(0.0, |pill| pill.width(ui));
        CONTROL_HEIGHT
            + button(ICON_ADD, &self.new_session.text)
            + search
            + attention
            + remote
            + gap
    }
}

impl OperonApp {
    fn build_toolbar_labels(&self, palette: &Palette, keys: bool, marks: bool) -> ToolbarLabels {
        let waiting = self.attention_order.len();
        let label = |word: &str, action: &str| {
            let full = match self.keymap.chord_for(action) {
                Some(chord) => format!("{word}  {}", chord_label(chord)),
                None => word.to_owned(),
            };
            let text = if keys { full.clone() } else { word.to_owned() };
            ToolbarLabel { text, full }
        };
        ToolbarLabels {
            marks,
            new_session: label(tr("新しいセッション"), "session.new"),
            search: label(tr("検索・操作"), "palette.open"),
            attention: (waiting > 0).then(|| {
                let word = label(&tf!("要対応 {p0}", p0 = waiting), "attention.next");
                if marks {
                    ToolbarLabel {
                        text: waiting.to_string(),
                        ..word
                    }
                } else {
                    word
                }
            }),
            remote: self.remote_pill(palette, marks),
        }
    }

    /// The richest step that stays clear of the navigation. The keys are read
    /// from the keymap, so a rebound key is the key a button shows.
    fn toolbar_labels(&self, ui: &egui::Ui, palette: &Palette, usage: bool) -> ToolbarLabels {
        let room = ui.available_width();
        let with_keys = self.build_toolbar_labels(palette, true, false);
        let usage_room = if usage { USAGE_ROOM } else { 0.0 };
        if with_keys.width(ui) + usage_room <= room {
            return with_keys;
        }
        let words = self.build_toolbar_labels(palette, false, false);
        if words.width(ui) <= room {
            return words;
        }
        self.build_toolbar_labels(palette, false, true)
    }

    /// The toolbar, which on macOS is also the window's title bar.
    ///
    /// Left to right: the mark, the segmented navigation, and — pushed to the
    /// far right — search, the one filled button on the screen, and settings.
    /// Nothing else. A toolbar is the one strip a person's eye returns to
    /// between tasks, so anything in it that is not a way somewhere else is
    /// noise; the sentence about where metadata lives moved to Settings, where
    /// somebody asking that question would go looking for it.
    pub(crate) fn ui_topbar(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let palette = self.store.theme.palette();
        egui::Panel::top("topbar")
            .resizable(false)
            .exact_size(TOOLBAR_HEIGHT)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(palette.raised)
                    .inner_margin(egui::Margin::symmetric(SPACE_SM as i8, 0)),
            )
            .show(root, |ui| {
                let panel_bounds = ui.clip_rect();
                let draggable_rect = egui::Rect::from_min_max(
                    egui::pos2(panel_bounds.min.x + TRAFFIC_LIGHT_INSET, panel_bounds.min.y),
                    panel_bounds.max,
                );
                let title_bar_response = ui.interact(
                    draggable_rect,
                    ui.scope_id().with("topbar_drag"),
                    egui::Sense::click_and_drag(),
                );

                // Zero-allocation stack buffer for topbar control exclusion bounds.
                // 24 entries comfortably cover the traffic-lights inset, all navigation tabs,
                // brand mark, action buttons, and rate limit indicators without heap allocations.
                let mut control_rects = [egui::Rect::NOTHING; 24];
                let mut control_count = 0;
                let mut register_control = |rect: egui::Rect| {
                    if control_count < control_rects.len() {
                        control_rects[control_count] = rect;
                        control_count += 1;
                    }
                };

                // Exclude macOS window buttons (traffic lights inset).
                register_control(egui::Rect::from_min_max(
                    panel_bounds.min,
                    egui::pos2(panel_bounds.min.x + TRAFFIC_LIGHT_INSET, panel_bounds.max.y),
                ));

                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_XS;
                    // The three window buttons live at the top left of this
                    // strip now, so the toolbar's own content starts after them.
                    ui.add_space(TRAFFIC_LIGHT_INSET - SPACE_SM - SPACE_XS);
                    let wordmark = RichText::new("Operon")
                        .size(14.0)
                        .strong()
                        .color(palette.text_strong);
                    // Mark and word are one control, so there is one hover
                    // target and one click target rather than two widgets that
                    // happen to sit together. A build whose bundled mark will
                    // not decode still gets a button, with the word alone.
                    let brand = match brand_mark_image(ui.ctx(), 18.0) {
                        Some(mark) => egui::Button::image_and_text(mark, wordmark),
                        None => egui::Button::new(wordmark),
                    };
                    let brand_res = ui.add(
                        brand
                            .stroke(egui::Stroke::NONE)
                            .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
                    );
                    paint_button_focus(ui, &brand_res, palette);
                    register_control(brand_res.rect);
                    if brand_res.on_hover_text(tr("ホーム")).clicked() {
                        self.page = Page::Home;
                    }
                    ui.add_space(SPACE_XS);
                    // No プロジェクト tab: a project's detail opens beside the
                    // session column, so セッション is current on both
                    // (change 329).
                    let usage = self.usage_entries(palette);
                    for (page, icon, label) in [
                        (Page::Home, ICON_TREE_MAIN, tr("ホーム")),
                        (Page::Sessions, ICON_SHOW, tr("セッション")),
                        (Page::Browser, ICON_BROWSER, tr("ブラウザ")),
                    ] {
                        let current = self.page == page
                            || (page == Page::Sessions && self.page.has_session_column());
                        let tab_res = if page == Page::Browser {
                            let compact_right =
                                self.build_toolbar_labels(palette, false, true).width(ui);
                            let full_browser_w = text_width(ui, &format!("{icon}  {label}"), 13.5)
                                + 2.0 * ui.spacing().button_padding.x
                                + ui.spacing().item_spacing.x;
                            let tight_for_controls =
                                full_browser_w + compact_right + 4.0 > ui.available_width();
                            let tight_for_usage = !usage.is_empty() && {
                                let with_keys =
                                    self.build_toolbar_labels(palette, true, false).width(ui);
                                let usage_full = self.usage_strip_full_width(ui, palette, &usage);
                                full_browser_w + with_keys + usage_full.max(USAGE_ROOM)
                                    > ui.available_width()
                            };
                            if tight_for_controls || tight_for_usage {
                                let res = icon_button(ui, palette, icon, label);
                                if current {
                                    paint_tab_mark(ui, res.rect, palette);
                                }
                                res
                            } else {
                                nav_tab(ui, palette, icon, label, current)
                            }
                        } else {
                            nav_tab(ui, palette, icon, label, current)
                        };
                        register_control(tab_res.rect);
                        if tab_res.clicked() {
                            if page == Page::Browser {
                                self.open_browser_hub();
                            } else {
                                self.page = page;
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let bar = self.toolbar_labels(ui, palette, !usage.is_empty());
                        let settings_res = icon_button(ui, palette, ICON_SETTINGS, tr("設定"));
                        register_control(settings_res.rect);
                        if settings_res.clicked() {
                            self.page = Page::Settings;
                        }
                        // One "+" in the window, and it starts a session: the
                        // project picker it used to be is the column's +,
                        // ⌘O, and a drop.
                        let new_session_res = bar.new_session.hint(primary_button(
                            ui,
                            palette,
                            ICON_ADD,
                            &bar.new_session.text,
                        ));
                        register_control(new_session_res.rect);
                        if new_session_res.clicked() {
                            self.open_new_session();
                        }
                        let search_res = if bar.marks {
                            icon_button(ui, palette, ICON_SEARCH, &bar.search.full)
                        } else {
                            bar.search
                                .hint(icon_text_button(ui, ICON_SEARCH, &bar.search.text))
                        };
                        register_control(search_res.rect);
                        if search_res.clicked() {
                            self.open_command_palette();
                        }
                        // While a session waits for a person, the way to it
                        // stays in reach from every page. Gone while none
                        // does: a zero is not something to act on.
                        if let Some(waiting) = &bar.attention {
                            let attention_res = waiting
                                .hint(icon_text_button(ui, ICON_ATTENTION, &waiting.text))
                                .on_hover_text(tr("次の要対応セッションへ移動します"));
                            register_control(attention_res.rect);
                            if attention_res.clicked() {
                                self.open_next_waiting_session();
                            }
                        }
                        // Left of the controls in this right-to-left row:
                        // a fact rather than a way somewhere, so it sits before
                        // the things that are.
                        if let Some(pill) = bar.remote {
                            register_control(self.ui_remote_status_pill(ui, palette, pill));
                        }
                        if let Some(usage_rect) = self.ui_account_usage(ui, palette, usage) {
                            register_control(usage_rect);
                        }
                    });
                });

                // Synchronize OS-reported viewport maximize state in a single query.
                if let Some(maximized) = ctx.input(|i| i.viewport().maximized) {
                    self.window_maximized = maximized;
                }

                // Defensive hit testing: coordinates must lie strictly inside the draggable
                // toolbar region, must not collide with any child control, and must fail closed.
                let is_over_control = |pos: egui::Pos2| -> bool {
                    !draggable_rect.contains(pos)
                        || control_rects[..control_count]
                            .iter()
                            .any(|rect| rect.contains(pos))
                };

                if title_bar_response.double_clicked() {
                    let pos =
                        ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()));
                    if let Some(pos) = pos {
                        if !is_over_control(pos) {
                            let new_state = !self.window_maximized;
                            self.window_maximized = new_state;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(new_state));
                        }
                    }
                } else if title_bar_response.drag_started_by(egui::PointerButton::Primary) {
                    let origin = ctx.input(|i| {
                        i.pointer
                            .press_origin()
                            .or_else(|| i.pointer.interact_pos())
                    });
                    if let Some(origin) = origin {
                        if !is_over_control(origin) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                    }
                }
            });
        // The toolbar and the page below it are two surfaces of nearly the same
        // value, so the hairline is what says where one ends. There are no
        // shadows in the content area.
        egui::Panel::top("topbar-rule")
            .resizable(false)
            .exact_size(1.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(palette.border_subtle))
            .show(root, |_| {});
        self.ui_hooks_setup_banner(root, palette);
    }
}
