//! Project groups in the session page's column (change 353): a named
//! heading that holds projects, created from the column's +, and arranged by
//! dragging — a project into a group, out of it, or among its members, and a
//! group among the column's other top-level items.
//!
//! A group is not a store record: it lives in `session-order.json` beside the
//! order it arranges, so the store's shape does not change. Its id stands in
//! `SessionArrangement::projects` where its heading is drawn, followed by its
//! members, so every reader of that order (the terminal page's list too)
//! draws grouped projects together.

use crate::*;

/// One group: its name, its members in order, and whether it is folded.
/// Unfolded unless the person folds it, so a new group shows what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct ProjectGroup {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) projects: Vec<Uuid>,
    #[serde(default)]
    pub(crate) folded: bool,
}

/// One top-level item of the column, below 「未分類」.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ColumnItem {
    Project(Uuid),
    Group { id: Uuid, members: Vec<Uuid> },
}

impl ColumnItem {
    pub(crate) fn id(&self) -> Uuid {
        match self {
            Self::Project(id) | Self::Group { id, .. } => *id,
        }
    }
}

/// Where a dragged project or group lands: among the top-level items, or
/// among one group's members; before `before`, or last when it is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColumnDrop {
    Top { before: Option<Uuid> },
    Group { group: Uuid, before: Option<Uuid> },
}

/// What the column draws for a drop: a line at a height, or an outline
/// around a group that takes the project as its last member.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum DropMark {
    Line(f32),
    Outline(egui::Rect),
}

/// A group as this frame drew it: its heading, the whole block (heading and
/// members), and each drawn member.
#[derive(Debug, Clone)]
pub(crate) struct GroupBlock {
    pub(crate) id: Uuid,
    pub(crate) header: egui::Rect,
    pub(crate) block: egui::Rect,
    pub(crate) members: Vec<(Uuid, egui::Rect)>,
}

/// What a dragged project or group can land among this frame: the top-level
/// items — a group as its whole block — and each group's drawn members.
#[derive(Debug, Default)]
pub(crate) struct ProjectTargets {
    /// A filter lists every match, whatever a group's fold.
    pub(crate) filtering: bool,
    pub(crate) top: Vec<(Uuid, egui::Rect)>,
    pub(crate) blocks: Vec<GroupBlock>,
}

impl ProjectTargets {
    pub(crate) fn new(filtering: bool) -> Self {
        Self {
            filtering,
            ..Self::default()
        }
    }

    pub(crate) fn push_group(&mut self, id: Uuid, header: egui::Rect) {
        self.top.push((id, header));
        self.blocks.push(GroupBlock {
            id,
            header,
            block: header,
            members: Vec::new(),
        });
    }

    /// A drawn project: a member of the last group when `in_group`, else a
    /// top-level item unless it is 「未分類」, which stays first.
    pub(crate) fn push_project(
        &mut self,
        id: Uuid,
        rect: egui::Rect,
        in_group: Option<Uuid>,
        unsorted: bool,
    ) {
        match self.blocks.last_mut().filter(|_| in_group.is_some()) {
            Some(block) => {
                block.members.push((id, rect));
                block.block = block.block.union(rect);
                if let Some(top) = self.top.last_mut() {
                    top.1 = block.block;
                }
            }
            None if !unsorted => self.top.push((id, rect)),
            None => {}
        }
    }
}

/// The column's top-level items from `ordered` (every project but
/// 「未分類」, in the column's order) and the groups. A project listed by two
/// groups belongs to the first; a member that is no longer a project is
/// passed over. Top-level items follow `arrangement.projects`; what it does
/// not list — a new group or project — leads, as elsewhere in the column.
pub(crate) fn column_tree(ordered: &[Uuid], arrangement: &SessionArrangement) -> Vec<ColumnItem> {
    let mut claimed = HashSet::new();
    let mut items = Vec::with_capacity(ordered.len() + arrangement.groups.len());
    for group in &arrangement.groups {
        let members = group
            .projects
            .iter()
            .copied()
            .filter(|id| ordered.contains(id) && claimed.insert(*id))
            .collect();
        items.push(ColumnItem::Group {
            id: group.id,
            members,
        });
    }
    items.extend(
        ordered
            .iter()
            .filter(|id| !claimed.contains(*id))
            .map(|id| ColumnItem::Project(*id)),
    );
    arrange_by(&arrangement.projects, &mut items, ColumnItem::id);
    items
}

/// Writes `tree` back: the groups' members, and the flattened order — each
/// group's id followed by its members — as the column's project order.
pub(crate) fn write_column_tree(arrangement: &mut SessionArrangement, tree: &[ColumnItem]) {
    let mut order = Vec::new();
    for item in tree {
        order.push(item.id());
        if let ColumnItem::Group { id, members } = item {
            order.extend(members.iter().copied());
            if let Some(group) = arrangement.groups.iter_mut().find(|g| g.id == *id) {
                group.projects = members.clone();
            }
        }
    }
    arrangement.projects = order;
}

/// Moves `moved` (a project or a group) within `tree` to `drop`. A group
/// does not go inside a group, and an anchor that is not where the drop says
/// puts the item last there. Whether anything changed.
pub(crate) fn move_in_tree(tree: &mut Vec<ColumnItem>, moved: Uuid, drop: ColumnDrop) -> bool {
    let before_move = tree.clone();
    let is_group = tree
        .iter()
        .any(|item| matches!(item, ColumnItem::Group { id, .. } if *id == moved));
    let is_project = !is_group
        && tree.iter().any(|item| match item {
            ColumnItem::Project(id) => *id == moved,
            ColumnItem::Group { members, .. } => members.contains(&moved),
        });
    if !is_group && !is_project {
        return false;
    }
    match drop {
        ColumnDrop::Top { before } => {
            if before == Some(moved) {
                return false;
            }
            let Some(item) = take_from_tree(tree, moved) else {
                return false;
            };
            let at = before
                .and_then(|anchor| tree.iter().position(|item| item.id() == anchor))
                .unwrap_or(tree.len());
            tree.insert(at, item);
        }
        ColumnDrop::Group { group, before } => {
            if is_group || before == Some(moved) {
                return false;
            }
            if !tree
                .iter()
                .any(|item| matches!(item, ColumnItem::Group { id, .. } if *id == group))
            {
                return false;
            }
            take_from_tree(tree, moved);
            if let Some(ColumnItem::Group { members, .. }) =
                tree.iter_mut().find(|item| item.id() == group)
            {
                let at = before
                    .and_then(|anchor| members.iter().position(|id| *id == anchor))
                    .unwrap_or(members.len());
                members.insert(at, moved);
            }
        }
    }
    *tree != before_move
}

/// Takes `moved` out of wherever it stands: a top-level item, or a member,
/// which comes out as a top-level project.
fn take_from_tree(tree: &mut Vec<ColumnItem>, moved: Uuid) -> Option<ColumnItem> {
    if let Some(at) = tree.iter().position(|item| item.id() == moved) {
        return Some(tree.remove(at));
    }
    for item in tree.iter_mut() {
        if let ColumnItem::Group { members, .. } = item {
            if let Some(at) = members.iter().position(|id| *id == moved) {
                members.remove(at);
                return Some(ColumnItem::Project(moved));
            }
        }
    }
    None
}

/// Where a project released at `pos` lands. Inside a group's block, below
/// the middle of its heading, it joins the group: among the drawn members,
/// or last when none are drawn (folded or empty), which the block's outline
/// shows. Anywhere else — the heading's upper half too — it lands among the
/// top-level items, whose rects are the projects' cards and the groups'
/// whole blocks.
pub(crate) fn project_drop_at(
    pos: egui::Pos2,
    top: &[(Uuid, egui::Rect)],
    blocks: &[GroupBlock],
    top_gap: f32,
    member_gap: f32,
) -> (ColumnDrop, Option<DropMark>) {
    let inside = blocks
        .iter()
        .find(|block| block.block.y_range().contains(pos.y));
    if let Some(block) = inside.filter(|block| pos.y >= block.header.center().y) {
        if block.members.is_empty() {
            return (
                ColumnDrop::Group {
                    group: block.id,
                    before: None,
                },
                Some(DropMark::Outline(block.block)),
            );
        }
        let rects = block
            .members
            .iter()
            .map(|(_, rect)| *rect)
            .collect::<Vec<_>>();
        let slot = drop_slot(pos.y, &rects);
        return (
            ColumnDrop::Group {
                group: block.id,
                before: block.members.get(slot).map(|(id, _)| *id),
            },
            slot_line_y(&rects, slot, member_gap).map(DropMark::Line),
        );
    }
    group_drop_at(pos, top, top_gap)
}

/// Where a group (or a project outside every group) released at `pos` lands
/// among the top-level items.
pub(crate) fn group_drop_at(
    pos: egui::Pos2,
    top: &[(Uuid, egui::Rect)],
    gap: f32,
) -> (ColumnDrop, Option<DropMark>) {
    let rects = top.iter().map(|(_, rect)| *rect).collect::<Vec<_>>();
    let slot = drop_slot(pos.y, &rects);
    (
        ColumnDrop::Top {
            before: top.get(slot).map(|(id, _)| *id),
        },
        slot_line_y(&rects, slot, gap).map(DropMark::Line),
    )
}

/// The group's name editor; the save/cancel decision, as the session's.
pub(crate) fn group_name_editor(
    ui: &mut egui::Ui,
    input: &mut String,
    needs_focus: &mut bool,
    width: f32,
) -> Option<bool> {
    let editor = ui.add_sized(
        egui::vec2(width, CONTROL_HEIGHT_SMALL),
        egui::TextEdit::singleline(input).hint_text(tr("グループ名")),
    );
    if *needs_focus {
        editor.request_focus();
        *needs_focus = false;
        None
    } else {
        rename_decision(ui, &editor)
    }
}

impl OperonApp {
    /// The column's top-level items as it draws them now.
    pub(crate) fn project_column_tree(&self) -> Vec<ColumnItem> {
        let mut projects = registered_projects(&self.store.projects).collect::<Vec<_>>();
        sort_column_projects(&mut projects, &self.session_arrangement);
        let ordered = projects
            .iter()
            .map(|project| project.id)
            .collect::<Vec<_>>();
        column_tree(&ordered, &self.session_arrangement)
    }

    /// Moves a project or a group to `drop`, and saves the column's order.
    pub(crate) fn apply_column_drop(&mut self, moved: Uuid, drop: ColumnDrop) -> bool {
        let mut tree = self.project_column_tree();
        if !move_in_tree(&mut tree, moved, drop) {
            return false;
        }
        let mut arrangement = self.session_arrangement.clone();
        write_column_tree(&mut arrangement, &tree);
        self.commit_session_arrangement(arrangement);
        true
    }

    /// 「グループを作成」: a new, empty group at the top of the column, its
    /// name open for editing.
    pub(crate) fn create_project_group(&mut self) -> Uuid {
        let id = self.create_named_project_group(tr("新しいグループ").to_owned());
        self.begin_group_rename(id);
        id
    }

    /// A new, empty group named `name` at the top of the column (change 358:
    /// a remote client names it as it asks).
    pub(crate) fn create_named_project_group(&mut self, name: String) -> Uuid {
        let id = Uuid::new_v4();
        let mut tree = self.project_column_tree();
        tree.insert(
            0,
            ColumnItem::Group {
                id,
                members: Vec::new(),
            },
        );
        let mut arrangement = self.session_arrangement.clone();
        arrangement.groups.insert(
            0,
            ProjectGroup {
                id,
                name,
                projects: Vec::new(),
                folded: false,
            },
        );
        write_column_tree(&mut arrangement, &tree);
        self.commit_session_arrangement(arrangement);
        self.ensure_item_appearance(id);
        id
    }

    pub(crate) fn begin_group_rename(&mut self, id: Uuid) {
        let Some(group) = self.session_arrangement.groups.iter().find(|g| g.id == id) else {
            return;
        };
        self.group_rename_input = group.name.clone();
        self.renaming_group = Some(id);
        self.group_rename_needs_focus = true;
    }

    /// Ends the name editor; a blank name keeps the old one.
    pub(crate) fn finish_group_rename(&mut self, save: bool) {
        let Some(id) = self.renaming_group.take() else {
            return;
        };
        let name = self.group_rename_input.trim().to_owned();
        self.group_rename_input.clear();
        if !save || name.is_empty() {
            return;
        }
        let mut arrangement = self.session_arrangement.clone();
        let Some(group) = arrangement.groups.iter_mut().find(|g| g.id == id) else {
            return;
        };
        if group.name == name {
            return;
        }
        group.name = name;
        self.commit_session_arrangement(arrangement);
    }

    /// 「グループを削除」: the group goes, its members stay where it stood,
    /// in their order. Nothing but the heading is lost, so it does not ask.
    pub(crate) fn delete_project_group(&mut self, id: Uuid) {
        let mut tree = self.project_column_tree();
        let Some(at) = tree.iter().position(|item| item.id() == id) else {
            return;
        };
        if let ColumnItem::Group { members, .. } = tree.remove(at) {
            for (offset, member) in members.into_iter().enumerate() {
                tree.insert(at + offset, ColumnItem::Project(member));
            }
        }
        let mut arrangement = self.session_arrangement.clone();
        arrangement.groups.retain(|group| group.id != id);
        write_column_tree(&mut arrangement, &tree);
        self.commit_session_arrangement(arrangement);
        self.remove_item_appearance(id);
        if self.renaming_group == Some(id) {
            self.renaming_group = None;
        }
    }

    pub(crate) fn toggle_group_fold(&mut self, id: Uuid) {
        let mut arrangement = self.session_arrangement.clone();
        let Some(group) = arrangement.groups.iter_mut().find(|g| g.id == id) else {
            return;
        };
        group.folded = !group.folded;
        self.commit_session_arrangement(arrangement);
    }
}

/// How far a group's projects sit in from its heading: about one
/// disclosure button, so a member's sits under the group's name.
pub(crate) const PROJECT_GROUP_INDENT: f32 = 20.0;

/// A project heading's margin, indented under its group (change 353).
pub(crate) fn project_heading_margin(in_group: Option<Uuid>) -> egui::Margin {
    let indent = in_group.map_or(0.0, |_| PROJECT_GROUP_INDENT);
    egui::Margin {
        left: (SPACE_XS + indent) as i8,
        ..egui::Margin::symmetric(SPACE_XS as i8, 0)
    }
}

impl OperonApp {
    /// A group's heading in the session page's column: its disclosure, its
    /// name — a drag handle, double-click or the menu to rename — and how
    /// many projects it holds. Acts on a fold, rename or removal at once:
    /// the column draws from a snapshot, so the change shows next frame.
    /// The heading's rect.
    pub(crate) fn ui_column_group_heading(
        &mut self,
        ui: &mut egui::Ui,
        id: Uuid,
        name: &str,
        folded: bool,
        members: usize,
        filtering: bool,
    ) -> egui::Rect {
        let palette = self.store.theme.palette();
        let dragging = self.workspace_column_drag.is_some();
        let mut fold = false;
        let mut rename = false;
        let mut open_appearance = false;
        let mut delete = false;
        let mut add = None;
        let mut finished = None;
        // Folded over the current project, the group stands in for it.
        let holds_current = folded
            && self
                .selected_project
                .is_some_and(|project| self.project_group(project).is_some_and(|g| g.id == id));
        let frame = egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(SPACE_XS as i8, 0))
            .stroke(if holds_current {
                egui::Stroke::new(1.0_f32, palette.border)
            } else {
                egui::Stroke::NONE
            })
            .corner_radius(egui::CornerRadius::same(RADIUS_CARD))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().interact_size.y = CONTROL_HEIGHT_SMALL;
                ui.horizontal(|ui| {
                    ui.spacing_mut().button_padding = egui::vec2(SPACE_XS, SPACE_XS);
                    ui.spacing_mut().item_spacing.x = SPACE_XS;
                    let (icon, tip) = if filtering {
                        (ICON_DISCLOSURE_OPEN, tr("フィルタ中はすべて表示されます"))
                    } else if folded {
                        (ICON_DISCLOSURE_CLOSED, tr("展開する"))
                    } else {
                        (ICON_DISCLOSURE_OPEN, tr("折りたたむ"))
                    };
                    if small_icon_button(ui, palette, icon, tip).clicked() && !filtering {
                        fold = true;
                    }
                    if self.ui_group_heading_icon(ui, palette, id) {
                        open_appearance = true;
                    }
                    if self.renaming_group == Some(id) {
                        finished = group_name_editor(
                            ui,
                            &mut self.group_rename_input,
                            &mut self.group_rename_needs_focus,
                            ui.available_width(),
                        );
                        return;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(members.to_string())
                                .size(11.5)
                                .color(palette.text_muted),
                        )
                        .on_hover_text(tf!("{p0} 件のプロジェクト", p0 = members));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let response = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(name).size(15.0).strong().color(
                                            if holds_current {
                                                palette.accent_text
                                            } else {
                                                palette.text_strong
                                            },
                                        ),
                                    )
                                    .truncate()
                                    .selectable(false)
                                    .sense(egui::Sense::click_and_drag()),
                                )
                                .on_hover_ui(|ui| {
                                    ui.label(name);
                                    ui.label(tr("ドラッグで並べ替え"));
                                    ui.label(tr(
                                        "プロジェクトをここへドラッグするとグループに入ります",
                                    ));
                                });
                            response.context_menu(|ui| {
                                // Create, then edit, then delete (change 370).
                                if let Some(choice) =
                                    Self::ui_group_add_items(ui, palette, members > 0)
                                {
                                    add = Some(choice);
                                }
                                ui.separator();
                                if menu_item(ui, palette, ICON_EDIT, tr("名前を変更"), false)
                                    .clicked()
                                {
                                    rename = true;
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
                                    open_appearance = true;
                                    ui.close();
                                }
                                ui.separator();
                                if menu_item(ui, palette, ICON_DELETE, tr("グループを削除"), true)
                                    .on_hover_text(tr("プロジェクトはグループの外に残ります"))
                                    .clicked()
                                {
                                    delete = true;
                                    ui.close();
                                }
                            });
                            if response.double_clicked() {
                                rename = true;
                            } else if response.clicked() && !filtering {
                                fold = true;
                            }
                            if response.hovered() && !dragging {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                            }
                            if response.drag_started() {
                                self.workspace_column_drag = Some(ColumnDrag::Group(id));
                            }
                        });
                    });
                });
            });
        paint_heading_color_bar(
            ui,
            frame.response.rect,
            self.item_appearance(id).color,
            palette,
        );
        match finished {
            Some(save) => self.finish_group_rename(save),
            None if fold => self.toggle_group_fold(id),
            None => {}
        }
        if rename {
            self.begin_group_rename(id);
        }
        if open_appearance {
            self.open_appearance_picker(id, AppearanceTargetKind::Group, name.to_owned());
        }
        if delete {
            self.delete_project_group(id);
        }
        if let Some(choice) = add {
            self.apply_group_add(id, choice);
        }
        frame.response.rect
    }

    /// A project into `group`, last, or out of its group with `None`.
    pub(crate) fn regroup_project(&mut self, regroup: Option<(Uuid, Option<Uuid>)>) {
        let Some((project, group)) = regroup else {
            return;
        };
        match group {
            Some(group) => {
                self.apply_column_drop(
                    project,
                    ColumnDrop::Group {
                        group,
                        before: None,
                    },
                );
            }
            None => self.take_project_out_of_group(project),
        }
    }

    /// 「グループから外す」: the project goes just below its group.
    pub(crate) fn take_project_out_of_group(&mut self, project: Uuid) {
        let tree = self.project_column_tree();
        let Some(at) = tree.iter().position(
            |item| matches!(item, ColumnItem::Group { members, .. } if members.contains(&project)),
        ) else {
            return;
        };
        let before = tree.get(at + 1).map(ColumnItem::id);
        self.apply_column_drop(project, ColumnDrop::Top { before });
    }
}

impl OperonApp {
    /// A project or group held over the column: the mark where it would
    /// land, when that moves it, and on release the move.
    /// One line of the column: a group's heading is drawn here and recorded
    /// in `targets`; a project's line returns its index and group.
    pub(crate) fn ui_sidebar_line(
        &mut self,
        ui: &mut egui::Ui,
        line: &SidebarLine,
        targets: &mut ProjectTargets,
    ) -> Option<(usize, Option<Uuid>)> {
        let filtering = targets.filtering;
        match line {
            SidebarLine::Group {
                id,
                name,
                folded,
                members,
            } => {
                let header =
                    self.ui_column_group_heading(ui, *id, name, *folded, *members, filtering);
                self.reveal_here(ui, header, *id);
                targets.push_group(*id, header);
                None
            }
            SidebarLine::Project { index, group } => Some((*index, *group)),
        }
    }

    /// Where a drag over the column lands: a session among its project's
    /// rows; a project or a group in the tree (change 353).
    pub(crate) fn ui_project_column_drop(
        &mut self,
        ui: &egui::Ui,
        drag: ColumnDrag,
        pos: Option<egui::Pos2>,
        (targets, sessions): (&ProjectTargets, &ColumnTargets),
        view: egui::Rect,
    ) {
        if let ColumnDrag::Session { .. } = drag {
            let slot = sessions.slot(drag.moved(), pos);
            self.ui_column_drop(
                ui,
                drag,
                sessions,
                slot,
                view.x_range(),
                SIDEBAR_ROW_GAP,
                true,
            );
            return;
        }
        let Some(pos) = pos else {
            return;
        };
        let (drop, mark) = match drag {
            ColumnDrag::Group(_) => group_drop_at(pos, &targets.top, SPACE_XS),
            _ => project_drop_at(pos, &targets.top, &targets.blocks, SPACE_XS, SPACE_XS),
        };
        let mut tree = self.project_column_tree();
        if !move_in_tree(&mut tree, drag.moved(), drop) {
            return;
        }
        let palette = self.store.theme.palette();
        let stroke = egui::Stroke::new(2.0_f32, palette.accent);
        match mark {
            Some(DropMark::Line(y)) => {
                // Set in as the members are: below a group's last member,
                // its last place and the one after the group are one height.
                let indent = match drop {
                    ColumnDrop::Group { .. } => PROJECT_GROUP_INDENT,
                    ColumnDrop::Top { .. } => 0.0,
                };
                let span = egui::Rangef::new(view.left() + indent, view.right());
                ui.painter().hline(span, y, stroke);
            }
            Some(DropMark::Outline(rect)) => {
                ui.painter()
                    .rect_stroke(rect, RADIUS_CONTROL, stroke, egui::StrokeKind::Inside);
            }
            None => {}
        }
        if ui.input(|i| i.pointer.primary_released()) {
            self.apply_column_drop(drag.moved(), drop);
        }
    }
}

impl OperonApp {
    /// A project name's menu entries for groups (change 353): 「グループへ
    /// 移動」, a submenu of every other group, and, in a group, 「グループから
    /// 外す」. `Some(Some(group))` to join it, `Some(None)` to leave.
    pub(crate) fn ui_project_group_items(
        ui: &mut egui::Ui,
        palette: &Palette,
        groups: &[(Uuid, String)],
        in_group: Option<Uuid>,
    ) -> Option<Option<Uuid>> {
        let mut chosen = None;
        let others = groups
            .iter()
            .filter(|(id, _)| Some(*id) != in_group)
            .collect::<Vec<_>>();
        if !others.is_empty() {
            let title = menu_item_text(ICON_GROUP, tr("グループへ移動"), palette.link);
            ui.menu_button(title, |ui| {
                for (id, name) in others {
                    if menu_item(ui, palette, ICON_GROUP, name, false).clicked() {
                        chosen = Some(Some(*id));
                        ui.close();
                    }
                }
            });
        }
        if in_group.is_some()
            && menu_item(
                ui,
                palette,
                ICON_PARENT_FOLDER,
                tr("グループから外す"),
                false,
            )
            .clicked()
        {
            chosen = Some(None);
            ui.close();
        }
        chosen
    }
}
