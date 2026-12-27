//! The in-app folder picker (change 317): one sheet in which a project's
//! folder is typed as a path, walked to by clicking, or created when it does
//! not exist yet. ⌘O, the session column and the launch sheet open it, and
//! the macOS dialog stays one button away.
//!
//! Nothing here touches the disk in a frame. `list_folder` reads a folder on
//! a background thread and the sheet draws what came back; a folder is made
//! on a background thread too.
//!
//! A child of `src/app.rs`, like `launch_projects.rs`. The choosers for the
//! macOS dialog live here as well, so that file does not grow.

use crate::*;

/// How many rows of folders the sheet shows before it scrolls.
const FOLDER_PICKER_VISIBLE_ROWS: usize = 10;
/// How many folders holding a project the sidebar offers (change 328).
pub(crate) const FOLDER_PICKER_PROJECT_PLACES: usize = 6;
/// The sidebar's width, beside the list.
const FOLDER_PICKER_SIDEBAR_WIDTH: f32 = 180.0;

/// Who opened the picker, and so what opening a folder does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FolderPickerTarget {
    /// ⌘O, the palette, the first-launch button: the folder is added and its
    /// detail opened beside the session column (change 329).
    Projects,
    /// The launch sheet: the folder becomes the sheet's project in place.
    LaunchSheet,
    /// The session page's column (change 319): the folder is added, and the
    /// window stays on the session page with it unfolded and chosen.
    SessionColumn,
    /// A group heading's 「プロジェクトを追加…」 (change 370): as
    /// `SessionColumn`, then filed into the group.
    Group(Uuid),
    /// 「ワークスペースをスキャン…」 (change 346, #15): chooses a folder to scan
    /// for Git repositories and hands it to `import_workspace`.
    WorkspaceScan,
    /// 「フォルダを関連付け…」 (change 410): links a real folder to an existing
    /// pathless project.
    LinkProject(Uuid),
}

/// A typed path, read as the folder to list and the name being typed in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderInput {
    pub(crate) dir: PathBuf,
    pub(crate) partial: String,
}

impl FolderInput {
    /// The path the text names: what 「開く」 opens.
    pub(crate) fn typed(&self) -> PathBuf {
        if self.partial.is_empty() {
            self.dir.clone()
        } else {
            self.dir.join(&self.partial)
        }
    }
}

/// Text ending in `/` lists that folder; otherwise the last component is a
/// name still being typed in its parent. Only `/…`, `~` and `~/…` are paths:
/// `dev/x` has no folder to be relative to, and `~name` is another person's
/// home, which nothing here resolves.
pub(crate) fn split_folder_input(text: &str, home: Option<&Path>) -> Option<FolderInput> {
    let full = if text == "~" {
        format!("{}/", home?.display())
    } else if let Some(rest) = text.strip_prefix("~/") {
        format!("{}/{rest}", home?.display())
    } else if text.starts_with('/') {
        text.to_owned()
    } else {
        return None;
    };
    let cut = full.rfind('/')? + 1;
    Some(FolderInput {
        dir: PathBuf::from(&full[..cut]),
        partial: full[cut..].to_owned(),
    })
}

/// `path` as the field spells a folder: `~` for the home folder, and a
/// trailing `/` so that it lists.
pub(crate) fn folder_input_text(path: &Path, home: Option<&Path>) -> String {
    let mut text = match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    };
    if !text.ends_with('/') {
        text.push('/');
    }
    text
}

/// Where the picker opens: beside the newest project, unless macOS guards
/// that folder — listing it would have macOS ask the person, in Operon's
/// name, about a folder they did not point at.
pub(crate) fn folder_picker_start(projects: &[Project], home: Option<&Path>) -> String {
    let beside = folder_projects(projects)
        .max_by_key(|project| project.added_at)
        .and_then(|project| project.path.parent())
        .filter(|parent| !is_in_protected_folder(parent, home));
    match (beside, home) {
        (Some(parent), _) => folder_input_text(parent, home),
        (None, Some(_)) => "~/".to_owned(),
        (None, None) => "/".to_owned(),
    }
}

/// What the folder being listed turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FolderDirState {
    Listed,
    Missing,
    Unreadable,
}

/// What the typed path turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FolderTarget {
    Folder,
    Missing,
    NotAFolder,
    /// The disk would not say: a parent that is a file, or one that may not
    /// be looked into. Not offered for creation, which would fail the same way.
    Unreadable,
}

/// One child folder: its name, and when it last changed (seconds since the
/// epoch), when the disk says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderEntry {
    pub(crate) name: String,
    pub(crate) modified: Option<u64>,
}

/// One folder read for one text. `input` is the text it was read for, so a
/// listing that arrives late can be told from the one the field wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderListing {
    pub(crate) input: String,
    /// Whether hidden folders were asked for: a listing read for the other
    /// choice is as stale as one read for other text.
    pub(crate) hidden: bool,
    pub(crate) dir: PathBuf,
    pub(crate) partial: String,
    pub(crate) typed: PathBuf,
    /// In name order, ignoring case.
    pub(crate) entries: Vec<FolderEntry>,
    pub(crate) dir_state: FolderDirState,
    pub(crate) truncated: bool,
    pub(crate) target: FolderTarget,
}

/// Reads the folder `text` points into: its child folders whose names start
/// with the partial, ignoring case, each with its modification time (a
/// symlink's is its target's). Hidden folders come with `show_hidden` or a
/// partial starting with `.`. At most `limit` entries are read, counted on
/// the open handle, and a listing that stopped there says so. Whether the
/// typed path is itself a folder is asked separately, so one past the ceiling
/// still opens. Runs on a background thread.
pub(crate) fn list_folder(
    text: &str,
    home: Option<&Path>,
    limit: usize,
    show_hidden: bool,
) -> Option<FolderListing> {
    let input = split_folder_input(text, home)?;
    let typed = input.typed();
    let target = match fs::metadata(&typed) {
        Ok(metadata) if metadata.is_dir() => FolderTarget::Folder,
        Ok(_) => FolderTarget::NotAFolder,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => FolderTarget::Missing,
        Err(_) => FolderTarget::Unreadable,
    };
    let needle = input.partial.to_lowercase();
    let mut found = Vec::new();
    let mut truncated = false;
    let dir_state = match fs::read_dir(&input.dir) {
        Ok(entries) => {
            for (read, entry) in entries.enumerate() {
                if read == limit {
                    truncated = true;
                    break;
                }
                let Ok(entry) = entry else {
                    continue;
                };
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') && !show_hidden && !needle.starts_with('.') {
                    continue;
                }
                if !name.to_lowercase().starts_with(&needle) {
                    continue;
                }
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let metadata = if kind.is_dir() {
                    entry.metadata().ok()
                } else if kind.is_symlink() {
                    fs::metadata(entry.path())
                        .ok()
                        .filter(|target| target.is_dir())
                } else {
                    continue;
                };
                if !kind.is_dir() && metadata.is_none() {
                    continue;
                }
                let modified = metadata
                    .and_then(|metadata| metadata.modified().ok())
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|since| since.as_secs());
                found.push(FolderEntry { name, modified });
            }
            found.sort_by_cached_key(|entry| entry.name.to_lowercase());
            FolderDirState::Listed
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => FolderDirState::Missing,
        Err(_) => FolderDirState::Unreadable,
    };
    Some(FolderListing {
        input: text.to_owned(),
        hidden: show_hidden,
        dir: input.dir,
        partial: input.partial,
        typed,
        entries: found,
        dir_state,
        truncated,
        target,
    })
}

/// What Tab makes of the partial: the one name left, closed with `/`, or as
/// much as every matching name shares. Nothing when that adds nothing.
pub(crate) fn folder_completion(entries: &[FolderEntry], partial: &str) -> Option<String> {
    let first = &entries.first()?.name;
    if entries.len() == 1 {
        return Some(format!("{first}/"));
    }
    let shared = entries[1..]
        .iter()
        .map(|FolderEntry { name, .. }| {
            first
                .chars()
                .zip(name.chars())
                .take_while(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
                .count()
        })
        .min()
        .unwrap_or(0);
    (shared > partial.chars().count()).then(|| first.chars().take(shared).collect())
}

/// What the rows are ordered by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FolderSortKey {
    #[default]
    Name,
    Modified,
}

/// The rows' order: a key and a direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct FolderSort {
    #[serde(default)]
    pub(crate) key: FolderSortKey,
    #[serde(default)]
    pub(crate) descending: bool,
}

impl Default for FolderSort {
    fn default() -> Self {
        Self {
            key: FolderSortKey::Name,
            descending: false,
        }
    }
}

impl FolderSort {
    /// A click on `key`'s heading: the key in use turns round; a new one
    /// starts A to Z for names and newest first for dates, as Finder does.
    pub(crate) fn toward(self, key: FolderSortKey) -> Self {
        if self.key == key {
            Self {
                key,
                descending: !self.descending,
            }
        } else {
            Self {
                key,
                descending: key == FolderSortKey::Modified,
            }
        }
    }
}

/// How the picker shows a folder, persisted in `Store::folder_picker_view`
/// across restarts (change 346, #13).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct FolderPickerView {
    #[serde(default)]
    pub(crate) sort: FolderSort,
    #[serde(default)]
    pub(crate) show_hidden: bool,
}

/// The order of `entries` under `sort`, as indices. Ties, and folders with no
/// time, fall back to name order; folders with no time go last either way.
pub(crate) fn sorted_folder_rows(entries: &[FolderEntry], sort: FolderSort) -> Vec<usize> {
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_cached_key(|&index| entries[index].name.to_lowercase());
    match sort.key {
        FolderSortKey::Name => {
            if sort.descending {
                order.reverse();
            }
        }
        FolderSortKey::Modified => {
            order.sort_by(|&a, &b| match (entries[a].modified, entries[b].modified) {
                (Some(a), Some(b)) if sort.descending => b.cmp(&a),
                (Some(a), Some(b)) => a.cmp(&b),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            });
        }
    }
    order
}

/// One row as the list draws it, built when a listing arrives or the view
/// changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderRow {
    pub(crate) name: String,
    pub(crate) label: String,
    /// How long ago it changed, or empty when the disk did not say.
    pub(crate) age: String,
}

/// Which group of the sidebar a place is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FolderPlaceKind {
    Usual,
    Project,
}

/// A sidebar row: a folder one click away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderPlace {
    pub(crate) kind: FolderPlaceKind,
    pub(crate) label: String,
    pub(crate) path: PathBuf,
    /// The full path, as the tooltip says it.
    pub(crate) tip: String,
}

/// The sidebar: the home folder and its Desktop, Documents and Downloads,
/// then the folders holding a registered project, newest project first,
/// distinct, at most `FOLDER_PICKER_PROJECT_PLACES`, none repeating a usual
/// place. Reads nothing from disk: on macOS the four always exist, and
/// asking would read Desktop, Documents and Downloads before the person
/// pointed at them.
pub(crate) fn folder_picker_places(projects: &[Project], home: Option<&Path>) -> Vec<FolderPlace> {
    let mut places = Vec::new();
    if let Some(home) = home {
        for (icon, label, child) in [
            (ICON_PLACE_HOME, tr("ホーム"), None),
            (ICON_PLACE_DESKTOP, tr("デスクトップ"), Some("Desktop")),
            (ICON_PLACE_DOCUMENTS, tr("書類"), Some("Documents")),
            (ICON_PLACE_DOWNLOADS, tr("ダウンロード"), Some("Downloads")),
        ] {
            let path = child.map_or_else(|| home.to_path_buf(), |child| home.join(child));
            places.push(FolderPlace {
                kind: FolderPlaceKind::Usual,
                label: format!("{icon}  {label}"),
                tip: friendly_path(&path),
                path,
            });
        }
    }
    let mut newest: Vec<&Project> = folder_projects(projects).collect();
    newest.sort_by_key(|project| std::cmp::Reverse(project.added_at));
    let mut offered = 0;
    for project in newest {
        if offered == FOLDER_PICKER_PROJECT_PLACES {
            break;
        }
        let Some(parent) = project.path.parent() else {
            continue;
        };
        if parent.as_os_str().is_empty() || places.iter().any(|place| place.path == parent) {
            continue;
        }
        let name = parent.file_name().map_or_else(
            || parent.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        places.push(FolderPlace {
            kind: FolderPlaceKind::Project,
            label: format!("{ICON_FOLDER_CLOSED}  {name}"),
            tip: friendly_path(parent),
            path: parent.to_path_buf(),
        });
        offered += 1;
    }
    places
}

/// The sheet's state. Everything the frame draws is here already: `rows`,
/// `location`, `note` and `question` are built when the text changes or a
/// listing arrives, never while drawing.
pub(crate) struct FolderPicker {
    pub(crate) target: FolderPickerTarget,
    pub(crate) input: String,
    pub(crate) home: Option<PathBuf>,
    /// The listing for `input`, or nothing while it is being read.
    pub(crate) listing: Option<FolderListing>,
    pub(crate) rows: Vec<FolderRow>,
    /// The column headings, with the order's arrow on the one in use.
    pub(crate) headings: [String; 2],
    /// The selected row, by name, so that a new order keeps it.
    pub(crate) selected: Option<String>,
    /// Field texts left by a move, for 「戻る」, and those 「戻る」 left, for 「進む」.
    pub(crate) back: Vec<String>,
    pub(crate) forward: Vec<String>,
    pub(crate) places: Vec<FolderPlace>,
    /// The folder the text points into, for marking the place being listed.
    pub(crate) listed_dir: Option<PathBuf>,
    /// A row the keyboard moved to, to bring into view on the next frame.
    pub(crate) scroll_to: Option<usize>,
    scroll_offset: f32,
    view_height: f32,
    /// The folder being listed, as the location row shows it.
    pub(crate) location: String,
    /// The text is not a path: no listing is asked for it.
    pub(crate) refused: bool,
    pub(crate) at_root: bool,
    /// Shown under a listing that stopped at the ceiling.
    pub(crate) note: Option<String>,
    /// The confirmation's question, while a missing folder waits for it.
    pub(crate) question: Option<String>,
    /// The folder is being made; the sheet waits for the answer.
    pub(crate) creating: bool,
    /// A conversion is open in the field, so Enter, Esc and Tab are the IME's.
    composing: bool,
    focus_field: bool,
    caret_to_end: bool,
}

impl FolderPicker {
    fn target(&self) -> Option<FolderTarget> {
        self.listing.as_ref().map(|listing| listing.target)
    }

    /// The line under the field: what is wrong with the text, or that 「開く」
    /// will make a folder.
    fn status_line(&self) -> Option<&'static str> {
        if self.refused {
            return Some(tr("/ または ~ で始まるパスを入力してください。"));
        }
        match self.target()? {
            FolderTarget::Folder => None,
            FolderTarget::Missing => Some(tr("このフォルダはまだありません。作成して開けます。")),
            FolderTarget::NotAFolder => Some(tr("これはフォルダではありません。")),
            FolderTarget::Unreadable => Some(tr("このパスは確認できません。")),
        }
    }

    /// What the list says when it has no row.
    fn empty_line(&self) -> Option<&'static str> {
        if self.refused {
            return None;
        }
        let Some(listing) = &self.listing else {
            return Some(tr("読み込み中…"));
        };
        Some(match listing.dir_state {
            FolderDirState::Missing => tr("この場所はまだありません。"),
            FolderDirState::Unreadable => tr("このフォルダは読み取れません。"),
            FolderDirState::Listed if listing.partial.is_empty() => tr("フォルダはありません。"),
            FolderDirState::Listed => tr("一致するフォルダはありません。"),
        })
    }

    /// Where the selected row is in the order shown.
    fn selected_row(&self) -> Option<usize> {
        let name = self.selected.as_deref()?;
        self.rows.iter().position(|row| row.name == name)
    }

    /// The selected folder's path, while it is in the listing.
    fn selected_path(&self) -> Option<PathBuf> {
        let listing = self.listing.as_ref()?;
        let name = self.selected.as_deref()?;
        listing
            .entries
            .iter()
            .any(|entry| entry.name == name)
            .then(|| listing.dir.join(name))
    }

    /// The rows and headings for the listing under `view`'s order.
    fn rebuild_rows(&mut self, sort: FolderSort) {
        let arrow = if sort.descending {
            ICON_SORT_DESCENDING
        } else {
            ICON_SORT_ASCENDING
        };
        let heading = |key: FolderSortKey, label: &str| {
            if sort.key == key {
                format!("{label} {arrow}")
            } else {
                label.to_owned()
            }
        };
        self.headings = [
            heading(FolderSortKey::Name, tr("名前")),
            heading(FolderSortKey::Modified, tr("変更日")),
        ];
        self.rows = match &self.listing {
            Some(listing) => sorted_folder_rows(&listing.entries, sort)
                .into_iter()
                .map(|index| {
                    let entry = &listing.entries[index];
                    FolderRow {
                        name: entry.name.clone(),
                        label: format!("{ICON_FOLDER_CLOSED}  {}", entry.name),
                        age: entry.modified.map(relative_time).unwrap_or_default(),
                    }
                })
                .collect(),
            None => Vec::new(),
        };
    }
}

/// What the person did in the sheet this frame, acted on once it has drawn.
enum FolderPickerAct {
    Cancel,
    Submit,
    Withdraw,
    Complete,
    Parent,
    Descend(usize),
    Finder,
    Select(usize),
    Move(isize),
    DescendSelected,
    Back,
    Forward,
    Place(usize),
    Sort(FolderSortKey),
    ToggleHidden,
    SwitchToPathless,
}

fn picker_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

impl OperonApp {
    /// Opens the picker, unless a progress modal owns the window. The palette
    /// that asked for it closes first.
    pub(crate) fn open_folder_picker(&mut self, target: FolderPickerTarget) {
        let launching = self
            .launch_progress
            .as_ref()
            .is_some_and(|progress| !progress.dismissed);
        if launching
            || self.restore_progress.is_some()
            || self.folder_picker.is_some()
            || self.pathless_project_sheet.is_some()
        {
            return;
        }
        if self.command_palette_open {
            self.close_command_palette();
        }
        let home = picker_home();
        let projects = folder_projects(&self.store.projects)
            .cloned()
            .collect::<Vec<_>>();
        let input = folder_picker_start(&projects, home.as_deref());
        let places = folder_picker_places(&projects, home.as_deref());
        self.folder_picker = Some(FolderPicker {
            target,
            input,
            home,
            listing: None,
            rows: Vec::new(),
            headings: Default::default(),
            selected: None,
            back: Vec::new(),
            forward: Vec::new(),
            places,
            listed_dir: None,
            scroll_to: None,
            scroll_offset: 0.0,
            view_height: 0.0,
            location: String::new(),
            refused: false,
            at_root: false,
            note: None,
            question: None,
            creating: false,
            composing: false,
            focus_field: true,
            caret_to_end: true,
        });
        let sort = self.folder_picker_view.sort;
        if let Some(picker) = self.folder_picker.as_mut() {
            // The headings show while the first listing is still being read.
            picker.rebuild_rows(sort);
        }
        self.folder_picker_input_changed();
    }

    /// Puts `text` in the field, as a click, Tab or a drop does.
    pub(crate) fn set_folder_picker_input(&mut self, text: String) {
        let Some(picker) = self.folder_picker.as_mut() else {
            return;
        };
        picker.input = text;
        picker.caret_to_end = true;
        // A click on a row took the keyboard; typing goes on in the field.
        picker.focus_field = true;
        self.folder_picker_input_changed();
    }

    /// A move to another folder — going in, going up, a place, a drop — kept
    /// for 「戻る」. Typing and Tab are not moves.
    pub(crate) fn navigate_folder_picker(&mut self, text: String) {
        let Some(picker) = self.folder_picker.as_mut() else {
            return;
        };
        if picker.input != text {
            picker.back.push(std::mem::take(&mut picker.input));
            picker.forward.clear();
        }
        self.set_folder_picker_input(text);
    }

    /// 「戻る」 and ⌘[.
    pub(crate) fn folder_picker_back(&mut self) {
        let Some(picker) = self.folder_picker.as_mut() else {
            return;
        };
        // A typed text can equal a remembered one: going there changes nothing.
        let Some(previous) =
            std::iter::from_fn(|| picker.back.pop()).find(|text| *text != picker.input)
        else {
            return;
        };
        picker.forward.push(std::mem::take(&mut picker.input));
        self.set_folder_picker_input(previous);
    }

    /// 「進む」 and ⌘].
    pub(crate) fn folder_picker_forward(&mut self) {
        let Some(picker) = self.folder_picker.as_mut() else {
            return;
        };
        let Some(next) =
            std::iter::from_fn(|| picker.forward.pop()).find(|text| *text != picker.input)
        else {
            return;
        };
        picker.back.push(std::mem::take(&mut picker.input));
        self.set_folder_picker_input(next);
    }

    /// A sidebar place was clicked: it is listed.
    pub(crate) fn folder_picker_go_to_place(&mut self, index: usize) {
        let Some(picker) = self.folder_picker.as_ref() else {
            return;
        };
        let Some(place) = picker.places.get(index) else {
            return;
        };
        let text = folder_input_text(&place.path, picker.home.as_deref());
        self.navigate_folder_picker(text);
    }

    /// A row was clicked: it is selected, and nothing else changes.
    pub(crate) fn folder_picker_select(&mut self, row: usize) {
        let Some(picker) = self.folder_picker.as_mut() else {
            return;
        };
        let Some(name) = picker.rows.get(row).map(|row| row.name.clone()) else {
            return;
        };
        picker.selected = Some(name);
        picker.question = None;
        // The button took the keyboard; typing goes on in the field.
        picker.focus_field = true;
    }

    /// ↑ and ↓: the selection moves by `step`, stopping at the ends; with
    /// nothing selected, ↓ takes the first row and ↑ the last.
    pub(crate) fn folder_picker_move(&mut self, step: isize) {
        let Some(picker) = self.folder_picker.as_mut() else {
            return;
        };
        let Some(last) = picker.rows.len().checked_sub(1) else {
            return;
        };
        let row = match picker.selected_row() {
            Some(row) => row.saturating_add_signed(step).min(last),
            None if step > 0 => 0,
            None => last,
        };
        picker.selected = Some(picker.rows[row].name.clone());
        picker.question = None;
        picker.scroll_to = Some(row);
    }

    /// ⌘↓: into the selected folder.
    pub(crate) fn folder_picker_descend_selected(&mut self) {
        let Some(picker) = self.folder_picker.as_ref() else {
            return;
        };
        if let Some(row) = picker.selected_row() {
            self.folder_picker_descend(row);
        }
    }

    /// Persists `folder_picker_view` into `Store`, rolling back `self.store` on
    /// write failure so `store` stays truthful to disk while keeping the live sheet responsive.
    fn persist_folder_picker_view(&mut self) {
        if self.store.folder_picker_view == self.folder_picker_view {
            return;
        }
        let previous = self.store.folder_picker_view;
        self.store.folder_picker_view = self.folder_picker_view;
        if !self.persist() {
            self.store.folder_picker_view = previous;
        }
    }

    /// A column heading was clicked.
    pub(crate) fn folder_picker_sort_by(&mut self, key: FolderSortKey) {
        self.folder_picker_view.sort = self.folder_picker_view.sort.toward(key);
        let sort = self.folder_picker_view.sort;
        if let Some(picker) = self.folder_picker.as_mut() {
            picker.rebuild_rows(sort);
            // The heading took the keyboard; typing goes on in the field.
            picker.focus_field = true;
        }
        self.persist_folder_picker_view();
    }

    /// 「隠しフォルダを表示」 and ⌘⇧.: the folder is read again.
    pub(crate) fn folder_picker_toggle_hidden(&mut self) {
        self.folder_picker_view.show_hidden = !self.folder_picker_view.show_hidden;
        if let Some(picker) = self.folder_picker.as_mut() {
            picker.focus_field = true;
        }
        self.persist_folder_picker_view();
        self.folder_picker_input_changed();
    }

    /// The field's text is new: what was known about the old text goes, a
    /// pending confirmation is withdrawn, and the new text's folder is asked.
    pub(crate) fn folder_picker_input_changed(&mut self) {
        let Some(picker) = self.folder_picker.as_mut() else {
            return;
        };
        picker.listing = None;
        picker.rows.clear();
        picker.note = None;
        picker.question = None;
        picker.selected = None;
        picker.scroll_to = None;
        match split_folder_input(&picker.input, picker.home.as_deref()) {
            Some(input) => {
                picker.refused = false;
                picker.at_root = input.dir.parent().is_none();
                // Rebuilt from its components, which drops the text's trailing `/`.
                let dir = input.dir.components().collect::<PathBuf>();
                picker.location = friendly_path(&dir);
                picker.listed_dir = Some(dir);
            }
            None => {
                picker.refused = true;
                picker.at_root = true;
                picker.location.clear();
                picker.listed_dir = None;
            }
        }
        self.request_folder_listing();
    }

    /// Asks for the listing of the field's text. One listing is read at a
    /// time; a text that changed meanwhile is asked when that one is back.
    pub(crate) fn request_folder_listing(&mut self) {
        let Some(picker) = self.folder_picker.as_ref() else {
            return;
        };
        if picker.refused || picker.listing.is_some() {
            return;
        }
        let text = picker.input.clone();
        let home = picker.home.clone();
        let show_hidden = self.folder_picker_view.show_hidden;
        self.spawn_background(BackgroundKey::FolderListing, move || {
            BackgroundResult::FolderListing(list_folder(
                &text,
                home.as_deref(),
                FOLDER_PICKER_ENTRY_LIMIT,
                show_hidden,
            ))
        });
    }

    /// A listing is back. One for text that is no longer in the field is
    /// dropped, and the field's text is asked instead.
    pub(crate) fn finish_folder_listing(&mut self, listing: Option<FolderListing>) {
        self.background_tasks.remove(&BackgroundKey::FolderListing);
        let Some(picker) = self.folder_picker.as_mut() else {
            return;
        };
        let view = self.folder_picker_view;
        match listing {
            Some(listing)
                if listing.input == picker.input && listing.hidden == view.show_hidden =>
            {
                picker.note = listing.truncated.then(|| {
                    tf!(
                        "項目が多いため、先頭の {count} 件だけを読みました。パスを最後まで入力すれば開けます。",
                        count = FOLDER_PICKER_ENTRY_LIMIT
                    )
                });
                picker.listing = Some(listing);
                picker.rebuild_rows(view.sort);
            }
            _ => self.request_folder_listing(),
        }
    }

    /// 「開く」, 「フォルダを作成…」 and Enter. An existing folder opens; a
    /// missing one is asked about first; anything else does nothing.
    pub(crate) fn submit_folder_picker(&mut self) {
        let Some(picker) = self.folder_picker.as_mut() else {
            return;
        };
        if picker.creating {
            return;
        }
        if picker.question.is_some() {
            self.confirm_folder_creation();
            return;
        }
        if let Some(path) = picker.selected_path() {
            self.open_folder_from_picker(path);
            return;
        }
        let Some(listing) = &picker.listing else {
            return;
        };
        match listing.target {
            FolderTarget::Folder => {
                let path = listing.typed.clone();
                self.open_folder_from_picker(path);
            }
            FolderTarget::Missing => {
                picker.question = Some(tf!(
                    "「{path}」を作成しますか？",
                    path = friendly_path(&listing.typed)
                ));
            }
            FolderTarget::NotAFolder | FolderTarget::Unreadable => {}
        }
    }

    /// 「作成して開く」: the folder and its missing parents are made on a
    /// background thread, and the sheet waits.
    pub(crate) fn confirm_folder_creation(&mut self) {
        let Some(picker) = self.folder_picker.as_mut() else {
            return;
        };
        let missing = picker
            .listing
            .as_ref()
            .filter(|listing| listing.target == FolderTarget::Missing);
        let (Some(listing), Some(_), false) = (missing, &picker.question, picker.creating) else {
            return;
        };
        let path = listing.typed.clone();
        picker.creating = true;
        self.spawn_background(BackgroundKey::FolderCreate, move || {
            let error = fs::create_dir_all(&path)
                .err()
                .map(|error| error.to_string());
            BackgroundResult::FolderCreated { path, error }
        });
    }

    /// The folder was made, or could not be. Made, it opens as any folder
    /// does; otherwise the sheet stays with its footer back.
    pub(crate) fn finish_folder_creation(&mut self, path: PathBuf, error: Option<String>) {
        self.background_tasks.remove(&BackgroundKey::FolderCreate);
        let Some(picker) = self.folder_picker.as_mut() else {
            return;
        };
        picker.creating = false;
        match error {
            None => self.open_folder_from_picker(path),
            Some(error) => {
                picker.question = None;
                self.notice = Some(tf!(
                    "「{path}」を作成できませんでした: {error}",
                    path = friendly_path(&path),
                    error = error
                ));
            }
        }
    }

    /// Closes the picker and hands `path` to whoever opened it. What they say
    /// about it — added, already there, not a folder — is their notice.
    fn open_folder_from_picker(&mut self, path: PathBuf) {
        let Some(picker) = self.folder_picker.take() else {
            return;
        };
        match picker.target {
            FolderPickerTarget::Projects => {
                self.add_project_path(path);
            }
            FolderPickerTarget::LaunchSheet => self.apply_launch_project_folder(Some(path)),
            FolderPickerTarget::SessionColumn => {
                self.apply_column_project_folder(Some(path));
            }
            FolderPickerTarget::Group(group) => self.apply_group_project_folder(group, Some(path)),
            FolderPickerTarget::WorkspaceScan => self.apply_workspace_folder_choice(Some(path)),
            FolderPickerTarget::LinkProject(project_id) => {
                self.link_project_folder(project_id, path);
            }
        }
    }

    /// 「キャンセル」, ✕ and Esc. Says nothing and changes nothing; a folder
    /// being made is waited for.
    pub(crate) fn close_folder_picker(&mut self) {
        if self
            .folder_picker
            .as_ref()
            .is_some_and(|picker| !picker.creating)
        {
            self.folder_picker = None;
        }
    }

    /// Tab: the partial grows to what the listed names share.
    pub(crate) fn folder_picker_complete(&mut self) {
        let Some(picker) = self.folder_picker.as_ref() else {
            return;
        };
        let Some(listing) = &picker.listing else {
            return;
        };
        // A listing cut at the ceiling does not know every match.
        if listing.truncated {
            return;
        }
        let Some(completed) = folder_completion(&listing.entries, &listing.partial) else {
            return;
        };
        let Some(stem) = picker.input.strip_suffix(listing.partial.as_str()) else {
            return;
        };
        // A bare `~` lists the home folder, and a name goes under it.
        let slash = if stem.ends_with('/') { "" } else { "/" };
        self.set_folder_picker_input(format!("{stem}{slash}{completed}"));
    }

    /// A row was double-clicked: that folder becomes the text, and is listed.
    pub(crate) fn folder_picker_descend(&mut self, row: usize) {
        let Some(picker) = self.folder_picker.as_ref() else {
            return;
        };
        let Some(listing) = &picker.listing else {
            return;
        };
        let Some(row) = picker.rows.get(row) else {
            return;
        };
        let text = folder_input_text(&listing.dir.join(&row.name), picker.home.as_deref());
        self.navigate_folder_picker(text);
    }

    /// 「上のフォルダへ」: the folder above the one being listed.
    pub(crate) fn folder_picker_parent(&mut self) {
        let Some(picker) = self.folder_picker.as_ref() else {
            return;
        };
        let home = picker.home.as_deref();
        let Some(input) = split_folder_input(&picker.input, home) else {
            return;
        };
        let Some(parent) = input.dir.parent() else {
            return;
        };
        let text = folder_input_text(parent, home);
        self.navigate_folder_picker(text);
    }

    /// 「Finder で選ぶ…」: the macOS dialog the entry opened before change
    /// 317, with the picker out of its way until it answers.
    pub(crate) fn choose_folder_in_finder(&mut self) {
        let Some(picker) = self.folder_picker.take() else {
            return;
        };
        #[cfg(not(test))]
        let selection = rfd::FileDialog::new()
            .set_title(match picker.target {
                FolderPickerTarget::WorkspaceScan => tr("スキャンするワークスペースを選択"),
                FolderPickerTarget::LinkProject(_) => tr("関連付けるフォルダを選択"),
                _ => tr("プロジェクトフォルダを選択"),
            })
            .pick_folder();
        // The suite opens no dialog: it is cancelled, and says it was asked.
        #[cfg(test)]
        let selection = {
            self.notice = Some(format!(
                "choose_folder_in_finder_invoked {:?}",
                picker.target
            ));
            None
        };
        self.apply_finder_folder_choice(picker, selection);
    }

    /// The macOS dialog answered. Cancelled, the sheet comes back as it was
    /// (change 328); a folder goes where the dialog's folder always went.
    pub(crate) fn apply_finder_folder_choice(
        &mut self,
        mut picker: FolderPicker,
        selection: Option<PathBuf>,
    ) {
        let Some(path) = selection else {
            picker.focus_field = true;
            self.folder_picker = Some(picker);
            return;
        };
        match picker.target {
            FolderPickerTarget::Projects => self.apply_project_folder_choice(Some(path)),
            FolderPickerTarget::LaunchSheet => self.apply_launch_project_folder(Some(path)),
            FolderPickerTarget::SessionColumn => {
                self.apply_column_project_folder(Some(path));
            }
            FolderPickerTarget::Group(group) => self.apply_group_project_folder(group, Some(path)),
            FolderPickerTarget::WorkspaceScan => self.apply_workspace_folder_choice(Some(path)),
            FolderPickerTarget::LinkProject(project_id) => {
                self.link_project_folder(project_id, path);
            }
        }
    }

    /// A folder dropped while the picker shows is typed for the person, not
    /// opened: they still press 「開く」.
    pub(crate) fn fill_folder_picker_from_drop(&mut self, dropped: &[egui::DroppedFileHandle]) {
        let Some(picker) = self.folder_picker.as_ref() else {
            return;
        };
        if picker.creating {
            return;
        }
        let (folders, _) = dropped_project_folders(dropped);
        if let Some(folder) = folders.first() {
            let text = folder_input_text(folder, picker.home.as_deref());
            self.navigate_folder_picker(text);
        }
    }

    /// 「フォルダを選択…」, ⌘O and the palette's project action.
    pub(crate) fn choose_project_folder(&mut self) {
        self.open_folder_picker(FolderPickerTarget::Projects);
    }

    pub(crate) fn apply_project_folder_choice(&mut self, selection: Option<PathBuf>) {
        if let Some(path) = selection {
            self.add_project_path(path);
        } else {
            self.notice = Some(tr("プロジェクトの選択をキャンセルしました。").into());
        }
    }

    pub(crate) fn choose_workspace_folder(&mut self) {
        self.open_folder_picker(FolderPickerTarget::WorkspaceScan);
    }

    pub(crate) fn apply_workspace_folder_choice(&mut self, selection: Option<PathBuf>) {
        if let Some(path) = selection {
            self.workspace_scan_input = path.display().to_string();
            self.import_workspace();
        } else {
            self.notice = Some(tr("ワークスペースの選択をキャンセルしました。").into());
        }
    }

    /// The sheet. Reads `FolderPicker` and nothing on disk.
    pub(crate) fn ui_folder_picker(&mut self, ctx: &egui::Context) {
        let Some(mut picker) = self.folder_picker.take() else {
            return;
        };
        let palette = self.store.theme.palette();
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("folder-picker-scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                // Takes the click and does nothing: a stray click must not
                // throw away a path somebody was typing.
                let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(rect, 0.0, palette.scrim);
            });
        // Read before the field draws, so that none of the three reaches it:
        // Tab completes rather than leaving the field, Enter opens. While a
        // conversion is open they are the IME's, and the Enter that confirms
        // one is not a request to open (lesson 016).
        let (step, composing) = ctx.input(|input| find_bar_step(&input.events, picker.composing));
        let conversion = picker.composing
            || composing
            || ctx.input(|input| {
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Ime(_)))
            });
        picker.composing = composing;
        let (escape, tab) = ctx.input_mut(|input| {
            // Taken from the field either way: a single-line field gives up
            // the keyboard on Enter.
            input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
            if conversion {
                return (false, false);
            }
            (
                input.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                input.consume_key(egui::Modifiers::NONE, egui::Key::Tab),
            )
        });
        let enter = step == Some(true);
        if conversion && ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            // egui takes the keyboard from a field on any Esc; it asks for it back.
            picker.focus_field = true;
        }
        let asking = picker.question.is_some();
        // Finder's keys (change 328). Left to the IME during a conversion, and
        // still while a question or a folder being made owns the sheet. The
        // more specific chord is asked first: egui ignores an extra Shift.
        let finder_key = if conversion || asking || picker.creating || escape || enter || tab {
            None
        } else {
            ctx.input_mut(|input| {
                let command = egui::Modifiers::COMMAND;
                if input.consume_key(command | egui::Modifiers::SHIFT, egui::Key::Period) {
                    Some(FolderPickerAct::ToggleHidden)
                } else if input.consume_key(command, egui::Key::ArrowDown) {
                    Some(FolderPickerAct::DescendSelected)
                } else if input.consume_key(command, egui::Key::ArrowUp) {
                    Some(FolderPickerAct::Parent)
                } else if input.consume_key(command, egui::Key::OpenBracket) {
                    Some(FolderPickerAct::Back)
                } else if input.consume_key(command, egui::Key::CloseBracket) {
                    Some(FolderPickerAct::Forward)
                } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    Some(FolderPickerAct::Move(1))
                } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    Some(FolderPickerAct::Move(-1))
                } else {
                    None
                }
            })
        };
        let mut act = None;
        if !picker.creating {
            if escape {
                act = Some(if asking {
                    FolderPickerAct::Withdraw
                } else {
                    FolderPickerAct::Cancel
                });
            } else if enter {
                act = Some(FolderPickerAct::Submit);
            } else if tab {
                act = Some(FolderPickerAct::Complete);
            } else {
                act = finder_key;
            }
        }
        let field_id = egui::Id::unique("folder-picker-path");
        if picker.caret_to_end {
            picker.caret_to_end = false;
            let mut state = egui::TextEdit::load_state(ctx, field_id).unwrap_or_default();
            let end = egui::text::CCursor::new(picker.input.chars().count());
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(end)));
            egui::TextEdit::store_state(ctx, field_id, state);
        }
        let view = self.folder_picker_view;
        let mut edited = false;
        const WIDTH: f32 = 820.0;
        egui::Area::new(egui::Id::unique("folder-picker"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(
                screen.center().x - WIDTH / 2.0 - SPACE_LG,
                screen.top() + screen.height() * 0.1,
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
                            let sheet_title = match picker.target {
                                FolderPickerTarget::WorkspaceScan => {
                                    tr("スキャンするワークスペースを選択")
                                }
                                FolderPickerTarget::LinkProject(_) => {
                                    tr("関連付けるフォルダを選択")
                                }
                                _ => tr("プロジェクトフォルダを開く"),
                            };
                            ui.label(
                                RichText::new(sheet_title)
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
                                        act = Some(FolderPickerAct::Cancel);
                                    }
                                },
                            );
                        });
                        ui.add_space(SPACE_SM);
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(!picker.creating, |ui| {
                                let elsewhere = |texts: &[String]| {
                                    texts.iter().any(|text| *text != picker.input)
                                };
                                ui.add_enabled_ui(elsewhere(&picker.back), |ui| {
                                    if small_icon_button(ui, palette, ICON_HISTORY_BACK, tr("戻る"))
                                        .clicked()
                                    {
                                        act = Some(FolderPickerAct::Back);
                                    }
                                });
                                ui.add_enabled_ui(elsewhere(&picker.forward), |ui| {
                                    if small_icon_button(
                                        ui,
                                        palette,
                                        ICON_HISTORY_FORWARD,
                                        tr("進む"),
                                    )
                                    .clicked()
                                    {
                                        act = Some(FolderPickerAct::Forward);
                                    }
                                });
                                ui.add_enabled_ui(!picker.at_root, |ui| {
                                    if small_icon_button(
                                        ui,
                                        palette,
                                        ICON_PARENT_FOLDER,
                                        tr("上のフォルダへ"),
                                    )
                                    .clicked()
                                    {
                                        act = Some(FolderPickerAct::Parent);
                                    }
                                });
                            });
                            let field = ui.add_enabled(
                                !picker.creating,
                                egui::TextEdit::singleline(&mut picker.input)
                                    .id(field_id)
                                    .hint_text("~/path/to/project")
                                    .desired_width(f32::INFINITY)
                                    .lock_focus(true),
                            );
                            if picker.focus_field {
                                picker.focus_field = false;
                                field.request_focus();
                            }
                            edited = field.changed();
                        });
                        if let Some(line) = picker.status_line() {
                            ui.label(RichText::new(line).color(palette.text_muted));
                        }
                        ui.add_space(SPACE_XS);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&picker.location).color(palette.text_muted),
                            )
                            .truncate(),
                        );
                        let row = CONTROL_HEIGHT_SMALL;
                        let row_full = row + ui.spacing().item_spacing.y;
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(FOLDER_PICKER_SIDEBAR_WIDTH);
                                ui.add_enabled_ui(!picker.creating, |ui| {
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                                    ui.label(
                                        RichText::new(tr("よく使う場所"))
                                            .small()
                                            .color(palette.text_muted),
                                    );
                                    let mut headed = false;
                                    for (index, place) in picker.places.iter().enumerate() {
                                        if place.kind == FolderPlaceKind::Project && !headed {
                                            headed = true;
                                            ui.add_space(SPACE_XS);
                                            ui.label(
                                                RichText::new(tr("プロジェクトの場所"))
                                                    .small()
                                                    .color(palette.text_muted),
                                            );
                                        }
                                        let here = picker.listed_dir.as_deref()
                                            == Some(place.path.as_path());
                                        if ui
                                            .add(
                                                egui::Button::selectable(here, &place.label)
                                                    .min_size(egui::vec2(
                                                        FOLDER_PICKER_SIDEBAR_WIDTH,
                                                        CONTROL_HEIGHT_SMALL,
                                                    )),
                                            )
                                            .on_hover_text(&place.tip)
                                            .clicked()
                                        {
                                            act = Some(FolderPickerAct::Place(index));
                                        }
                                    }
                                });
                            });
                            ui.vertical(|ui| {
                                ui.add_enabled_ui(!picker.creating, |ui| {
                                    ui.horizontal(|ui| {
                                        let [name, modified] = &picker.headings;
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(name).color(palette.text_muted),
                                                )
                                                .frame(false)
                                                .min_size(egui::vec2(0.0, CONTROL_HEIGHT_SMALL)),
                                            )
                                            .clicked()
                                        {
                                            act = Some(FolderPickerAct::Sort(FolderSortKey::Name));
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(modified)
                                                                .color(palette.text_muted),
                                                        )
                                                        .frame(false)
                                                        .min_size(egui::vec2(
                                                            0.0,
                                                            CONTROL_HEIGHT_SMALL,
                                                        )),
                                                    )
                                                    .clicked()
                                                {
                                                    act = Some(FolderPickerAct::Sort(
                                                        FolderSortKey::Modified,
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                    card_frame(palette).show(ui, |ui| {
                                        let mut area = egui::ScrollArea::vertical()
                                            .id_salt("folder-picker-rows")
                                            .auto_shrink([false, false])
                                            .max_height(
                                                row_full * FOLDER_PICKER_VISIBLE_ROWS as f32,
                                            );
                                        if let Some(index) = picker.scroll_to.take() {
                                            let top = index as f32 * row_full;
                                            let bottom = top + row_full;
                                            let offset = if top < picker.scroll_offset {
                                                top
                                            } else if bottom
                                                > picker.scroll_offset + picker.view_height
                                            {
                                                bottom - picker.view_height
                                            } else {
                                                picker.scroll_offset
                                            };
                                            area = area.vertical_scroll_offset(offset);
                                        }
                                        let shown = area.show_rows(
                                            ui,
                                            row,
                                            picker.rows.len(),
                                            |ui, visible| {
                                                ui.style_mut().wrap_mode =
                                                    Some(egui::TextWrapMode::Truncate);
                                                if let (true, Some(line)) =
                                                    (picker.rows.is_empty(), picker.empty_line())
                                                {
                                                    ui.label(
                                                        RichText::new(line)
                                                            .color(palette.text_muted),
                                                    );
                                                }
                                                let width = ui.available_width();
                                                for index in visible {
                                                    let entry = &picker.rows[index];
                                                    let selected = picker.selected.as_deref()
                                                        == Some(entry.name.as_str());
                                                    let response = ui.add(
                                                        egui::Button::selectable(
                                                            selected,
                                                            RichText::new(&entry.label)
                                                                .color(palette.text_strong),
                                                        )
                                                        .right_text(
                                                            RichText::new(&entry.age)
                                                                .color(palette.text_muted),
                                                        )
                                                        .min_size(egui::vec2(
                                                            width,
                                                            CONTROL_HEIGHT_SMALL,
                                                        )),
                                                    );
                                                    if response.double_clicked() {
                                                        act = Some(FolderPickerAct::Descend(index));
                                                    } else if response.clicked() {
                                                        act = Some(FolderPickerAct::Select(index));
                                                    }
                                                }
                                            },
                                        );
                                        picker.scroll_offset = shown.state.clamped_offset().y;
                                        picker.view_height = shown.inner_rect.height();
                                    });
                                    let mut hidden = view.show_hidden;
                                    if ui.checkbox(&mut hidden, tr("隠しフォルダを表示")).changed()
                                    {
                                        act = Some(FolderPickerAct::ToggleHidden);
                                    }
                                });
                            });
                        });
                        if let Some(note) = &picker.note {
                            ui.label(RichText::new(note).small().color(palette.text_muted));
                        }
                        ui.add_space(SPACE_SM);
                        if picker.creating {
                            ui.label(RichText::new(tr("作成中…")).color(palette.text_muted));
                        } else if let Some(question) = &picker.question {
                            ui.label(RichText::new(question).color(palette.text_strong));
                            ui.label(
                                RichText::new(tr("途中のフォルダも、まだなければ作成します。"))
                                    .color(palette.text_muted),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if primary_button(ui, palette, ICON_ADD, tr("作成して開く"))
                                        .clicked()
                                    {
                                        act = Some(FolderPickerAct::Submit);
                                    }
                                    if secondary_button(ui, tr("やめる")).clicked() {
                                        act = Some(FolderPickerAct::Withdraw);
                                    }
                                },
                            );
                        } else {
                            let target = picker.target();
                            // A selection is only ever a row of the listing shown.
                            let chosen = picker.selected.is_some();
                            ui.horizontal(|ui| {
                                if quiet_button(ui, palette, tr("Finder で選ぶ…")).clicked() {
                                    act = Some(FolderPickerAct::Finder);
                                }
                                if PathlessProjectTarget::from_folder_picker(picker.target)
                                    .is_some()
                                    && quiet_button(ui, palette, tr("フォルダなしで作成…"))
                                        .clicked()
                                {
                                    act = Some(FolderPickerAct::SwitchToPathless);
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (icon, label) =
                                            if !chosen && target == Some(FolderTarget::Missing) {
                                                (ICON_ADD, tr("フォルダを作成…"))
                                            } else {
                                                (ICON_FOLDER_OPEN, tr("開く"))
                                            };
                                        let ready = chosen
                                            || matches!(
                                                target,
                                                Some(FolderTarget::Folder | FolderTarget::Missing)
                                            );
                                        ui.add_enabled_ui(ready, |ui| {
                                            if primary_button(ui, palette, icon, label).clicked() {
                                                act = Some(FolderPickerAct::Submit);
                                            }
                                        });
                                        if secondary_button(ui, tr("キャンセル")).clicked() {
                                            act = Some(FolderPickerAct::Cancel);
                                        }
                                    },
                                );
                            });
                        }
                    });
            });
        self.folder_picker = Some(picker);
        if edited {
            self.folder_picker_input_changed();
        }
        match act {
            Some(FolderPickerAct::Cancel) => self.close_folder_picker(),
            Some(FolderPickerAct::Submit) => self.submit_folder_picker(),
            Some(FolderPickerAct::Withdraw) => {
                if let Some(picker) = self.folder_picker.as_mut() {
                    picker.question = None;
                }
            }
            Some(FolderPickerAct::Complete) => self.folder_picker_complete(),
            Some(FolderPickerAct::Parent) => self.folder_picker_parent(),
            Some(FolderPickerAct::Descend(row)) => self.folder_picker_descend(row),
            Some(FolderPickerAct::Finder) => self.choose_folder_in_finder(),
            Some(FolderPickerAct::Select(row)) => self.folder_picker_select(row),
            Some(FolderPickerAct::Move(step)) => self.folder_picker_move(step),
            Some(FolderPickerAct::DescendSelected) => self.folder_picker_descend_selected(),
            Some(FolderPickerAct::Back) => self.folder_picker_back(),
            Some(FolderPickerAct::Forward) => self.folder_picker_forward(),
            Some(FolderPickerAct::Place(index)) => self.folder_picker_go_to_place(index),
            Some(FolderPickerAct::Sort(key)) => self.folder_picker_sort_by(key),
            Some(FolderPickerAct::ToggleHidden) => self.folder_picker_toggle_hidden(),
            Some(FolderPickerAct::SwitchToPathless) => {
                if let Some(target) = self
                    .folder_picker
                    .as_ref()
                    .and_then(|picker| PathlessProjectTarget::from_folder_picker(picker.target))
                {
                    self.open_pathless_project_sheet(target);
                }
            }
            None => {}
        }
    }
}
