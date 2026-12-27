//! What the session page's column can add (change 319): a new session, a
//! project, or the projects a workspace scan finds (change 329), from the +
//! beside the column's heading, a right-click on the column's empty space, or
//! a right-click on a project's heading. A project added here stays in the
//! column, unfolded and chosen as the workspace's project, rather than opening
//! its detail as the other entries do.
//!
//! A child of `src/app.rs`, like `launch_menu.rs`, so that neither `app.rs`
//! nor `screens.rs` grows past its size band.

use crate::*;

/// One thing the column offers to add.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColumnAdd {
    /// 「新しいセッション…」: the 新しいセッション sheet, as ⌘N opens it.
    Session,
    /// 「プロジェクトを追加…」: the folder picker, for the column.
    Project,
    /// 「フォルダなしでプロジェクトを作成…」: name-only project at home (change 410).
    PathlessProject,
    /// 「ワークスペースをスキャン…」: the Git repositories under a folder, as the
    /// first-launch block offers (change 329: it was the projects page's).
    Scan,
    /// 「グループを作成」: an empty project group at the top (change 353).
    Group,
}

impl ColumnAdd {
    pub(crate) fn label(self) -> &'static str {
        match self {
            ColumnAdd::Session => tr("新しいセッション…"),
            ColumnAdd::Project => tr("プロジェクトを追加…"),
            ColumnAdd::PathlessProject => tr("フォルダなしでプロジェクトを作成…"),
            ColumnAdd::Scan => tr("ワークスペースをスキャン…"),
            ColumnAdd::Group => tr("グループを作成"),
        }
    }

    /// The icon its menu entry leads with (change 331).
    pub(crate) fn icon(self) -> &'static str {
        match self {
            ColumnAdd::Session => ICON_ADD,
            ColumnAdd::Project => ICON_ADD_PROJECT,
            ColumnAdd::PathlessProject => ICON_ADD_PATHLESS_PROJECT,
            ColumnAdd::Scan => ICON_SEARCH,
            ColumnAdd::Group => ICON_ADD_GROUP,
        }
    }
}

/// The popup under the column heading's +, so that an Escape closing it is
/// not passed on to a terminal (`take_launch_menu_escape`).
pub(crate) fn column_add_menu_id() -> egui::Id {
    egui::Id::unique("column-add-menu")
}

/// What the + and the empty space offer, top to bottom.
pub(crate) const COLUMN_ADD_CHOICES: [ColumnAdd; 5] = [
    ColumnAdd::Session,
    ColumnAdd::Project,
    ColumnAdd::PathlessProject,
    ColumnAdd::Scan,
    ColumnAdd::Group,
];

impl OperonApp {
    /// Acts on a choice from any of the column's menus.
    pub(crate) fn apply_column_add(&mut self, choice: ColumnAdd) {
        match choice {
            ColumnAdd::Session => self.open_new_session(),
            ColumnAdd::Project => self.open_folder_picker(FolderPickerTarget::SessionColumn),
            ColumnAdd::PathlessProject => {
                self.open_pathless_project_sheet(PathlessProjectTarget::SessionColumn)
            }
            ColumnAdd::Scan => self.choose_workspace_folder(),
            ColumnAdd::Group => {
                self.create_project_group();
            }
        }
    }

    /// The + popup's and the empty-space menu's rows. Returns the choice; the
    /// caller acts on it after the menu is drawn, so the act sees it closed.
    pub(crate) fn ui_column_add_items(ui: &mut egui::Ui, palette: &Palette) -> Option<ColumnAdd> {
        let mut chosen = None;
        for choice in COLUMN_ADD_CHOICES {
            // What is made, then how the column is arranged (change 370).
            if choice == ColumnAdd::Group {
                ui.separator();
            }
            if menu_item(ui, palette, choice.icon(), choice.label(), false).clicked() {
                chosen = Some(choice);
                ui.close();
            }
        }
        chosen
    }

    /// A group heading's creation rows (change 370): a new session in one
    /// of its projects, when it holds any, and a project filed into it.
    pub(crate) fn ui_group_add_items(
        ui: &mut egui::Ui,
        palette: &Palette,
        holds_projects: bool,
    ) -> Option<ColumnAdd> {
        let mut chosen = None;
        let session = ColumnAdd::Session;
        if holds_projects
            && menu_item(ui, palette, session.icon(), session.label(), false).clicked()
        {
            chosen = Some(session);
            ui.close();
        }
        if Self::ui_column_add_project_item(ui, palette) {
            chosen = Some(ColumnAdd::Project);
        }
        let pathless = ColumnAdd::PathlessProject;
        if menu_item(ui, palette, pathless.icon(), pathless.label(), false).clicked() {
            chosen = Some(pathless);
            ui.close();
        }
        chosen
    }

    /// Acts on a group heading's creation row (change 370). The session sheet
    /// opens on the group's project in use, else its first; a project chosen
    /// in the picker is filed into the group.
    pub(crate) fn apply_group_add(&mut self, group: Uuid, choice: ColumnAdd) {
        match choice {
            ColumnAdd::Session => {
                let Some(members) = self
                    .session_arrangement
                    .groups
                    .iter()
                    .find(|g| g.id == group)
                    .map(|g| g.projects.clone())
                else {
                    return;
                };
                let current = self
                    .selected_session
                    .and_then(|session| {
                        self.store
                            .sessions
                            .iter()
                            .find(|s| s.id == session)
                            .map(|s| s.project_id)
                    })
                    .or(self.selected_project)
                    .filter(|project| members.contains(project));
                if let Some(project) = current.or_else(|| members.first().copied()) {
                    self.open_project_session_setup(project);
                }
            }
            ColumnAdd::Project => self.open_folder_picker(FolderPickerTarget::Group(group)),
            ColumnAdd::PathlessProject => {
                self.open_pathless_project_sheet(PathlessProjectTarget::Group(group))
            }
            ColumnAdd::Scan | ColumnAdd::Group => self.apply_column_add(choice),
        }
    }

    /// The folder the picker opened for a group's 「プロジェクトを追加…」:
    /// added as from the column, then filed last into the group, which is
    /// unfolded so the project shows (change 370).
    pub(crate) fn apply_group_project_folder(&mut self, group: Uuid, selection: Option<PathBuf>) {
        let Some(project) = self.apply_column_project_folder(selection) else {
            return;
        };
        let Some(entry) = self
            .session_arrangement
            .groups
            .iter()
            .find(|g| g.id == group)
        else {
            return;
        };
        let (holds, folded) = (entry.projects.contains(&project), entry.folded);
        if !holds {
            self.apply_column_drop(
                project,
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

    /// 「プロジェクトを追加…」 alone, for the heading menu.
    pub(crate) fn ui_column_add_project_item(ui: &mut egui::Ui, palette: &Palette) -> bool {
        let project = ColumnAdd::Project;
        let clicked = menu_item(ui, palette, project.icon(), project.label(), false).clicked();
        if clicked {
            ui.close();
        }
        clicked
    }

    /// The folder the picker opened for the column (or `None` when the macOS
    /// dialog was cancelled): registered as anywhere else, then kept on the
    /// session page, unfolded and chosen. A folder already registered is
    /// unfolded and chosen the same way. Returns the project, when there is one.
    pub(crate) fn apply_column_project_folder(
        &mut self,
        selection: Option<PathBuf>,
    ) -> Option<Uuid> {
        let Some(path) = selection else {
            self.notice = Some(tr("プロジェクトの選択をキャンセルしました。").into());
            return None;
        };
        let (project_id, notice) = match self.register_project_folder(path) {
            Ok(RegisteredProject::New(id)) => (id, tr("プロジェクトを追加しました。")),
            Ok(RegisteredProject::Existing(id)) => {
                (id, tr("そのプロジェクトは追加済みのため、開きました。"))
            }
            // register_project_folder has said why.
            Err(_) => return None,
        };
        // Beside a project's detail, the added one's detail; otherwise the
        // terminals, as from the column it always was (change 329).
        if self.page == Page::Project {
            self.open_project_detail(project_id);
        } else {
            let workspace_context = self.selected_session;
            self.select_project(Some(project_id));
            self.set_terminal_session_context(workspace_context);
            self.page = Page::Sessions;
            self.select_workspace_project(project_id);
        }
        self.notice_briefly(notice);
        self.show_added_project(project_id);
        // Unfolds it, and the group a registered one is filed in. Says so
        // itself when the order file cannot be written.
        self.reveal_in_column(session_crumb::CrumbStep::Project(project_id));
        Some(project_id)
    }

    /// Puts a project just added on screen in the column (change 384): a
    /// filter lists only projects with a matching session, so one that leaves
    /// this project out is cleared, and the column scrolls to it.
    pub(crate) fn show_added_project(&mut self, project: Uuid) {
        if self.has_session_filters()
            && !self
                .project_tab_sessions(project)
                .iter()
                .any(|session| self.session_matches_filters(session))
        {
            self.clear_session_filters();
        }
        self.column_reveal = Some(project);
    }
}

/// The icon of a block offered in a row's 「プロジェクトへ移動」 submenu:
/// 「未分類」 its tray, a project its folder (change 331). Kept out of the
/// column's drawing, whose headings carry no project icon (change 245).
pub(crate) fn move_target_icon(unsorted: bool) -> &'static str {
    if unsorted {
        ICON_UNSORTED
    } else {
        ICON_PROJECT
    }
}
