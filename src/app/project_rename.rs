use crate::*;

pub(crate) enum ProjectHeadingMenuAction {
    StartSession,
    Rename,
    ResetName,
    LinkFolder,
    Appearance,
    AddProject,
    /// Into a group, or out of one with `None` (change 353).
    Regroup(Option<Uuid>),
    Remove,
}

pub(crate) fn project_default_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Project")
        .to_owned()
}

pub(crate) fn workspace_inline_name_editor(
    ui: &mut egui::Ui,
    input: &mut String,
    needs_focus: &mut bool,
    width: f32,
    height: f32,
    font_size: Option<f32>,
    hint: &str,
) -> Option<bool> {
    // A margin of its own: egui 0.37 takes a field's from `button_padding`,
    // which the tab row zeroes, and the name was painted over the border
    // (change 399).
    let mut text_edit = egui::TextEdit::singleline(input)
        .hint_text(hint)
        .margin(egui::Margin::symmetric(6, 2))
        .align(egui::Align2::LEFT_CENTER);
    if let Some(size) = font_size {
        text_edit = text_edit.font(egui::FontId::proportional(size));
    }
    let editor = ui.add_sized(egui::vec2(width, height), text_edit);
    if *needs_focus {
        editor.request_focus();
        let mut state = egui::TextEdit::load_state(ui.ctx(), editor.id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(input.chars().count()),
            )));
        egui::TextEdit::store_state(ui.ctx(), editor.id, state);
        *needs_focus = false;
        return None;
    }
    rename_decision(ui, &editor)
}

/// The one rule every rename editor ends by: `Some(true)` saves, `Some(false)`
/// cancels. Leaving the field saves, so a typed name is not lost to a click.
/// An Esc beside the input method's own events ends a conversion, not the
/// rename, and the field asks for the keyboard egui took back.
pub(crate) fn rename_decision(ui: &egui::Ui, editor: &egui::Response) -> Option<bool> {
    let (escape, ime) = ui.input(|input| {
        (
            input.key_pressed(egui::Key::Escape),
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Ime(egui::ImeEvent::Preedit { .. } | egui::ImeEvent::Commit(_))
                )
            }),
        )
    });
    if escape && ime {
        editor.request_focus();
        None
    } else if escape {
        Some(false)
    } else {
        editor.lost_focus().then_some(true)
    }
}

/// The same editor at either name, in the 12px both names are drawn in; return
/// the save/cancel decision so a caller can finish borrowing row metadata
/// before changing the store.
pub(crate) fn workspace_session_name_editor(
    ui: &mut egui::Ui,
    input: &mut String,
    needs_focus: &mut bool,
    width: f32,
) -> Option<bool> {
    workspace_inline_name_editor(
        ui,
        input,
        needs_focus,
        width,
        CONTROL_HEIGHT_SMALL,
        Some(12.0),
        tr("セッション名"),
    )
}

pub(crate) fn ui_project_heading_menu(
    ui: &mut egui::Ui,
    palette: &Palette,
    has_folder: bool,
    custom_named: bool,
    (groups, in_group): (&[(Uuid, String)], Option<Uuid>),
) -> Option<ProjectHeadingMenuAction> {
    let mut action = None;
    // Create, edit, move, then delete (change 370).
    if menu_item(ui, palette, ICON_ADD, tr("セッションを開始"), false).clicked() {
        action = Some(ProjectHeadingMenuAction::StartSession);
        ui.close();
    }
    if OperonApp::ui_column_add_project_item(ui, palette) {
        action = Some(ProjectHeadingMenuAction::AddProject);
    }
    ui.separator();
    if menu_item(ui, palette, ICON_EDIT, tr("名前を変更"), false).clicked() {
        action = Some(ProjectHeadingMenuAction::Rename);
        ui.close();
    }
    if !has_folder
        && menu_item(
            ui,
            palette,
            ICON_FOLDER_OPEN,
            tr("フォルダを関連付け…"),
            false,
        )
        .clicked()
    {
        action = Some(ProjectHeadingMenuAction::LinkFolder);
        ui.close();
    }
    if has_folder
        && custom_named
        && menu_item(ui, palette, ICON_RESUME, tr("フォルダ名に戻す"), false).clicked()
    {
        action = Some(ProjectHeadingMenuAction::ResetName);
        ui.close();
    }
    if menu_item(
        ui,
        palette,
        ICON_APPEARANCE,
        tr("アイコンと色を変更…"),
        false,
    )
    .clicked()
    {
        action = Some(ProjectHeadingMenuAction::Appearance);
        ui.close();
    }
    if let Some(choice) = OperonApp::ui_project_group_items(ui, palette, groups, in_group) {
        action = Some(ProjectHeadingMenuAction::Regroup(choice));
    }
    ui.separator();
    // Removal asks in the detail, where the project is shown whole (change 329).
    if menu_item(ui, palette, ICON_DELETE, tr("プロジェクトを削除…"), true).clicked() {
        action = Some(ProjectHeadingMenuAction::Remove);
        ui.close();
    }
    action
}

/// The width a project's name keeps beside the buttons of its heading.
const PROJECT_NAME_LEAST: f32 = 160.0;

impl OperonApp {
    pub(crate) fn begin_project_rename(&mut self, project_id: Uuid) {
        if project_id == UNSORTED_PROJECT_ID {
            return;
        }
        let Some(project) = self
            .store
            .projects
            .iter()
            .find(|project| project.id == project_id && !project.is_unsorted())
            .cloned()
        else {
            return;
        };
        self.cancel_session_rename();
        self.renaming_project = Some(project.id);
        self.project_rename_input = project.name;
        self.project_rename_in_detail = false;
        self.project_rename_needs_focus = true;
    }

    pub(crate) fn begin_project_rename_in_detail(&mut self, project_id: Uuid) {
        self.begin_project_rename(project_id);
        if self.renaming_project == Some(project_id) {
            self.project_rename_in_detail = true;
        }
    }

    pub(crate) fn cancel_project_rename(&mut self) {
        self.renaming_project = None;
        self.project_rename_input.clear();
        self.project_rename_needs_focus = false;
        self.project_rename_in_detail = false;
    }

    /// Commit an inline project rename. An empty name would leave a project
    /// without a label in the sidebar and palette, so it keeps the previous one.
    pub(crate) fn commit_project_rename(&mut self) {
        let Some(project_id) = self.renaming_project.take() else {
            return;
        };
        let name = self.project_rename_input.trim().to_owned();
        self.project_rename_input.clear();
        self.project_rename_needs_focus = false;
        self.project_rename_in_detail = false;
        if name.is_empty() {
            self.notice =
                Some(tr("プロジェクト名は空にできません。前の名前のままにしました。").into());
            return;
        }
        let previous_store = self.store.clone();
        let Some(project) = self
            .store
            .projects
            .iter_mut()
            .find(|project| project.id == project_id && !project.is_unsorted())
        else {
            return;
        };
        if project.name == name {
            return;
        }
        project.name = name;
        if !self.persist() {
            self.store = previous_store;
        }
    }

    /// Restore a custom-named project's display name back to its folder name.
    pub(crate) fn reset_project_name_to_folder(&mut self, project_id: Uuid) {
        if project_id == UNSORTED_PROJECT_ID {
            return;
        }
        if self.renaming_project == Some(project_id) {
            self.cancel_project_rename();
        }
        let previous_store = self.store.clone();
        let Some(project) = self
            .store
            .projects
            .iter_mut()
            .find(|project| project.id == project_id && project.has_folder())
        else {
            return;
        };
        let default_name = project_default_name(&project.path);
        if project.name == default_name {
            return;
        }
        project.name = default_name;
        if !self.persist() {
            self.store = previous_store;
        }
    }

    pub(crate) fn ui_project_detail_header(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = &self.store.theme.palette();
        let mut remove_requested = false;
        let mut rename_requested = false;
        let mut reset_name_requested = false;
        let mut link_folder_requested = false;
        let mut appearance_requested = false;
        let mut rename_finished = None;
        let renaming_here =
            self.renaming_project == Some(project.id) && self.project_rename_in_detail;
        let (remove, link) = (tr("プロジェクトを削除…"), tr("フォルダを関連付け…"));
        ui.horizontal(|ui| {
            let appearance = self.item_appearance(project.id);
            if self
                .ui_item_icon_badge(
                    ui,
                    palette,
                    &appearance,
                    PROJECT_DETAIL_ICON_SIZE,
                    false,
                    true,
                )
                .clicked()
            {
                appearance_requested = true;
            }
            ui.add_space(SPACE_XS);
            // The buttons at the right end are measured first: the row laid
            // them over a long name, and over any name when there is no folder.
            // With no room for their words, they are their icons (change 430).
            let gap = ui.spacing().item_spacing.x;
            let around = 2.0 * ui.spacing().button_padding.x + gap;
            let worded = |icon: &str, label: &str| {
                text_width(ui, &format!("{icon}  {label}"), 13.5) + around
            };
            let square = CONTROL_HEIGHT + gap;
            let mut words = worded(ICON_DELETE, remove);
            let mut word_icons = square;
            let mut icons = square;
            if project.has_folder() {
                icons += square;
            } else {
                words += worded(ICON_FOLDER_OPEN, link);
                word_icons += square;
            }
            if !renaming_here {
                icons += square;
            }
            let room = ui.available_width() - icons;
            let in_words = room - words >= PROJECT_NAME_LEAST;
            let max_title_width =
                (room - if in_words { words } else { word_icons }).max(PROJECT_NAME_LEAST);
            ui.vertical(|ui| {
                ui.set_max_width(max_title_width);
                if renaming_here {
                    rename_finished = workspace_inline_name_editor(
                        ui,
                        &mut self.project_rename_input,
                        &mut self.project_rename_needs_focus,
                        max_title_width.clamp(PROJECT_NAME_LEAST, 360.0),
                        CONTROL_HEIGHT + 4.0,
                        Some(20.0),
                        tr("プロジェクト名"),
                    );
                } else {
                    let title_res = ui
                        .add(
                            egui::Label::new(
                                RichText::new(&project.name)
                                    .size(24.0)
                                    .strong()
                                    .color(palette.text_strong),
                            )
                            .truncate()
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_text(tr("ダブルクリックで名前を変更"));
                    if title_res.double_clicked() {
                        rename_requested = true;
                    }
                    title_res.context_menu(|ui| {
                        if menu_item(ui, palette, ICON_EDIT, tr("名前を変更"), false).clicked()
                        {
                            rename_requested = true;
                            ui.close();
                        }
                        if !project.has_folder()
                            && menu_item(
                                ui,
                                palette,
                                ICON_FOLDER_OPEN,
                                tr("フォルダを関連付け…"),
                                false,
                            )
                            .clicked()
                        {
                            link_folder_requested = true;
                            ui.close();
                        }
                        if project.has_folder()
                            && project.name != project_default_name(&project.path)
                            && menu_item(ui, palette, ICON_RESUME, tr("フォルダ名に戻す"), false)
                                .clicked()
                        {
                            reset_name_requested = true;
                            ui.close();
                        }
                        if menu_item(
                            ui,
                            palette,
                            ICON_APPEARANCE,
                            tr("アイコンと色を変更…"),
                            false,
                        )
                        .clicked()
                        {
                            appearance_requested = true;
                            ui.close();
                        }
                    });
                }
                ui.label(
                    RichText::new(project.path_summary())
                        .size(12.5)
                        .color(palette.text_muted),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = |ui: &mut egui::Ui, icon: &str, label: &str| {
                    if in_words && icon == ICON_DELETE {
                        verb_button(ui, palette, icon, label, true)
                    } else if in_words {
                        icon_text_button(ui, icon, label)
                    } else {
                        icon_button(ui, palette, icon, label)
                    }
                };
                if button(ui, ICON_DELETE, remove)
                    .on_hover_text(tr("Operon の記録からこのプロジェクトを外します"))
                    .clicked()
                {
                    remove_requested = true;
                }
                if project.has_folder() {
                    if icon_button(ui, palette, ICON_FOLDER_OPEN, tr("Finder で表示")).clicked()
                    {
                        let path = project.path.clone();
                        self.request_system_action(tr("Finder で表示"), move || {
                            reveal_path(&path)
                        });
                    }
                } else if button(ui, ICON_FOLDER_OPEN, link).clicked() {
                    link_folder_requested = true;
                }
                if !renaming_here && icon_button(ui, palette, ICON_EDIT, tr("名前を変更")).clicked()
                {
                    rename_requested = true;
                }
                if icon_button(ui, palette, ICON_APPEARANCE, tr("アイコンと色を変更")).clicked()
                {
                    appearance_requested = true;
                }
            });
        });
        ui.add_space(SPACE_MD);
        hairline(ui, palette);
        ui.add_space(SPACE_LG);
        match rename_finished {
            Some(true) => self.commit_project_rename(),
            Some(false) => self.cancel_project_rename(),
            None => {}
        }
        if rename_requested {
            self.begin_project_rename_in_detail(project.id);
        }
        if reset_name_requested {
            self.reset_project_name_to_folder(project.id);
        }
        if link_folder_requested {
            self.open_folder_picker(FolderPickerTarget::LinkProject(project.id));
        }
        if appearance_requested {
            self.open_appearance_picker(
                project.id,
                AppearanceTargetKind::Project,
                project.name.clone(),
            );
        }
        if remove_requested {
            self.pending_project_removal = Some(project.id);
        }
    }
}
