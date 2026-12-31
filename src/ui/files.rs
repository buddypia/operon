use crate::*;
use std::hash::{Hash, Hasher};

/// What a click in the project tree asked for.
///
/// Collected rather than acted on, because walking the tree borrows both the
/// cached tree and the set of open directories out of the app, and either
/// change would invalidate the walk that is still running.
pub(crate) enum FileTreeAction {
    Open(PathBuf),
    Toggle(PathBuf),
    Context {
        path: PathBuf,
        is_dir: bool,
        action: RightPaneFileAction,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RightPaneFileAction {
    Open,
    OpenInNewWindow,
    OpenInSplit,
    Preview,
    OpenDiff,
    ToggleExpand,
    RevealInFinder,
    OpenWithDefaultApp,
    OpenInExternalIde(ExternalIde),
    CopyAbsolutePath,
    CopyRelativePath,
    CopyFileName,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RightPaneFileContext {
    pub(crate) is_dir: bool,
    pub(crate) is_expanded: bool,
    pub(crate) is_deleted: bool,
    pub(crate) has_diff: bool,
    pub(crate) can_preview: bool,
}

pub(crate) fn is_deleted_git_status(status: &str) -> bool {
    matches!(status, "D" | "AD" | " D")
}

pub(crate) fn right_pane_file_actions(ctx: RightPaneFileContext) -> Vec<RightPaneFileAction> {
    let mut actions = Vec::new();
    if ctx.is_dir {
        actions.push(RightPaneFileAction::ToggleExpand);
        actions.push(RightPaneFileAction::RevealInFinder);
        for ide in ExternalIde::ALL {
            if ide != ExternalIde::Finder {
                actions.push(RightPaneFileAction::OpenInExternalIde(ide));
            }
        }
        actions.push(RightPaneFileAction::CopyAbsolutePath);
        actions.push(RightPaneFileAction::CopyRelativePath);
        actions.push(RightPaneFileAction::CopyFileName);
        return actions;
    }
    if ctx.is_deleted {
        if ctx.has_diff {
            actions.push(RightPaneFileAction::OpenDiff);
        }
        actions.push(RightPaneFileAction::CopyAbsolutePath);
        actions.push(RightPaneFileAction::CopyRelativePath);
        actions.push(RightPaneFileAction::CopyFileName);
        return actions;
    }
    actions.push(RightPaneFileAction::Open);
    actions.push(RightPaneFileAction::OpenInNewWindow);
    actions.push(RightPaneFileAction::OpenInSplit);
    if ctx.can_preview {
        actions.push(RightPaneFileAction::Preview);
    }
    if ctx.has_diff {
        actions.push(RightPaneFileAction::OpenDiff);
    }
    actions.push(RightPaneFileAction::RevealInFinder);
    actions.push(RightPaneFileAction::OpenWithDefaultApp);
    for ide in ExternalIde::ALL {
        if ide != ExternalIde::Finder {
            actions.push(RightPaneFileAction::OpenInExternalIde(ide));
        }
    }
    actions.push(RightPaneFileAction::CopyAbsolutePath);
    actions.push(RightPaneFileAction::CopyRelativePath);
    actions.push(RightPaneFileAction::CopyFileName);
    actions
}

pub(crate) fn ui_right_pane_file_context_menu(
    ui: &mut egui::Ui,
    palette: &Palette,
    ctx: RightPaneFileContext,
) -> Option<RightPaneFileAction> {
    let actions = right_pane_file_actions(ctx);
    let mut chosen = None;
    let mut last_group = None;
    let mut ide_submenu_drawn = false;

    let group_of = |action: RightPaneFileAction| -> u8 {
        match action {
            RightPaneFileAction::Open
            | RightPaneFileAction::OpenInNewWindow
            | RightPaneFileAction::OpenInSplit
            | RightPaneFileAction::Preview
            | RightPaneFileAction::OpenDiff
            | RightPaneFileAction::ToggleExpand => 1,
            RightPaneFileAction::RevealInFinder
            | RightPaneFileAction::OpenWithDefaultApp
            | RightPaneFileAction::OpenInExternalIde(_) => 2,
            RightPaneFileAction::CopyAbsolutePath
            | RightPaneFileAction::CopyRelativePath
            | RightPaneFileAction::CopyFileName => 3,
        }
    };

    for &action in &actions {
        let group = group_of(action);
        if let Some(prev) = last_group {
            if prev != group {
                ui.separator();
            }
        }
        last_group = Some(group);

        match action {
            RightPaneFileAction::Open => {
                if menu_item(ui, palette, ICON_EDIT, tr("Operon で開く"), false).clicked() {
                    chosen = Some(action);
                }
            }
            RightPaneFileAction::OpenInNewWindow => {
                if menu_item(
                    ui,
                    palette,
                    ICON_OPEN_EXTERNAL,
                    tr("新しいウィンドウで開く"),
                    false,
                )
                .clicked()
                {
                    chosen = Some(action);
                }
            }
            RightPaneFileAction::OpenInSplit => {
                if menu_item(ui, palette, ICON_PANEL_SHOW, tr("右に分割して開く"), false).clicked()
                {
                    chosen = Some(action);
                }
            }
            RightPaneFileAction::Preview => {
                if menu_item(ui, palette, ICON_PREVIEW, tr("プレビューを開く"), false).clicked()
                {
                    chosen = Some(action);
                }
            }
            RightPaneFileAction::OpenDiff => {
                if menu_item(ui, palette, ICON_DIFF, tr("差分を見る"), false).clicked() {
                    chosen = Some(action);
                }
            }
            RightPaneFileAction::ToggleExpand => {
                let (icon, label) = if ctx.is_expanded {
                    (ICON_DISCLOSURE_OPEN, tr("折りたたむ"))
                } else {
                    (ICON_DISCLOSURE_CLOSED, tr("展開"))
                };
                if menu_item(ui, palette, icon, label, false).clicked() {
                    chosen = Some(action);
                }
            }
            RightPaneFileAction::RevealInFinder => {
                if menu_item(ui, palette, ICON_FOLDER_OPEN, tr("Finder で表示"), false).clicked()
                {
                    chosen = Some(action);
                }
            }
            RightPaneFileAction::OpenWithDefaultApp => {
                if menu_item(
                    ui,
                    palette,
                    ICON_OPEN_EXTERNAL,
                    tr("既定のアプリで開く"),
                    false,
                )
                .clicked()
                {
                    chosen = Some(action);
                }
            }
            RightPaneFileAction::OpenInExternalIde(_) => {
                if !ide_submenu_drawn {
                    ide_submenu_drawn = true;
                    ui.menu_button(
                        menu_item_text(ICON_OPEN_EXTERNAL, tr("外部エディタで開く"), palette.link),
                        |ui| {
                            for candidate in &actions {
                                if let RightPaneFileAction::OpenInExternalIde(ide) = *candidate {
                                    if ui.button(ide.label()).clicked() {
                                        chosen = Some(RightPaneFileAction::OpenInExternalIde(ide));
                                        ui.close();
                                    }
                                }
                            }
                        },
                    );
                }
            }
            RightPaneFileAction::CopyAbsolutePath => {
                if menu_item(ui, palette, ICON_COPY, tr("パスをコピー"), false).clicked() {
                    chosen = Some(action);
                }
            }
            RightPaneFileAction::CopyRelativePath => {
                if menu_item(ui, palette, ICON_COPY, tr("相対パスをコピー"), false).clicked()
                {
                    chosen = Some(action);
                }
            }
            RightPaneFileAction::CopyFileName => {
                let label = if ctx.is_dir {
                    tr("フォルダ名をコピー")
                } else {
                    tr("ファイル名をコピー")
                };
                if menu_item(ui, palette, ICON_COPY, label, false).clicked() {
                    chosen = Some(action);
                }
            }
        }
    }

    if chosen.is_some() {
        ui.close();
    }
    chosen
}

struct CachedTreeEntry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    open: bool,
    depth: usize,
    icon: &'static str,
    badge: Option<String>,
}

/// Cached flattened visible rows for the project file tree so steady frames
/// avoid re-traversing expanded directories and rebuilding per-row keys.
#[derive(Default)]
pub(crate) struct FileTreeRowCache {
    fingerprint: Option<u64>,
    rows: Vec<CachedTreeEntry>,
    builds: usize,
    hits: usize,
}

/// Precompute a content fingerprint over a `FileTreeNode` forest in O(roots)
/// using the bottom-up `subtree_hash` computed once in `build_file_tree`.
pub(crate) fn file_tree_fingerprint(nodes: &[FileTreeNode]) -> u64 {
    let mut h = FastHasher::new();
    nodes.len().hash(&mut h);
    for node in nodes {
        node.subtree_hash.hash(&mut h);
    }
    h.finish()
}

impl FileTreeRowCache {
    #[cfg(test)]
    pub(crate) fn builds(&self) -> usize {
        self.builds
    }

    #[cfg(test)]
    pub(crate) fn hits(&self) -> usize {
        self.hits
    }

    fn push_nodes(
        nodes: &[FileTreeNode],
        expanded: &HashSet<&Path>,
        badges: &HashMap<String, String>,
        force_open: bool,
        depth: usize,
        out: &mut Vec<CachedTreeEntry>,
    ) {
        for node in nodes {
            let is_dir = node.is_directory();
            let open = is_dir && (force_open || expanded.contains(node.path.as_path()));
            let icon = if is_dir {
                if open {
                    ICON_DISCLOSURE_OPEN
                } else {
                    ICON_DISCLOSURE_CLOSED
                }
            } else {
                file_tree_icon(&node.name)
            };
            let badge = badges.get(node.path.to_string_lossy().as_ref()).cloned();
            out.push(CachedTreeEntry {
                name: node.name.clone(),
                path: node.path.clone(),
                is_dir,
                open,
                depth,
                icon,
                badge,
            });
            if is_dir && open {
                Self::push_nodes(&node.children, expanded, badges, force_open, depth + 1, out);
            }
        }
    }

    fn ensure(
        &mut self,
        nodes: &[FileTreeNode],
        tree_fp: Option<u64>,
        project: Uuid,
        expanded: &HashSet<(Uuid, PathBuf)>,
        badges: &HashMap<String, String>,
        force_open: bool,
    ) {
        let mut h = FastHasher::new();
        project.hash(&mut h);
        force_open.hash(&mut h);
        let nodes_fp = tree_fp.unwrap_or_else(|| file_tree_fingerprint(nodes));
        nodes_fp.hash(&mut h);
        let mut expanded_hash = UnorderedHash::default();
        for (pid, path) in expanded {
            if *pid == project {
                let mut eh = FastHasher::new();
                eh.write(path.as_os_str().as_encoded_bytes());
                expanded_hash.insert_hash(eh.finish());
            }
        }
        expanded_hash.finish(&mut h);
        let mut badges_hash = UnorderedHash::default();
        for (k, v) in badges {
            let mut eh = FastHasher::new();
            k.hash(&mut eh);
            v.hash(&mut eh);
            badges_hash.insert_hash(eh.finish());
        }
        badges_hash.finish(&mut h);
        let fp = h.finish();
        if self.fingerprint == Some(fp) {
            self.hits += 1;
            return;
        }
        let expanded_set: HashSet<&Path> = expanded
            .iter()
            .filter_map(|(pid, path)| (*pid == project).then_some(path.as_path()))
            .collect();
        self.rows.clear();
        Self::push_nodes(nodes, &expanded_set, badges, force_open, 0, &mut self.rows);
        self.fingerprint = Some(fp);
        self.builds += 1;
    }
}

/// Draw the project tree using `cache` on steady frames when provided, or
/// falling back to direct zero-clone traversal when uncached.
#[allow(dead_code, clippy::too_many_arguments)]
pub(crate) fn file_tree_rows(
    ui: &mut egui::Ui,
    nodes: &[FileTreeNode],
    project: Uuid,
    expanded: &HashSet<(Uuid, PathBuf)>,
    badges: &HashMap<String, String>,
    active: Option<&DocumentId>,
    force_open: bool,
    depth: usize,
    palette: &Palette,
    actions: &mut Vec<FileTreeAction>,
) {
    file_tree_rows_for_root(
        ui, nodes, project, expanded, badges, active, force_open, depth, true, palette, actions,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn file_tree_rows_for_root(
    ui: &mut egui::Ui,
    nodes: &[FileTreeNode],
    project: Uuid,
    expanded: &HashSet<(Uuid, PathBuf)>,
    badges: &HashMap<String, String>,
    active: Option<&DocumentId>,
    force_open: bool,
    depth: usize,
    project_rooted: bool,
    palette: &Palette,
    actions: &mut Vec<FileTreeAction>,
) {
    let expanded_paths: HashSet<&Path> = expanded
        .iter()
        .filter_map(|(pid, path)| (*pid == project).then_some(path.as_path()))
        .collect();
    file_tree_rows_borrowed(
        ui,
        nodes,
        project,
        &expanded_paths,
        badges,
        active,
        force_open,
        depth,
        project_rooted,
        palette,
        actions,
    );
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn file_tree_rows_cached(
    ui: &mut egui::Ui,
    nodes: &[FileTreeNode],
    project: Uuid,
    expanded: &HashSet<(Uuid, PathBuf)>,
    badges: &HashMap<String, String>,
    active: Option<&DocumentId>,
    force_open: bool,
    palette: &Palette,
    actions: &mut Vec<FileTreeAction>,
    cache: Option<&mut FileTreeRowCache>,
) {
    file_tree_rows_cached_with_fp(
        ui, nodes, None, project, expanded, badges, active, force_open, palette, actions, cache,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn file_tree_rows_cached_with_fp(
    ui: &mut egui::Ui,
    nodes: &[FileTreeNode],
    tree_fp: Option<u64>,
    project: Uuid,
    expanded: &HashSet<(Uuid, PathBuf)>,
    badges: &HashMap<String, String>,
    active: Option<&DocumentId>,
    force_open: bool,
    palette: &Palette,
    actions: &mut Vec<FileTreeAction>,
    cache: Option<&mut FileTreeRowCache>,
) {
    file_tree_rows_cached_rooted(
        ui, nodes, tree_fp, project, expanded, badges, active, force_open, true, palette, actions,
        cache,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn file_tree_rows_cached_rooted(
    ui: &mut egui::Ui,
    nodes: &[FileTreeNode],
    tree_fp: Option<u64>,
    project: Uuid,
    expanded: &HashSet<(Uuid, PathBuf)>,
    badges: &HashMap<String, String>,
    active: Option<&DocumentId>,
    force_open: bool,
    project_rooted: bool,
    palette: &Palette,
    actions: &mut Vec<FileTreeAction>,
    cache: Option<&mut FileTreeRowCache>,
) {
    let Some(cache) = cache else {
        file_tree_rows_for_root(
            ui,
            nodes,
            project,
            expanded,
            badges,
            active,
            force_open,
            0,
            project_rooted,
            palette,
            actions,
        );
        return;
    };
    cache.ensure(nodes, tree_fp, project, expanded, badges, force_open);
    let total = cache.rows.len();
    if total == 0 {
        return;
    }
    let row_height = CONTROL_HEIGHT_SMALL;
    let spacing_y = ui.spacing().item_spacing.y;
    let stride = (row_height + spacing_y).max(1.0);
    let avail_w = ui.available_width();
    let base_y = ui.cursor().min.y;
    let clip = ui.clip_rect();

    // Virtualize offscreen rows in O(1): every row strictly above `clip.min.y`
    // is hidden and advances by `row_height + spacing_y`, so skip them with one
    // top spacer. Then walk rows until the cursor passes `clip.max.y` (so the
    // actual painted height of `paint_file_tree_entry` is always respected),
    // and reserve one bottom spacer for the remaining hidden rows.
    let first = if clip.min.y <= base_y {
        0
    } else {
        (((clip.min.y - base_y) / stride).floor().max(0.0) as usize)
            .saturating_sub(1)
            .min(total)
    };

    if first > 0 {
        let skip_h = (first as f32 * stride - spacing_y).max(0.0);
        ui.allocate_space(egui::vec2(avail_w, skip_h));
    }
    let mut idx = first;
    while idx < total && ui.cursor().min.y <= clip.max.y {
        let entry = &cache.rows[idx];
        let row_rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(avail_w, row_height));
        if ui.is_rect_visible(row_rect) {
            paint_file_tree_entry(
                ui,
                entry.is_dir,
                entry.open,
                entry.depth,
                &entry.name,
                &entry.path,
                entry.icon,
                entry.badge.as_deref(),
                project,
                active,
                project_rooted,
                palette,
                actions,
            );
        } else {
            ui.allocate_space(egui::vec2(avail_w, row_height));
        }
        idx += 1;
    }
    let remaining = total - idx;
    if remaining > 0 {
        let skip_h = (remaining as f32 * stride - spacing_y).max(0.0);
        ui.allocate_space(egui::vec2(avail_w, skip_h));
    }
}

#[allow(clippy::too_many_arguments)]
fn file_tree_rows_borrowed(
    ui: &mut egui::Ui,
    nodes: &[FileTreeNode],
    project: Uuid,
    expanded: &HashSet<&Path>,
    badges: &HashMap<String, String>,
    active: Option<&DocumentId>,
    force_open: bool,
    depth: usize,
    project_rooted: bool,
    palette: &Palette,
    actions: &mut Vec<FileTreeAction>,
) {
    let row_height = CONTROL_HEIGHT_SMALL;
    for node in nodes {
        let is_dir = node.is_directory();
        let open = is_dir && (force_open || expanded.contains(node.path.as_path()));
        let row_rect = egui::Rect::from_min_size(
            ui.cursor().min,
            egui::vec2(ui.available_width(), row_height),
        );
        if ui.is_rect_visible(row_rect) {
            let icon = if is_dir {
                if open {
                    ICON_DISCLOSURE_OPEN
                } else {
                    ICON_DISCLOSURE_CLOSED
                }
            } else {
                file_tree_icon(&node.name)
            };
            let badge = badges
                .get(node.path.to_string_lossy().as_ref())
                .map(String::as_str);
            paint_file_tree_entry(
                ui,
                is_dir,
                open,
                depth,
                &node.name,
                &node.path,
                icon,
                badge,
                project,
                active,
                project_rooted,
                palette,
                actions,
            );
        } else {
            ui.allocate_exact_size(
                egui::vec2(ui.available_width(), row_height),
                egui::Sense::hover(),
            );
        }

        if is_dir && open {
            file_tree_rows_borrowed(
                ui,
                &node.children,
                project,
                expanded,
                badges,
                active,
                force_open,
                depth + 1,
                project_rooted,
                palette,
                actions,
            );
        }
    }
}

fn attach_tree_context_menu(
    response: egui::Response,
    path: &Path,
    ctx: RightPaneFileContext,
    palette: &Palette,
    actions: &mut Vec<FileTreeAction>,
) {
    response.context_menu(|ui| {
        if let Some(action) = ui_right_pane_file_context_menu(ui, palette, ctx) {
            actions.push(FileTreeAction::Context {
                path: path.to_path_buf(),
                is_dir: ctx.is_dir,
                action,
            });
        }
    });
}

/// A folder's caret, whose glyph is as wide as it is tall.
const TREE_CARET_SIZE: f32 = 11.5;

#[allow(clippy::too_many_arguments)]
fn paint_file_tree_entry(
    ui: &mut egui::Ui,
    is_dir: bool,
    open: bool,
    depth: usize,
    name: &str,
    path: &Path,
    icon: &str,
    badge: Option<&str>,
    project: Uuid,
    active: Option<&DocumentId>,
    project_rooted: bool,
    palette: &Palette,
    actions: &mut Vec<FileTreeAction>,
) {
    let ctx = RightPaneFileContext {
        is_dir,
        is_expanded: open,
        is_deleted: !is_dir && badge.is_some_and(is_deleted_git_status),
        has_diff: !is_dir && badge.is_some() && project_rooted,
        can_preview: !is_dir && (is_markdown(path) || is_image(path)),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add_space(4.0 + depth as f32 * 13.0);
        let mut icon_clicked = false;
        if is_dir {
            let chevron_res = ui.add(
                egui::Label::new(
                    RichText::new(icon)
                        .size(TREE_CARET_SIZE)
                        .color(palette.text_faint),
                )
                .sense(egui::Sense::click()),
            );
            let folder_res = ui.add(
                egui::Label::new(
                    RichText::new(if open {
                        ICON_FOLDER_OPEN
                    } else {
                        ICON_FOLDER_CLOSED
                    })
                    .size(13.5)
                    .color(palette.text_muted),
                )
                .sense(egui::Sense::click()),
            );
            if chevron_res.clicked() || folder_res.clicked() {
                icon_clicked = true;
            }
            attach_tree_context_menu(chevron_res, path, ctx, palette, actions);
            attach_tree_context_menu(folder_res, path, ctx, palette, actions);
        } else {
            // A file's row lines up with the name of a directory beside it
            // rather than with its caret, so the column of names stays a
            // column.
            ui.add_space(TREE_CARET_SIZE + ui.spacing().item_spacing.x);
            let file_res = ui.add(
                egui::Label::new(RichText::new(icon).size(13.5).color(palette.text_muted))
                    .sense(egui::Sense::click()),
            );
            if file_res.clicked() {
                icon_clicked = true;
            }
            attach_tree_context_menu(file_res, path, ctx, palette, actions);
        }
        let selected = !is_dir
            && active.is_some_and(|active| active.project == project && active.path == path);
        // The letter after the name keeps its place, and a name longer than the
        // tree is cut short: it widened the tree, and the editor beside it
        // went out of the window (change 430).
        let badge = badge.map(|status| (status, git_status_badge(status, palette)));
        let badge_room = badge.map_or(0.0, |(_, (mark, _))| {
            ui.spacing().item_spacing.x + text_width(ui, mark, 11.5)
        });
        let room = (ui.available_width() - badge_room).max(0.0);
        let text = RichText::new(name).size(12.5).color(if selected {
            palette.text_strong
        } else {
            palette.text
        });
        let mut response = ui
            .scope(|ui| {
                ui.set_max_width(room);
                ui.add(egui::Button::selectable(selected, text).truncate())
            })
            .inner;
        if response.hovered()
            && 2.0 * ui.spacing().button_padding.x + text_width(ui, name, 12.5) > room
        {
            response = response.on_hover_text(name);
        }
        if response.clicked() || icon_clicked {
            actions.push(if is_dir {
                FileTreeAction::Toggle(path.to_path_buf())
            } else {
                FileTreeAction::Open(path.to_path_buf())
            });
        }
        attach_tree_context_menu(response, path, ctx, palette, actions);
        // The badge is the whole reason the editor knows about git: it is
        // how a person spots, without opening anything, which files the
        // agent that just finished actually touched.
        if let Some((status, (mark, colour))) = badge {
            let badge_res = ui
                .add(
                    egui::Label::new(RichText::new(mark).size(11.5).color(colour))
                        .sense(egui::Sense::click()),
                )
                .on_hover_text(git_status_wording(status));
            attach_tree_context_menu(badge_res, path, ctx, palette, actions);
        }
    });
}

/// The one letter beside a changed file, and the ink it is drawn in. Letters
/// rather than glyphs: `M`, `A`, `D` are what git itself prints and what every
/// tool that shows this has taught people to read.
pub(crate) fn git_status_badge(status: &str, palette: &Palette) -> (&'static str, Color32) {
    match status {
        "??" | "A" | "AM" => ("A", palette.diff_added),
        "D" | "AD" | " D" => ("D", palette.diff_removed),
        status if status.contains('R') => ("R", palette.info),
        status if status.contains('U') => ("U", palette.warning),
        _ => ("M", palette.accent_text),
    }
}

pub(crate) fn git_status_wording(status: &str) -> &'static str {
    match status {
        "??" => tr("追跡されていない新しいファイルです"),
        "A" | "AM" => tr("追加されたファイルです"),
        "D" | "AD" | " D" => tr("削除されたファイルです"),
        status if status.contains('R') => tr("名前が変更されたファイルです"),
        status if status.contains('U') => tr("コンフリクトしているファイルです"),
        _ => tr("変更されたファイルです"),
    }
}
