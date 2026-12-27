//! Projects without a physical folder on disk (change 410).
//!
//! A pathless project is stored as an ordinary `Project` record with an empty
//! `path` (`PathBuf::new()`), distinct from 「未分類」 (`UNSORTED_PROJECT_ID`).
//! Sessions started in one run in the user's home folder (`~`) with repository
//! scanning disabled and `auto_approve` forced off; a real folder can be linked
//! later through 「フォルダを関連付け…」.
//!
//! A child of `src/app.rs` so neither `src/app.rs` nor `src/app/screens.rs`
//! exceeds the module-size band. Contains no direct filesystem I/O, process
//! spawning, or color literals.

use crate::*;

/// Who opened the pathless-project creation sheet, and where the new project
/// should land once created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathlessProjectTarget {
    /// First-launch screen or folder picker opened from `Projects`.
    Projects,
    /// Session column `+`, empty-space menu, or empty-column CTA.
    SessionColumn,
    /// A group heading menu: created and filed last into the group.
    Group(Uuid),
    /// The 新しいセッション sheet: switches the sheet to the new project.
    LaunchSheet,
}

impl PathlessProjectTarget {
    /// Maps a folder-picker target to the corresponding pathless creation
    /// target, if that picker supports creating a project without a folder.
    pub(crate) fn from_folder_picker(target: FolderPickerTarget) -> Option<Self> {
        match target {
            FolderPickerTarget::Projects => Some(Self::Projects),
            FolderPickerTarget::SessionColumn => Some(Self::SessionColumn),
            FolderPickerTarget::Group(group) => Some(Self::Group(group)),
            FolderPickerTarget::LaunchSheet => Some(Self::LaunchSheet),
            FolderPickerTarget::WorkspaceScan | FolderPickerTarget::LinkProject(_) => None,
        }
    }
}

/// Modal sheet state for creating a project with just a name.
#[derive(Debug, Clone)]
pub(crate) struct PathlessProjectSheet {
    pub(crate) target: PathlessProjectTarget,
    pub(crate) name_input: String,
    pub(crate) focus_field: bool,
    pub(crate) composing: bool,
    pub(crate) error: Option<String>,
}

enum PathlessSheetAct {
    Cancel,
    Submit,
}

impl OperonApp {
    pub(crate) fn add_project_path(&mut self, path: PathBuf) -> bool {
        self.try_add_project_path(path) == ProjectAddition::Added
    }

    /// Like `add_project_path`, and says why a folder was not added, so a
    /// caller never has to read the notice's (translated) text to find out.
    pub(crate) fn try_add_project_path(&mut self, path: PathBuf) -> ProjectAddition {
        let project_id = match self.register_project_folder(path) {
            Ok(RegisteredProject::New(project_id)) => project_id,
            Ok(RegisteredProject::Existing(existing_id)) => {
                self.open_project_detail(existing_id);
                self.notice = Some(tr("そのプロジェクトは追加済みのため、開きました。").into());
                return ProjectAddition::Declined;
            }
            Err(declined) => return declined,
        };
        self.open_project_detail(project_id);
        self.project_tab = ProjectTab::Overview;
        self.show_added_project(project_id);
        self.notice = Some(tr("プロジェクトを追加しました。").into());
        ProjectAddition::Added
    }

    pub(crate) fn add_dropped_folders(&mut self, dropped: Vec<egui::DroppedFileHandle>) {
        let (folders, rejected_count) = dropped_project_folders(&dropped);
        if folders.is_empty() {
            self.notice = Some(tr("Finder からフォルダをドロップすると追加できます。").into());
            return;
        }
        let folder_count = folders.len();
        let mut added = 0;
        let mut save_error = None;
        for path in folders {
            match self.try_add_project_path(path) {
                ProjectAddition::Added => added += 1,
                ProjectAddition::NotSaved => save_error = self.notice.clone(),
                ProjectAddition::Declined => {}
            }
        }
        let duplicates_or_failed = folder_count.saturating_sub(added);
        if folder_count > 1 || rejected_count > 0 || duplicates_or_failed > 0 {
            // The column lists what was added; there is no list page to land on
            // (change 329).
            self.page = Page::Sessions;
            self.notice = Some(if let Some(error) = save_error {
                tf!(
                    "{added} 件のプロジェクトフォルダを追加しました。{error}",
                    added = added,
                    error = error
                )
            } else {
                tf!(
                    "{added} 件のプロジェクトフォルダを追加しました。{duplicates}{rejected}",
                    added = added,
                    duplicates = if duplicates_or_failed > 0 {
                        tf!(" {duplicates_or_failed} 件のフォルダは登録済みか、保存できませんでした。", duplicates_or_failed = duplicates_or_failed)
                    } else {
                        String::new()
                    },
                    rejected = if rejected_count > 0 {
                        tf!(
                            " フォルダではない {rejected_count} 件を無視しました。",
                            rejected_count = rejected_count
                        )
                    } else {
                        String::new()
                    }
                )
            });
        }
    }

    /// Opens the pathless-project creation sheet, closing the folder picker if
    /// it was showing.
    pub(crate) fn open_pathless_project_sheet(&mut self, target: PathlessProjectTarget) {
        let launching = self
            .launch_progress
            .as_ref()
            .is_some_and(|progress| !progress.dismissed);
        if launching || self.restore_progress.is_some() {
            return;
        }
        if self.command_palette_open {
            self.close_command_palette();
        }
        self.folder_picker = None;
        self.pathless_project_sheet = Some(PathlessProjectSheet {
            target,
            name_input: String::new(),
            focus_field: true,
            composing: false,
            error: None,
        });
    }

    pub(crate) fn close_pathless_project_sheet(&mut self) {
        self.pathless_project_sheet = None;
    }

    /// Registers a pathless project with `name` (trimmed, capped at 80 chars).
    pub(crate) fn register_pathless_project(
        &mut self,
        name: String,
    ) -> Result<Uuid, ProjectAddition> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            self.notice = Some(tr("プロジェクト名を入力してください。").into());
            return Err(ProjectAddition::Declined);
        }
        let name: String = trimmed.chars().take(80).collect();
        let project = Project {
            id: Uuid::new_v4(),
            path: PathBuf::new(),
            name,
            added_at: now(),
        };
        let previous_store = self.store.clone();
        let project_id = project.id;
        self.store.projects.push(project);
        if !self.persist() {
            self.store = previous_store;
            return Err(ProjectAddition::NotSaved);
        }
        self.ensure_item_appearance(project_id);
        Ok(project_id)
    }

    /// Files or selects a newly created pathless project according to where
    /// creation was started.
    pub(crate) fn apply_pathless_project_for_target(
        &mut self,
        target: PathlessProjectTarget,
        project_id: Uuid,
    ) {
        match target {
            PathlessProjectTarget::Projects => {
                self.open_project_detail(project_id);
                self.project_tab = ProjectTab::Overview;
                self.show_added_project(project_id);
            }
            PathlessProjectTarget::SessionColumn => {
                if self.page == Page::Project {
                    self.open_project_detail(project_id);
                } else {
                    let workspace_context = self.selected_session;
                    self.select_project(Some(project_id));
                    self.set_terminal_session_context(workspace_context);
                    self.page = Page::Sessions;
                    self.select_workspace_project(project_id);
                }
                self.show_added_project(project_id);
                self.reveal_in_column(session_crumb::CrumbStep::Project(project_id));
            }
            PathlessProjectTarget::Group(group) => {
                if self.page == Page::Project {
                    self.open_project_detail(project_id);
                } else {
                    let workspace_context = self.selected_session;
                    self.select_project(Some(project_id));
                    self.set_terminal_session_context(workspace_context);
                    self.page = Page::Sessions;
                    self.select_workspace_project(project_id);
                }
                self.show_added_project(project_id);
                self.reveal_in_column(session_crumb::CrumbStep::Project(project_id));
                if let Some(entry) = self
                    .session_arrangement
                    .groups
                    .iter()
                    .find(|g| g.id == group)
                {
                    let (holds, folded) = (entry.projects.contains(&project_id), entry.folded);
                    if !holds {
                        self.apply_column_drop(
                            project_id,
                            ColumnDrop::Group {
                                group,
                                before: None,
                            },
                        );
                    }
                    if folded {
                        self.toggle_group_fold(group);
                    }
                }
            }
            PathlessProjectTarget::LaunchSheet => {
                self.point_launch_sheet_at(project_id);
                self.show_added_project(project_id);
            }
        }
        self.notice_briefly(tr("フォルダなしのプロジェクトを作成しました。"));
    }

    pub(crate) fn submit_pathless_project_sheet(&mut self) {
        let Some(sheet) = self.pathless_project_sheet.as_mut() else {
            return;
        };
        let name = sheet.name_input.trim().to_owned();
        if name.is_empty() {
            sheet.error = Some(tr("プロジェクト名を入力してください。").into());
            sheet.focus_field = true;
            return;
        }
        let target = sheet.target;
        match self.register_pathless_project(name) {
            Ok(project_id) => {
                self.pathless_project_sheet = None;
                self.apply_pathless_project_for_target(target, project_id);
            }
            Err(_) => {
                if let Some(sheet) = self.pathless_project_sheet.as_mut() {
                    sheet.error = self.notice.clone();
                    sheet.focus_field = true;
                }
            }
        }
    }

    /// The modal sheet for creating a project by name alone (IME-safe).
    pub(crate) fn ui_pathless_project_sheet(&mut self, ctx: &egui::Context) {
        let Some(mut sheet) = self.pathless_project_sheet.take() else {
            return;
        };
        let palette = self.store.theme.palette();
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("pathless-project-scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(rect, 0.0, palette.scrim);
            });
        let (step, composing) = ctx.input(|input| find_bar_step(&input.events, sheet.composing));
        let conversion = sheet.composing
            || composing
            || ctx.input(|input| {
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Ime(_)))
            });
        sheet.composing = composing;
        let escape = ctx.input_mut(|input| {
            input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
            if conversion {
                return false;
            }
            input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
        });
        let enter = !conversion && step == Some(true);
        if conversion && ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            sheet.focus_field = true;
        }
        let mut act = if escape {
            Some(PathlessSheetAct::Cancel)
        } else if enter {
            Some(PathlessSheetAct::Submit)
        } else {
            None
        };
        let field_id = egui::Id::unique("pathless-project-name");
        const WIDTH: f32 = 440.0;
        egui::Area::new(egui::Id::unique("pathless-project-sheet"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(
                screen.center().x - WIDTH / 2.0 - SPACE_LG,
                screen.top() + screen.height() * 0.2,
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
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr("フォルダなしでプロジェクトを作成"))
                                    .size(16.0)
                                    .strong()
                                    .color(palette.text_strong),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if small_icon_button(ui, palette, ICON_CLOSE, tr("閉じる"))
                                        .clicked()
                                    {
                                        act = Some(PathlessSheetAct::Cancel);
                                    }
                                },
                            );
                        });
                        ui.add_space(SPACE_XS);
                        ui.label(
                            RichText::new(tr(
                                "セッションはホームフォルダ (~) で実行されます。フォルダは後から関連付けられます。",
                            ))
                            .small()
                            .color(palette.text_muted),
                        );
                        ui.add_space(SPACE_SM);
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut sheet.name_input)
                                .id(field_id)
                                .char_limit(80)
                                .hint_text(tr("例: リサーチ・デザイン・チーム共通"))
                                .desired_width(f32::INFINITY)
                                .lock_focus(true),
                        );
                        if sheet.focus_field {
                            sheet.focus_field = false;
                            field.request_focus();
                        }
                        if field.changed() && sheet.error.is_some() && !sheet.name_input.trim().is_empty() {
                            sheet.error = None;
                        }
                        if let Some(error) = &sheet.error {
                            ui.add_space(SPACE_XS);
                            ui.label(RichText::new(error).small().color(palette.danger));
                        }
                        ui.add_space(SPACE_MD);
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let ready = !sheet.name_input.trim().is_empty();
                                    ui.add_enabled_ui(ready, |ui| {
                                        if primary_button(ui, palette, ICON_ADD, tr("作成")).clicked()
                                        {
                                            act = Some(PathlessSheetAct::Submit);
                                        }
                                    });
                                    if secondary_button(ui, tr("キャンセル")).clicked() {
                                        act = Some(PathlessSheetAct::Cancel);
                                    }
                                },
                            );
                        });
                    });
            });
        self.pathless_project_sheet = Some(sheet);
        match act {
            Some(PathlessSheetAct::Cancel) => self.close_pathless_project_sheet(),
            Some(PathlessSheetAct::Submit) => self.submit_pathless_project_sheet(),
            None => {}
        }
    }

    /// Overview tab for a pathless project: links to attach a folder, session
    /// count, start button, and recent sessions.
    pub(crate) fn ui_pathless_overview(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        ui.add_space(SPACE_MD);
        card_frame(palette).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(tr("このプロジェクトにはフォルダが関連付けられていません。"))
                    .strong()
                    .color(palette.text_strong),
            );
            ui.label(
                RichText::new(tr(
                    "セッションはホームフォルダ (~) で実行されます。Git・ファイル・ナレッジを使うにはフォルダを関連付けてください。",
                ))
                .size(12.5)
                .color(palette.text_muted),
            );
            ui.add_space(SPACE_SM);
            if primary_button(ui, palette, ICON_FOLDER_OPEN, tr("フォルダを関連付け…")).clicked()
            {
                self.open_folder_picker(FolderPickerTarget::LinkProject(project.id));
            }
        });
        ui.add_space(SPACE_MD);
        let session_count = self
            .store
            .sessions
            .iter()
            .filter(|session| session.project_id == project.id)
            .count();
        screens::overview_tile(ui, palette, tr("セッション"), &session_count.to_string());
        ui.add_space(SPACE_MD);
        if icon_text_button(ui, ICON_ADD, tr("新しいセッション")).clicked() {
            self.open_project_session_setup(project.id);
        }
        ui.add_space(SPACE_LG);
        ui.label(
            RichText::new(tr("このプロジェクトのセッション"))
                .size(15.0)
                .strong()
                .color(palette.text_strong),
        );
        ui.add_space(SPACE_SM);
        let mut sessions: Vec<&Session> = self
            .store
            .sessions
            .iter()
            .filter(|session| session.project_id == project.id)
            .collect();
        sessions.sort_by_key(|session| std::cmp::Reverse(session.created_at));
        let sessions: Vec<Session> = sessions.into_iter().take(8).cloned().collect();
        if sessions.is_empty() {
            ui.label(RichText::new(tr("セッションはまだありません。")).weak());
        }
        for session in &sessions {
            self.home_session_row(ui, session, "project");
        }
    }

    /// Placeholder shown for folder-backed tabs on a pathless project.
    pub(crate) fn ui_pathless_tab_placeholder(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        tab: ProjectTab,
    ) {
        let palette = self.store.theme.palette();
        ui.add_space(SPACE_LG);
        ui.vertical_centered(|ui| {
            card_frame(palette).show(ui, |ui| {
                ui.set_max_width(420.0);
                ui.label(
                    RichText::new(tab.label())
                        .size(15.0)
                        .strong()
                        .color(palette.text_strong),
                );
                ui.add_space(SPACE_XS);
                ui.label(
                    RichText::new(tr(
                        "このタブを使うには、プロジェクトにフォルダを関連付けてください。",
                    ))
                    .color(palette.text_muted),
                );
                ui.add_space(SPACE_SM);
                if primary_button(ui, palette, ICON_FOLDER_OPEN, tr("フォルダを関連付け…"))
                    .clicked()
                {
                    self.open_folder_picker(FolderPickerTarget::LinkProject(project.id));
                }
            });
        });
    }

    /// The 「作業場所」 row of the launch sheet, extracted from `screens.rs`.
    pub(crate) fn ui_launch_location_row(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        project: &Project,
    ) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("作業場所"))
                    .strong()
                    .color(palette.text_strong),
            );
            if !project.has_folder() {
                ui.label(RichText::new(tr("ホームフォルダ (~)")).color(palette.accent_text));
                ui.label(
                    RichText::new(tr("フォルダ未設定"))
                        .small()
                        .color(palette.text_muted),
                );
                return;
            }
            let worktree_active = !self.session_path_input.trim().is_empty();
            let target_path = if worktree_active {
                PathBuf::from(self.session_path_input.trim())
            } else {
                project.path.clone()
            };
            let folder_chip = if worktree_active {
                // From the worktree tab's cache, never from `git`: this row is
                // drawn every frame the sheet is open, and a child process here
                // would block the window on every keystroke typed into it.
                let branch = self
                    .worktree_cache
                    .get(&project.id)
                    .and_then(|worktrees| worktrees.as_ref().ok())
                    .and_then(|worktrees| {
                        worktrees
                            .iter()
                            .find(|worktree| worktree.path == target_path)
                            .and_then(|worktree| worktree.branch.clone())
                    })
                    .unwrap_or_default();
                if branch.is_empty() {
                    "worktree".to_owned()
                } else {
                    tf!("ワークツリー: {branch}", branch = branch)
                }
            } else {
                tr("プロジェクト直下").to_owned()
            };
            ui.label(RichText::new(folder_chip).color(palette.accent_text));
            if worktree_active && secondary_button(ui, tr("プロジェクト直下に戻す")).clicked()
            {
                self.session_path_input.clear();
                self.session_path_project = None;
            }
            if small_icon_button(
                ui,
                palette,
                ICON_OPEN_EXTERNAL,
                tr("作業フォルダを Finder で表示"),
            )
            .clicked()
            {
                let reveal_target = target_path.clone();
                self.request_system_action(tr("Finder で表示"), move || {
                    reveal_path(&reveal_target)
                });
            }
        });
    }
}
